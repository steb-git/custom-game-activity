//! What the plugin keeps while it runs, and what it saves in storage.

use std::{
   cell::RefCell,
   collections::{
      BTreeMap,
      BTreeSet,
   },
};

use crate::{
   apply::{
      Failure,
      HOLD_MAX_MS,
      Hold,
   },
   game::{
      Details,
      Game,
      Listing,
      XboxItem,
      best_listing,
   },
   layout::RECENTS,
   platform::{
      PLATFORMS,
      box_art_by_default,
      shows_box_art,
   },
   search::SearchKey,
   stores::{
      ArtAttempt,
      BoxArt,
   },
   strings::{
      quote,
      valid_id,
   },
   sunbird::plugin::{
      gateway::Subscription,
      gateway_send::SendHook,
      host::now,
      json::Value,
      log::{
         Level,
         write,
      },
      storage,
      ui::{
         Mounted,
         Node,
      },
   },
};

// Storage keys. `enabled` is also the settings switch's key.
pub const ENABLED_KEY: &str = "enabled";
/// `{id,name,icon}` JSON, the shape the plugin's 1.x versions saved too, so
/// a pick made with them carries over.
pub const SEARCHED_KEY: &str = "searchedGame";
pub const MANUAL_KEY: &str = "manualId";
/// Each game's [`Stats`]: `{id: {played, set, shownMs}}`.
pub const STATS_KEY: &str = "gameStats";
/// How often the time the custom game shows is counted and saved (ms), so
/// closing Discord loses less than this of it.
pub const COUNT_EVERY_MS: u32 = 60_000;
pub const PLATFORM_KEY: &str = "platform";
pub const TITLE_KEY: &str = "title";
pub const REAL_FIRST_KEY: &str = "realGamesFirst";
/// Whether the elapsed timer keeps running through badge changes and
/// Discord restarts.
pub const KEEP_TIMER_KEY: &str = "keepTimer";
/// When the shown game started, as `<id>:<ms>`, kept while [`KEEP_TIMER_KEY`]
/// is on.
pub const TIMER_KEY: &str = "timerStart";
/// The Timer switch's two values.
pub const TIMER_KEEP: &str = "keep";
pub const TIMER_RESTART: &str = "restart";
pub const RECENT_KEY: &str = "recentCustom";
pub const PLAYED_KEY: &str = "recentPlayed";
/// [`VIEW_GRID`] or [`VIEW_LIST`].
pub const VIEW_KEY: &str = "recentsView";
/// [`ART_POSTER`] or [`ART_SQUARE`].
pub const ART_KEY: &str = "artStyle";
/// Discord's resized copies of Steam's posters, by the poster's address.
pub const SMALL_POSTERS_KEY: &str = "smallPosters";
/// [`ACTIVITY_BOX_ART`] or [`ACTIVITY_ICON`].
pub const ACTIVITY_ART_KEY: &str = "activityArt";

// The two-way options' values, as stored and as their switches send them.
pub const VIEW_GRID: &str = "grid";
pub const VIEW_LIST: &str = "list";
pub const ART_POSTER: &str = "poster";
pub const ART_SQUARE: &str = "square";
pub const ACTIVITY_BOX_ART: &str = "boxart";
pub const ACTIVITY_ICON: &str = "icon";

/// The settings button that opens the menu.
pub const OPEN_KEY: &str = "open";

impl Game {
   fn from_json(value: &Value) -> Self {
      Self {
         id: field(value, "id"),
         name: field(value, "name"),
         icon: field(value, "icon"),
         ..Self::default()
      }
   }
}

/// What the user chose, saved in storage.
#[expect(
   clippy::struct_excessive_bools,
   reason = "independent switches the user sets, not a state machine"
)]
pub struct Config {
   pub enabled:    bool,
   pub searched:   Game,
   pub manual:     String,
   pub platform:   String,
   pub title:      String,
   pub real_first: bool,
   /// The elapsed timer keeps running through badge changes and Discord
   /// restarts (`true`), or starts over on each.
   pub keep_timer: bool,
   /// The activity shows the store box art (`true`) or the game's icon.
   pub box_art:    bool,
}

