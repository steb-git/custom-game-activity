//! What the menu's buttons, switches and boxes do.

use crate::{
   BAD_ID,
   DEFER_APPLY,
   DEFER_POSTERS,
   DEFER_TIMER,
   apply::apply_now,
   banners::{
      banner,
      preview_active,
      show_preview,
   },
   exports::sunbird::plugin::ui_handler::Event,
   game::Game,
   layout::{
      PREDICTED,
      RECENTS,
   },
   menu::{
      ACCOUNT_BUTTON,
      ACTIVITY_ART_SWITCH,
      ART_SWITCH,
      CLEAR_CANCEL,
      CLEAR_RECENTS,
      CLEAR_YES,
      CLEARED_MS,
      CardView,
      DETAILS_BACK,
      DETAILS_COMMUNITY,
      DETAILS_LOAD,
      DETAILS_REMOVE,
      DETAILS_STEAM,
      DETAILS_TRAILER,
      DETAILS_WIKI,
      DETAILS_XBOX,
      ENABLED,
      KEEP_TIMER,
      MANUAL_BUTTON,
      MANUAL_INPUT,
      PAGE_OFFSET,
      PLATFORM_BASE,
      PLAYED_BASE,
      PREDICT_BASE,
      REAL_GAMES,
      RECENT_BASE,
      REMOVE_OFFSET,
      ROOT,
      SEARCH_BUTTON,
      SEARCH_INPUT,
      TITLE_BUTTON,
      TITLE_INPUT,
      VIEW_SWITCH,
      cleared_words,
      close_details,
      open,
      refresh_page,
      results_block,
      show_details,
   },
   platform::{
      PLATFORMS,
      box_art_by_default,
   },
   search::{
      MIN_QUERY_CHARS,
      matches_for,
   },
   state::{
      ACTIVITY_ART_KEY,
      ACTIVITY_BOX_ART,
      ACTIVITY_ICON,
      ART_KEY,
      ART_POSTER,
      ART_SQUARE,
      Clearing,
      ENABLED_KEY,
      KEEP_TIMER_KEY,
      MANUAL_KEY,
      PLATFORM_KEY,
      PLAYED_KEY,
      Page,
      REAL_FIRST_KEY,
      RECENT_KEY,
      SEARCHED_KEY,
      Started,
      State,
      TIMER_KEEP,
      TITLE_KEY,
      VIEW_GRID,
      VIEW_KEY,
      VIEW_LIST,
      remember,
      save,
      save_bool,
      save_games,
      save_text,
      with,
   },
   stores::{
      detectable_games,
      fetch_box_art,
      fetch_details,
      fetch_portraits,
      look_up,
   },
   strings::{
      clip_name,
      safe,
      url_encode,
      valid_id,
   },
   sunbird::plugin::{
      host::{
         defer,
         now,
         sleep,
      },
      log::{
         Level,
         write,
      },
      ui::{
         Component,
         Text,
         TextStyle,
         open_url,
         toast,
      },
   },
   ui::{
      results_box,
      text,
   },
};

/// How long typing must pause before the predictions update.
const TYPING_PAUSE_MS: u32 = 250;

/// The id of the game drawn at `at` on a recents shelf. Buttons resolve
/// through what was drawn, not the live list, since "Games you played" can
/// grow while the menu is open.
fn drawn_id(state: &State, base: u32, at: usize) -> Option<String> {
   let page = state.page.as_ref()?;
   let drawn = if base == RECENT_BASE {
      &page.drawn_recent
   } else {
      &page.drawn_played
   };
   drawn.get(at).cloned()
}

/// Takes a game off a recents list.
fn forget(base: u32, at: usize) {
   with(|state| {
      let Some(id) = drawn_id(state, base, at) else {
         return;
      };
      let (list, key) = if base == RECENT_BASE {
         (&mut state.recent, RECENT_KEY)
      } else {
         (&mut state.played, PLAYED_KEY)
      };
      list.retain(|game| game.id != id);
      save_games(key, list);
   });
   refresh_page();
}

