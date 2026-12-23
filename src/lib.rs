//! Shows any game as the user's "Playing" status.
//!
//! Everything is set on the plugin's own menu page, opened from its settings
//! or from its button in the account bar. Each presence update the client
//! sends (op 3) gets the chosen game added through `gateway_send`, so nothing
//! extra goes to Discord and no Application ID of the user's own is needed.

// Test builds leave out the host glue below, so some helpers go unused there.
#![cfg_attr(test, allow(dead_code))]

// Pure helpers: they need nothing from the host, so `cargo test` builds and
// tests them on the host.
mod fit;
mod game;
mod layout;
mod platform;
mod proto;
mod search;
mod strings;

// The rest talks to the host through the bindings the `plugin` macro below
// generates. Those only build for wasm (the macro's allocator refuses any
// other target), so test builds leave them out.
#[cfg(not(test))] mod actions;
#[cfg(not(test))] mod apply;
#[cfg(not(test))] mod banners;
#[cfg(not(test))] mod icons;
#[cfg(not(test))] mod menu;
#[cfg(not(test))] mod presence;
#[cfg(not(test))] mod rounded;
#[cfg(not(test))] mod state;
#[cfg(not(test))] mod stores;
#[cfg(not(test))] mod ui;

#[cfg(not(test))]
use std::collections::{
   BTreeMap,
   BTreeSet,
};

#[cfg(not(test))]
use crate::{
   actions::{
      handle,
      presence_sent,
      set_enabled,
      show_page,
      tick_timer,
   },
   apply::{
      PENDING_SWITCH_KEY,
      apply_now,
      recover_switch,
   },
   exports::sunbird::plugin::{
      gateway_send_handler::Verdict,
      ui_handler::Event,
   },
   game::Game,
   menu::{
      account_button,
      define_settings,
      keep_account_button,
      refresh_account,
      refresh_page,
      retry_account_button,
   },
   presence::{
      keep_counting,
      keep_status,
      note_played,
      note_sessions,
      rewrite_payload,
   },
   state::{
      ART_KEY,
      ART_SQUARE,
      Config,
      ENABLED_KEY,
      OPEN_KEY,
      PLAYED_KEY,
      RECENT_KEY,
      STATE,
      Search,
      Started,
      State,
      VIEW_KEY,
      VIEW_LIST,
      load_games,
      load_small_posters,
      load_stats,
      read_text,
      with,
   },
   stores::{
      backfill_icon,
      fetch_box_art,
      fetch_portraits,
      look_up,
      shrink_posters,
   },
   sunbird::plugin::{
      gateway::{
         Filter,
         Payload,
         subscribe,
      },
      gateway_send::intercept,
      host::defer,
      json::Value,
      log::{
         Level,
         write,
      },
      settings::Value as Setting,
      storage,
      types::Place,
   },
};

// ---------------------------------------------------------------------------
// Text shown to the user
// ---------------------------------------------------------------------------

const PAGE_TITLE: &str = "Custom Game Activity";
/// The manual way, for when the automatic status switch can't be done.
const MANUAL_APPLY: &str = "Set your status to Idle once to show it.";
const BAD_ID: &str = "That doesn't look like a Game ID. It should be 17 to 20 digits.";

/// The manifest's description, as a sentence. The `plugin` macro only takes a
/// literal, so the two are kept in step by hand.
const ABOUT_TEXT: &str =
   "Show any game as your Playing status, with game search, console badges and custom titles.";
const AUTHOR: &str = "the_steb";
const REPO: &str = "github.com/steb-git/custom-game-activity";
/// Where the plugin works, one short line (a long one runs off the page).
const WORKS_ON: &str = "Works on Windows, macOS & Linux. Not on Android or iOS yet.";
/// The Discord build the plugin was last tested on.
const TESTED_DISCORD: &str = "v2.0.101652";

// ---------------------------------------------------------------------------
// Plugin
// ---------------------------------------------------------------------------

#[cfg(not(test))]
struct CustomGameActivity;