impl Config {
   /// From storage. Values that wouldn't make a valid activity (an ID
   /// that isn't one, an unknown platform) are left out.
   pub fn load() -> Self {
      let mut searched = read(SEARCHED_KEY).map_or_default(|v| Game::from_json(&v));
      if !valid_id(&searched.id) {
         searched = Game::default();
      }
      let platform: String = read(PLATFORM_KEY)
         .and_then(|v| v.text())
         .filter(|platform| PLATFORMS.iter().any(|(value, _)| value == platform))
         .unwrap_or_default();
      // Never switched: what suits the badge.
      let box_art = read_text(ACTIVITY_ART_KEY)
         .map_or_else(|| box_art_by_default(&platform), |art| art != ACTIVITY_ICON);
      Self {
         enabled: read(ENABLED_KEY).and_then(|v| v.boolean()).unwrap_or(true),
         searched,
         manual: read(MANUAL_KEY).and_then(|v| v.text()).unwrap_or_default(),
         platform,

         title: read(TITLE_KEY).and_then(|v| v.text()).unwrap_or_default(),
         real_first: read(REAL_FIRST_KEY)
            .and_then(|v| v.boolean())
            .unwrap_or(false),
         keep_timer: read(KEEP_TIMER_KEY)
            .and_then(|v| v.boolean())
            .unwrap_or(true),
         box_art,
      }
   }

   /// Whether the activity should carry box art: it's chosen, and the badge
   /// is one that shows it.
   pub fn wants_box_art(&self) -> bool {
      self.box_art && shows_box_art(&self.platform)
   }

   /// The game to show: a searched pick first, else a valid manual ID.
   pub fn active_id(&self) -> Option<&str> {
      if !self.searched.id.is_empty() {
         Some(&self.searched.id)
      } else if valid_id(&self.manual) {
         Some(&self.manual)
      } else {
         None
      }
   }
}

#[derive(Default)]
pub struct Search {
   /// Discord's detectable games, once downloaded.
   pub games:     Option<Vec<Game>>,
   /// Each game's name prepared for fuzzy search, in the same order.
   pub keys:      Vec<SearchKey>,
   /// Where each game is in `games`, by ID: the list holds tens of thousands,
   /// and a game is looked up on every presence update and timer tick.
   pub by_id:     BTreeMap<String, usize>,
   /// A download is under way, so a second one isn't started.
   pub loading:   bool,
   /// The last download failed (it's tried again on the next search).
   pub failed:    bool,
   /// When it failed (ms): quiet loads (typing, the menu opening) wait
   /// [`LIST_RETRY_MS`](crate::stores::LIST_RETRY_MS) before downloading
   /// the multi-MB list again.
   pub failed_at: u64,
   pub query:     String,
   pub matches:   Vec<usize>,
   pub index:     usize,
}

impl Search {
   /// The detectable game with ID `id`, once the list is downloaded.
   pub fn game(&self, id: &str) -> Option<&Game> {
      self.games.as_ref()?.get(*self.by_id.get(id)?)
   }
}