/// The recents' Remove all, Cancel and Yes, delete.
fn clear_pressed(tag: u32) {
   let generation = with(|state| {
      let page = state.page.as_mut()?;
      // Only from the state that shows the button (a double click's second
      // press comes after it changed).
      match (tag, page.clearing) {
         (CLEAR_RECENTS, Clearing::Idle) => page.clearing = Clearing::Asking,
         (CLEAR_CANCEL, Clearing::Asking) => page.clearing = Clearing::Idle,
         (CLEAR_YES, Clearing::Asking) => {
            page.clearing = Clearing::Cleared(now() + CLEARED_MS, page.clear_base);
            let generation = page.generation;
            state.recent.clear();
            state.played.clear();
            save_games(RECENT_KEY, &state.recent);
            save_games(PLAYED_KEY, &state.played);
            return Some(Some(generation));
         },
         _ => return None,
      }
      Some(None)
   })
   .flatten();
   let Some(generation) = generation else {
      return;
   };
   refresh_page();
   if let Some(generation) = generation {
      defer(crate::DEFER_CLEARED, generation);
   }
}

/// Counts the recents' "cleared" message down each second, then puts Remove
/// all back, while menu `generation` is open and the count is the one
/// started (a second clear starts its own).
pub async fn count_down_cleared(generation: u64) {
   loop {
      // To the next whole second left, so each tick shows a new number.
      let wait = with(|state| {
         let page = state
            .page
            .as_ref()
            .filter(|page| page.generation == generation)?;
         let Clearing::Cleared(until, _) = page.clearing else {
            return None;
         };
         let left = until.saturating_sub(now());
         Some(
            match left % 1000 {
               0 => 1000,
               part => part,
            }
            .min(left.max(1)),
         )
      })
      .flatten();
      let Some(wait) = wait else {
         return;
      };
      sleep(u32::try_from(wait).unwrap_or(1000)).await;
      let done = with(|state| {
         let page = state
            .page
            .as_mut()
            .filter(|page| page.generation == generation)?;
         let Clearing::Cleared(until, _) = page.clearing else {
            return None;
         };
         let at = now();
         if until <= at {
            page.clearing = Clearing::Idle;
            return Some(true);
         }
         if let Some(countdown) = &page.cleared_text {
            let _ = countdown.update(&Component::Text(Text {
               value: cleared_words(until, at),
               style: TextStyle::Body,
               color: Some(crate::layout::BLURPLE),
            }));
         }
         Some(false)
      })
      .flatten();
      match done {
         Some(true) => {
            refresh_page();
            return;
         },
         Some(false) => {},
         None => return,
      }
   }
}

/// The Activity art switch. Box art is fetched by `handle` after this, if
/// it's needed; then the change is applied like any other.
fn set_activity_art(box_art: bool) {
   with(|state| state.config.box_art = box_art);
   save_activity_art(box_art);
   refresh_page();
}

/// Saves the Activity art choice.
fn save_activity_art(box_art: bool) {
   save_text(
      ACTIVITY_ART_KEY,
      if box_art {
         ACTIVITY_BOX_ART
      } else {
         ACTIVITY_ICON
      },
   );
}

fn set_view(grid: bool) {
   with(|state| state.grid = grid);
   save_text(VIEW_KEY, if grid { VIEW_GRID } else { VIEW_LIST });
   refresh_page();
}

async fn set_art(posters: bool) {
   with(|state| state.posters = posters);
   save_text(ART_KEY, if posters { ART_POSTER } else { ART_SQUARE });
   refresh_page();
   if posters {
      fetch_portraits().await;
      refresh_page();
   }
}

/// Redraws the predictions under the search box for what it holds now.
fn predict() {
   with(|state| {
      let query = state
         .page
         .as_ref()
         .map_or_default(|page| page.query.trim().to_lowercase());
      let chosen = state.config.searched.id.clone();
      let shown = match state.search.games.as_deref() {
         Some(games) if query.chars().count() >= MIN_QUERY_CHARS => {
            matches_for(games, &state.search.keys, &query)
               .into_iter()
               .take(PREDICTED)
               .filter_map(|at| games.get(at).cloned())
               .collect::<Vec<_>>()
         },
         _ => vec![],
      };
      let Some(page) = state.page.as_mut() else {
         return;
      };
      for old in page.predicted.drain(..) {
         page.predictions.remove(&old);
      }
      let note = if !shown.is_empty() || query.chars().count() < MIN_QUERY_CHARS {
         None
      } else if state.search.games.is_some() {
         Some("No games match.")
      } else if state.search.failed {
         Some("Couldn't load Discord's game list. Press Search to try again.")
      } else {
         Some("Loading games…")
      };
      if let Some(note) = note
         && let Ok(line) = text(note, TextStyle::Muted)
         && let Ok(boxed) = results_box(&line, 0)
      {
         page.predictions.insert(&boxed, None);
         page.predicted.push(boxed);
      }
      if !shown.is_empty() {
         match results_block(&shown, &chosen) {
            Ok(boxed) => {
               page.predictions.insert(&boxed, None);
               page.predicted.push(boxed);
            },
            Err(err) => write(Level::Warn, &format!("search results: {err}")),
         }
      }
      page.shown = shown;
   });
}

