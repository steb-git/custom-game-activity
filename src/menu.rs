//! The menu page: its tags, the settings that open it, the now playing card,
//! Status Details, the sections, the recents, and the account bar button.

use std::collections::BTreeMap;

use sunbird_sdk::Slot;

use crate::{
   ABOUT_TEXT,
   AUTHOR,
   DEFER_ACCOUNT,
   PAGE_TITLE,
   REPO,
   TESTED_DISCORD,
   WORKS_ON,
   banners::shown_name,
   game::{
      Details,
      Game,
   },
   icons::{
      CLOCK,
      GAMEPAD,
      ID_CARD,
      INFO,
      JOYSTICK,
      MONITOR,
      PEN,
      PICTURE,
      POWER,
      SEARCH,
      icon,
      platform_icon,
      shrink,
      store_logo,
   },
   layout::{
      BADGE_PX,
      BANNER_H,
      BANNER_W,
      BLURPLE,
      BODY_LINE,
      BUTTON_H,
      CARD_ART,
      DETAILS_HEADING_PX,
      DETAILS_ICON,
      DETAILS_INFO_PANE,
      DETAILS_LINES,
      DETAILS_POSTER_H,
      DETAILS_POSTER_PANE,
      DETAILS_POSTER_W,
      DETAILS_TEXT_PX,
      DIALOG_TITLE_PX,
      FACT_PX,
      GAP_MD,
      GAP_SM,
      GAP_XS,
      GLANCE_PANE,
      GLANCE_TEXT_PX,
      GREEN,
      GREY,
      HEADING_LINE,
      LABEL_LINE,
      LINKS_PANE,
      LIST_BANNER_H,
      LIST_BANNER_W,
      LIVE_PANE,
      LIVE_X,
      PANE_PAD,
      PIECE_PX,
      POSTER_H,
      POSTER_W,
      PREDICTED,
      PREDICTION_ART,
      PREVIEW_PILL,
      RECENTS,
      RED,
      SCREENSHOT_H,
      SCREENSHOT_W,
      SCREENSHOTS,
      SHOT_COLS,
      SHOT_GAP,
      SHOTS_PANE,
      SOURCE_BADGE_PX,
      STAT_PANE,
      STATUS_LABEL_W,
      STATUS_PANE,
      STATUS_X,
      TILE_ICON,
      TILE_TEXT_H,
      TILE_W,
      TOP_FRAME_TALL,
      YELLOW,
      button_px,
      lines_px,
      logo_size,
      padded_label,
      pill_px,
      result_name,
      result_rows,
      spread_title,
      text_px,
      tile_lines,
      wrap,
   },
   platform::{
      PLATFORMS,
      platform_color,
      platform_name,
      playing_line,
   },
   state::{
      ACTIVITY_BOX_ART,
      ACTIVITY_ICON,
      ART_POSTER,
      ART_SQUARE,
      Clearing,
      Config,
      ENABLED_KEY,
      Footer,
      OPEN_KEY,
      Page,
      State,
      Stats,
      TIMER_KEEP,
      TIMER_RESTART,
      VIEW_GRID,
      VIEW_LIST,
      with,
   },
   stores::BoxArt,
   strings::{
      elapsed,
      shown_time,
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
      settings::{
         Kind,
         Spec,
         SwitchSpec,
         define,
      },
      types::Icon,
      ui::{
         Align,
         ButtonStyle,
         Component,
         Dialog,
         DialogSize,
         InputStyle,
         Mounted,
         Node,
         Scroll,
         Select,
         SelectEntry,
         Space,
         Stack,
         TextStyle,
         Toggle,
         mount,
         open_dialog,
         open_page,
      },
   },
   ui::{
      Paint,
      Piece,
      RESULT_GAP,
      aligned_column,
      badge,
      button,
      button_component,
      colored,
      column,
      field_row,
      firm,
      frame_piece,
      framed,
      framed_split,
      glyph,
      icon_node,
      icon_picture,
      input,
      node,
      pane,
      picture,
      results_box,
      row,
      rule,
      section,
      spacer,
      square_picture,
      swap_child,
      switch_block,
      text,
      unstretched,
   },
};

// ---------------------------------------------------------------------------
// Node tags
// ---------------------------------------------------------------------------

pub const ROOT: u32 = 1;
pub const ENABLED: u32 = 2;
pub const SEARCH_INPUT: u32 = 3;
pub const SEARCH_BUTTON: u32 = 4;
pub const MANUAL_INPUT: u32 = 5;
pub const MANUAL_BUTTON: u32 = 6;
pub const TITLE_INPUT: u32 = 7;
pub const TITLE_BUTTON: u32 = 8;
pub const REAL_GAMES: u32 = 9;
/// The Timer switch (keep running / restart), beside Activity art.
pub const KEEP_TIMER: u32 = 10;
/// The account bar button that opens the menu.
pub const ACCOUNT_BUTTON: u32 = 11;
/// The recents' Grid / List switch, or its two buttons where Discord has no
/// segmented control.
pub const VIEW_SWITCH: u32 = 12;
/// Square art (Discord's icons) or posters (Steam's portrait art).
pub const ART_SWITCH: u32 = 13;
/// What the activity itself shows: the game's icon or its store box art.
pub const ACTIVITY_ART_SWITCH: u32 = 14;
/// The details view's Back, Load and Remove buttons.
pub const DETAILS_BACK: u32 = 15;
pub const DETAILS_LOAD: u32 = 16;
pub const DETAILS_REMOVE: u32 = 17;
/// Its store page buttons.
pub const DETAILS_STEAM: u32 = 18;
pub const DETAILS_XBOX: u32 = 19;
/// One per entry of [`PLATFORMS`].
pub const PLATFORM_BASE: u32 = 20;
/// One per prediction under the search box.
pub const PREDICT_BASE: u32 = 40;
/// Load buttons: one per recent custom game, then one per recent game
/// actually played. Remove buttons follow at `REMOVE_OFFSET` past them,
/// and View Game Page buttons (which show the game's details) at
/// `PAGE_OFFSET`.
pub const RECENT_BASE: u32 = 60;
pub const PLAYED_BASE: u32 = 80;
pub const REMOVE_OFFSET: u32 = 100;
pub const PAGE_OFFSET: u32 = 200;
/// The View Game Page label, padded with no-break spaces (Sunbird keeps
/// them) so the button is as wide as Load and Remove beside each other:
/// measured in Discord, Load is 60px (its minimum), the gap 4, Remove 72,
/// and the bare label's button about 123, a space about 3.7.
const PAGE_LABEL: &str = "\u{a0}\u{a0}View Game Page\u{a0}\u{a0}";
/// The details view's link buttons: the game's Steam Community hub, its
/// PC Gaming Wiki page and a search for its trailers. Past every numbered
/// range below `STATIC`.
pub const DETAILS_COMMUNITY: u32 = 900;
pub const DETAILS_WIKI: u32 = 901;
pub const DETAILS_TRAILER: u32 = 902;
/// The recents' Remove all, and its Cancel and Yes, delete.
pub const CLEAR_RECENTS: u32 = 903;
pub const CLEAR_CANCEL: u32 = 904;
pub const CLEAR_YES: u32 = 905;
/// The menu's title over its settings, and over a game's page.
const SETTINGS_TITLE: &str = "Custom Game Activity · Settings";
const GAME_PAGE_TITLE: &str = "Custom Game Activity · Game Page";
/// How many games a grid row holds.
const GRID_COLUMNS: u8 = 5;
/// Text, icons and rows nothing listens to.
pub const STATIC: u32 = 1000;

// The numbered ranges above must not run into each other.
const _: () = assert!(
   DETAILS_BACK < DETAILS_XBOX
      && DETAILS_XBOX < PLATFORM_BASE
      && PLATFORM_BASE as usize + PLATFORMS.len() <= PREDICT_BASE as usize
      && PREDICT_BASE as usize + PREDICTED <= RECENT_BASE as usize
      && RECENT_BASE as usize + RECENTS <= PLAYED_BASE as usize
      && PLAYED_BASE as usize + RECENTS <= (RECENT_BASE + REMOVE_OFFSET) as usize
      && (PLAYED_BASE + REMOVE_OFFSET) as usize + RECENTS <= (RECENT_BASE + PAGE_OFFSET) as usize
      && (PLAYED_BASE + PAGE_OFFSET) as usize + RECENTS <= DETAILS_COMMUNITY as usize
      && DETAILS_COMMUNITY < DETAILS_TRAILER
      && DETAILS_TRAILER < CLEAR_RECENTS
      && CLEAR_RECENTS < CLEAR_YES
      && CLEAR_YES < STATIC
);

/// Which row of Status Details a [`StatusLine`] is.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Detail {
   Status,
   Source,
   Platform,
   Title,
   Art,
   Priority,
   Timer,
}

/// One row of Status Details: icon, label, value and the value's colour, if
/// any.
pub struct StatusLine {
   pub detail: Detail,
   icon:       Icon,
   label:      &'static str,
   pub value:  String,
   color:      Option<u32>,
}

impl StatusLine {
   const fn new(detail: Detail, icon: Icon, label: &'static str, value: String) -> Self {
      Self {
         detail,
         icon,
         label,
         value,
         color: None,
      }
   }
}

/// What's active, for the Status Details pane.
pub fn status_lines(state: &State) -> Vec<StatusLine> {
   let config = &state.config;
   let source = state
      .active_game()
      .map_or("Nothing picked", |game| state.source_label(&game));
   let title = config.title.trim();
   // Which picture the activity carries: the box art only goes with console
   // and device badges, once found and taken by Discord.
   let active = config.active_id().filter(|_| config.wants_box_art());
   let found = active.map(|id| state.box_art.get(id));
   let failed = active.is_some_and(|id| state.art_tries.get(id).is_some_and(|tried| tried.failed));
   let art = match found {
      Some(Some(Some(BoxArt { asset: Some(_), .. }))) => "Box art",
      // Found, but Discord didn't take it.
      Some(Some(Some(_))) => "Icon (art refused)",
      Some(Some(None)) => "Icon (no box art)",
      // A lookup failed (it's tried again a minute later).
      Some(None) if failed => "Icon (art failed)",
      // Not looked up yet: it's looked up while the plugin is on.
      Some(None) if config.enabled => "Looking for art…",
      // No game, the icon was chosen, a badge that shows the app icon, or
      // turned off before it was looked up.
      None | Some(None) => "Game icon",
   };
   let (status, color) = if state.applying || state.announce {
      ("Applying…".to_owned(), YELLOW)
   } else if let Some(failure) = &state.apply_error {
      // Just the code: the value column is narrow. The card says why.
      (failure.code.clone(), RED)
   } else if config.enabled {
      ("On".to_owned(), GREEN)
   } else {
      ("Off".to_owned(), GREY)
   };
   vec![
      StatusLine {
         color: Some(color),
         ..StatusLine::new(Detail::Status, icon(POWER), "Status", status)
      },
      StatusLine::new(Detail::Source, icon(SEARCH), "Source", source.to_owned()),
      StatusLine::new(
         Detail::Platform,
         shrink(platform_icon(&config.platform)),
         "Platform",
         platform_name(&config.platform).unwrap_or("None").to_owned(),
      ),
      // Which kind, not the title itself: a long one would run past the
      // pane (the card above shows it).
      StatusLine::new(
         Detail::Title,
         icon(PEN),
         "Title",
         if title.is_empty() {
            "Official name"
         } else {
            "Custom title"
         }
         .to_owned(),
      ),
      StatusLine::new(Detail::Art, icon(PICTURE), "Activity Art", art.to_owned()),
      StatusLine::new(
         Detail::Priority,
         icon(GAMEPAD),
         "Status Priority",
         if config.real_first {
            "Real games first"
         } else {
            "Custom game first"
         }
         .to_owned(),
      ),
      // The Timer switch beside Activity art.
      StatusLine::new(
         Detail::Timer,
         icon(CLOCK),
         "Timer",
         if config.keep_timer {
            "Keeps running"
         } else {
            "Restarts each time"
         }
         .to_owned(),
      ),
   ]
}