/// A game page's way back to the settings (see [`Page::footer`]).
pub enum Footer {
   /// The game page's dialog footer, holding Back: only held, so
   /// it lives as long as the dialog.
   Dialog(#[expect(dead_code, reason = "held for the dialog")] Node),
   /// A Back button that is the root's last child.
   InRoot(Node),
}

/// The open menu's nodes that change while it shows.
pub struct Page {
   pub mounted:        Mounted,
   /// The page's root, holding `body`, or the details view in its place.
   pub root:           Node,
   /// Every section of the menu, taken out while a game's details show.
   pub body:           Node,
   /// EXPERIMENT: where photos are drawn once as icons, to be rounded
   /// (`rounded`): a child of `root` in every view, so always on screen.
   pub warm:           Node,
   /// The details view, while it shows, and the recents shelf and game it's
   /// for.
   pub details:        Option<Node>,
   /// While a game's page shows: its dialog's footer (Back), or,
   /// where the dialog couldn't open, a Back left as the root's last child,
   /// which Sunbird pins in the page's footer instead.
   pub footer:         Option<Footer>,
   pub viewing:        Option<(u32, Game)>,
   /// Whether the shown game's details failed to load.
   pub details_failed: bool,
   /// Details that came back with a store failing, shown but not kept, so
   /// the stores are asked again next time.
   pub partial:        Option<Details>,
   /// Counts the details views opened, so a lookup only redraws the view it
   /// was started for.
   pub view_serial:    u64,
   /// Which opening this is, so an old page's loops stop.
   pub generation:     u64,
   /// The "now playing" card, redrawn from `parts`.
   pub card:           Node,
   /// The Status Details pane and the grid in it.
   pub status:         Node,
   pub status_grid:    Option<Node>,
   /// The ids of the games on each recents shelf, as last drawn.
   pub drawn_recent:   Vec<String>,
   pub drawn_played:   Vec<String>,
   /// The custom title as typed, applied on Apply or Enter.
   pub title_draft:    String,
   /// The menu's two switches, redrawn with their value on every refresh.
   pub enabled_switch: Node,
   pub real_switch:    Node,
   pub parts:          Vec<Node>,
   pub timer:          Option<Node>,
   pub predictions:    Node,
   pub predicted:      Vec<Node>,
   pub recents:        Node,
   pub recent:         Vec<Node>,
   pub platform_area:  Node,
   pub platform_grid:  Option<Node>,
   /// What the text boxes hold, kept from their `input` events.
   pub query:          String,
   pub manual:         String,
   /// When the search box last changed, and whether a pause is being waited
   /// for.
   pub typed_at:       u64,
   pub waiting:        bool,
   /// The games the predictions show, by position.
   pub shown:          Vec<Game>,
   /// What the status grid, platform grid, switches and timer last showed,
   /// so a refresh that changes nothing there leaves them be: every change to
   /// a shown page makes Sunbird copy the whole page again.
   pub drawn_status:   String,
   pub drawn_platform: String,
   pub drawn_switches: Option<(bool, bool)>,
   pub drawn_timer:    Option<(String, u32)>,
   /// The settings changed (pictures rounded) while a game's page showed:
   /// redrawn on the way back.
   pub settings_stale: bool,
   /// The recents' Remove all: asking, or cleared and counting down.
   pub clearing:       Clearing,
   /// The countdown's text while it shows.
   pub cleared_text:   Option<Node>,
   /// Which shelf (its first tag) Remove all was last drawn on.
   pub clear_base:     u32,
}

/// Where the recents' Remove all stands.
#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub enum Clearing {
   #[default]
   Idle,
   /// Asking whether to clear them, with Cancel and Yes, delete.
   Asking,
   /// Cleared: saying so until this time (`now()`, ms), on the shelf that
   /// carried Remove all (its first tag).
   Cleared(u64, u32),
}

/// When the shown game started (`at`, ms), so the elapsed timer keeps counting
/// for as long as game `id` stays shown.
#[derive(Default)]
pub struct Started {
   pub id: String,
   pub at: u64,
}

impl Started {
   /// The start saved under [`TIMER_KEY`], if there's a valid one.
   pub fn load() -> Self {
      read_text(TIMER_KEY)
         .and_then(|text| {
            let (id, at) = text.split_once(':')?;
            Some(Self {
               id: id.to_owned(),
               at: at.parse().ok()?,
            })
         })
         .filter(|started| valid_id(&started.id) && started.at > 0)
         .unwrap_or_default()
   }

   /// Saves it under [`TIMER_KEY`], or deletes that when there's no start.
   pub fn save(&self) {
      if self.id.is_empty() {
         storage::delete(TIMER_KEY);
      } else {
         save_text(TIMER_KEY, &format!("{}:{}", self.id, self.at));
      }
   }
}