/// Makes `game` the shown game, remembers it, and says so.
fn choose(game: &Game, detail: &str) {
   let settings = with(|state| {
      if state.config.active_id() != Some(game.id.as_str()) {
         state.count_set(&game.id);
      }
      state.config.searched = game.stored();
      state.looked_up = game.clone();
      if remember(&mut state.recent, game) {
         save_games(RECENT_KEY, &state.recent);
      }
      (state.config.platform.clone(), state.config.title.clone())
   });
   let Some((platform, title)) = settings else {
      return;
   };
   save(SEARCHED_KEY, &game.to_json());
   show_preview(game, detail, &platform, &title);
   refresh_page();
   predict();
}

/// The Search button and Enter: the next best match for what's typed.
async fn search() {
   let raw = with(|state| state.page.as_ref().map(|page| page.query.trim().to_owned()))
      .flatten()
      .unwrap_or_default();
   let query = raw.to_lowercase();
   if query.is_empty() {
      banner(
         "Nothing to search",
         "Type a game name in the search box first.",
         None,
      );
      return;
   }
   if let Err(err) = detectable_games(false).await {
      banner(
         "Search failed",
         &format!("Couldn't load Discord's game list ({err})."),
         None,
      );
      return;
   }
   let next = with(|state| {
      let search = &mut state.search;
      if search.query != query {
         search.matches = matches_for(
            search.games.as_deref().unwrap_or_default(),
            &search.keys,
            &query,
         );
         search.query = query;
         search.index = 0;
      } else if !search.matches.is_empty() {
         search.index = (search.index + 1) % search.matches.len();
      }
      let games = search.games.as_ref()?;
      let &at = search.matches.get(search.index)?;
      Some((
         games.get(at)?.clone(),
         search.index + 1,
         search.matches.len(),
      ))
   })
   .flatten();
   match next {
      Some((game, number, total)) => choose(&game, &format!("Match {number} of {total}")),
      None => {
         banner(
            "No matches",
            &format!("No games found matching '{raw}'."),
            None,
         );
      },
   }
}

/// Typing in the search box: the predictions update once typing pauses.
async fn typed(query: String) {
   let start = with(|state| {
      let page = state.page.as_mut()?;
      page.query = query;
      page.typed_at = now();
      (!page.waiting).then(|| {
         page.waiting = true;
         page.generation
      })
   })
   .flatten();
   let Some(generation) = start else {
      return;
   };
   if detectable_games(true).await.is_err() {
      write(Level::Warn, "couldn't load the game list");
   }
   loop {
      sleep(TYPING_PAUSE_MS).await;
      let settled = with(|state| {
         let page = state
            .page
            .as_mut()
            .filter(|page| page.generation == generation)?;
         let quiet = now().saturating_sub(page.typed_at) >= u64::from(TYPING_PAUSE_MS);
         if quiet {
            page.waiting = false;
         }
         Some(quiet)
      })
      .flatten();
      match settled {
         Some(true) => break,
         Some(false) => {},
         None => return,
      }
   }
   predict();
}

async fn use_manual() {
   let raw = with(|state| {
      state
         .page
         .as_ref()
         .map(|page| page.manual.trim().to_owned())
   })
   .flatten()
   .unwrap_or_default();
   if raw.is_empty() {
      banner(
         "No Game ID",
         "Paste an Application ID in the box first.",
         None,
      );
      return;
   }
   if !valid_id(&raw) {
      banner("Invalid Game ID", BAD_ID, None);
      return;
   }
   with(|state| {
      if state.config.active_id() != Some(raw.as_str()) {
         state.count_set(&raw);
      }
      state.config.manual.clone_from(&raw);
      state.config.searched = Game::default();
   });
   save_text(MANUAL_KEY, &raw);
   save(SEARCHED_KEY, &Game::default().to_json());
   look_up(raw).await;
   with(|state| {
      let game = state.looked_up.clone();
      if remember(&mut state.recent, &game) {
         save_games(RECENT_KEY, &state.recent);
      }
   });
   preview_active("Manual ID");
   refresh_page();
   fetch_posters_later();
}