// `host::defer` tags: work started once the current call returns.
/// What start leaves for after it: lookups, box art, an unfinished switch.
const DEFER_START: u32 = 0;
/// An apply that shouldn't hold up the call that asked for it.
const DEFER_APPLY: u32 = 1;
/// The open menu's timer (`id` = the menu's generation).
const DEFER_TIMER: u32 = 2;
/// The recents' posters, after a pick.
const DEFER_POSTERS: u32 = 3;
/// The account bar button, when start couldn't put it up.
const DEFER_ACCOUNT: u32 = 4;
/// The recents' Steam posters, shrunk through Discord after they're found.
const DEFER_SHRINK: u32 = 5;
/// Counting how long the custom game shows, for its stats.
const DEFER_STATS: u32 = 6;
/// Rounding the photos (see `rounded`).
const DEFER_ROUND: u32 = 7;
/// The recents' "cleared" countdown (`id` = the menu's generation).
pub const DEFER_CLEARED: u32 = 8;

/// The gateway op of the presence updates the client sends.
const PRESENCE_UPDATE: u32 = 3;
/// The tag of the hook on them (the plugin's only send hook).
const PRESENCE_HOOK: u32 = 0;
/// The tag of the subscription to the account's sessions (the plugin's only
/// subscription): their games include a linked console's.
const SESSIONS_HOOK: u32 = 1;
/// The event listing the account's sessions and what each plays.
const SESSIONS_REPLACE: &str = "SESSIONS_REPLACE";