#[expect(
   clippy::struct_excessive_bools,
   reason = "independent view and session flags, not a state machine"
)]
pub struct State {
   pub config:            Config,
   pub search:            Search,
   /// The name and icon found for a manual ID.
   pub looked_up:         Game,
   pub started:           Started,
   /// Games picked here, and games Discord detected being played, newest first.
   pub recent:            Vec<Game>,
   pub played:            Vec<Game>,
   /// Steam's listing with portrait art, by Steam app ID (`None`: none).
   pub portraits:         BTreeMap<String, Option<Listing>>,
   /// Steam's 460x215 store header by app ID, for the recents as a list.
   pub steam_banners:     BTreeMap<String, Listing>,
   /// Discord's copies of Steam's posters at the Xbox posters' size, by the
   /// Steam poster's address ([`SMALL_POSTERS_KEY`]).
   pub small_posters:     BTreeMap<String, String>,
   /// Whether `shrink_posters` is running (one run at a time).
   pub shrinking:         bool,
   /// When Discord last refused a poster to shrink: the rest wait
   /// [`ART_RETRY_MS`](crate::stores::ART_RETRY_MS).
   pub shrink_failed_at:  u64,
   /// The posters Discord refused, skipped until restart.
   pub shrink_refused:    BTreeSet<String>,
   /// Xbox Store products by product ID (`None`: the catalog has none).
   pub xbox:              BTreeMap<String, Option<XboxItem>>,
   /// Store box art by Discord application ID (`None`: there's none).
   pub box_art:           BTreeMap<String, Option<BoxArt>>,
   /// The last box art lookup per application ID (see
   /// [`ART_RETRY_MS`](crate::stores::ART_RETRY_MS)).
   pub art_tries:         BTreeMap<String, ArtAttempt>,
   /// The recents as a grid (`true`) or as a list.
   pub grid:              bool,
   /// Steam's portrait posters (`true`) or Discord's square icons.
   pub posters:           bool,
   /// Each game's details, by game ID, once looked up (failures aren't
   /// kept, so they're asked again).
   pub details:           BTreeMap<String, Details>,
   /// Each game's [`Stats`], by game ID, saved under [`STATS_KEY`].
   pub stats:             BTreeMap<String, Stats>,
   /// The real games in the last presence update, so a game still playing
   /// isn't counted again on the next one.
   pub detected:          BTreeSet<String>,
   /// Whether `detected` holds a presence update's games yet: the first
   /// after start only notes the games already running, so a restart
   /// doesn't count them again.
   pub detected_seeded:   bool,
   /// The same as `detected`, for the games the account's other sessions
   /// play (a linked console), from `SESSIONS_REPLACE`.
   pub remote:            BTreeSet<String>,
   pub remote_seeded:     bool,
   /// What the last `SESSIONS_REPLACE` was logged as, so an unchanged one
   /// isn't logged again.
   pub remote_logged:     String,
   /// The game friends see as the custom game right now, if any, and when
   /// its showing time was last counted (ms).
   pub showing:           Option<String>,
   pub stats_tick:        u64,
   pub page:              Option<Page>,
   pub pages:             u64,
   pub _send_hook:        Option<SendHook>,
   /// The `SESSIONS_REPLACE` subscription, if this Discord build has it.
   pub _sessions_hook:    Option<Subscription>,
   /// The last presence update (`d`) the client sent, as it sent it.
   pub client_d:          String,
   /// What went out in its place (the same text when it was kept).
   pub sent:              String,
   /// How many presence updates the client has sent.
   pub frames:            u64,
   /// While a status switch applies a change, what friends keep seeing.
   pub hold:              Option<Hold>,
   /// A status the user picked themselves while a switch ran: it's kept,
   /// not switched back.
   pub picked:            Option<String>,
   /// Bumped by each apply request; only the newest one runs.
   pub apply_gen:         u64,
   pub applying:          bool,
   /// An "Applying…" banner is waiting for its "applied" one.
   pub announce:          bool,
   /// Why the last change couldn't be shown, in a few words, until the next
   /// try.
   pub apply_error:       Option<Failure>,
   /// When the last status switch ended.
   pub last_switch:       u64,
   /// When a poster request (Xbox Store or Steam) last failed: they wait
   /// [`ART_RETRY_MS`](crate::stores::ART_RETRY_MS) after one, rather than
   /// being asked again at once.
   pub posters_failed_at: u64,
   /// The account bar button, kept so it stays.
   pub account:           Option<(Node, Mounted)>,
   /// The status its tooltip shows.
   pub account_shown:     String,
   /// Whether `keep_account_button` is trying to put the button up.
   pub account_retrying:  bool,
}

