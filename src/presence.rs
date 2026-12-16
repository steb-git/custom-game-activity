//! The presence updates the client sends, with the chosen game put in.

use std::{
   collections::BTreeSet,
   fmt::Write as _,
};

use crate::{
   game::Game,
   state::{
      COUNT_EVERY_MS,
      PLAYED_KEY,
      Started,
      field,
      remember,
      save_games,
      save_stats,
      with,
   },
   strings::{
      clip_name,
      quote,
      valid_id,
   },
   sunbird::plugin::{
      host::{
         now,
         sleep,
      },
      json::Value,
      log::{
         Level,
         write,
      },
   },
};

/// The fewest characters Discord takes for a picture's hover text.
const MIN_LARGE_TEXT: usize = 2;

/// Whether an activity is a game ("Playing", type 0).
fn is_game(item: &Value) -> bool {
   item.get("type").and_then(|t| t.integer()) == Some(0)
}

/// Counts the time the custom game shows, for its stats, every
/// [`COUNT_EVERY_MS`] for as long as the plugin runs.
pub async fn keep_counting() {
   loop {
      sleep(COUNT_EVERY_MS).await;
      with(|state| {
         if state.showing.is_some() {
            state.count_shown();
            save_stats(&state.stats);
         }
      });
   }
}

/// Notes the real games Discord detected in the presence update `payload`,
/// for the menu's "Games you played" and their stats.
pub fn note_played(payload: &Value) {
   let current = payload.get("activities").map_or_default(|a| a.items());
   with(|state| {
      state.count_played(
         current
            .iter()
            .filter(|item| is_game(item))
            .map(|item| field(item, "application_id"))
            .filter(|id| valid_id(id))
            .collect::<BTreeSet<_>>(),
      );
      let active = state.config.active_id().map(str::to_owned);
      for item in current.iter().filter(|item| is_game(item)) {
         let played = Game {
            id: field(item, "application_id"),
            name: field(item, "name"),
            ..Game::default()
         };
         if valid_id(&played.id)
            && Some(&played.id) != active.as_ref()
            && remember(&mut state.played, &played)
         {
            save_games(PLAYED_KEY, &state.played);
         }
      }
   });
}

/// The kinds of session that are this or another Discord client, whose
/// games aren't a linked console's: this client's own are seen in its
/// presence updates already.
const CLIENT_SESSIONS: [&str; 3] = ["desktop", "web", "mobile"];

/// Notes the games the account's other sessions play (a linked console,
/// whose games never pass through this client's presence updates), from
/// a `SESSIONS_REPLACE` event's `payload`: a list of sessions, each with its
/// `client_info` and `activities`. The `"all"` session is everyone's sum,
/// and client sessions are left out. Gives whether "Games you played"
/// changed.
pub fn note_sessions(payload: &Value) -> bool {
   let sessions = payload.items();
   log_sessions(&sessions);
   with(|state| {
      let active = state.config.active_id().map(str::to_owned);
      let mut playing = BTreeSet::new();
      let mut changed = false;
      for session in &sessions {
         let client = session
            .get("client_info")
            .map_or_default(|info| field(&info, "client"));
         if field(session, "session_id") == "all" || CLIENT_SESSIONS.contains(&client.as_str()) {
            continue;
         }
         let activities = ["activities", "hidden_activities"]
            .into_iter()
            .filter_map(|key| session.get(key))
            .flat_map(|list| list.items());
         for item in activities.filter(is_game) {
            let played = Game {
               id: field(&item, "application_id"),
               name: clip_name(&field(&item, "name")),
               ..Game::default()
            };
            if !valid_id(&played.id) || Some(&played.id) == active.as_ref() {
               continue;
            }
            playing.insert(played.id.clone());
            if remember(&mut state.played, &played) {
               changed = true;
            }
         }
      }
      state.count_remote(playing);
      if changed {
         save_games(PLAYED_KEY, &state.played);
      }
      changed
   })
   .unwrap_or(false)
}

/// Logs what a `SESSIONS_REPLACE` holds, when it differs from the last one:
/// each session's kind and its games, without its ID. For finding out how a
/// linked console's games come in.
fn log_sessions(sessions: &[Value]) {
   let mut line = String::new();
   for session in sessions {
      let info = session.get("client_info");
      let id = field(session, "session_id");
      let kind = if id == "all" {
         "all"
      } else if id.starts_with("h:") {
         "headless"
      } else {
         "session"
      };
      let _ = write!(
         line,
         "[{kind} client={} os={} status={}",
         info.as_ref().map_or_default(|info| field(info, "client")),
         info.as_ref().map_or_default(|info| field(info, "os")),
         field(session, "status"),
      );
      for key in ["activities", "hidden_activities"] {
         for item in session.get(key).map_or_default(|list| list.items()) {
            let _ = write!(
               line,
               " {key}:{{type={} name={:?} app={} platform={}}}",
               item.get("type").and_then(|t| t.integer()).unwrap_or(-1),
               field(&item, "name"),
               field(&item, "application_id"),
               field(&item, "platform"),
            );
         }
      }
      line.push(']');
   }
   let fresh = with(|state| {
      let fresh = state.remote_logged != line;
      if fresh {
         state.remote_logged.clone_from(&line);
      }
      fresh
   })
   .unwrap_or(false);
   if fresh {
      write(Level::Info, &format!("sessions: {line}"));
   }
}