// The macro takes literals only: the description is `ABOUT_TEXT` without its
// full stop, the author is `AUTHOR`, and the version must match Cargo.toml's
// (the About line shows that one).
#[cfg(not(test))]
#[sunbird_sdk::plugin(
   grants: [gateway, gateway_send, http, discord_read, discord_write],
   platform: "desktop",
   description: "Show any game as your Playing status, with game search, console badges and \
                 custom titles",
   version: "2.4.1",
   author: "the_steb",
)]
impl Plugin for CustomGameActivity {
   #[expect(
      clippy::unused_async_trait_impl,
      reason = "the trait's init is async; its network work waits for DEFER_START"
   )]
   async fn init() -> Result<(), String> {
      let config = Config::load();
      // A start kept from before, if the timer is to keep running.
      let started = if config.keep_timer {
         Started::load()
      } else {
         Started::default()
      };
      let hook = intercept(PRESENCE_HOOK, PRESENCE_UPDATE)
         .map_err(|err| format!("presence hook refused: {err:?}"))?;
      // The account's sessions, for the games played on its other devices,
      // such as a linked console. A Discord build without the event refuses
      // it, and only those games are missed.
      let any = Filter {
         channel: None,
         guild:   None,
         author:  None,
      };
      let sessions_hook = subscribe(SESSIONS_HOOK, SESSIONS_REPLACE, any)
         .inspect_err(|err| write(Level::Warn, &format!("sessions hook refused: {err:?}")))
         .ok();
      define_settings(&config);
      let mut recent = load_games(RECENT_KEY);
      if recent.is_empty() && !config.searched.id.is_empty() {
         recent.push(config.searched.clone());
      }
      STATE.set(Some(State {
         config,
         search: Search::default(),
         looked_up: Game::default(),
         started,
         recent,
         played: load_games(PLAYED_KEY),
         portraits: BTreeMap::new(),
         steam_banners: BTreeMap::new(),
         small_posters: load_small_posters(),
         shrinking: false,
         shrink_failed_at: 0,
         shrink_refused: BTreeSet::new(),
         xbox: BTreeMap::new(),
         box_art: BTreeMap::new(),
         art_tries: BTreeMap::new(),
         grid: read_text(VIEW_KEY).as_deref() != Some(VIEW_LIST),
         posters: read_text(ART_KEY).as_deref() != Some(ART_SQUARE),
         details: BTreeMap::new(),
         stats: load_stats(),
         detected: BTreeSet::new(),
         detected_seeded: false,
         remote: BTreeSet::new(),
         remote_seeded: false,
         showing: None,
         stats_tick: 0,
         page: None,
         pages: 0,
         _send_hook: Some(hook),
         _sessions_hook: sessions_hook,
         client_d: String::new(),
         sent: String::new(),
         frames: 0,
         hold: None,
         picked: None,
         apply_gen: 0,
         applying: false,
         announce: false,
         apply_error: None,
         last_switch: 0,
         posters_failed_at: 0,
         account: account_button(PAGE_TITLE).ok(),
         account_shown: PAGE_TITLE.to_owned(),
         account_retrying: false,
      }));
      refresh_account();
      // Anything that needs the network waits for after start, so a slow
      // one doesn't hold it up.
      defer(DEFER_START, 0);
      defer(DEFER_STATS, 0);
      if with(|state| state.account.is_none()).unwrap_or(false) {
         retry_account_button();
      }
      Ok(())
   }

   async fn deferred(tag: u32, id: u64) {
      match tag {
         DEFER_START => start_late().await,
         DEFER_APPLY => apply_now().await,
         DEFER_TIMER => tick_timer(id).await,
         DEFER_POSTERS => {
            fetch_portraits().await;
            refresh_page();
         },
         DEFER_ACCOUNT => keep_account_button().await,
         DEFER_SHRINK => shrink_posters().await,
         DEFER_STATS => keep_counting().await,
         DEFER_ROUND => rounded::run(id).await,
         DEFER_CLEARED => actions::count_down_cleared(id).await,
         _ => write(Level::Debug, &format!("unknown deferred tag {tag}")),
      }
   }

   async fn setting_changed(key: String, value: Setting) {
      if let (ENABLED_KEY, Setting::Switch(on)) = (key.as_str(), value) {
         set_enabled(on);
         fetch_box_art().await;
         apply_now().await;
      }
   }

   async fn setting_pressed(key: String) {
      if key == OPEN_KEY {
         show_page().await;
      }
   }

   async fn ui_event(tag: u32, event: Event, _place: Place) {
      handle(tag, event).await;
   }

   #[expect(
      clippy::unused_async_trait_impl,
      reason = "the trait's handler is async; the posters' lookup waits for DEFER_POSTERS"
   )]
   async fn gateway_event(tag: u32, payload: &Payload) {
      if tag == SESSIONS_HOOK && note_sessions(&payload.json()) {
         // A new game in the recents: its poster, then a redraw.
         defer(DEFER_POSTERS, 0);
      }
   }

   fn gateway_send(_tag: u32, op: u32, d: String) -> Verdict {
      if op != PRESENCE_UPDATE {
         return Verdict::Keep;
      }
      // Parsed once: this runs on every presence update.
      let payload = Value::parse(&d);
      let status = payload
         .as_ref()
         .and_then(|payload| payload.get("status"))
         .and_then(|status| status.text());
      // Played games are noted before `rewrite` replaces them in `payload`.
      let mut out = payload.as_ref().and_then(|payload| {
         note_played(payload);
         rewrite_payload(payload)
      });
      let hold = with(|state| {
         state.frames += 1;
         state.held(status.as_deref())
      })
      .flatten();
      // Whether the update carries the custom game: before the status hold,
      // which makes an update to send even when it doesn't.
      let rewritten = out.is_some();
      // `payload` holds the rewritten update by now, if there is one.
      if let (Some(hold), Some(payload)) = (hold, &payload) {
         out = keep_status(payload, &hold).or(out);
      }
      // What friends now see, for the stats: the custom game when the update
      // going out has it, unless the status is invisible (which hides it).
      let visible = payload
         .as_ref()
         .and_then(|payload| payload.get("status"))
         .and_then(|status| status.text())
         .as_deref()
         != Some("invisible");
      with(|state| {
         let showing = (rewritten && visible)
            .then(|| state.config.active_id().map(str::to_owned))
            .flatten();
         state.set_showing(showing);
         state.sent = out.clone().unwrap_or_else(|| d.clone());
         state.client_d = d;
      });
      out.map_or(Verdict::Keep, Verdict::Replace)
   }
}

/// After start: a manual ID's name and an old pick's icon, then box art,
/// then an unfinished switch is finished.
#[cfg(not(test))]
async fn start_late() {
   let (manual, backfill) = with(|state| {
      let config = &state.config;
      let manual = config
         .active_id()
         .filter(|id| *id != config.searched.id)
         .map(str::to_owned);
      let backfill = (!config.searched.id.is_empty() && config.searched.icon.is_empty())
         .then(|| config.searched.id.clone());
      (manual, backfill)
   })
   .unwrap_or_default();
   // The name may come after the client's first update went out with
   // "Game", so it counts as a change to show.
   let named = manual.is_some();
   if let Some(id) = manual {
      look_up(id).await;
      refresh_account();
      refresh_page();
   }
   if let Some(id) = backfill {
      backfill_icon(id).await;
   }
   // Art found once the client has sent an update needs a fresh one.
   if (fetch_box_art().await || named) && presence_sent() {
      apply_now().await;
   }
   if storage::keys()
      .iter()
      .any(|key| key.starts_with(PENDING_SWITCH_KEY))
   {
      recover_switch().await;
   }
}