impl State {
   /// The update whose status goes out in place of the client's `status`,
   /// while a switch holds one; none once the hold ran past its time.
   /// Before the user picks a status, a status the switch explains (chosen,
   /// shown, temporary) is held, and any other is the user's pick. After a
   /// pick, the statuses the plugin wrote show the pick, and any other is a
   /// newer pick; picks go out as they are.
   pub fn held(&mut self, status: Option<&str>) -> Option<String> {
      let hold = self.hold.as_mut()?;
      if now() > hold.until {
         self.hold = None;
         return None;
      }
      let Some(status) = status else {
         return Some(hold.d.clone());
      };
      let explained = if self.picked.is_some() {
         hold.ours.iter().any(|ours| ours == status)
      } else {
         hold.expected.iter().any(|known| known == status)
      };
      if explained {
         return Some(hold.d.clone());
      }
      if let Some(d) = Value::parse(&hold.d) {
         d.set("status", &quote(status));
         hold.d = d.to_text();
      }
      self.picked = Some(status.to_owned());
      None
   }

   /// Notes that the switch writes `status`, and gives the hold its full
   /// time again from now.
   pub fn writing(&mut self, status: &str) {
      if let Some(hold) = self.hold.as_mut() {
         if !hold.ours.iter().any(|ours| ours == status) {
            hold.ours.push(status.to_owned());
         }
         hold.until = now() + HOLD_MAX_MS;
      }
   }

   /// The game that will be shown, with its name and icon if known.
   pub fn active_game(&self) -> Option<Game> {
      let id = self.config.active_id()?;
      if id == self.config.searched.id {
         Some(self.config.searched.clone())
      } else if id == self.looked_up.id {
         Some(self.looked_up.clone())
      } else {
         Some(Game {
            id: id.to_owned(),
            ..Game::default()
         })
      }
   }

