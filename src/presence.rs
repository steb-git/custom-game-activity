//! The presence updates the client sends, with the chosen game put in.

use std::fmt::Write as _;

use crate::{
   game::Game,
   state::{
      PLAYED_KEY,
      Started,
      field,
      remember,
      save_games,
      with,
   },
   strings::{
      quote,
      valid_id,
   },
   sunbird::plugin::{
      host::now,
      json::Value,
   },
};

/// Discord refuses an activity name over this many characters.
const MAX_ACTIVITY_NAME: usize = 128;
/// The fewest characters Discord takes for a picture's hover text.
const MIN_LARGE_TEXT: usize = 2;

/// `text` trimmed and cut to what Discord takes as an activity name.
pub fn clip_name(text: &str) -> String {
   text.trim().chars().take(MAX_ACTIVITY_NAME).collect()
}

/// Whether an activity is a game ("Playing", type 0).
fn is_game(item: &Value) -> bool {
   item.get("type").and_then(|t| t.integer()) == Some(0)
}

/// Notes the real games Discord detected in the presence update `d`, for the
/// menu's "Games you played".
pub fn note_played(d: &str) {
   let Some(payload) = Value::parse(d) else {
      return;
   };
   let current = payload.get("activities").map_or_default(|a| a.items());
   with(|state| {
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

/// The presence update `d` with the chosen game in it, or `None` to keep it.
/// Starts the elapsed timer of a newly shown game on the way.
pub fn rewrite(d: &str) -> Option<String> {
   with(|state| {
      let payload = Value::parse(d)?;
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

      let name = [
         clip_name(&config.title),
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
      .find(|name| !name.is_empty())
      .unwrap_or_else(|| "Game".to_owned());

      // Keep the elapsed timer from resetting on every presence update.
      if state.started.id != active {
         state.started = Started {
            id: active.clone(),
            at: now(),
         };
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
         // [`MAX_ACTIVITY_NAME`] characters.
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

/// `d` with the status, `since` and `afk` of the update `hold`.
pub fn keep_status(d: &str, hold: &str) -> Option<String> {
   let payload = Value::parse(d)?;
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
