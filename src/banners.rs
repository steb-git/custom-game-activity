//! The notification banners that tell the user what happened.

use crate::{
   game::Game,
   menu::{
      Detail,
      status_lines,
   },
   platform::badge_line,
   state::{
      State,
      with,
   },
   sunbird::plugin::{
      log::{
         Level,
         write,
      },
      ui::{
         PictureShape,
         notify,
         notify_picture,
      },
   },
};

/// A notification banner naming the plugin, with `picture` on its left when
/// given. Plugin banners have no accent colour, duration or close handle, so
/// they all look alike and close on their own. Logged at Debug only, as they
/// can hold what the user typed.
pub fn banner(title: &str, body: &str, picture: Option<&str>) {
   write(Level::Debug, &format!("banner: {title}: {body}"));
   let body = (!body.is_empty()).then(|| body.to_owned());
   match picture {
      Some(url) => notify_picture(title, body.as_deref(), false, url, PictureShape::Square),
      None => notify(title, body.as_deref(), false),
   }
}

/// The name the profile will show: the custom title, else the game's name.
pub fn shown_name(game: &Game, title: &str) -> String {
   [title.trim(), game.name.as_str()]
      .into_iter()
      .find(|name| !name.is_empty())
      .map_or_else(|| format!("Application ID {}", game.id), str::to_owned)
}

/// The first of two banners: "Applying… · <name>" and its badge line, no
/// picture yet. `apply_now` follows it with "Game status set" (with the
/// game's thumbnail) once it shows.
pub fn show_preview(game: &Game, detail: &str, platform: &str, title: &str) {
   let mut badge = badge_line(platform);
   if !detail.is_empty() {
      badge.push_str("  •  ");
      badge.push_str(detail);
   }
   let enabled = with(|state| {
      state.announce = state.config.enabled;
      state.config.enabled
   })
   .unwrap_or(false);
   if enabled {
      banner(
         &format!("Applying… · {}", shown_name(game, title)),
         &format!("{badge}\nShowing it on your profile…"),
         None,
      );
   } else {
      banner(
         &format!("Saved · {}", shown_name(game, title)),
         &format!("{badge}\nTurn on “Show my custom game” to show it."),
         None,
      );
   }
}

/// The basics of what's showing, for the "Game status set" banner: the
/// title, the activity's picture and which game wins, as Status Details
/// words them.
fn status_summary(state: &State) -> String {
   let custom = !state.config.title.trim().is_empty();
   status_lines(state)
      .into_iter()
      .filter(|line| matches!(line.detail, Detail::Title | Detail::Art | Detail::Priority))
      .map(|line| {
         if line.detail == Detail::Title && custom {
            format!("Custom title {}", line.value)
         } else {
            line.value
         }
      })
      .collect::<Vec<_>>()
      .join("  •  ")
}

/// What the "Game status set" banner tells.
struct Applied {
   game:     Game,
   platform: String,
   title:    String,
   summary:  String,
}

/// The second banner, once a change shows (or a turned-off game is gone).
pub fn announce_applied() {
   // `None`: nothing to tell; `Some(None)`: the custom game was turned off.
   let Some(shown) = with(|state| {
      // Turned on with no game picked: nothing to tell.
      if !std::mem::take(&mut state.announce)
         || (state.config.enabled && state.active_game().is_none())
      {
         return None;
      }
      Some(
         state
            .config
            .enabled
            .then(|| state.active_game().map(|game| state.known(&game)))
            .flatten()
            .map(|game| {
               Applied {
                  game,
                  platform: state.config.platform.clone(),
                  title: state.config.title.clone(),
                  summary: status_summary(state),
               }
            }),
      )
   })
   .flatten() else {
      return;
   };
   match shown {
      Some(Applied {
         game,
         platform,
         title,
         summary,
      }) => {
         banner(
            &format!("Game status set · {}", shown_name(&game, &title)),
            &format!("{}\n{summary}", badge_line(&platform)),
            game.icon_url().as_deref(),
         );
      },
      None => {
         banner(
            "Custom game off",
            "Service off. Detected games take priority now.",
            None,
         );
      },
   }
}

/// Previews the game that will be shown, if there is one, with the current
/// platform and title. Returns whether there was one.
pub fn preview_active(detail: &str) -> bool {
   let found = with(|state| {
      state.active_game().map(|game| {
         (
            game,
            state.config.platform.clone(),
            state.config.title.clone(),
         )
      })
   })
   .flatten();
   match found {
      Some((game, platform, title)) => {
         show_preview(&game, detail, &platform, &title);
         true
      },
      None => false,
   }
}