   /// How the shown `game` was picked, as Status Details and the account
   /// bar's tooltip word it.
   pub fn source_label(&self, game: &Game) -> &'static str {
      if game.id == self.config.searched.id {
         "Game search"
      } else {
         "Application ID"
      }
   }

   /// `game` with what the detectable list knows filled in.
   pub fn known(&self, game: &Game) -> Game {
      let found = self.search.game(&game.id);
      let mut out = game.clone();
      if let Some(found) = found {
         if out.name.is_empty() {
            out.name.clone_from(&found.name);
         }
         if out.icon.is_empty() {
            out.icon.clone_from(&found.icon);
         }
         out.steam.clone_from(&found.steam);
         out.xbox.clone_from(&found.xbox);
         if out.cover.is_empty() {
            out.cover.clone_from(&found.cover);
         }
      }
      out
   }

   /// The store box art the activity carries for the active game, if the
   /// badge is one that shows it and Discord took the art.
   pub fn box_art(&self) -> Option<&BoxArt> {
      if !self.config.wants_box_art() {
         return None;
      }
      self
         .box_art
         .get(self.config.active_id()?)?
         .as_ref()
         .filter(|art| art.asset.is_some())
   }

   /// The Xbox Store's wide hero art for `game`, from its best-matching
   /// product.
   pub fn xbox_banner(&self, game: &Game) -> Option<String> {
      // Only products with hero art: one without isn't the banner's pick.
      let listings = game
         .xbox
         .iter()
         .filter_map(|id| self.xbox.get(id)?.as_ref())
         .filter(|item| !item.banner.is_empty())
         .map(|item| {
            Listing {
               title: item.title.clone(),
               game:  item.game,
               art:   item.banner.clone(),
            }
         })
         .collect::<Vec<_>>();
      best_listing(&game.name, listings.iter()).map(|listing| listing.art.clone())
   }

   /// Steam's store header for `game`, from its best-matching app that has
   /// one.
   fn steam_banner(&self, game: &Game) -> Option<String> {
      let listings = game
         .steam
         .iter()
         .filter_map(|id| self.steam_banners.get(id));
      best_listing(&game.name, listings).map(|listing| listing.art.clone())
   }

   /// The art for `game` in the recents as a list, and whether it's a wide
   /// banner (else a square icon): with posters on, a banner (see below);
   /// else Discord's icon.
   pub fn list_art(&self, game: &Game) -> Option<(String, bool)> {
      if self.posters {
         // Store art, else Discord's cover (cropped to the banner), else its
         // icon in the banner's place, else the placeholder.
         let banner = self
            .xbox_banner(game)
            .or_else(|| self.steam_banner(game))
            .or_else(|| game.cover_url());
         return Some(banner.map_or_else(
            || {
               game
                  .icon_url()
                  .map_or_else(|| (String::new(), true), |url| (url, false))
            },
            |url| (url, true),
         ));
      }
      game.icon_url().map(|url| (url, false))
   }

   /// The Xbox Store art for `game` from its best-matching product: the
   /// tall poster (`poster`) or the square box art.
   pub fn xbox_art(&self, game: &Game, poster: bool) -> Option<String> {
      let listings = game
         .xbox
         .iter()
         .filter_map(|id| self.xbox.get(id)?.as_ref())
         .map(|item| {
            Listing {
               title: item.title.clone(),
               game:  item.game,
               art:   if poster {
                  item.poster.clone()
               } else {
                  item.box_art.clone()
               },
            }
         })
         .collect::<Vec<_>>();
      best_listing(&game.name, listings.iter()).map(|listing| listing.art.clone())
   }

   /// Steam's poster for `game`, from its best-matching app.
   pub fn steam_poster(&self, game: &Game) -> Option<String> {
      let listings = game
         .steam
         .iter()
         .filter_map(|id| self.portraits.get(id)?.as_ref());
      best_listing(&game.name, listings).map(|listing| listing.art.clone())
   }

   /// Steam's poster at `url`, through Discord's resized copy once there's
   /// one: Steam has no smaller poster and doesn't resize its own.
   fn small_poster(&self, url: String) -> String {
      // Copies saved before the tile grew are asked for at the new size.
      self
         .small_posters
         .get(&url)
         .map(|small| small.replace(crate::stores::OLD_SMALL_POSTER, crate::stores::SMALL_POSTER))
         .unwrap_or(url)
   }

   /// Adds the time since it was last counted to the game showing, if any.
   pub fn count_shown(&mut self) {
      let at = now();
      let gap = at.saturating_sub(self.stats_tick);
      // A longer gap is the computer asleep or its clock moved: Discord
      // wasn't connected for most of it, so it isn't counted.
      if let Some(id) = &self.showing
         && gap <= 2 * u64::from(COUNT_EVERY_MS)
      {
         let stats = self.stats.entry(id.clone()).or_default();
         stats.shown_ms = stats.shown_ms.saturating_add(gap);
      }
      self.stats_tick = at;
   }

   /// Notes that friends now see game `id` as the custom game (`None`:
   /// none), counting the time the last one showed.
   pub fn set_showing(&mut self, id: Option<String>) {
      if self.showing != id {
         self.count_shown();
         self.showing = id;
         save_stats(&self.stats);
      }
   }

   /// Counts game `id` being picked as the custom game, with the badge it
   /// goes out with.
   pub fn count_set(&mut self, id: &str) {
      if valid_id(id) {
         let slot = platform_slot(&self.config.platform);
         let stats = self.stats.entry(id.to_owned()).or_default();
         stats.set = stats.set.saturating_add(1);
         if let Some(at) = slot {
            stats.platforms[at] = stats.platforms[at].saturating_add(1);
         }
         save_stats(&self.stats);
      }
   }

   /// Counts the badge just picked for the custom game, if there is one.
   pub fn count_platform(&mut self) {
      let Some(id) = self.config.active_id().map(str::to_owned) else {
         return;
      };
      if let Some(at) = platform_slot(&self.config.platform)
         && valid_id(&id)
      {
         let stats = self.stats.entry(id).or_default();
         stats.platforms[at] = stats.platforms[at].saturating_add(1);
         save_stats(&self.stats);
      }
   }

   /// Counts the real games in `detected` (a presence update's) that
   /// weren't in the last one as played once more.
   pub fn count_played(&mut self, detected: BTreeSet<String>) {
      if !self.detected_seeded {
         self.detected_seeded = true;
         self.detected = detected;
         return;
      }
      let mut counted = false;
      for id in detected.difference(&self.detected) {
         let stats = self.stats.entry(id.clone()).or_default();
         stats.played = stats.played.saturating_add(1);
         counted = true;
      }
      self.detected = detected;
      if counted {
         save_stats(&self.stats);
      }
   }

   /// [`State::count_played`] for the games the account's other sessions
   /// play, kept apart so neither source wipes the other's last set. A game
   /// this client already counted as playing isn't counted again.
   pub fn count_remote(&mut self, playing: BTreeSet<String>) {
      if !self.remote_seeded {
         self.remote_seeded = true;
         self.remote = playing;
         return;
      }
      let mut counted = false;
      for id in playing.difference(&self.remote) {
         if self.detected.contains(id) {
            continue;
         }
         let stats = self.stats.entry(id.clone()).or_default();
         stats.played = stats.played.saturating_add(1);
         counted = true;
      }
      self.remote = playing;
      if counted {
         save_stats(&self.stats);
      }
   }

   /// A tall poster for `game`, whatever the recents' Art switch says: the
   /// Xbox Store's, else Steam's, if they're known.
   pub fn portrait(&self, game: &Game) -> Option<String> {
      self
         .xbox_art(game, true)
         .or_else(|| self.steam_poster(game).map(|url| self.small_poster(url)))
   }

   /// The art for `game` and whether it's a portrait: with posters on, the
   /// Xbox Store's poster, else Steam's; else Discord's square icon.
   pub fn poster(&self, game: &Game) -> Option<(String, bool)> {
      if self.posters
         && let Some(url) = self
            .xbox_art(game, true)
            .or_else(|| self.steam_poster(game).map(|url| self.small_poster(url)))
      {
         return Some((url, true));
      }
      // No store art: Discord's cover, else the placeholder (an empty
      // address).
      if self.posters {
         return Some((game.cover_url().unwrap_or_default(), true));
      }
      game.icon_url().map(|url| (url, false))
   }
}