/// Fetches the recents' posters on their own, so the change goes out to the
/// profile without waiting for them (they don't change what friends see).
fn fetch_posters_later() {
   defer(DEFER_POSTERS, 0);
}

/// Makes the typed title the one shown.
fn apply_title() {
   let title = with(|state| {
      let draft = clip_name(&state.page.as_ref()?.title_draft);
      state.config.title.clone_from(&draft);
      Some(draft)
   })
   .flatten();
   if let Some(title) = &title {
      save_text(TITLE_KEY, title);
   }
   let custom = with(|state| !state.config.title.trim().is_empty()).unwrap_or(false);
   if !preview_active(if custom {
      "Custom title"
   } else {
      "Official title"
   }) {
      banner(
         "No game selected",
         "Pick a game first, then apply your title.",
         None,
      );
   }
   refresh_page();
}

fn set_platform(at: usize) {
   let Some(&(value, _)) = PLATFORMS.get(at) else {
      return;
   };
   // A new badge sets Activity art to what suits it (box art for the
   // PlayStation ones, the icon for the rest); picking the same one again
   // keeps what the user chose on the switch.
   let box_art = with(|state| {
      let changed = state.config.platform != value;
      value.clone_into(&mut state.config.platform);
      if changed {
         state.config.box_art = box_art_by_default(value);
         state.count_platform();
         // Unless it's kept running, the timer starts over with the badge.
         if !state.config.keep_timer {
            state.started = Started::default();
         }
      }
      changed.then_some(state.config.box_art)
   })
   .flatten();
   save_text(PLATFORM_KEY, value);
   if let Some(box_art) = box_art {
      save_activity_art(box_art);
   }
   refresh_page();
   // Preview the new badge on the chosen game.
   preview_active("");
}

/// The Timer switch: Keep running, the current start is saved so a
/// Discord restart picks it up; Restart, the saved one goes, so the next
/// restart or badge change starts the timer over.
fn set_keep_timer(on: bool) {
   with(|state| {
      state.config.keep_timer = on;
      if on {
         state.started.save();
      } else {
         Started::default().save();
      }
   });
   save_bool(KEEP_TIMER_KEY, on);
   refresh_page();
}

/// The switch on the menu and the one in settings both land here. Sunbird
/// keeps showing what the settings switch was last set to there, so after a
/// flip on the menu the two can disagree until the settings one is touched.
pub fn set_enabled(on: bool) {
   with(|state| {
      state.config.enabled = on;
      // Turned off, the game stops showing: turned back on, its timer
      // starts over instead of counting the time it was off.
      if !on {
         state.started = Started::default();
         state.started.save();
         state.announce = true;
      }
   });
   save_bool(ENABLED_KEY, on);
   refresh_page();
   if !on {
      banner(
         "Applying…",
         "Shutting down the custom game activity service…",
         None,
      );
   } else if !preview_active("Turned on") {
      with(|state| state.announce = false);
      banner("Custom game on", "Pick a game to show it.", None);
   }
}

/// Opens the menu, loads what it shows, then keeps its timer ticking for as
/// long as it stays open. A page still held from before is closed first:
/// Sunbird keeps only the newest page's close callback, so if another page
/// opened over ours we never hear it close, and refusing to reopen would
/// leave the menu stuck until restart.
pub async fn show_page() {
   let Some((generation, stale)) = with(|state| {
      state.pages += 1;
      (state.pages, state.page.take())
   }) else {
      return;
   };
   // Dropped outside `with`: closing it may call back into the host.
   drop(stale);
   // EXPERIMENT: icons drawn in it were never filed.
   crate::rounded::page_closed();
   if let Err(err) = open(generation) {
      write(Level::Warn, &format!("open page failed: {err}"));
      toast("Couldn't open the menu on this Discord build.");
      return;
   }
   // The game list names the recents, links them to Steam and feeds the
   // predictions; then Steam's portrait art.
   if detectable_games(true).await.is_ok() {
      refresh_page();
   }
   fetch_portraits().await;
   refresh_page();
   // The apply and the timer run on their own, so neither waits for the
   // other.
   if fetch_box_art().await && presence_sent() {
      defer(DEFER_APPLY, 0);
   }
   defer(DEFER_TIMER, generation);
}