/// The presence update `d` with the chosen game in it, or `None` to keep it.
pub fn rewrite(d: &str) -> Option<String> {
   rewrite_payload(&Value::parse(d)?)
}

/// Puts the chosen game in the presence update `payload`, and gives it as
/// text; `None` (and `payload` left as it was) to keep it. Starts the elapsed
/// timer of a newly shown game on the way.
pub fn rewrite_payload(payload: &Value) -> Option<String> {
   with(|state| {
      let current = payload.get("activities").map_or_default(|a| a.items());
      let config = &state.config;
      if !config.enabled {
         return None;
      }
      let active = config.active_id()?.to_owned();
      if config.real_first
         && current
            .iter()
            .any(|item| is_game(item) && field(item, "application_id") != active)
      {
         return None;
      }

      // Every name is clipped, not just the title: one from storage, /rpc or
      // the game list may be padded or too long, and Discord refuses those.
      let name = [
         config.title.clone(),
         if config.searched.id == active {
            config.searched.name.clone()
         } else {
            String::new()
         },
         if state.looked_up.id == active {
            state.looked_up.name.clone()
         } else {
            String::new()
         },
         // Known only from the game list (a manual ID /rpc doesn't know).
         state
            .active_game()
            .map_or_default(|game| state.known(&game).name),
      ]
      .into_iter()
      .map(|name| clip_name(&name))
      .find(|name| !name.is_empty())
      .unwrap_or_else(|| "Game".to_owned());

      // Keep the elapsed timer from resetting on every presence update.
      if state.started.id != active {
         state.started = Started {
            id: active.clone(),
            at: now(),
         };
         if config.keep_timer {
            state.started.save();
         }
      }

      let mut activity = format!(
         r#"{{"application_id":{},"name":{},"type":0,"timestamps":{{"start":{}}}"#,
         quote(&active),
         quote(&name),
         state.started.at,
      );
      if !config.platform.is_empty() {
         let _ = write!(activity, r#","platform":{}"#, quote(&config.platform));
      }
      // Console and device activities show the game's box art, not its icon.
      if let Some(asset) = state.box_art().and_then(|art| art.asset.as_ref()) {
         let _ = write!(activity, r#","assets":{{"large_image":{}"#, quote(asset));
         // The picture's hover text; Discord takes [`MIN_LARGE_TEXT`] to
         // [`MAX_ACTIVITY_NAME`] characters, and `name` is clipped to that.
         if name.chars().count() >= MIN_LARGE_TEXT {
            let _ = write!(activity, r#","large_text":{}"#, quote(&name));
         }
         activity.push('}');
      }
      activity.push('}');

      // Replace only "Playing" activities; keep custom status (type 4),
      // Spotify, etc.
      let mut list = vec![activity];
      list.extend(
         current
            .iter()
            .filter(|item| !is_game(item))
            .map(Value::to_text),
      );
      payload
         .set("activities", &format!("[{}]", list.join(",")))
         .then(|| payload.to_text())
   })
   .flatten()
}

/// The update `payload` with the status, `since` and `afk` of the update
/// `hold`, as text.
pub fn keep_status(payload: &Value, hold: &str) -> Option<String> {
   let hold = Value::parse(hold)?;
   for key in ["status", "since", "afk"] {
      if let Some(value) = hold.get(key) {
         payload.set(key, &value.to_text());
      }
   }
   Some(payload.to_text())
}

/// The activities of a presence update, as text.
fn activities(d: &str) -> String {
   Value::parse(d)
      .and_then(|payload| payload.get("activities"))
      .map_or_default(|list| list.to_text())
}

/// Whether friends see other activities than the next update would carry.
pub fn out_of_date() -> bool {
   let Some(client_d) = with(|state| state.client_d.clone()) else {
      return false;
   };
   if client_d.is_empty() {
      // No update seen since the plugin started (installed or turned on
      // with Discord running): one is needed if there's a game to show.
      return with(|state| state.config.enabled && state.config.active_id().is_some())
         .unwrap_or(false);
   }
   // `rewrite` starts the timer of a newly picked game, as the next real
   // update will; doing it twice changes nothing.
   let next = rewrite(&client_d).unwrap_or(client_d);
   with(|state| activities(&next) != activities(&state.sent)).unwrap_or(false)
}
