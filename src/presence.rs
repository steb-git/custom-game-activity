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

/// The game a "Playing" activity `item` is, unless it isn't a game, its ID
/// isn't valid, or it's `active` (the custom game the plugin itself shows).
fn played_game(item: &Value, active: Option<&str>) -> Option<Game> {
   let id = field(item, "application_id");
   (is_game(item) && valid_id(&id) && Some(id.as_str()) != active).then(|| {
      Game {
         id,
         name: clip_name(&field(item, "name")),
         ..Game::default()
      }
   })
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
      let mut changed = false;
      for played in current
         .iter()
         .filter_map(|item| played_game(item, active.as_deref()))
      {
         changed |= remember(&mut state.played, &played);
      }
      if changed {
         save_games(PLAYED_KEY, &state.played);
      }
   });
}

/// The `client_info.client` kinds of Discord's own apps. Their games are
/// left to each app: this one's are seen in its presence updates.
const CLIENT_SESSIONS: [&str; 3] = ["desktop", "web", "mobile"];
/// The session that sums up all the others.
const ALL_SESSIONS: &str = "all";

/// Notes the games the account's other sessions play, from a
/// `SESSIONS_REPLACE` event's `payload` (a list of sessions, each with its
/// `client_info` and `activities`): any session that isn't the `"all"` sum or
/// one of Discord's own apps (desktop, web, mobile), such as a linked console,
/// whose games never pass through this client's presence updates. Only games
/// that just started move to the front of "Games you played", so two running
/// at once don't keep swapping places. Gives whether that list changed.
pub fn note_sessions(payload: &Value) -> bool {
   let sessions = payload.items();
   with(|state| {
      let active = state.config.active_id().map(str::to_owned);
      let mut playing = Vec::new();
      for session in &sessions {
         let client = session
            .get("client_info")
            .map_or_default(|info| field(&info, "client"));
         if field(session, "session_id") == ALL_SESSIONS
            || CLIENT_SESSIONS.contains(&client.as_str())
         {
            continue;
         }
         playing.extend(
            session
               .get("activities")
               .map_or_default(|list| list.items())
               .iter()
               .filter_map(|item| played_game(item, active.as_deref())),
         );
      }
      let mut changed = false;
      for game in playing
         .iter()
         .filter(|game| !state.remote.contains(&game.id))
      {
         changed |= remember(&mut state.played, game);
      }
      write(
         Level::Debug,
         &format!(
            "sessions: {}, games on other devices: {}",
            sessions.len(),
            playing.len()
         ),
      );
      state.count_remote(playing.into_iter().map(|game| game.id).collect());
      if changed {
         save_games(PLAYED_KEY, &state.played);
      }
      changed
   })
   .unwrap_or(false)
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