/// The status lines as a small table: icon and grey label, a faint vertical
/// line, then the value. Every row is 20px (an icon's height) with no gap,
/// so the line's pieces meet into one unbroken line down the table.
fn status_grid(lines: &[StatusLine]) -> Result<Node, String> {
   // Start-aligned, not stretched: each row keeps its own width, so the
   // label cell's blank holds it to exactly STATUS_LABEL_W.
   let table = aligned_column(Space::None, Align::Start)?;
   for line in lines {
      let cells = row(Space::None)?;
      // The label column, held to one width so the line runs straight.
      let name_cell = column(Space::None)?;
      name_cell.insert(&spacer(STATUS_LABEL_W, 0)?, None);
      let name = row(Space::Sm)?;
      name.insert(&node(STATIC, &Component::Icon(line.icon.clone()))?, None);
      name.insert(&text(line.label, TextStyle::Muted)?, None);
      name_cell.insert(&name, None);
      cells.insert(&firm(&name_cell)?, None);
      cells.insert(&frame_piece(Piece::Down, Paint::Faint)?, None);
      cells.insert(&spacer(6, 0)?, None);
      cells.insert(&colored(&line.value, TextStyle::Body, line.color)?, None);
      table.insert(&cells, None);
   }
   Ok(table)
}

/// The platforms in one line, sharing the width equally: each an 80px
/// square around its logo (the most that fits ten across) with its name
/// under it. The selected one's square is outlined at full strength and its
/// name is the highlighted button; the rest are faint squares with plain
/// buttons. (Sunbird draws icons only in its grey and has no coloured
/// outline, so the platform's colour shows on the card's badge instead.)
fn platform_grid(platform: &str) -> Result<Node, String> {
   let line = node(
      STATIC,
      &Component::Scroll(Scroll {
         max_height: None,
         columns:    u8::try_from(PLATFORMS.len()).unwrap_or(u8::MAX),
      }),
   )?;
   for (at, (value, label)) in (0u32..).zip(PLATFORMS) {
      let cell = aligned_column(Space::Sm, Align::Center)?;
      let logo = node(STATIC, &Component::Icon(platform_icon(value)))?;
      let picked = value == platform;
      let paint = if picked { Paint::Strong } else { Paint::Faint };
      cell.insert(&framed(&logo, 4, 2, Align::Center, paint)?, None);
      // Every name is the same kind of button, the selected one highlighted.
      cell.insert(
         &node(
            PLATFORM_BASE + at,
            &button_component(label, None, ButtonStyle::Secondary, picked),
         )?,
         None,
      );
      line.insert(&firm(&cell)?, None);
   }
   Ok(line)
}

const ENABLED_LABEL: &str = "Show my custom game";
const REAL_GAMES_LABEL: &str = "Let real games take over";

// ---------------------------------------------------------------------------
// Settings: the switch, and the way into the menu
// ---------------------------------------------------------------------------

pub fn define_settings(config: &Config) {
   define(&[
      Spec {
         key:         ENABLED_KEY.to_owned(),
         title:       ENABLED_LABEL.to_owned(),
         description: Some(
            "Changes show by themselves. If one doesn't, set your status to Idle once, then \
             switch back. If you flip the switch in the menu, this one may still show the old \
             position; the menu's switch is always right."
               .to_owned(),
         ),
         kind:        Kind::Switch(SwitchSpec {
            default: config.enabled,
            holds:   None,
         }),
      },
      Spec {
         key:         OPEN_KEY.to_owned(),
         title:       "Open menu".to_owned(),
         description: Some(format!(
            "Pick a game, a platform badge and a title. Also in the account bar at the bottom \
             left (tested on Discord {TESTED_DISCORD}; on other versions that button may not \
             show, so use this one)."
         )),
         kind:        Kind::Button(Some(icon(JOYSTICK))),
      },
   ]);
}

// ---------------------------------------------------------------------------
// The menu
// ---------------------------------------------------------------------------

/// What the "now playing" card draws, like the activity card on a profile.
pub struct CardView {
   enabled:  bool,
   game:     Option<Game>,
   platform: String,
   title:    String,
   since:    Option<u64>,
   /// The store box art the activity shows with this badge, if found.
   box_art:  Option<String>,
   /// A change is on its way to the profile.
   applying: bool,
   /// Why the last change couldn't be shown (see [`State::apply_error`]).
   failed:   Option<String>,
}

impl CardView {
   pub fn of(state: &State) -> Self {
      let game = state.active_game().map(|game| state.known(&game));
      let since = game
         .as_ref()
         .filter(|game| state.started.id == game.id)
         .map(|_| state.started.at);
      Self {
         enabled: state.config.enabled,
         game,
         platform: state.config.platform.clone(),
         title: state.config.title.clone(),
         since,
         box_art: state.box_art().map(|art| art.url.clone()),
         applying: state.applying || state.announce,
         failed: state
            .apply_error
            .as_ref()
            .map(|failure| failure.reason.clone()),
      }
   }

   /// The timer line's colour: yellow while applying, red after a failed
   /// change, else green.
   pub const fn time_color(&self) -> u32 {
      if self.applying {
         YELLOW
      } else if self.failed.is_some() {
         RED
      } else if !self.enabled {
         GREY
      } else {
         GREEN
      }
   }

   /// The timer line: "Applying…" while a change goes out, "Failed: <why>"
   /// after one that couldn't be shown, "Off" while turned off, else the
   /// elapsed time (or how it starts showing).
   pub fn time(&self) -> String {
      if self.applying {
         return "Applying…".to_owned();
      }
      if let Some(reason) = &self.failed {
         return format!("Failed: {reason}");
      }
      if !self.enabled {
         return "Off".to_owned();
      }
      self.since.map_or_else(
         || "Showing in a moment".to_owned(),
         |since| elapsed(now().saturating_sub(since)),
      )
   }

   /// The card's rows, and the timer text to keep ticking.
   fn parts(&self) -> Result<(Vec<Node>, Option<Node>), String> {
      let Some(game) = &self.game else {
         return Ok((
            vec![
               text("No game selected", TextStyle::Heading)?,
               text(
                  "Search for a game below, or pick one from your recents.",
                  TextStyle::Muted,
               )?,
            ],
            None,
         ));
      };

      // "Playing on Xbox" and its icon, or why it isn't showing.
      let header = row(Space::Xs)?;
      if self.enabled {
         // Discord's own font, at the size the logo beside it is drawn.
         header.insert(&text(&playing_line(&self.platform), TextStyle::Body)?, None);
         header.insert(
            &node(
               STATIC,
               &Component::Icon(shrink(platform_icon(&self.platform))),
            )?,
            None,
         );
      } else {
         header.insert(
            &text("Turned off · not showing on your profile", TextStyle::Muted)?,
            None,
         );
      }

      let body = row(Space::Md)?;
      if let Some(url) = self.box_art.clone().or_else(|| game.icon_url()) {
         body.insert(&picture(url, CARD_ART, CARD_ART)?, None);
      }
      let info = column(Space::Xs)?;
      info.insert(
         &text(&shown_name(game, &self.title), TextStyle::Heading)?,
         None,
      );
      let clock = row(Space::Xs)?;
      clock.insert(&glyph(GAMEPAD)?, None);
      let timer = colored(&self.time(), TextStyle::Body, Some(self.time_color()))?;
      clock.insert(&timer, None);
      info.insert(&clock, None);
      if !self.title.trim().is_empty() && !game.name.is_empty() {
         info.insert(
            &text(&format!("Custom title for {}", game.name), TextStyle::Muted)?,
            None,
         );
      }
      body.insert(&firm(&info)?, None);

      let tags = row(Space::Sm)?;
      if let Some(name) = platform_name(&self.platform) {
         tags.insert(&badge(name, platform_color(&self.platform))?, None);
      }
      tags.insert(&text(&format!("ID {}", game.id), TextStyle::Muted)?, None);

      Ok((vec![header, body, tags], Some(timer)))
   }
}

/// The titles above the top frame, each starting on its rectangle's left
/// line: "Live Activity [PREVIEW]" on the page margin (like "Show my custom
/// game"), "Status Details" on the divider (in the middle of its piece).
fn frame_titles() -> Result<Node, String> {
   let live_title = row(Space::Sm)?;
   live_title.insert(&text("Live Activity", TextStyle::Heading)?, None);
   live_title.insert(&badge("PREVIEW", PREVIEW_PILL)?, None);
   let titles = row(Space::None)?;
   let first = aligned_column(Space::None, Align::Start)?;
   // The live pane, its side piece, and the divider piece's half up to its
   // line.
   first.insert(
      &spacer(PIECE_PX * LIVE_PANE + PIECE_PX + PIECE_PX / 2, 0)?,
      None,
   );
   first.insert(&live_title, None);
   titles.insert(&firm(&first)?, None);
   titles.insert(&text("Status Details", TextStyle::Heading)?, None);
   unstretched(&titles)
}

/// "Game": the search box and button, the Layout and Art switches, then the
/// predictions and the recents, which are filled on refresh (returned too).
fn game_section(grid: bool, posters: bool) -> Result<(Node, Node, Node), String> {
   let game = section("GAME")?;
   game.insert(
      &field_row(
         &input(
            SEARCH_INPUT,
            "",
            "Search games, e.g. Halo or Minecraft",
            InputStyle::Search,
         )?,
         &button(SEARCH_BUTTON, "Search", SEARCH, ButtonStyle::Primary)?,
      )?,
      None,
   );
   game.insert(&options_row(grid, posters)?, None);
   let predictions = column(Space::Xs)?;
   game.insert(&predictions, None);
   let recents = column(Space::Md)?;
   game.insert(&recents, None);
   Ok((game, predictions, recents))
}

/// "Or use an Application ID": its box, holding `manual`, and Use ID.
fn manual_section(manual: &str) -> Result<Node, String> {
   let block = section("OR USE AN APPLICATION ID")?;
   block.insert(
      &field_row(
         // Grand Theft Auto VI's ID in Discord's detectable games list.
         &input(
            MANUAL_INPUT,
            manual,
            "Example: 1445160676522856458",
            InputStyle::Plain,
         )?,
         &button(MANUAL_BUTTON, "Use ID", ID_CARD, ButtonStyle::Secondary)?,
      )?,
      None,
   );
   Ok(block)
}