/// Whether the client has sent a presence update since the plugin started.
/// Before that, the first one carries every change anyway.
pub fn presence_sent() -> bool {
   with(|state| !state.client_d.is_empty()).unwrap_or(false)
}

/// How often the menu's elapsed timer is redrawn.
const TIMER_TICK_MS: u32 = 1000;

/// Keeps the menu's elapsed timer ticking while menu `generation` is open.
pub async fn tick_timer(generation: u64) {
   loop {
      sleep(TIMER_TICK_MS).await;
      let alive = with(|state| {
         let page = state
            .page
            .as_ref()
            .filter(|page| page.generation == generation)?;
         // Kept ticking behind a game's page too (Sunbird doesn't redraw what's
         // off the page), so it's right the moment the settings show again.
         if page.timer.is_none() {
            return Some(());
         }
         let view = CardView::of(state);
         let shown = (view.time(), view.time_color());
         let page = state.page.as_mut()?;
         // Only when it reads differently: every change to a shown page
         // makes Sunbird copy the whole page.
         if page.drawn_timer.as_ref() != Some(&shown)
            && let Some(timer) = &page.timer
         {
            let _ = timer.update(&Component::Text(Text {
               value: shown.0.clone(),
               style: TextStyle::Body,
               color: Some(shown.1),
            }));
            page.drawn_timer = Some(shown);
         }
         Some(())
      })
      .flatten();
      if alive.is_none() {
         return;
      }
      crate::rounded::save_if_due();
   }
}

/// The game a recents button stands for.
fn recent_at(base: u32, at: usize) -> Option<Game> {
   with(|state| {
      let id = drawn_id(state, base, at)?;
      let list = if base == RECENT_BASE {
         &state.recent
      } else {
         &state.played
      };
      list
         .iter()
         .find(|game| game.id == id)
         .map(|game| state.known(game))
   })
   .flatten()
}

/// Runs `f` on the open menu, if there is one.
fn with_page(f: impl FnOnce(&mut Page)) {
   with(|state| state.page.as_mut().map(f));
}

/// Which of the `len` buttons tagged from `base` on `tag` is, if any.
fn slot(tag: u32, base: u32, len: usize) -> Option<usize> {
   let at = tag.checked_sub(base)? as usize;
   (at < len).then_some(at)
}