thread_local! {
   pub static STATE: RefCell<Option<State>> = const { RefCell::new(None) };
}

pub fn with<R>(f: impl FnOnce(&mut State) -> R) -> Option<R> {
   STATE.with_borrow_mut(|state| state.as_mut().map(f))
}

pub fn read(key: &str) -> Option<Value> {
   storage::get(key).and_then(|text| Value::parse(&text))
}

/// A saved string.
pub fn read_text(key: &str) -> Option<String> {
   read(key).and_then(|value| value.text())
}

pub fn save(key: &str, json: &str) {
   if storage::set(key, json).is_err() {
      write(Level::Warn, &format!("could not save {key}"));
   }
}

pub fn save_bool(key: &str, on: bool) {
   save(key, if on { "true" } else { "false" });
}

pub fn save_text(key: &str, text: &str) {
   save(key, &quote(text));
}

pub fn field(value: &Value, key: &str) -> String {
   value
      .get(key)
      .and_then(|v| v.text().or_else(|| v.unsigned().map(|n| n.to_string())))
      .unwrap_or_default()
}

/// The saved resized copies of Steam's posters ([`SMALL_POSTERS_KEY`]).
pub fn load_small_posters() -> BTreeMap<String, String> {
   read(SMALL_POSTERS_KEY).map_or_default(|map| {
      map.entries()
         .into_iter()
         .filter_map(|(url, small)| Some((url, small.text()?)))
         .collect()
   })
}