/// "Custom title": its box, holding `title`, and Apply.
fn title_section(title: &str) -> Result<Node, String> {
   let block = section("CUSTOM TITLE")?;
   block.insert(
      &field_row(
         &input(
            TITLE_INPUT,
            title,
            "Leave blank for the official name",
            InputStyle::Plain,
         )?,
         &button(TITLE_BUTTON, "Apply", PEN, ButtonStyle::Secondary)?,
      )?,
      None,
   );
   Ok(block)
}

/// Where the plugin works and what it was tested on, at the page's foot, one
/// Where the plugin's game data comes from, for the footer.
const DATA_SOURCES: &str =
   "Game names and icons from Discord; art and details from Steam and the XBOX Store.";

/// short line each (a long one runs off the page).
fn support_lines() -> Result<Node, String> {
   let lines = column(Space::Xs)?;
   let tested = format!("Tested on Sunbird v0.8.2 and Discord {TESTED_DISCORD}.");
   for (path, note) in [
      (MONITOR, WORKS_ON),
      (INFO, tested.as_str()),
      (PICTURE, DATA_SOURCES),
   ] {
      let line = row(Space::Sm)?;
      line.insert(&glyph(path)?, None);
      line.insert(&text(note, TextStyle::Muted)?, None);
      lines.insert(&line, None);
   }
   Ok(lines)
}

/// About: the plugin's name, version and author, what it does, and where its
/// code lives.
fn about_section() -> Result<Node, String> {
   let about = column(Space::Sm)?;
   let heading = row(Space::Xs)?;
   heading.insert(&glyph(INFO)?, None);
   heading.insert(&text("ABOUT", TextStyle::Label)?, None);
   about.insert(&heading, None);
   about.insert(
      &text(
         &format!(
            "{PAGE_TITLE} · v{} Rust edition · by {AUTHOR}",
            env!("CARGO_PKG_VERSION")
         ),
         TextStyle::Body,
      )?,
      None,
   );
   about.insert(&text(ABOUT_TEXT, TextStyle::Muted)?, None);
   about.insert(&text(REPO, TextStyle::Muted)?, None);
   Ok(about)
}

/// What the menu is built from, read from the state at once.
#[expect(
   clippy::struct_excessive_bools,
   reason = "a copy of independent settings"
)]
struct MenuSnapshot {
   view:       CardView,
   lines:      Vec<StatusLine>,
   enabled:    bool,
   manual:     String,
   platform:   String,
   title:      String,
   real_first: bool,
   keep_timer: bool,
   grid:       bool,
   posters:    bool,
   box_art:    bool,
}

impl MenuSnapshot {
   fn of(state: &State) -> Self {
      let config = &state.config;
      Self {
         view:       CardView::of(state),
         lines:      status_lines(state),
         enabled:    config.enabled,
         manual:     config.manual.clone(),
         platform:   config.platform.clone(),
         title:      config.title.clone(),
         real_first: config.real_first,
         keep_timer: config.keep_timer,
         grid:       state.grid,
         posters:    state.posters,
         box_art:    config.box_art,
      }
   }
}

/// The top of the menu and the nodes in it that change.
struct NowPlaying {
   block:          Node,
   card:           Node,
   parts:          Vec<Node>,
   timer:          Option<Node>,
   status:         Node,
   status_grid:    Node,
   enabled_switch: Node,
}

/// Now playing: one frame split in two, the live preview on the left and
/// what's active on the right, then the main switch and the Activity art
/// switch. Both panes' contents are swapped on refresh; the frame stays.
fn now_playing(menu: &MenuSnapshot) -> Result<NowPlaying, String> {
   let block = column(Space::Sm)?;
   let card = column(Space::Sm)?;
   let (parts, timer) = menu.view.parts()?;
   for part in &parts {
      card.insert(part, None);
   }
   let status = column(Space::None)?;
   let status_grid = status_grid(&menu.lines)?;
   status.insert(&status_grid, None);
   block.insert(&frame_titles()?, None);
   block.insert(
      &framed_split(
         &[
            (pane(&card, LIVE_X - PIECE_PX)?, LIVE_PANE),
            (pane(&status, STATUS_X)?, STATUS_PANE),
         ],
         TOP_FRAME_TALL,
         Paint::Faint,
      )?,
      None,
   );
   let (switch, enabled_switch) = switch_block(
      ENABLED,
      ENABLED_LABEL,
      menu.enabled,
      "Turn it off to go back to your normal activity.",
   )?;
   block.insert(&switch, None);
   // Near the preview, since it changes the art the card shows.
   block.insert(&activity_art_row(menu.box_art, menu.keep_timer)?, None);
   Ok(NowPlaying {
      block,
      card,
      parts,
      timer,
      status,
      status_grid,
      enabled_switch,
   })
}

/// Builds the menu, opens it, and keeps the nodes that change in a [`Page`].
pub fn open(generation: u64) -> Result<(), String> {
   let menu = with(|state| MenuSnapshot::of(state)).ok_or("not started")?;

   let root = page_root()?;

   // Every section goes in `body`, so the details view can take its place
   // and give it back as it was.
   let body = node(
      STATIC,
      &Component::Column(Stack {
         gap:   Space::Lg,
         align: Align::Stretch,
         wrap:  false,
      }),
   )?;
   let top = now_playing(&menu)?;
   body.insert(&top.block, None);
   body.insert(&node(STATIC, &Component::Divider)?, None);

   let (game, predictions, recents) = game_section(menu.grid, menu.posters)?;
   body.insert(&game, None);
   body.insert(&manual_section(&menu.manual)?, None);
   body.insert(&node(STATIC, &Component::Divider)?, None);

   // Display: the badge, the title, real games
   let display = section("PLATFORM BADGE")?;
   // The grid is rebuilt on refresh, so the outline follows the pick.
   let platform_area = column(Space::None)?;
   let grid = platform_grid(&menu.platform)?;
   platform_area.insert(&grid, None);
   display.insert(&platform_area, None);
   body.insert(&display, None);
   body.insert(&title_section(&menu.title)?, None);
   let (block, real_switch) = switch_block(
      REAL_GAMES,
      REAL_GAMES_LABEL,
      menu.real_first,
      "When Discord detects a game you're actually playing, show that instead.",
   )?;
   body.insert(&block, None);
   body.insert(&node(STATIC, &Component::Divider)?, None);

   // About, then where it works at the very foot
   body.insert(&about_section()?, None);
   body.insert(&node(STATIC, &Component::Divider)?, None);
   body.insert(&support_lines()?, None);
   root.insert(&body, None);
   // Where photos are drawn once as icons, to be rounded: in the
   // root, after whichever view shows. A scroll area no taller than nothing,
   // so the icons are built (which files them) but never seen, and take no
   // room (a plain row showed them as 20 px squares above the game page).
   let warm = node(
      STATIC,
      &Component::Scroll(Scroll {
         max_height: Some(0),
         columns:    1,
      }),
   )?;
   root.insert(&warm, None);

   let mounted = open_page(SETTINGS_TITLE, &root).map_err(|err| err.name().to_owned())?;
   with(|state| {
      state.page = Some(Page {
         mounted,
         root,
         body,
         warm,
         details: None,
         footer: None,
         viewing: None,
         details_failed: false,
         partial: None,
         view_serial: 0,
         generation,
         card: top.card,
         parts: top.parts,
         timer: top.timer,
         status: top.status,
         status_grid: Some(top.status_grid),
         enabled_switch: top.enabled_switch,
         real_switch,
         drawn_recent: vec![],
         drawn_played: vec![],
         title_draft: menu.title,
         predictions,
         predicted: vec![],
         recents,
         recent: vec![],
         platform_area,
         platform_grid: Some(grid),
         query: String::new(),
         manual: menu.manual,
         typed_at: 0,
         waiting: false,
         shown: vec![],
         drawn_status: String::new(),
         drawn_platform: String::new(),
         drawn_switches: None,
         drawn_timer: None,
         settings_stale: false,
         clearing: Clearing::Idle,
         cleared_text: None,
         clear_base: RECENT_BASE,
      });
   });
   crate::rounded::page_opened();
   refresh_page();
   Ok(())
}

/// Redraws the card, the platform buttons and the recents.
pub fn refresh_page() {
   refresh_account();
   with(|state| {
      let view = CardView::of(state);
      let lines = status_lines(state);
      let (enabled, real_first) = (state.config.enabled, state.config.real_first);
      let platform = state.config.platform.clone();
      let recent = state
         .recent
         .iter()
         .map(|game| state.known(game))
         .collect::<Vec<_>>();
      let played = state
         .played
         .iter()
         .map(|game| state.known(game))
         .collect::<Vec<_>>();
      // A grid shows posters; a list, banners.
      let posters = |games: &[Game]| {
         games
            .iter()
            .map(|game| {
               let art = if state.grid {
                  state.poster(game)
               } else {
                  state.list_art(game)
               };
               (game.clone(), art)
            })
            .collect::<Vec<_>>()
      };
      let (recent, played) = (posters(&recent), posters(&played));
      let grid = state.grid;
      let at = now();
      let Some(page) = state.page.as_mut() else {
         return;
      };

      // Built before the old parts go, so a failure leaves the card as it was.
      // The new parts go in before the old ones come out, so the page never
      // gets shorter in between (which would jump a page scrolled down).
      match view.parts() {
         Ok((parts, timer)) => {
            let first_old = page.parts.first();
            for part in &parts {
               page.card.insert(part, first_old);
            }
            for old in page.parts.drain(..) {
               page.card.remove(&old);
            }
            page.parts = parts;
            page.timer = timer;
            page.drawn_timer = None;
         },
         Err(err) => write(Level::Warn, &format!("card: {err}")),
      }

      let switches = [
         (&page.enabled_switch, ENABLED_LABEL, enabled),
         (&page.real_switch, REAL_GAMES_LABEL, real_first),
      ];
      let unchanged = page.drawn_switches == Some((enabled, real_first));
      page.drawn_switches = Some((enabled, real_first));
      for (switch, label, on) in switches.into_iter().filter(|_| !unchanged) {
         let toggle = Component::Toggle(Toggle {
            label: label.to_owned(),
            on,
         });
         if let Err(err) = switch.update(&toggle) {
            write(Level::Warn, &format!("{label}: {}", err.name()));
         }
      }

      // Rebuilt only when what they show changed.
      let status = lines
         .iter()
         .map(|line| format!("{}\u{1}{}\u{1}{:?}", line.label, line.value, line.color))
         .collect::<Vec<_>>()
         .join("\u{2}")
         + "\u{2}"
         + &platform;
      if status != page.drawn_status
         && let Ok(fresh) = status_grid(&lines)
      {
         swap_child(&page.status, &mut page.status_grid, fresh);
         page.drawn_status = status;
      }
      if platform != page.drawn_platform
         && let Ok(fresh) = platform_grid(&platform)
      {
         swap_child(&page.platform_area, &mut page.platform_grid, fresh);
         page.drawn_platform = platform;
      }

      // The new shelves go in before the old ones come out (see the card).
      let old_recent = std::mem::take(&mut page.recent);
      let before = old_recent.first();
      page.drawn_recent = recent.iter().map(|(game, _)| game.id.clone()).collect();
      page.drawn_played = played.iter().map(|(game, _)| game.id.clone()).collect();
      // Cleared and counting down: the shelf stays to say so, empty.
      if let Clearing::Cleared(until, _) = page.clearing
         && until <= at
      {
         page.clearing = Clearing::Idle;
      }
      // The question goes with the games it was about, whatever took them.
      if page.clearing == Clearing::Asking && recent.is_empty() && played.is_empty() {
         page.clearing = Clearing::Idle;
      }
      // The shelf the countdown shows on: the one Remove all was on.
      let cleared_on = match page.clearing {
         Clearing::Cleared(_, base) => Some(base),
         _ => None,
      };
      let cleared = cleared_on.is_some();
      page.cleared_text = None;
      if (!recent.is_empty() || !played.is_empty() || cleared)
         && let Ok(label) = text("RECENTS", TextStyle::Label)
      {
         page.recents.insert(&label, before);
         page.recent.push(label);
      }
      for (label, base, games) in [
         ("Your custom games", RECENT_BASE, &recent),
         ("Games you played", PLAYED_BASE, &played),
      ] {
         // The first shelf shown carries Remove all.
         let first = page.recent.len() == 1;
         if games.is_empty() && cleared_on != Some(base) {
            continue;
         }
         let control = if first {
            page.clear_base = base;
            clear_control(page.clearing, at).ok()
         } else {
            None
         };
         let control = control.map(|(node, px, countdown)| {
            if countdown.is_some() {
               page.cleared_text = countdown;
            }
            (node, px)
         });
         let Ok(block) = shelf(label, base, games, grid, control) else {
            continue;
         };
         page.recents.insert(&block, before);
         page.recent.push(block);
      }
      for old in &old_recent {
         page.recents.remove(old);
      }
   });
}