/// What a press, toggle or typing on the menu does.
pub async fn handle(tag: u32, event: Event) {
   // Whether the event may have changed what friends see. Typing in a box,
   // opening or closing the menu and the recents' Layout and Art switches
   // don't: an apply after them would clear a failed apply's message, and
   // could start status switches nobody asked for.
   let changed = match (tag, event) {
      (ROOT, Event::Dismissed) => {
         // Dropped outside `with`, like in `show_page`.
         let page = with(|state| state.page.take()).flatten();
         drop(page);
         // EXPERIMENT: nothing drawn in a closed menu gets filed.
         crate::rounded::page_closed();
         false
      },
      // Opening the menu applies box art it finds by itself.
      (ACCOUNT_BUTTON, Event::Press) => {
         show_page().await;
         false
      },
      (ENABLED, Event::Toggled(on)) => {
         set_enabled(on);
         true
      },
      (KEEP_TIMER, Event::Input(value)) => {
         set_keep_timer(value == TIMER_KEEP);
         // Nothing friends see changes until the next start.
         false
      },
      (REAL_GAMES, Event::Toggled(on)) => {
         with(|state| state.config.real_first = on);
         save_bool(REAL_FIRST_KEY, on);
         refresh_page();
         true
      },
      (SEARCH_INPUT, Event::Input(text)) => {
         typed(text).await;
         false
      },
      (SEARCH_INPUT, Event::Submit(text)) => {
         with_page(|page| page.query = text);
         search().await;
         true
      },
      (SEARCH_BUTTON, Event::Press) => {
         search().await;
         true
      },
      (MANUAL_INPUT, Event::Input(text)) => {
         with_page(|page| page.manual = text);
         false
      },
      (MANUAL_INPUT, Event::Submit(text)) => {
         with_page(|page| page.manual = text);
         use_manual().await;
         true
      },
      (MANUAL_BUTTON, Event::Press) => {
         use_manual().await;
         true
      },
      // The title only takes effect on Apply or Enter, not as it's typed.
      (TITLE_INPUT, Event::Input(text)) => {
         with_page(|page| page.title_draft = text);
         false
      },
      (TITLE_INPUT, Event::Submit(text)) => {
         with_page(|page| page.title_draft = text);
         apply_title();
         true
      },
      (TITLE_BUTTON, Event::Press) => {
         apply_title();
         true
      },
      (VIEW_SWITCH, Event::Input(value)) => {
         set_view(value != VIEW_LIST);
         false
      },
      (ART_SWITCH, Event::Input(value)) => {
         set_art(value != ART_SQUARE).await;
         false
      },
      (ACTIVITY_ART_SWITCH, Event::Input(value)) => {
         set_activity_art(value != ACTIVITY_ICON);
         true
      },
      // Looking at a game's details changes nothing friends see.
      (tag, Event::Press) if page_slot(tag).is_some() => {
         view_details(tag).await;
         false
      },
      (DETAILS_BACK..=DETAILS_XBOX, Event::Press) => details_pressed(tag),
      // Clearing the recents changes nothing friends see.
      (CLEAR_RECENTS..=CLEAR_YES, Event::Press) => {
         clear_pressed(tag);
         false
      },
      (DETAILS_COMMUNITY..=DETAILS_TRAILER, Event::Press) => {
         open_link(tag);
         false
      },
      (tag, Event::Press) => {
         pressed(tag);
         true
      },
      _ => false,
   };
   if !changed {
      return;
   }
   // A new game, badge or on/off may need box art. Already-known art costs
   // nothing, so this runs after every change.
   fetch_box_art().await;
   // Then, if what friends see is now out of date, update it.
   apply_now().await;
}

/// The recents group and place of the View Game Page button `tag`, if it
/// is one.
fn page_slot(tag: u32) -> Option<(u32, usize)> {
   [RECENT_BASE, PLAYED_BASE]
      .into_iter()
      .find_map(|base| slot(tag, base + PAGE_OFFSET, RECENTS).map(|at| (base, at)))
}

/// Shows the details of the recent game whose View Game Page button `tag`
/// is, in place of the menu's sections, looking them up the first time.
async fn view_details(tag: u32) {
   let Some((base, game)) =
      page_slot(tag).and_then(|(base, at)| Some((base, recent_at(base, at)?)))
   else {
      return;
   };
   let serial = with(|state| {
      let page = state.page.as_mut()?;
      page.view_serial += 1;
      page.viewing = Some((base, game.clone()));
      page.details_failed = false;
      page.partial = None;
      Some((page.generation, page.view_serial))
   })
   .flatten();
   show_details();
   if with(|state| state.details.contains_key(&game.id)) != Some(false) {
      return;
   }
   let found = fetch_details(&game).await;
   let still = with(|state| {
      // Still the view this lookup was started for: Back, another game or a
      // reopened menu since would make it another.
      let still = state
         .page
         .as_ref()
         .is_some_and(|page| Some((page.generation, page.view_serial)) == serial);
      match found {
         // Kept only when every store answered; else shown, and asked again
         // next time.
         Ok((details, true)) => {
            state.details.insert(game.id.clone(), details);
         },
         Ok((details, false)) if still => {
            if let Some(page) = state.page.as_mut() {
               page.partial = Some(details);
            }
         },
         Err(_) if still => {
            if let Some(page) = state.page.as_mut() {
               page.details_failed = true;
            }
         },
         Ok(_) | Err(_) => {},
      }
      still
   });
   if still == Some(true) {
      show_details();
   }
}

/// The game the details view shows, and its place on its shelf as drawn.
fn viewed() -> Option<(u32, Option<usize>, Game)> {
   with(|state| {
      let page = state.page.as_ref()?;
      let (base, game) = page.viewing.clone()?;
      let drawn = if base == RECENT_BASE {
         &page.drawn_recent
      } else {
         &page.drawn_played
      };
      let at = drawn.iter().position(|id| *id == game.id);
      Some((base, at, game))
   })
   .flatten()
}