/// How often a game was played for real (each time Discord detected it
/// starting), picked as the custom game, and how long friends saw it as
/// one (ms). Counted from the version that added them.
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub struct Stats {
   pub played:    u32,
   pub set:       u32,
   pub shown_ms:  u64,
   /// How often each of [`PLATFORMS`] was its badge when it was set or the
   /// badge changed while it was the custom game, in that list's order.
   pub platforms: [u32; PLATFORMS.len()],
}

impl Stats {
   /// The badge this game was set with most (the first of a tie), and how
   /// often.
   pub fn top_platform(&self) -> Option<(&'static str, u32)> {
      let (at, &count) = self
         .platforms
         .iter()
         .enumerate()
         .rev()
         .max_by_key(|(_, count)| **count)?;
      (count > 0).then(|| (PLATFORMS[at].0, count))
   }
}

/// Where `platform` is in [`PLATFORMS`].
fn platform_slot(platform: &str) -> Option<usize> {
   PLATFORMS.iter().position(|(value, _)| *value == platform)
}

pub fn load_stats() -> BTreeMap<String, Stats> {
   read(STATS_KEY).map_or_default(|map| {
      map.entries()
         .into_iter()
         .filter(|(id, _)| valid_id(id))
         .map(|(id, value)| {
            let number = |key: &str| value.get(key).and_then(|n| n.unsigned()).unwrap_or(0);
            let count = |key: &str| u32::try_from(number(key)).unwrap_or(u32::MAX);
            let mut platforms = [0; PLATFORMS.len()];
            if let Some(map) = value.get("platforms") {
               for (platform, n) in map.entries() {
                  if let Some(at) = platform_slot(&platform) {
                     platforms[at] = n
                        .unsigned()
                        .map_or(0, |n| u32::try_from(n).unwrap_or(u32::MAX));
                  }
               }
            }
            (id, Stats {
               played: count("played"),
               set: count("set"),
               shown_ms: number("shownMs"),
               platforms,
            })
         })
         .collect()
   })
}

pub fn save_stats(stats: &BTreeMap<String, Stats>) {
   let entries = stats
      .iter()
      .map(|(id, s)| {
         let platforms = PLATFORMS
            .iter()
            .zip(s.platforms)
            .filter(|(_, n)| *n > 0)
            .map(|((value, _), n)| format!("{}:{n}", quote(value)))
            .collect::<Vec<_>>()
            .join(",");
         format!(
            r#"{}:{{"played":{},"set":{},"shownMs":{},"platforms":{{{platforms}}}}}"#,
            quote(id),
            s.played,
            s.set,
            s.shown_ms
         )
      })
      .collect::<Vec<_>>()
      .join(",");
   save(STATS_KEY, &format!("{{{entries}}}"));
}

/// Saves the resized copies of Steam's posters.
pub fn save_small_posters(map: &BTreeMap<String, String>) {
   let entries = map
      .iter()
      .map(|(url, small)| format!("{}:{}", quote(url), quote(small)))
      .collect::<Vec<_>>()
      .join(",");
   save(SMALL_POSTERS_KEY, &format!("{{{entries}}}"));
}

pub fn save_games(key: &str, games: &[Game]) {
   let list = games
      .iter()
      .map(Game::to_json)
      .collect::<Vec<_>>()
      .join(",");
   save(key, &format!("[{list}]"));
}

pub fn load_games(key: &str) -> Vec<Game> {
   read(key).map_or_default(|list| {
      list
         .items()
         .iter()
         .map(Game::from_json)
         .filter(|game| valid_id(&game.id))
         // One row's worth, which fits the menu (a saved list may hold more).
         .take(RECENTS)
         .collect()
   })
}

/// Puts `game` first in `list`, once, keeping at most [`RECENTS`].
pub fn remember(list: &mut Vec<Game>, game: &Game) -> bool {
   if list
      .first()
      .is_some_and(|first| first.id == game.id && first.name == game.name)
   {
      return false;
   }
   list.retain(|known| known.id != game.id);
   list.insert(0, game.stored());
   list.truncate(RECENTS);
   true
}