/// A two-way switch: Discord's segmented control, or its dropdown on a build
/// without one. Picking sends `input` with the value.
fn two_way(tag: u32, options: [(&str, &str); 2], picked: &str) -> Result<Node, String> {
   let select = Select {
      entries:  options
         .iter()
         .map(|(value, label)| {
            SelectEntry {
               value: (*value).to_owned(),
               label: (*label).to_owned(),
            }
         })
         .collect(),
      selected: Some(picked.to_owned()),
   };
   Node::create_segmented(tag, &select)
      .or_else(|_| Node::create_select(tag, &select))
      .map_err(|err| err.name().to_owned())
}

/// "Layout: Grid | List" and "Art: Square | Poster", under the search box.
fn options_row(grid: bool, posters: bool) -> Result<Node, String> {
   let line = row(Space::Lg)?;
   for (label, control) in [
      (
         "Layout",
         two_way(
            VIEW_SWITCH,
            [(VIEW_GRID, "Grid"), (VIEW_LIST, "List")],
            if grid { VIEW_GRID } else { VIEW_LIST },
         )?,
      ),
      (
         "Art",
         two_way(
            ART_SWITCH,
            [(ART_SQUARE, "Square"), (ART_POSTER, "Poster")],
            if posters { ART_POSTER } else { ART_SQUARE },
         )?,
      ),
   ] {
      let option = row(Space::Sm)?;
      option.insert(&text(label, TextStyle::Muted)?, None);
      option.insert(&control, None);
      line.insert(&option, None);
   }
   Ok(line)
}

/// The room between the Activity art and Timer switches.
const TIMER_GAP_PX: u32 = 24;

/// "Activity art: Game icon | Box art" and "Timer: Keep running | Restart",
/// right under the preview: what the activity itself shows (the recents' Art
/// switch only changes the menu) and whether its elapsed time starts over.
/// The notes sit on their own lines, so the switches keep their natural
/// width instead of being squeezed (their labels wrapped beside a long note).
fn activity_art_row(box_art: bool, keep_timer: bool) -> Result<Node, String> {
   let block = column(Space::Xs)?;
   let line = row(Space::Sm)?;
   line.insert(&text("Activity art", TextStyle::Muted)?, None);
   line.insert(
      &two_way(
         ACTIVITY_ART_SWITCH,
         // Non-breaking spaces: Discord's segmented control wraps a label at
         // its space ("Game" / "icon" on two lines), and has no width option.
         [
            (ACTIVITY_ICON, "Game\u{a0}icon"),
            (ACTIVITY_BOX_ART, "Box\u{a0}art"),
         ],
         if box_art {
            ACTIVITY_BOX_ART
         } else {
            ACTIVITY_ICON
         },
      )?,
      None,
   );
   // The timer's switch on the same line: both change what the card shows.
   line.insert(&spacer(TIMER_GAP_PX, 0)?, None);
   line.insert(&text("Timer", TextStyle::Muted)?, None);
   line.insert(
      &two_way(
         KEEP_TIMER,
         [
            (TIMER_KEEP, "Keep\u{a0}running"),
            (TIMER_RESTART, "Restart"),
         ],
         if keep_timer {
            TIMER_KEEP
         } else {
            TIMER_RESTART
         },
      )?,
      None,
   );
   block.insert(&unstretched(&line)?, None);
   block.insert(
      &text(
         "Box art shows with any platform badge except None and Desktop, for games on the XBOX \
          Store.\nTimer: Keep running counts on through badge changes and Discord restarts; \
          Restart starts over on each.",
         TextStyle::Muted,
      )?,
      None,
   );
   Ok(block)
}

/// Two blank lines of body text, a non-breaking space wide: what keeps a
/// one-line tile name as tall as a two-line one.
fn blank_lines() -> Result<Node, String> {
   let lines = column(Space::None)?;
   for _ in 0..2 {
      lines.insert(&text("\u{a0}", TextStyle::Body)?, None);
   }
   Ok(lines)
}

/// How wide a list's art is: the placeholder's two icons.
const LIST_ART_W: u32 = ICON_PX * 2;

/// How big a tile's art is: a poster, or a square icon.
const fn art_size(art: Option<&(String, bool)>) -> (u32, u32) {
   match art {
      Some((_, true)) => (POSTER_W, POSTER_H),
      _ => (TILE_ICON, TILE_ICON),
   }
}

/// How tall a tile's art is.
const fn art_height(art: Option<&(String, bool)>) -> u32 {
   art_size(art).1
}

/// One game in a grid: its art, its name on two lines, then its buttons.
/// Every tile is [`TILE_W`] wide, its art takes `art_h` (the row's tallest)
/// and its name two lines even when one is enough, so the buttons of every
/// tile line up, in both recents groups.
fn tile(
   game: &Game,
   art: Option<&(String, bool)>,
   art_h: u32,
   buttons: &[Node],
   page: &Node,
) -> Result<Node, String> {
   let item = aligned_column(Space::Xs, Align::Center)?;
   item.insert(&spacer(TILE_W, 0)?, None);
   let art_box = aligned_column(Space::None, Align::Center)?;
   match art {
      // A poster with no address is the placeholder (as big, in icons).
      Some((url, true)) if url.is_empty() => {
         art_box.insert(
            &crate::ui::placeholder(POSTER_W / ICON_PX, POSTER_H / ICON_PX)?,
            None,
         );
      },
      Some((url, _)) => {
         let (width, height) = art_size(art);
         art_box.insert(&picture(url.clone(), width, height)?, None);
      },
      None => {},
   }
   let short = art_h.saturating_sub(if art.is_some() { art_height(art) } else { 0 });
   if short > 0 {
      art_box.insert(&spacer(POSTER_W, short)?, None);
   }
   item.insert(&art_box, None);
   // Discord doesn't wrap this text: it's broken into lines here. A name on
   // one line sits in a row between two blank two-line columns: the row is
   // as tall as two lines, whatever Sunbird's line height, and centres it.
   let (first, second) = tile_lines(game.display_name());
   let name = aligned_column(Space::None, Align::Center)?;
   let first = if first.is_empty() {
      "\u{a0}".to_owned()
   } else {
      first
   };
   if second.is_empty() {
      let line = row(Space::None)?;
      line.insert(&firm(&blank_lines()?)?, None);
      line.insert(&text(&first, TextStyle::Body)?, None);
      line.insert(&firm(&blank_lines()?)?, None);
      name.insert(&line, None);
   } else {
      name.insert(&text(&first, TextStyle::Body)?, None);
      name.insert(&text(&second, TextStyle::Body)?, None);
   }
   item.insert(&name, None);
   // Load and Remove side by side, View Game Page under them, both centred
   // under the art.
   let controls = aligned_column(Space::Xs, Align::Center)?;
   let line = row(Space::Xs)?;
   for button in buttons {
      line.insert(button, None);
   }
   controls.insert(&line, None);
   controls.insert(page, None);
   item.insert(&controls, None);
   Ok(item)
}

/// `tiles` side by side, [`GRID_COLUMNS`] to a row, with a vertical rule
/// between neighbours. A scroll with columns lays its children out that way,
/// since a column on its own takes the full width; each tile sits in a row
/// with its rule so the rule keeps its own narrow width. The last row is
/// filled so its games keep the same width.
fn grid_of(tiles: &[Node], height: u32) -> Result<Node, String> {
   let grid = node(
      STATIC,
      &Component::Scroll(Scroll {
         max_height: None,
         columns:    GRID_COLUMNS,
      }),
   )?;
   let columns = usize::from(GRID_COLUMNS);
   let filler = (columns - tiles.len() % columns) % columns;
   for (at, tile) in tiles.iter().enumerate() {
      let cell = column(Space::None)?;
      let line = row(Space::Sm)?;
      line.insert(&firm(tile)?, None);
      let last_in_row = at % columns == columns - 1 || at + 1 == tiles.len();
      if !last_in_row {
         line.insert(&rule(height, Paint::Faint)?, None);
      }
      cell.insert(&line, None);
      grid.insert(&firm(&cell)?, None);
   }
   // As wide as a tile, so a group with fewer games keeps the same columns.
   for _ in 0..filler {
      let cell = column(Space::None)?;
      cell.insert(&spacer(TILE_W, 0)?, None);
      grid.insert(&firm(&cell)?, None);
   }
   Ok(grid)
}