/// A press on one of the details view's buttons; whether it may have
/// changed what friends see (Load and Remove may).
fn details_pressed(tag: u32) -> bool {
   match tag {
      DETAILS_LOAD => {
         load_viewed();
         true
      },
      DETAILS_REMOVE => {
         remove_viewed();
         true
      },
      DETAILS_STEAM | DETAILS_XBOX => {
         open_store_page(tag == DETAILS_STEAM);
         false
      },
      _ => {
         close_details();
         false
      },
   }
}

/// Opens the shown game's Steam (`steam`) or Xbox Store page in the browser.
fn open_store_page(steam: bool) {
   let url = with(|state| {
      let page = state.page.as_ref()?;
      let (_, game) = page.viewing.as_ref()?;
      let details = state.details.get(&game.id).or(page.partial.as_ref())?;
      if steam {
         let id = &details.steam_id;
         (!id.is_empty() && id.bytes().all(|b| b.is_ascii_digit()))
            .then(|| format!("https://store.steampowered.com/app/{id}/"))
      } else {
         let id = &details.xbox_id;
         safe(id).then(|| format!("https://www.xbox.com/games/store/_/{id}"))
      }
   })
   .flatten();
   if let Some(url) = url
      && let Err(err) = open_url(&url)
   {
      write(Level::Warn, &format!("open {url}: {err:?}"));
      toast("Couldn't open the store page.");
   }
}

/// Opens one of the details view's links in the browser: the shown game's
/// Steam Community hub (`DETAILS_COMMUNITY`), its PC Gaming Wiki page (by
/// its Steam app when it has one, else a search), or a search for its
/// trailers.
fn open_link(tag: u32) {
   let url = with(|state| {
      let page = state.page.as_ref()?;
      let (_, game) = page.viewing.as_ref()?;
      let steam = state
         .details
         .get(&game.id)
         .or(page.partial.as_ref())
         .map(|details| details.steam_id.clone())
         .filter(|id| !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit()));
      let name = game.display_name();
      match tag {
         DETAILS_COMMUNITY => steam.map(|id| format!("https://steamcommunity.com/app/{id}")),
         DETAILS_WIKI => {
            Some(steam.map_or_else(
               || {
                  format!(
                     "https://www.pcgamingwiki.com/w/index.php?search={}",
                     url_encode(name)
                  )
               },
               |id| format!("https://www.pcgamingwiki.com/api/appid.php?appid={id}"),
            ))
         },
         DETAILS_TRAILER => {
            Some(format!(
               "https://www.youtube.com/results?search_query={}",
               url_encode(&format!("{name} trailer"))
            ))
         },
         _ => None,
      }
   })
   .flatten();
   if let Some(url) = url
      && let Err(err) = open_url(&url)
   {
      write(Level::Warn, &format!("open {url}: {err:?}"));
      toast("Couldn't open the link.");
   }
}

/// The details view's Load: picks its game and goes back to the menu.
fn load_viewed() {
   let Some((base, _, game)) = viewed() else {
      return;
   };
   close_details();
   let detail = if base == RECENT_BASE {
      "From your recents"
   } else {
      "A game you played"
   };
   choose(&game, detail);
}

/// The details view's Remove: takes its game off its shelf and goes back.
fn remove_viewed() {
   let Some((base, at, _)) = viewed() else {
      return;
   };
   close_details();
   if let Some(at) = at {
      forget(base, at);
   }
}
/// A press on one of the menu's numbered buttons: a platform, a prediction,
/// or a recent game's Load or Remove.
fn pressed(tag: u32) {
   if let Some(at) = slot(tag, PLATFORM_BASE, PLATFORMS.len()) {
      set_platform(at);
   } else if let Some(at) = slot(tag, PREDICT_BASE, PREDICTED) {
      let picked = with(|state| state.page.as_ref()?.shown.get(at).cloned()).flatten();
      if let Some(game) = picked {
         choose(&game, "From search");
         fetch_posters_later();
      }
   } else {
      for (base, detail) in [
         (RECENT_BASE, "From your recents"),
         (PLAYED_BASE, "A game you played"),
      ] {
         if let Some(at) = slot(tag, base + REMOVE_OFFSET, RECENTS) {
            forget(base, at);
         } else if let Some(game) = slot(tag, base, RECENTS).and_then(|at| recent_at(base, at)) {
            choose(&game, detail);
         }
      }
   }
}