/// One recents group: as a grid, posters side by side with the name and the
/// Load / Remove buttons under each; as a list, one game per row with its
/// buttons after its name.
fn shelf(
   label: &str,
   base: u32,
   games: &[(Game, Option<(String, bool)>)],
   grid: bool,
   control: Option<(Node, u32)>,
) -> Result<Node, String> {
   let block = column(Space::Sm)?;
   let heading = row(Space::Xs)?;
   heading.insert(&glyph(CLOCK)?, None);
   heading.insert(&text(label, TextStyle::Body)?, None);
   // Remove all (or its question, or the countdown) on the right.
   match control {
      Some((right, right_px)) => {
         let heading_px = ICON_PX + GAP_XS + text_px(label);
         block.insert(&spread(&heading, heading_px, &right, right_px)?, None);
      },
      None => block.insert(&heading, None),
   }

   let load = |at: u32| {
      node(
         base + at,
         &button_component("Load", None, ButtonStyle::Primary, false),
      )
   };
   let remove = |at: u32| {
      node(
         base + REMOVE_OFFSET + at,
         &button_component("Remove", None, ButtonStyle::Secondary, false),
      )
   };
   let page = |at: u32| {
      node(
         base + PAGE_OFFSET + at,
         &button_component(PAGE_LABEL, None, ButtonStyle::Secondary, false),
      )
   };

   if grid {
      // Every tile's art takes the tallest's height.
      let tallest = games
         .iter()
         .map(|(_, poster)| art_height(poster.as_ref()))
         .max()
         .unwrap_or(TILE_ICON);
      let mut tiles = Vec::with_capacity(games.len());
      for (at, (game, poster)) in (0u32..).zip(games) {
         tiles.push(tile(
            game,
            poster.as_ref(),
            tallest,
            &[load(at)?, remove(at)?],
            &page(at)?,
         )?);
      }
      // The art, the name and the buttons under it.
      block.insert(&grid_of(&tiles, tallest + TILE_TEXT_H)?, None);
   } else {
      let list = column(Space::Sm)?;
      let any_banner = games.iter().any(|(_, art)| matches!(art, Some((_, true))));
      for (at, (game, poster)) in (0u32..).zip(games) {
         let line = row(Space::Md)?;
         if let Some((url, banner)) = poster {
            // Every list's art as wide as a banner (or, with Art on Square,
            // the placeholder's two icons), so the names line up.
            let width = if any_banner {
               LIST_BANNER_W
            } else {
               LIST_ART_W
            };
            // Start-aligned: a column in a row takes a share of its width,
            // and would centre the art in it.
            let cell = aligned_column(Space::None, Align::Start)?;
            cell.insert(&spacer(width, 0)?, None);
            if url.is_empty() {
               cell.insert(
                  &crate::ui::placeholder(LIST_BANNER_W / ICON_PX, LIST_BANNER_H / ICON_PX)?,
                  None,
               );
            } else if *banner {
               cell.insert(&picture(url.clone(), LIST_BANNER_W, LIST_BANNER_H)?, None);
            } else {
               cell.insert(&picture(url.clone(), PREDICTION_ART, PREDICTION_ART)?, None);
            }
            line.insert(&firm(&cell)?, None);
         }
         let info = column(Space::Xs)?;
         info.insert(&text(game.display_name(), TextStyle::Body)?, None);
         info.insert(&text(&format!("ID {}", game.id), TextStyle::Muted)?, None);
         line.insert(&firm(&info)?, None);
         line.insert(&load(at)?, None);
         line.insert(&remove(at)?, None);
         line.insert(&page(at)?, None);
         // A line between games, the faint grey of the grid's lines.
         if at > 0 {
            list.insert(&crate::ui::hrule(BANNER_W, Paint::Faint)?, None);
         }
         list.insert(&line, None);
      }
      block.insert(&list, None);
   }
   Ok(block)
}

/// What a details view shows while its game's details are on their way, or
/// once they're in or have failed.
pub enum DetailsState<'a> {
   Loading,
   Failed,
   Ready(&'a Details),
}

/// A store's colour, for its badge on the details view.
const STEAM_BLUE: u32 = 0x1A_9F_FF;
const XBOX_GREEN: u32 = 0x10_7C_10;

/// How large the game's icon is drawn above its facts at a glance.
const GLANCE_ICON: u32 = 156;

/// How wide Sunbird draws an icon, in pixels.
const ICON_PX: u32 = 20;

/// The least room between a frame's line and its content, above and below:
/// the frame's own pieces already leave a little.
const FRAME_PAD_PX: u32 = 4;
/// The stats' accents: played, picked, shown.
const STAT_COLORS: [u32; 3] = [0x94_9C_F7, 0x57_F2_87, 0xFE_E7_5C];
/// The badge on a stat its game leads.
const STAT_LEAD: u32 = 0xF0_B2_3A;

/// A frame's height in pieces for content at most `px` tall, and how far
/// down to start every pane's content so the tallest sits in the middle
/// (each pane also starts with a 1px line, for its width).
const fn fit(px: u32) -> (u32, u32) {
   let tall = frame_tall(px + 1 + FRAME_PAD_PX * 2);
   (tall, (tall * PIECE_PX - px - 1) / 2)
}

/// `content`, `top` pixels down.
fn lowered(content: &Node, top: u32) -> Result<Node, String> {
   let column = aligned_column(Space::None, Align::Start)?;
   column.insert(&spacer(0, top)?, None);
   column.insert(content, None);
   Ok(column)
}

/// `count` items' heights in `heights`, with `gap` between each.
fn stacked(heights: &[u32], gap: u32) -> u32 {
   let count = u32::try_from(heights.len()).unwrap_or(0);
   heights.iter().sum::<u32>() + gap * count.saturating_sub(1)
}

/// How many lines `text` has.
fn line_count(text: &str) -> u32 {
   u32::try_from(text.lines().count()).unwrap_or(1).max(1)
}

/// A game's developer, publisher and release date, those it has: labels in
/// one column and values in the next, each one line, so they stay level.
/// `None` when it has none of them.
fn facts_grid(details: &Details) -> Result<Option<(Node, u32)>, String> {
   let facts = [
      ("DEVELOPER", &details.developer),
      ("PUBLISHER", &details.publisher),
      ("RELEASED", &details.released),
   ];
   let facts = facts
      .iter()
      .filter(|(_, value)| !value.is_empty())
      .collect::<Vec<_>>();
   if facts.is_empty() {
      return Ok(None);
   }
   let grid = row(Space::Md)?;
   let labels = aligned_column(Space::Xs, Align::Start)?;
   let values = aligned_column(Space::Xs, Align::Start)?;
   for (label, value) in &facts {
      labels.insert(&colored(label, TextStyle::Body, Some(GREY))?, None);
      values.insert(&text(&wrap(value, FACT_PX, 1), TextStyle::Body)?, None);
   }
   grid.insert(&firm(&labels)?, None);
   grid.insert(&firm(&values)?, None);
   let line = lines_px(1, BODY_LINE);
   Ok(Some((grid, stacked(&vec![line; facts.len()], GAP_XS))))
}

/// A game's genres as grey pills, a few at most.
fn genre_pills(genres: &str) -> Result<Option<Node>, String> {
   let names = genres
      .split(',')
      .map(str::trim)
      .filter(|name| !name.is_empty())
      .take(5)
      .collect::<Vec<_>>();
   if names.is_empty() {
      return Ok(None);
   }
   // As many as fit the info pane's width on one row (Sunbird rows don't
   // wrap).
   let pills = row(Space::Xs)?;
   let mut used = 0;
   for name in names {
      let label = name.to_uppercase();
      let px = pill_px(&label) + 4;
      if used + px > DETAILS_TEXT_PX {
         break;
      }
      used += px;
      pills.insert(&badge(&label, PREVIEW_PILL)?, None);
   }
   Ok((used > 0).then_some(pills))
}

/// The details view's info pane: the game's logo, its name and where the
/// details came from, the genres, the facts, the description and the ID,
/// with how tall it all is (px).
fn details_info(game: &Game, details: &DetailsState<'_>) -> Result<(Node, u32), String> {
   let info = aligned_column(Space::Sm, Align::Start)?;
   let mut heights = Vec::new();
   let ready = match details {
      DetailsState::Ready(details) => Some(*details),
      _ => None,
   };
   if let Some((url, w, h)) = ready
      .and_then(|details| details.logo.clone())
      .and_then(|(url, w, h)| logo_size(w, h).map(|(w, h)| (url, w, h)))
   {
      // The logo keeps its own shape.
      info.insert(&square_picture(url, w, h)?, None);
      heights.push(h);
   }
   // Narrower when the STEAM or XBOX badge goes beside it.
   let badged = ready.is_some_and(|details| !details.source.is_empty());
   let room = if badged {
      DETAILS_HEADING_PX - SOURCE_BADGE_PX
   } else {
      DETAILS_HEADING_PX
   };
   let name = wrap(game.display_name(), room, 2);
   let title = row(Space::Sm)?;
   title.insert(&text(&name, TextStyle::Heading)?, None);
   if let Some(details) = ready {
      match details.source {
         "Steam" => title.insert(&badge("STEAM", STEAM_BLUE)?, None),
         "Xbox Store" => title.insert(&badge("XBOX", XBOX_GREEN)?, None),
         _ => {},
      }
   }
   info.insert(&title, None);
   heights.push(lines_px(line_count(&name), HEADING_LINE).max(BADGE_PX));
   let mut add = |node: &Node, px: u32| {
      info.insert(node, None);
      heights.push(px);
   };
   let one_line = lines_px(1, BODY_LINE);
   match details {
      DetailsState::Loading => add(&text("Loading details…", TextStyle::Muted)?, one_line),
      DetailsState::Failed => {
         add(
            &text(
               "Couldn't load the details. Go back and try again in a moment.",
               TextStyle::Muted,
            )?,
            one_line,
         );
      },
      DetailsState::Ready(details) => {
         if let Some(pills) = genre_pills(&details.genres)? {
            add(&pills, BADGE_PX);
         }
         if let Some((grid, px)) = facts_grid(details)? {
            add(&grid, px);
         }
         let description = if details.description.is_empty() {
            "Discord and the stores have no description for this game.".to_owned()
         } else {
            wrap(&details.description, DETAILS_TEXT_PX, DETAILS_LINES)
         };
         let lines = line_count(&description);
         add(
            &text(&description, TextStyle::Body)?,
            lines_px(lines, BODY_LINE),
         );
      },
   }
   add(
      &text(&format!("ID {}", game.id), TextStyle::Muted)?,
      one_line,
   );
   Ok((info, stacked(&heights, GAP_SM)))
}

/// The frame's height in pieces for content about `px` tall.
const fn frame_tall(px: u32) -> u32 {
   let pieces = px.div_ceil(PIECE_PX);
   if pieces < 2 { 2 } else { pieces }
}

/// A frame title: a heading on the page margin, like the top frame's.
fn frame_title(label: &str) -> Result<Node, String> {
   unstretched(&text(label, TextStyle::Heading)?)
}

/// A button of the details view.
fn details_button(tag: u32, label: &str, style: ButtonStyle) -> Result<Node, String> {
   node(tag, &button_component(label, None, style, false))
}

/// The recents' Remove all as it stands at `at`: the gray button (Sunbird
/// has no clickable text; every button style but Primary and Danger draws
/// as this gray one), the
/// question with Cancel and Yes, delete, or the blurple countdown (also
/// handed back, to be ticked down). Always a button's height, so the shelf
/// doesn't shift as it changes.
fn clear_control(clearing: Clearing, at: u64) -> Result<(Node, u32, Option<Node>), String> {
   let line = row(Space::Xs)?;
   line.insert(&spacer(1, BUTTON_H)?, None);
   let mut countdown = None;
   let px = match clearing {
      Clearing::Idle => {
         line.insert(
            &details_button(CLEAR_RECENTS, REMOVE_ALL, ButtonStyle::Secondary)?,
            None,
         );
         button_px(REMOVE_ALL)
      },
      Clearing::Asking => {
         line.insert(&text(CLEAR_QUESTION, TextStyle::Body)?, None);
         line.insert(&spacer(GAP_XS, 0)?, None);
         line.insert(
            &details_button(CLEAR_CANCEL, "Cancel", ButtonStyle::Secondary)?,
            None,
         );
         line.insert(
            &details_button(CLEAR_YES, "Yes, delete", ButtonStyle::Danger)?,
            None,
         );
         text_px(CLEAR_QUESTION) + GAP_XS * 4 + button_px("Cancel") + button_px("Yes, delete")
      },
      Clearing::Cleared(until, _) => {
         let words = cleared_words(until, at);
         let node = colored(&words, TextStyle::Body, Some(BLURPLE))?;
         line.insert(&node, None);
         countdown = Some(node);
         // The widest the count gets, so it stays put as it counts down.
         text_px(&cleared_words(at + CLEARED_MS, at))
      },
   };
   Ok((line, px + GAP_XS + 1, countdown))
}

/// The link's label and the question it asks.
const REMOVE_ALL: &str = "Remove all";
const CLEAR_QUESTION: &str = "Clear all your recent games, custom and played?";
/// How long "cleared" shows before Remove all comes back.
pub const CLEARED_MS: u64 = 8000;

/// "All game history has been cleared. (Ns.)", N the whole seconds left
/// until `until`, counted from `at`.
pub fn cleared_words(until: u64, at: u64) -> String {
   let left = until.saturating_sub(at).div_ceil(1000);
   format!("All game history has been cleared. ({left}s.)")
}

/// `left` on the page's left margin and `right` pushed to its right one, on
/// one line: Sunbird rows don't spread their items, so the gap between is
/// a spacer as wide as what's left (`right_px` being about how wide `right`
/// is, `left_px` the same for `left`).
fn spread(left: &Node, left_px: u32, right: &Node, right_px: u32) -> Result<Node, String> {
   let line = row(Space::None)?;
   line.insert(left, None);
   // A few pixels short, so an estimate a little low can't push past the
   // margin.
   line.insert(
      &spacer(BANNER_W.saturating_sub(left_px + right_px + 8), 0)?,
      None,
   );
   line.insert(right, None);
   unstretched(&line)
}

/// A row of the details view's buttons, each after its store's logo when
/// it has one, and about how wide it is.
fn button_group(buttons: &[(u32, &str, ButtonStyle, Option<bool>)]) -> Result<(Node, u32), String> {
   let group = row(Space::Xs)?;
   let mut px = 0;
   for (at, (tag, label, style, logo)) in buttons.iter().enumerate() {
      if at > 0 {
         // A wider gap before a logo, so it reads as its button's.
         let gap = if logo.is_some() { GAP_MD } else { 0 };
         group.insert(&spacer(gap, 0)?, None);
         px += GAP_XS * 2 + gap;
      }
      if let Some(steam) = logo {
         group.insert(&icon_node(store_logo(*steam))?, None);
         px += ICON_PX + GAP_XS;
      }
      group.insert(&details_button(*tag, label, *style)?, None);
      px += button_px(label);
   }
   Ok((group, px))
}

/// Where this game stands among every game with a stat: its place by one
/// stat and how many games have that stat at all, if it has it.
#[derive(Clone, Copy, Default)]
pub struct Standing {
   place: usize,
   of:    usize,
}

/// How wide a stat's words may run in its pane: the pane between the lines
/// on either side, less a little room.
const STAT_TEXT_PX: u32 = STAT_PANE * PIECE_PX - 8;
/// How many icon tiles across (and down) a stat's large icon is.
const STAT_ICON_TILES: u32 = 2;

/// One stat for its own pane, every part centred across it: a large icon,
/// its value (a coloured heading, or a node such as a badge), what it
/// counts (two lines at most, each centred) and a pill; with how tall it is
/// (px).
fn stat_column(
   icon: &Icon,
   value: &Node,
   value_px: u32,
   label: &str,
   pill: (&str, u32),
) -> Result<(Node, u32), String> {
   let column = aligned_column(Space::Sm, Align::Center)?;
   // As wide as the text may run, so the rest centres on it.
   column.insert(&spacer(STAT_TEXT_PX, 0)?, None);
   column.insert(&crate::ui::big_icon(icon, STAT_ICON_TILES)?, None);
   let words = aligned_column(Space::Xs, Align::Center)?;
   words.insert(value, None);
   let label = wrap(label, STAT_TEXT_PX, 2);
   let lines = aligned_column(Space::None, Align::Center)?;
   for line in label.lines() {
      lines.insert(&text(line, TextStyle::Muted)?, None);
   }
   // Always two lines tall, so every pane's pill sits level.
   if line_count(&label) < 2 {
      lines.insert(&spacer(0, lines_px(1, BODY_LINE))?, None);
   }
   words.insert(&lines, None);
   column.insert(&words, None);
   column.insert(&badge(pill.0, pill.1)?, None);
   // One body line per label line (separate texts, nothing between).
   let label_px = lines_px(1, BODY_LINE) * 2;
   let words_px = value_px + GAP_XS + label_px;
   // The width spacer counts as an item, with a gap after it.
   let icon_px = ICON_PX * STAT_ICON_TILES;
   Ok((
      column,
      GAP_SM + stacked(&[icon_px, words_px, BADGE_PX], GAP_SM),
   ))
}

/// The game's four stats, each a column for its own pane: how often it was
/// played, set and shown, where it stands by each among your games, and the
/// badge it was set with most. With the tallest's height (px).
fn stat_columns(
   stats: Stats,
   standings: [Option<Standing>; 3],
) -> Result<(Vec<(Node, u32)>, u32), String> {
   let heading = lines_px(1, HEADING_LINE);
   let counts = [
      (JOYSTICK, stats.played.to_string(), "Times played"),
      (PEN, stats.set.to_string(), "Times set as your game"),
      (CLOCK, shown_time(stats.shown_ms), "Shown as your status"),
   ];
   let mut columns = Vec::with_capacity(4);
   let mut tallest = 0;
   for (at, (path, value, label)) in counts.iter().enumerate() {
      let pill = match standings[at] {
         Some(Standing { of: 1, .. }) => ("ONLY GAME".to_owned(), STAT_LEAD),
         Some(Standing { place: 1, .. }) => ("TOP GAME".to_owned(), STAT_LEAD),
         Some(Standing { place, of }) => (format!("#{place} OF {of}"), PREVIEW_PILL),
         None => ("NOT YET".to_owned(), PREVIEW_PILL),
      };
      let value = colored(value, TextStyle::Heading, Some(STAT_COLORS[at]))?;
      let (column, px) = stat_column(
         &crate::icons::icon(path),
         &value,
         heading,
         label,
         (&pill.0, pill.1),
      )?;
      columns.push((column, px));
      tallest = tallest.max(px);
   }
   // The badge set most: its logo, and its name in its colour.
   let (logo, value, pill) = match stats.top_platform() {
      Some((platform, count)) => {
         let name = platform_name(platform).unwrap_or("No badge");
         let times = if count == 1 {
            "SET ONCE".to_owned()
         } else {
            format!("SET {count} TIMES")
         };
         (
            platform_icon(platform),
            colored(name, TextStyle::Heading, Some(platform_color(platform)))?,
            (times, PREVIEW_PILL),
         )
      },
      None => {
         (
            crate::icons::icon(GAMEPAD),
            colored("None yet", TextStyle::Heading, Some(GREY))?,
            ("NOT YET".to_owned(), PREVIEW_PILL),
         )
      },
   };
   let (column, px) = stat_column(
      &logo,
      &value,
      heading,
      "Platform set most",
      (&pill.0, pill.1),
   )?;
   columns.push((column, px));
   Ok((columns, tallest.max(px)))
}
/// How wide the link buttons are: the links' pane less its icon, the gap
/// after it, and the padding on both sides (on the right, the frame's line
/// half a piece past the pane leaves as much again as the divider on the
/// left).
const LINK_BUTTON_W: u32 = LINKS_PANE * PIECE_PX - PANE_PAD * 2 - ICON_PX - GAP_SM;

/// The game's links on the right, each a wide button after its icon: its
/// store pages, its Steam Community hub, PC Gaming Wiki and its trailers;
/// how tall they are (px).
fn links_pane(ready: Option<&Details>) -> Result<(Node, u32), String> {
   let steam = ready.is_some_and(|details| !details.steam_id.is_empty());
   let xbox = ready.is_some_and(|details| !details.xbox_id.is_empty());
   let mut links = Vec::new();
   if steam {
      links.push((DETAILS_STEAM, "Steam Store Page", store_logo(true)));
   }
   if xbox {
      links.push((DETAILS_XBOX, "XBOX Store Page", store_logo(false)));
   }
   if steam {
      links.push((DETAILS_COMMUNITY, "Steam Community", store_logo(true)));
   }
   links.push((DETAILS_WIKI, "PCGamingWiki", crate::icons::icon(MONITOR)));
   links.push((
      DETAILS_TRAILER,
      "Trailers on YouTube",
      crate::icons::icon(PICTURE),
   ));
   let pane = aligned_column(Space::Sm, Align::Start)?;
   pane.insert(&text("LINKS", TextStyle::Label)?, None);
   let mut heights = vec![lines_px(1, LABEL_LINE)];
   for (tag, label, logo) in links {
      let line = row(Space::Sm)?;
      line.insert(&icon_node(logo)?, None);
      line.insert(
         &details_button(
            tag,
            &padded_label(label, LINK_BUTTON_W),
            ButtonStyle::Secondary,
         )?,
         None,
      );
      pane.insert(&line, None);
      heights.push(BUTTON_PX);
   }
   Ok((pane, stacked(&heights, GAP_SM)))
}
/// The stats and the links in one frame, each stat in its own pane and the
/// links in the last, the frame's dividers between them: the links from
/// the top, each stat in the middle of its pane both ways.
fn stats_and_links(
   stats: Stats,
   standings: [Option<Standing>; 3],
   ready: Option<&Details>,
) -> Result<Node, String> {
   let (columns, stats_px) = stat_columns(stats, standings)?;
   let (links, links_px) = links_pane(ready)?;
   let (tall, top) = fit(stats_px.max(links_px));
   let mut panes = Vec::with_capacity(columns.len() + 1);
   for (at, (column, px)) in columns.iter().enumerate() {
      let px = *px;
      // Between the line before the pane (the frame's edge, a piece before
      // it, for the first; else a divider half a piece before it) and the
      // divider half a piece past it.
      let before = if at == 0 { PIECE_PX } else { PIECE_PX / 2 };
      let pad = (STAT_PANE * PIECE_PX + PIECE_PX / 2).saturating_sub(before + STAT_TEXT_PX) / 2;
      // Every stat from one top (the tallest in the middle), so they line
      // up across the panes.
      let down = (tall * PIECE_PX).saturating_sub(stats_px.max(px) + 1) / 2;
      panes.push((pane(&lowered(column, down)?, pad)?, STAT_PANE));
   }
   panes.push((pane(&lowered(&links, top)?, PANE_PAD)?, LINKS_PANE));
   crate::ui::framed_split_aligned(&panes, tall, Paint::Faint, Align::Start)
}
/// The "at a glance" pane beside the info: the game's icon, then the
/// store's facts, each a small label over its value, and how tall it is
/// (px).
fn glance_pane(game: &Game, details: &DetailsState<'_>) -> Result<(Node, u32), String> {
   let glance = aligned_column(Space::Sm, Align::Start)?;
   let mut heights = Vec::new();
   if let Some(icon) = game.large_icon_url() {
      // In the middle of the pane between its two lines: its left one sits
      // half a piece before it, its right one half a piece past its end.
      let centred = row(Space::None)?;
      centred.insert(
         &spacer((GLANCE_PANE * PIECE_PX - GLANCE_ICON) / 2 - PANE_PAD, 0)?,
         None,
      );
      // The game's icon keeps its own design.
      centred.insert(&icon_picture(icon, GLANCE_ICON, GLANCE_ICON)?, None);
      glance.insert(&centred, None);
      heights.push(GLANCE_ICON);
   }
   glance.insert(&text("AT A GLANCE", TextStyle::Label)?, None);
   heights.push(lines_px(1, LABEL_LINE));
   let facts = match details {
      DetailsState::Ready(details) => details.glance.as_slice(),
      _ => &[],
   };
   if facts.is_empty() {
      glance.insert(&text("Nothing from the stores.", TextStyle::Muted)?, None);
      heights.push(lines_px(1, BODY_LINE));
   }
   for (label, value) in facts {
      let fact = column(Space::None)?;
      fact.insert(&colored(label, TextStyle::Muted, Some(GREY))?, None);
      let value = wrap(value, GLANCE_TEXT_PX, 2);
      fact.insert(&text(&value, TextStyle::Body)?, None);
      glance.insert(&fact, None);
      heights.push(lines_px(1, BODY_LINE) + lines_px(line_count(&value), BODY_LINE));
   }
   Ok((glance, stacked(&heights, GAP_SM)))
}

/// Where the details came from, in the same style as the about section's
/// notes: an icon and a muted line each.
fn sources_note(details: &DetailsState<'_>) -> Result<Node, String> {
   let mut stores = Vec::new();
   if let DetailsState::Ready(details) = details {
      // The stores that filled something in, not those only linked to.
      if details.source == "Steam" {
         stores.push("Steam");
      }
      if details.source == "Xbox Store" || details.xbox_art {
         stores.push("the XBOX Store");
      }
   }
   stores.push("Discord");
   let from = match stores.as_slice() {
      [only] => (*only).to_owned(),
      [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
      [] => String::new(),
   };
   let notes = [
      (
         INFO,
         format!("Game details and art from {from}. Store logos are trademarks of their owners."),
      ),
      (
         CLOCK,
         "Your stats are counted by this plugin, on this device.".to_owned(),
      ),
   ];
   let block = aligned_column(Space::Xs, Align::Start)?;
   for (path, note) in notes {
      let line = row(Space::Sm)?;
      line.insert(&glyph(path)?, None);
      line.insert(&text(&note, TextStyle::Muted)?, None);
      block.insert(&line, None);
   }
   Ok(block)
}

/// The poster, the info and the facts at a glance, in one frame like the
/// About how tall one of Discord's small buttons is, in pixels.
const BUTTON_PX: u32 = 32;

/// The poster, the info and the facts at a glance, in one frame like the
/// top one, their tops level; Load and Remove under the poster, as wide as
/// it.
fn info_frame(
   game: &Game,
   art: Option<&(String, bool)>,
   details: &DetailsState<'_>,
) -> Result<Node, String> {
   let (info, info_px) = details_info(game, details)?;
   let (glance, glance_px) = glance_pane(game, details)?;
   // Centred on each other: an icon (narrower) over the buttons.
   let poster = aligned_column(Space::None, Align::Center)?;
   let art_h = match art {
      // No art anywhere: the placeholder, about the poster's size.
      Some((url, true)) if url.is_empty() => {
         poster.insert(
            &crate::ui::placeholder(DETAILS_POSTER_W / ICON_PX, DETAILS_POSTER_H / ICON_PX)?,
            None,
         );
         DETAILS_POSTER_H / ICON_PX * ICON_PX
      },
      Some((url, true)) => {
         poster.insert(
            &picture(url.clone(), DETAILS_POSTER_W, DETAILS_POSTER_H)?,
            None,
         );
         DETAILS_POSTER_H
      },
      Some((url, false)) => {
         poster.insert(
            &icon_picture(url.clone(), DETAILS_ICON, DETAILS_ICON)?,
            None,
         );
         DETAILS_ICON
      },
      None => 0,
   };
   let actions = [
      (
         DETAILS_LOAD,
         "Load custom game activity",
         ButtonStyle::Primary,
      ),
      (DETAILS_REMOVE, "Remove from recent", ButtonStyle::Secondary),
   ];
   let buttons = u32::try_from(actions.len()).unwrap_or(2);
   let buttons_px = BUTTON_PX * buttons + GAP_SM * (buttons - 1);
   let (tall, top) = fit(info_px.max(glance_px).max(art_h + GAP_SM + buttons_px));
   // The buttons in the middle of the room between the poster and the
   // frame's lower line (half a piece under the pane's foot), however tall
   // the info beside them makes the frame.
   let below = (tall * PIECE_PX + PIECE_PX / 2).saturating_sub(top + art_h);
   poster.insert(
      &spacer(0, (below.saturating_sub(buttons_px) / 2).max(GAP_SM))?,
      None,
   );
   for (at, (tag, label, style)) in actions.into_iter().enumerate() {
      if at > 0 {
         poster.insert(&spacer(0, GAP_SM)?, None);
      }
      poster.insert(
         &details_button(tag, &padded_label(label, DETAILS_POSTER_W), style)?,
         None,
      );
   }
   // Centred between the frame's left line (on the edge of the piece before
   // the pane) and the divider (half a piece past the pane).
   let poster_pad =
      (DETAILS_POSTER_PANE * PIECE_PX).saturating_sub(DETAILS_POSTER_W + PIECE_PX / 2) / 2;
   crate::ui::framed_split_aligned(
      &[
         (
            pane(&lowered(&poster, top)?, poster_pad)?,
            DETAILS_POSTER_PANE,
         ),
         (pane(&lowered(&info, top)?, PANE_PAD)?, DETAILS_INFO_PANE),
         (pane(&lowered(&glance, top)?, PANE_PAD)?, GLANCE_PANE),
      ],
      tall,
      Paint::Faint,
      Align::Start,
   )
}

/// A game's details, in place of the menu's sections, laid out like a store
/// page: Back on the right, its banner, its poster beside its logo, name,
/// genres, facts and description and the store's facts at a glance, in one
/// frame with Load and Remove under the poster, its stats beside its links,
/// its screenshots, and where it all came from. (The way back to the
/// settings is [`back_to_settings`], pinned in the footer.)
fn details_view(
   game: &Game,
   art: Option<&(String, bool)>,
   stats: Stats,
   standings: [Option<Standing>; 3],
   details: &DetailsState<'_>,
) -> Result<Node, String> {
   let view = column(Space::Lg)?;
   // The BETA pill on the left and Back on the right (the dialog's title
   // names the page), close over the banner.
   let top = column(Space::Sm)?;
   let (back, back_px) = button_group(&[(DETAILS_BACK, "Back", ButtonStyle::Secondary, None)])?;
   top.insert(
      &spread(
         &badge("BETA", crate::layout::BLURPLE)?,
         pill_px("BETA"),
         &back,
         back_px,
      )?,
      None,
   );
   let ready = match details {
      DetailsState::Ready(details) => Some(*details),
      _ => None,
   };
   if let Some(details) = ready.filter(|details| !details.banner.is_empty()) {
      top.insert(
         &unstretched(&picture(details.banner.clone(), BANNER_W, BANNER_H)?)?,
         None,
      );
   }
   view.insert(&top, None);

   view.insert(&info_frame(game, art, details)?, None);

   view.insert(&stats_and_links(stats, standings, ready)?, None);

   if let Some(details) = ready.filter(|details| !details.screenshots.is_empty()) {
      view.insert(&frame_title("Screenshots")?, None);
      // A 2x2 grid: rows of SHOT_COLS, Space::Md (SHOT_GAP) apart.
      let strip = aligned_column(Space::Md, Align::Start)?;
      let shots: Vec<_> = details.screenshots.iter().take(SCREENSHOTS).collect();
      for pair in shots.chunks(SHOT_COLS) {
         let line = row(Space::Md)?;
         for url in pair {
            line.insert(&picture((*url).clone(), SCREENSHOT_W, SCREENSHOT_H)?, None);
         }
         strip.insert(&line, None);
      }
      #[expect(clippy::cast_possible_truncation, reason = "at most two rows")]
      let rows = shots.len().div_ceil(SHOT_COLS) as u32;
      let (tall, top) = fit(rows * SCREENSHOT_H + (rows - 1) * SHOT_GAP);
      view.insert(
         &framed_split(
            &[(
               pane(&lowered(&unstretched(&strip)?, top)?, PANE_PAD)?,
               SHOTS_PANE,
            )],
            tall,
            Paint::Faint,
         )?,
         None,
      );
   }
   view.insert(&sources_note(details)?, None);
   Ok(view)
}

/// Where the game `id` stands by each stat among every game that has it.
fn standings(all: &BTreeMap<String, Stats>, id: &str) -> [Option<Standing>; 3] {
   let measures: [fn(&Stats) -> u64; 3] = [
      |stats| u64::from(stats.played),
      |stats| u64::from(stats.set),
      |stats| stats.shown_ms,
   ];
   measures.map(|measure| {
      let mine = all.get(id).map_or(0, measure);
      if mine == 0 {
         return None;
      }
      let counted = all.values().map(measure).filter(|&value| value > 0);
      let of = counted.clone().count();
      let place = 1 + counted.filter(|&value| value > mine).count();
      Some(Standing { place, of })
   })
}

/// Shows the details of the game in `page.viewing` in place of the menu's
/// sections, or redraws them when they already show.
pub fn show_details() {
   let entering = with(|state| {
      let Some((_, game)) = state.page.as_ref().and_then(|page| page.viewing.clone()) else {
         return false;
      };
      let game = state.known(&game);
      let page = state.page.as_ref();
      let failed = page.is_some_and(|page| page.details_failed);
      let partial = page.and_then(|page| page.partial.as_ref());
      let details = match state.details.get(&game.id).or(partial) {
         Some(details) => DetailsState::Ready(details),
         None if failed => DetailsState::Failed,
         None => DetailsState::Loading,
      };
      // The store's poster, else the one the recents show, else the icon.
      let art = match &details {
         DetailsState::Ready(details) if !details.poster.is_empty() => {
            Some((details.poster.clone(), true))
         },
         _ => {
            Some(
               state
                  .portrait(&game)
                  .map(|url| (url, true))
                  .or_else(|| game.cover_url().map(|url| (url, false)))
                  .or_else(|| game.large_icon_url().map(|url| (url, false)))
                  // The placeholder.
                  .unwrap_or_default(),
            )
            .map(|(url, portrait)| (url.clone(), portrait || url.is_empty()))
         },
      };
      let stats = state.stats.get(&game.id).copied().unwrap_or_default();
      let standings = standings(&state.stats, &game.id);
      let view = match details_view(&game, art.as_ref(), stats, standings, &details) {
         Ok(view) => view,
         Err(err) => {
            write(Level::Warn, &format!("details: {err}"));
            return false;
         },
      };
      let Some(page) = state.page.as_mut() else {
         return false;
      };
      let entering = page.details.is_none();
      if entering {
         page.root.remove(&page.body);
      }
      // In the old view's place (in before it goes out, so the page never
      // gets shorter in between), or before the warm-up area, which stays out
      // of sight at the foot.
      if let Some(old) = page.details.take() {
         page.root.insert(&view, Some(&old));
         page.root.remove(&old);
      } else {
         page.root.insert(&view, Some(&page.warm));
      }
      page.details = Some(view);
      // A Back left in the root must stay its last child.
      if let Some(Footer::InRoot(back)) = &page.footer {
         page.root.remove(back);
         page.root.insert(back, None);
      }
      entering
   });
   if entering == Some(true) {
      remount(true);
   }
}
/// Puts the menu's sections back in place of the details view.
pub fn close_details() {
   let left = with(|state| {
      let page = state.page.as_mut()?;
      page.viewing = None;
      page.details_failed = false;
      page.partial = None;
      if let Some(Footer::InRoot(back)) = page.footer.take() {
         page.root.remove(&back);
      }
      let view = page.details.take()?;
      page.root.insert(&page.body, Some(&view));
      page.root.remove(&view);
      Some(std::mem::take(&mut page.settings_stale))
   })
   .flatten();
   if let Some(stale) = left {
      remount(false);
      // Pictures rounded while the game's page showed.
      if stale {
         refresh_page();
      }
   }
}

/// An empty root for the menu: a column its view goes in.
fn page_root() -> Result<Node, String> {
   node(
      ROOT,
      &Component::Column(Stack {
         gap:   Space::Lg,
         align: Align::Stretch,
         wrap:  false,
      }),
   )
}

/// The wide way back to the settings: the main (primary) button, which
/// Enter presses.
fn back_to_settings() -> Result<Node, String> {
   details_button(
      DETAILS_BACK,
      "Back to custom game activity settings",
      ButtonStyle::Primary,
   )
}

/// A game page's footer: just Back, as the dialog's X closes the menu (and
/// a dialog with footer buttons gets no Close of Sunbird's).
fn game_page_footer() -> Result<Node, String> {
   let footer = row(Space::Sm)?;
   footer.insert(&back_to_settings()?, None);
   Ok(footer)
}

/// Reopens the menu with its view (a game's page when `game_page`, else
/// the settings) under that view's title: a page's title can't change once
/// open. The view moves to a fresh root, as a tree a page showed can't be
/// shown again. A game's page opens as a dialog, whose footer is the
/// plugin's own (just Back). Opening over the open menu swaps what
/// the window shows, with no open animation, and then dropping the old one
/// changes nothing on screen (Sunbird only closes the page on top).
fn remount(game_page: bool) {
   let old = with(|state| {
      // The game's name (else its ID) at the title's right end.
      let title = state
         .page
         .as_ref()
         .and_then(|page| page.viewing.as_ref())
         .map_or_else(
            || GAME_PAGE_TITLE.to_owned(),
            |(_, game)| {
               spread_title(
                  GAME_PAGE_TITLE,
                  &shown_name(&state.known(game), ""),
                  DIALOG_TITLE_PX,
               )
            },
         );
      let page = state.page.as_mut()?;
      let fresh = match page_root() {
         Ok(fresh) => fresh,
         Err(err) => {
            write(Level::Warn, &format!("menu title: {err}"));
            return None;
         },
      };
      let view = if game_page {
         page.details.as_ref()?
      } else {
         &page.body
      };
      page.root.remove(view);
      fresh.insert(view, None);
      let opened = if game_page {
         game_page_footer().and_then(|footer| {
            let dialog = Dialog {
               title,
               subtitle: None,
               size: DialogSize::Large,
            };
            let mounted =
               open_dialog(&dialog, &fresh, Some(&footer)).map_err(|err| err.name().to_owned())?;
            Ok((mounted, Some(Footer::Dialog(footer))))
         })
      } else {
         open_page(SETTINGS_TITLE, &fresh)
            .map(|mounted| (mounted, None))
            .map_err(|err| err.name().to_owned())
      };
      match opened {
         Ok((mounted, footer)) => {
            // The warm-up row goes along, icons and all.
            page.root.remove(&page.warm);
            fresh.insert(&page.warm, None);
            let old_root = std::mem::replace(&mut page.root, fresh);
            let old_mounted = std::mem::replace(&mut page.mounted, mounted);
            let old_footer = std::mem::replace(&mut page.footer, footer);
            Some((old_mounted, old_root, old_footer))
         },
         Err(err) => {
            // Kept as it was, under its old title, with the Back as the
            // page's last child so Sunbird pins it in the footer.
            write(Level::Warn, &format!("menu title: {err}"));
            fresh.remove(view);
            page.root.insert(view, Some(&page.warm));
            if game_page && let Ok(back) = back_to_settings() {
               page.root.insert(&back, None);
               page.footer = Some(Footer::InRoot(back));
            }
            None
         },
      }
   })
   .flatten();
   // Dropped outside `with`, like the Dismissed page.
   drop(old);
}

/// The search results in their box: compact chips (small square art and the
/// name as a button), side by side over as many rows as they need, in a
/// rounded box like a search bar's dropdown. They look nothing like the
/// recents' poster tiles, so the two don't mix.
pub fn results_block(shown: &[Game], chosen: &str) -> Result<Node, String> {
   let names = shown
      .iter()
      .map(|game| result_name(&game.name))
      .collect::<Vec<_>>();
   let layout = result_rows(&names);
   let chips = aligned_column(RESULT_GAP, Align::Start)?;
   let mut results = (0u32..).zip(shown.iter().zip(&names));
   for &count in &layout {
      let line = row(RESULT_GAP)?;
      for (at, (game, name)) in results.by_ref().take(count) {
         let chip = row(Space::Xs)?;
         if let Some(url) = game.icon_url() {
            chip.insert(&picture(url, PREDICTION_ART, PREDICTION_ART)?, None);
         }
         let picked = game.id == chosen;
         chip.insert(
            &node(
               PREDICT_BASE + at,
               // Not `Pill`: newer Sunbirds draw that as their own rounded
               // shape, a little shorter than Discord's buttons.
               &button_component(name, None, ButtonStyle::Secondary, picked),
            )?,
            None,
         );
         line.insert(&chip, None);
      }
      chips.insert(&line, None);
   }
   let block = column(Space::Sm)?;
   block.insert(&text("SEARCH RESULTS", TextStyle::Label)?, None);
   block.insert(&chips, None);
   results_box(&block, u32::try_from(layout.len()).unwrap_or(0))
}

/// The account-bar button's label, which Sunbird shows as its tooltip: on or
/// off, and what's being shown and how it was picked.
fn account_label(state: &State) -> String {
   let config = &state.config;
   if !config.enabled {
      return format!("{PAGE_TITLE}: Off");
   }
   let Some(game) = state.active_game() else {
      return format!("{PAGE_TITLE}: On · No game picked");
   };
   let method = state.source_label(&game);
   let mut label = format!(
      "{PAGE_TITLE}: On · {} · {method}",
      shown_name(&state.known(&game), &config.title)
   );
   if !config.title.trim().is_empty() {
      label.push_str(" · Custom title");
   }
   if let Some(platform) = platform_name(&config.platform) {
      label.push_str(" · ");
      label.push_str(platform);
   }
   if config.real_first {
      label.push_str(" · Real games take over");
   }
   label
}

/// Brings the account-bar button's tooltip up to date. Sunbird builds the
/// tooltip when the button goes up, so a new label alone may not reach it:
/// when the status changes, the button is put up again with the new one.
pub fn refresh_account() {
   let Some((label, old)) = with(|state| {
      let label = account_label(state);
      if label == state.account_shown || state.account.is_none() {
         return None;
      }
      state.account_shown.clone_from(&label);
      Some((label, state.account.take()))
   })
   .flatten() else {
      return;
   };
   // Taken down and put up outside `with`: both call into the host.
   drop(old);
   let fresh = account_button(&label);
   let lost = fresh.is_err();
   if let Err(err) = &fresh {
      write(Level::Info, &format!("account bar button lost: {err}"));
   }
   with(|state| state.account = fresh.ok());
   // Newer Discord builds can refuse it while the user panel redraws: it's
   // put back once they take it again.
   if lost {
      retry_account_button();
   }
}

/// Starts [`keep_account_button`], unless it's already running.
pub fn retry_account_button() {
   let start = with(|state| !std::mem::replace(&mut state.account_retrying, true)).unwrap_or(false);
   if start {
      defer(DEFER_ACCOUNT, 0);
   }
}

/// The account bar's button, mounted; `Err` says why it couldn't be.
pub fn account_button(label: &str) -> Result<(Node, Mounted), String> {
   let button = node(
      ACCOUNT_BUTTON,
      &button_component(label, Some(JOYSTICK), ButtonStyle::Icon, false),
   )?;
   let mounted =
      mount(Slot::AccountActions.name(), &button).map_err(|err| err.name().to_owned())?;
   Ok((button, mounted))
}

/// How often the account bar button is tried again while Sunbird refuses it.
const ACCOUNT_RETRY_MS: u32 = 2000;
/// How long it's tried: the bar only takes buttons once Discord has drawn the
/// user panel, which waits for sign-in and can come well after start.
const ACCOUNT_TRIES: u32 = 300;

/// Puts up the account bar button if start couldn't: Sunbird refuses it until
/// Discord has drawn the user panel, which newer Discord builds do later.
/// Gives up after [`ACCOUNT_TRIES`]; the menu stays open-able from the
/// plugin's settings.
pub async fn keep_account_button() {
   keep_trying_account().await;
   with(|state| state.account_retrying = false);
}

/// The tries of [`keep_account_button`].
async fn keep_trying_account() {
   let mut last = String::new();
   for _ in 0..ACCOUNT_TRIES {
      let Some(label) =
         with(|state| state.account.is_none().then(|| account_label(state))).flatten()
      else {
         return;
      };
      match account_button(&label) {
         Ok(fresh) => {
            with(|state| {
               state.account = Some(fresh);
               state.account_shown = label;
            });
            write(Level::Debug, "account bar button up");
            return;
         },
         Err(err) => last = err,
      }
      sleep(ACCOUNT_RETRY_MS).await;
   }
   write(Level::Info, &format!("no account bar button: {last}"));
}
