//! Shows any game as the user's "Playing" status.
//!
//! Everything is set on the plugin's own menu page, opened from its settings
//! or from its button in the account bar. Each presence update the client
//! sends (op 3) gets the chosen game added through `gateway_send`, so nothing
//! extra goes to Discord and no Application ID of the user's own is needed.

use std::{
   cell::RefCell,
   collections::BTreeMap,
   fmt::Write as _,
};

use exports::sunbird::plugin::{
   gateway_send_handler::Verdict,
   ui_handler::Event,
};
use sunbird::plugin::{
   discord::{
      RequestError,
      get as api_get,
   },
   discord_write::{
      Write as ApiWrite,
      WriteMethod,
      send as api_send,
   },
   gateway_send::{
      SendHook,
      intercept,
   },
   host::{
      current_user,
      defer,
      now,
      sleep,
   },
   http::{
      FetchError,
      Method,
      Request,
      fetch,
   },
   json::Value,
   log::{
      Level,
      write,
   },
   settings::{
      Kind,
      Spec,
      SwitchSpec,
      Value as Setting,
      define,
   },
   storage,
   types::{
      Icon,
      Place,
   },
   ui::{
      Align,
      Badge,
      Button,
      ButtonStyle,
      Component,
      Image,
      Input,
      InputStyle,
      Mounted,
      Node,
      PictureShape,
      Scroll,
      Select,
      SelectEntry,
      Space,
      Stack,
      Text,
      TextStyle,
      Toggle,
      mount,
      notify,
      notify_picture,
      open_page,
      toast,
   },
};
use sunbird_sdk::Slot;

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
const TESTED_DISCORD: &str = "v2.0.1000825";

/// `(value, label)`; the value is what Discord's `platform` field takes.
const PLATFORMS: [(&str, &str); 10] = [
   ("", "None"),
   ("xbox", "XBOX"),
   ("ps5", "PS5"),
   ("ps4", "PS4"),
   ("meta_quest", "Meta Quest"),
   ("samsung", "Samsung"),
   ("desktop", "Desktop"),
   ("android", "Android"),
   ("ios", "iOS"),
   ("embedded", "Embedded"),
];

/// The platform's name in the badge line, as Discord words it (the label in
/// [`PLATFORMS`]), or `None` for no badge.
fn platform_name(platform: &str) -> Option<&'static str> {
   PLATFORMS
      .iter()
      .find(|(value, _)| !value.is_empty() && *value == platform)
      .map(|(_, label)| *label)
}

/// The platform badge's colour (0xRRGGBB), each in its brand's colour.
fn platform_color(platform: &str) -> u32 {
   match platform {
      "xbox" => 0x10_7C_10,
      "ps5" => 0x00_70_D1,
      "ps4" => 0x00_37_91,
      "meta_quest" => 0x00_81_FB,
      "samsung" => 0x14_28_A0,
      "android" => 0x3D_DC_84,
      "ios" => 0xA2_AA_AD,
      "embedded" => 0xEB_45_9E,
      "" => GREY,
      // Desktop has no brand of its own: Discord's blurple.
      _ => BLURPLE,
   }
}

/// "Playing on XBOX", or just "Playing" with no badge, as a profile says it.
fn playing_line(platform: &str) -> String {
   platform_name(platform).map_or_else(|| "Playing".to_owned(), |name| format!("Playing on {name}"))
}

/// The banners' badge line: [`playing_line`], saying so when there's no badge.
fn badge_line(platform: &str) -> String {
   if platform_name(platform).is_some() {
      playing_line(platform)
   } else {
      "Playing (no console badge)".to_owned()
   }
}

/// Discord's green for the elapsed time.
const GREEN: u32 = 0x23_A5_5A;
/// Discord's warning yellow: a change on its way to the profile. Grouped
/// differently, as clippy reads `0xF0_B2_32` as 0xF0B2 with an `i32` suffix.
const YELLOW: u32 = 0x00F0_B232;
/// Discord's danger red: a change that couldn't be shown.
const RED: u32 = 0xF2_3F_43;
/// Discord's muted grey: turned off.
const GREY: u32 = 0x80_84_8E;
/// Discord's blurple.
const BLURPLE: u32 = 0x58_65_F2;

/// Sizes, in pixels.
const CARD_ART: u32 = 72;
const PREDICTION_ART: u32 = 36;
const POSTER_W: u32 = 80;
const POSTER_H: u32 = 120;

/// How many predictions show under the search box.
const PREDICTED: usize = 5;
/// How many games each recents row keeps.
const RECENTS: usize = 5;
/// How long typing must pause before the predictions update.
const TYPING_PAUSE_MS: u32 = 250;

// ---------------------------------------------------------------------------
// Icons (24x24, drawn for this plugin)
// ---------------------------------------------------------------------------

const SEARCH: &str = "M10 3a7 7 0 0 1 5.6 11.2l5.1 5.1-1.4 1.4-5.1-5.1A7 7 0 1 1 10 3zm0 2a5 5 0 \
                      1 0 0 10 5 5 0 0 0 0-10z";
/// A classic controller (rounded grips, a D-pad and two buttons), like the one
/// Discord shows beside a game's elapsed time.
const GAMEPAD: &str = "M7.5 6h9A5.5 5.5 0 0 1 22 11.5v3.3a3.2 3.2 0 0 1-5.75 1.95L14.75 \
                       15h-5.5l-1.5 1.75A3.2 3.2 0 0 1 2 14.8v-3.3A5.5 5.5 0 0 1 7.5 6zM6.75 \
                       8.75v1.75H5v1.5h1.75v1.75h1.5V12H10v-1.5H8.25V8.75zM16 9a1 1 0 1 0 0 2 1 1 \
                       0 0 0 0-2zm2 2.5a1 1 0 1 0 0 2 1 1 0 0 0 0-2z";
const ID_CARD: &str = "M3 5h18a1 1 0 0 1 1 1v12a1 1 0 0 1-1 1H3a1 1 0 0 1-1-1V6a1 1 0 0 1 1-1zm1 \
                       2v10h16V7zm2 2h5v2H6zm0 4h8v2H6z";
const PEN: &str = "M15.2 4.2a2 2 0 0 1 2.8 0l1.8 1.8a2 2 0 0 1 0 2.8L9 19.6 4 20l.4-5zM6.3 \
                   15.7l-.2 2.2 2.2-.2 8.6-8.6-2-2z";
const MONITOR: &str = "M3 4h18a1 1 0 0 1 1 1v11a1 1 0 0 1-1 1h-7v2h3v2H7v-2h3v-2H3a1 1 0 0 \
                       1-1-1V5a1 1 0 0 1 1-1zm1 2v9h16V6z";
const PHONE: &str = "M7 2h10a2 2 0 0 1 2 2v16a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2zm0 \
                     3v13h10V5zm4 14v1h2v-1z";
const HEADSET: &str = "M4 7h16a2 2 0 0 1 2 2v6a2 2 0 0 1-2 2h-4.5l-2-2.5h-3l-2 2.5H4a2 2 0 0 \
                       1-2-2V9a2 2 0 0 1 2-2zm3 3a2 2 0 1 0 0 4 2 2 0 0 0 0-4zm10 0a2 2 0 1 0 0 4 \
                       2 2 0 0 0 0-4z";
/// The plugin's own mark: an arcade joystick filling the whole 24x24 box, so
/// it reads at the account bar's fixed icon size and doesn't look like the
/// gamepad other plugins use.
const JOYSTICK: &str = "M12 1.5a4.5 4.5 0 1 1 0 9 4.5 4.5 0 0 1 0-9zM10.75 10.5h2.5v4.5h-2.5zM5 \
                        15h14a2.5 2.5 0 0 1 2.5 2.5v3A2.5 2.5 0 0 1 19 23H5a2.5 2.5 0 0 \
                        1-2.5-2.5v-3A2.5 2.5 0 0 1 5 15zm2 2.75a1.25 1.25 0 1 0 0 2.5 1.25 1.25 0 \
                        0 0 0-2.5z";
/// A power symbol.
const POWER: &str =
   "M11 2h2v10h-2zM6.34 5.34l1.42 1.42a6.5 6.5 0 1 0 8.48 0l1.42-1.42a8.5 8.5 0 1 1-11.32 0z";
/// A circled "i".
const INFO: &str = "M12 2a10 10 0 1 1 0 20 10 10 0 0 1 0-20zm0 1.8a8.2 8.2 0 1 0 0 16.4 8.2 8.2 0 \
                    0 0 0-16.4zM11 10.5h2V17h-2zm0-3.5h2v2h-2z";
const CLOCK: &str = "M12 2a10 10 0 1 1 0 20 10 10 0 0 1 0-20zm0 2a8 8 0 1 0 0 16 8 8 0 0 0 \
                     0-16zm-1 3h2v5.6l3.7 2.2-1 1.7L11 13.7z";
/// A framed picture: a mountain and a sun.
const PICTURE: &str = "M3 4h18a1 1 0 0 1 1 1v14a1 1 0 0 1-1 1H3a1 1 0 0 1-1-1V5a1 1 0 0 1 1-1zm1 \
                       2v12h16V6zm1 11l4.5-6 3.5 4.5 2.5-3 3.5 4.5zm11-9.5a1.5 1.5 0 1 1 0 3 1.5 \
                       1.5 0 0 1 0-3z";

// Platform logos from Simple Icons (CC0, simpleicons.org), drawn with the
// nonzero fill rule they're made for. The logos are trademarks of their
// owners, used only to name the platform.
const XBOX_LOGO: &str =
   "M4.102 21.033C6.211 22.881 8.977 24 12 24c3.026 0 5.789-1.119 7.902-2.967 \
    1.877-1.912-4.316-8.709-7.902-11.417-3.582 2.708-9.779 9.505-7.898 11.417zm11.16-14.406c2.5 \
    2.961 7.484 10.313 6.076 12.912C23.002 17.48 24 14.861 24 \
    12.004c0-3.34-1.365-6.362-3.57-8.536 0 \
    0-.027-.022-.082-.042-.063-.022-.152-.045-.281-.045-.592 0-1.985.434-4.805 3.246zM3.654 \
    3.426c-.057.02-.082.041-.086.042C1.365 5.642 0 8.664 0 12.004c0 2.854.998 5.473 2.661 \
    7.533-1.401-2.605 3.579-9.951 6.08-12.91-2.82-2.813-4.216-3.245-4.806-3.245-.131 \
    0-.223.021-.281.046v-.002zM12 3.551S9.055 1.828 6.755 \
    1.746c-.903-.033-1.454.295-1.521.339C7.379.646 9.659 0 11.984 0H12c2.334 0 4.605.646 6.766 \
    2.085-.068-.046-.615-.372-1.52-.339C14.946 1.828 12 3.545 12 3.545v.006z";
const PLAYSTATION_LOGO: &str =
   "M8.984 2.596v17.547l3.915 1.261V6.688c0-.69.304-1.151.794-.991.636.18.76.814.76 \
    1.505v5.875c2.441 1.193 4.362-.002 4.362-3.152 \
    0-3.237-1.126-4.675-4.438-5.827-1.307-.448-3.728-1.186-5.39-1.502zm4.656 \
    16.241l6.296-2.275c.715-.258.826-.625.246-.818-.586-.192-1.637-.139-2.357.123l-4.205 \
    1.5V14.98l.24-.085s1.201-.42 2.913-.615c1.696-.18 3.785.03 5.437.661 1.848.601 2.04 1.472 \
    1.576 2.072-.465.6-1.622 1.036-1.622 1.036l-8.544 3.107V18.86zM1.807 \
    18.6c-1.9-.545-2.214-1.668-1.352-2.32.801-.586 2.16-1.052 2.16-1.052l5.615-2.013v2.313L4.205 \
    17c-.705.271-.825.632-.239.826.586.195 1.637.15 2.343-.12L8.247 \
    17v2.074c-.12.03-.256.044-.39.073-1.939.331-3.996.196-6.038-.479z";
const META_LOGO: &str =
   "M6.915 4.03c-1.968 0-3.683 1.28-4.871 3.113C.704 9.208 0 11.883 0 14.449c0 .706.07 1.369.21 \
    1.973a6.624 6.624 0 0 0 .265.86 5.297 5.297 0 0 0 .371.761c.696 1.159 1.818 1.927 3.593 1.927 \
    1.497 0 2.633-.671 3.965-2.444.76-1.012 1.144-1.626 \
    2.663-4.32l.756-1.339.186-.325c.061.1.121.196.183.3l2.152 3.595c.724 1.21 1.665 2.556 2.47 \
    3.314 1.046.987 1.992 1.22 3.06 1.22 1.075 0 1.876-.355 2.455-.843a3.743 3.743 0 0 0 \
    .81-.973c.542-.939.861-2.127.861-3.745 \
    0-2.72-.681-5.357-2.084-7.45-1.282-1.912-2.957-2.93-4.716-2.93-1.047 0-2.088.467-3.053 \
    1.308-.652.57-1.257 1.29-1.82 \
    2.05-.69-.875-1.335-1.547-1.958-2.056-1.182-.966-2.315-1.303-3.454-1.303zm10.16 2.053c1.147 0 \
    2.188.758 2.992 1.999 1.132 1.748 1.647 4.195 1.647 6.4 0 1.548-.368 2.9-1.839 2.9-.58 \
    0-1.027-.23-1.664-1.004-.496-.601-1.343-1.878-2.832-4.358l-.617-1.028a44.908 44.908 0 0 \
    0-1.255-1.98c.07-.109.141-.224.211-.327 1.12-1.667 2.118-2.602 3.358-2.602zm-10.201.553c1.265 \
    0 2.058.791 2.675 1.446.307.327.737.871 1.234 1.579l-1.02 1.566c-.757 1.163-1.882 3.017-2.837 \
    4.338-1.191 1.649-1.81 1.817-2.486 1.817-.524 \
    0-1.038-.237-1.383-.794-.263-.426-.464-1.13-.464-2.046 0-2.221.63-4.535 \
    1.66-6.088.454-.687.964-1.226 1.533-1.533a2.264 2.264 0 0 1 1.088-.285z";
const ANDROID_LOGO: &str =
   "M18.4395 5.5586c-.675 1.1664-1.352 2.3318-2.0274 \
    3.498-.0366-.0155-.0742-.0286-.1113-.043-1.8249-.6957-3.484-.8-4.42-.787-1.8551.0185-3.3544.\
    4643-4.2597.8203-.084-.1494-1.7526-3.021-2.0215-3.4864a1.1451 1.1451 0 0 \
    0-.1406-.1914c-.3312-.364-.9054-.4859-1.379-.203-.475.282-.7136.9361-.3886 1.5019 1.9466 \
    3.3696-.0966-.2158 1.9473 3.3593.0172.031-.4946.2642-1.3926 1.0177C2.8987 12.176.452 14.772 0 \
    18.9902h24c-.119-1.1108-.3686-2.099-.7461-3.0683-.7438-1.9118-1.8435-3.2928-2.7402-4.1836a12.\
    1048 12.1048 0 0 0-2.1309-1.6875c.6594-1.122 1.312-2.2559 \
    1.9649-3.3848.2077-.3615.1886-.7956-.0079-1.1191a1.1001 1.1001 0 0 \
    0-.8515-.5332c-.5225-.0536-.9392.3128-1.0488.5449zm-.0391 8.461c.3944.5926.324 1.3306-.1563 \
    1.6503-.4799.3197-1.188.0985-1.582-.4941-.3944-.5927-.324-1.3307.1563-1.6504.4727-.315 \
    1.1812-.1086 1.582.4941zM7.207 13.5273c.4803.3197.5506 1.0577.1563 \
    1.6504-.394.5926-1.1038.8138-1.584.4941-.48-.3197-.5503-1.0577-.1563-1.6504.4008-.6021 \
    1.1087-.8106 1.584-.4941z";
const APPLE_LOGO: &str =
   "M12.152 6.896c-.948 0-2.415-1.078-3.96-1.04-2.04.027-3.91 1.183-4.961 3.014-2.117 3.675-.546 \
    9.103 1.519 12.09 1.013 1.454 2.208 3.09 3.792 3.039 1.52-.065 2.09-.987 3.935-.987 1.831 0 \
    2.35.987 3.96.948 1.637-.026 2.676-1.48 3.676-2.948 1.156-1.688 1.636-3.325 \
    1.662-3.415-.039-.013-3.182-1.221-3.22-4.857-.026-3.04 2.48-4.494 \
    2.597-4.559-1.429-2.09-3.623-2.324-4.39-2.376-2-.156-3.675 1.09-4.61 1.09zM15.53 \
    3.83c.843-1.012 1.4-2.427 1.245-3.83-1.207.052-2.662.805-3.532 1.818-.78.896-1.454 \
    2.338-1.273 3.714 1.338.104 2.715-.688 3.559-1.701";

/// The start of every icon's SVG: a 24x24 box.
const SVG_OPEN: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24">"#;

fn icon(path: &str) -> Icon {
   Icon::Svg(format!(
      r##"{SVG_OPEN}<path fill="#000" fill-rule="evenodd" d="{path}"/></svg>"##
   ))
}

fn logo(path: &str) -> Icon {
   Icon::Svg(format!(
      r##"{SVG_OPEN}<path fill="#000" d="{path}"/></svg>"##
   ))
}

/// `icon` drawn smaller inside the same fixed 20px box (Sunbird gives icons
/// no size), by widening its viewBox, so it lines up with body text.
fn shrink(icon: Icon) -> Icon {
   match icon {
      Icon::Svg(svg) => {
         Icon::Svg(svg.replace(r#"viewBox="0 0 24 24""#, r#"viewBox="-5 -5 34 34""#))
      },
      other => other,
   }
}

/// The platform's logo, or a plain device icon where there's no logo to use.
fn platform_icon(platform: &str) -> Icon {
   match platform {
      "xbox" => logo(XBOX_LOGO),
      "ps5" | "ps4" => logo(PLAYSTATION_LOGO),
      "meta_quest" => logo(META_LOGO),
      "android" => logo(ANDROID_LOGO),
      "ios" => logo(APPLE_LOGO),
      "samsung" => icon(PHONE),
      "embedded" => icon(HEADSET),
      _ => icon(MONITOR),
   }
}

// ---------------------------------------------------------------------------
// Node tags
// ---------------------------------------------------------------------------

const ROOT: u32 = 1;
const ENABLED: u32 = 2;
const SEARCH_INPUT: u32 = 3;
const SEARCH_BUTTON: u32 = 4;
const MANUAL_INPUT: u32 = 5;
const MANUAL_BUTTON: u32 = 6;
const TITLE_INPUT: u32 = 7;
const TITLE_BUTTON: u32 = 8;
const REAL_GAMES: u32 = 9;
// 10 is free.
/// The account bar button that opens the menu.
const ACCOUNT_BUTTON: u32 = 11;
/// The recents' Grid / List switch, or its two buttons where Discord has no
/// segmented control.
const VIEW_SWITCH: u32 = 12;
/// Square art (Discord's icons) or posters (Steam's portrait art).
const ART_SWITCH: u32 = 13;
/// What the activity itself shows: the game's icon or its store box art.
const ACTIVITY_ART_SWITCH: u32 = 14;
/// One per entry of [`PLATFORMS`].
const PLATFORM_BASE: u32 = 20;
/// One per prediction under the search box.
const PREDICT_BASE: u32 = 40;
/// Load buttons: one per recent custom game, then one per recent game
/// actually played. Remove buttons follow at `REMOVE_OFFSET` past them.
const RECENT_BASE: u32 = 60;
const PLAYED_BASE: u32 = 80;
const REMOVE_OFFSET: u32 = 100;
/// How many games a grid row holds.
const GRID_COLUMNS: u8 = 5;
/// Text, icons and rows nothing listens to.
const STATIC: u32 = 1000;

// The numbered ranges above must not run into each other.
const _: () = assert!(
   PLATFORM_BASE as usize + PLATFORMS.len() <= PREDICT_BASE as usize
      && PREDICT_BASE as usize + PREDICTED <= RECENT_BASE as usize
      && RECENT_BASE as usize + RECENTS <= PLAYED_BASE as usize
      && PLAYED_BASE as usize + RECENTS <= (RECENT_BASE + REMOVE_OFFSET) as usize
      && (PLAYED_BASE + REMOVE_OFFSET) as usize + RECENTS <= STATIC as usize
);

// Storage keys. `enabled` is also the settings switch's key.
const ENABLED_KEY: &str = "enabled";
/// `{id,name,icon}` JSON, the shape the plugin's 1.x versions saved too, so
/// a pick made with them carries over.
const SEARCHED_KEY: &str = "searchedGame";
const MANUAL_KEY: &str = "manualId";
const PLATFORM_KEY: &str = "platform";
const TITLE_KEY: &str = "title";
const REAL_FIRST_KEY: &str = "realGamesFirst";
const RECENT_KEY: &str = "recentCustom";
const PLAYED_KEY: &str = "recentPlayed";
/// [`VIEW_GRID`] or [`VIEW_LIST`].
const VIEW_KEY: &str = "recentsView";
/// [`ART_POSTER`] or [`ART_SQUARE`].
const ART_KEY: &str = "artStyle";
/// [`ACTIVITY_BOX_ART`] or [`ACTIVITY_ICON`].
const ACTIVITY_ART_KEY: &str = "activityArt";

// The two-way options' values, as stored and as their switches send them.
const VIEW_GRID: &str = "grid";
const VIEW_LIST: &str = "list";
const ART_POSTER: &str = "poster";
const ART_SQUARE: &str = "square";
const ACTIVITY_BOX_ART: &str = "boxart";
const ACTIVITY_ICON: &str = "icon";

/// The settings button that opens the menu.
const OPEN_KEY: &str = "open";

// ---------------------------------------------------------------------------
// State
// ---------------------------------------------------------------------------

#[derive(Clone, Default, PartialEq, Eq)]
struct Game {
   id:    String,
   name:  String,
   /// The icon's hash on Discord's CDN, or empty when it has none.
   icon:  String,
   /// The game's Steam app ID, from Discord's detectable list, if it has one.
   steam: Vec<String>,
   /// The game's Xbox Store product IDs, from the same list. A game often
   /// has several (editions, bundles, DLC) in no useful order, so the right
   /// one is picked by its title ([`best_listing`]).
   xbox:  Vec<String>,
}

impl Game {
   /// Discord's CDN address for the game's icon, or `None` when it has none.
   fn icon_url(&self) -> Option<String> {
      (safe(&self.id) && safe(&self.icon)).then(|| {
         format!(
            "https://cdn.discordapp.com/app-icons/{}/{}.png?size=128",
            self.id, self.icon
         )
      })
   }

   fn to_json(&self) -> String {
      format!(
         r#"{{"id":{},"name":{},"icon":{}}}"#,
         quote(&self.id),
         quote(&self.name),
         quote(&self.icon)
      )
   }

   fn from_json(value: &Value) -> Self {
      Self {
         id: field(value, "id"),
         name: field(value, "name"),
         icon: field(value, "icon"),
         ..Self::default()
      }
   }

   /// Only what's saved ([`Game::to_json`]): the store IDs come from the
   /// game list again when needed.
   fn stored(&self) -> Self {
      Self {
         id: self.id.clone(),
         name: self.name.clone(),
         icon: self.icon.clone(),
         ..Self::default()
      }
   }

   /// The game's name, or "Unknown game" when it has none.
   fn display_name(&self) -> &str {
      if self.name.is_empty() {
         "Unknown game"
      } else {
         &self.name
      }
   }
}

/// A game's store box art: its address, and the `mp:` asset key Discord gave
/// it (`None` until Discord has taken it, or if it refused).
#[derive(Clone)]
struct BoxArt {
   url:   String,
   asset: Option<String>,
}

/// A box art lookup for one game: when it started (ms), and whether it
/// failed (a network error, or Discord refusing the art).
#[derive(Clone, Copy)]
struct ArtAttempt {
   at:     u64,
   failed: bool,
}

/// How long a box art lookup that's running or failed holds off the next
/// one for the same game. Lookups start after every menu event, each
/// keystroke too, so without this a slow or failing one would be repeated
/// on every key.
const ART_RETRY_MS: u64 = 60_000;

/// At most this many store IDs are kept per game (a big series can list
/// several, for its editions and bundles).
const MAX_STORE_IDS: usize = 12;

/// One store listing under a game's store IDs: its title, whether it's the
/// game itself (not DLC, a pack or an app), and its art.
#[derive(Clone)]
struct Listing {
   title: String,
   game:  bool,
   art:   String,
}

/// An Xbox Store product, as the catalog lists it: what [`Listing`] needs,
/// with both of its pictures.
#[derive(Clone)]
struct XboxItem {
   title:   String,
   /// A game, not an add-on ("Durable": DLC, packs).
   game:    bool,
   /// Square box art (the activity, the preview card); empty if none.
   box_art: String,
   /// Tall 2:3 poster (the recents); empty if none.
   poster:  String,
}

/// `text` lowercased to plain words: letters and digits, single spaces, so
/// "Far Cry® 5" and "Far Cry 5" compare equal. Lowercased like the typed
/// query (all of Unicode, not just ASCII), so "ÉLITE" matches "élite".
fn simplify(text: &str) -> String {
   let mut out = String::with_capacity(text.len());
   for c in text.chars() {
      if c.is_alphanumeric() {
         out.extend(c.to_lowercase());
      } else {
         out.push(' ');
      }
   }
   out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Words in a listing's title (past the game's name) that mark it as an
/// edition, bundle or add-on rather than the plain game.
const EXTRA_WORDS: [&str; 22] = [
   "ultimate",
   "deluxe",
   "premium",
   "gold",
   "special",
   "vault",
   "bundle",
   "pack",
   "preorder",
   "pre",
   "order",
   "collector",
   "collectors",
   "complete",
   "launcher",
   "season",
   "pass",
   "expansion",
   "dlc",
   "soundtrack",
   "upgrade",
   "anniversary",
];

/// How far `listing` is from being plainly the game called `name`: 0 for
/// the exact title, more for each extra word, most for another name.
fn listing_score(name: &str, listing: &Listing) -> u32 {
   let name = simplify(name);
   let title = simplify(&listing.title);
   let mut score = 0;
   if title == name {
      return score;
   }
   let rest = title
      .strip_prefix(&name)
      // A whole word only: "Doomsday" doesn't start with the game "Doom".
      .filter(|rest| rest.starts_with(' '))
      .unwrap_or_else(|| {
         // Not even starting with the name: likely another game or a bundle.
         score += 100;
         &title
      });
   for word in rest.split_whitespace() {
      score += match word {
         "standard" | "base" => 0,
         "edition" => 1,
         word if EXTRA_WORDS.contains(&word) => 20,
         _ => 3,
      };
   }
   score
}

/// The listing that's most plainly the game called `name`; ties go to the
/// first, in the store list's order. DLC, packs and apps never count: their
/// art isn't the game's, so the square icon is better than them.
fn best_listing<'a>(
   name: &str,
   listings: impl Iterator<Item = &'a Listing>,
) -> Option<&'a Listing> {
   listings
      .filter(|listing| listing.game && !listing.art.is_empty())
      .min_by_key(|listing| listing_score(name, listing))
}

/// Whether the badge is one whose real activities carry the game's box art
/// (console and device badges do; a PC activity shows the app's icon).
fn shows_box_art(platform: &str) -> bool {
   !platform.is_empty() && platform != "desktop"
}

/// Letters, digits and `_` only, so it's safe in a URL path.
fn safe(text: &str) -> bool {
   !text.is_empty() && text.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

/// What the user chose, saved in storage.
struct Config {
   enabled:    bool,
   searched:   Game,
   manual:     String,
   platform:   String,
   title:      String,
   real_first: bool,
   /// The activity shows the store box art (`true`) or the game's icon.
   box_art:    bool,
}

impl Config {
   /// From storage. Values that wouldn't make a valid activity (an ID
   /// that isn't one, an unknown platform) are left out.
   fn load() -> Self {
      let mut searched = read(SEARCHED_KEY).map_or_default(|v| Game::from_json(&v));
      if !valid_id(&searched.id) {
         searched = Game::default();
      }
      Self {
         enabled: read(ENABLED_KEY).and_then(|v| v.boolean()).unwrap_or(true),
         searched,
         manual: read(MANUAL_KEY).and_then(|v| v.text()).unwrap_or_default(),
         platform: read(PLATFORM_KEY)
            .and_then(|v| v.text())
            .filter(|platform| PLATFORMS.iter().any(|(value, _)| value == platform))
            .unwrap_or_default(),
         title: read(TITLE_KEY).and_then(|v| v.text()).unwrap_or_default(),
         real_first: read(REAL_FIRST_KEY)
            .and_then(|v| v.boolean())
            .unwrap_or(false),
         box_art: read_text(ACTIVITY_ART_KEY).as_deref() != Some(ACTIVITY_ICON),
      }
   }

   /// Whether the activity should carry box art: it's chosen, and the badge
   /// is one that shows it.
   fn wants_box_art(&self) -> bool {
      self.box_art && shows_box_art(&self.platform)
   }

   /// The game to show: a searched pick first, else a valid manual ID.
   fn active_id(&self) -> Option<&str> {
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
struct Search {
   /// Discord's detectable games, once downloaded.
   games:     Option<Vec<Game>>,
   /// Each game's name prepared for fuzzy search, in the same order.
   keys:      Vec<SearchKey>,
   /// A download is under way, so a second one isn't started.
   loading:   bool,
   /// The last download failed (it's tried again on the next search).
   failed:    bool,
   /// When it failed (ms): quiet loads (typing, the menu opening) wait
   /// [`LIST_RETRY_MS`] before downloading the multi-MB list again.
   failed_at: u64,
   query:     String,
   matches:   Vec<usize>,
   index:     usize,
}

/// The open menu's nodes that change while it shows.
struct Page {
   _mounted:       Mounted,
   _root:          Node,
   /// Which opening this is, so an old page's loops stop.
   generation:     u64,
   /// The "now playing" card, redrawn from `parts`.
   card:           Node,
   /// The Status Details pane and the grid in it.
   status:         Node,
   status_grid:    Option<Node>,
   /// The ids of the games on each recents shelf, as last drawn.
   drawn_recent:   Vec<String>,
   drawn_played:   Vec<String>,
   /// The custom title as typed, applied on Apply or Enter.
   title_draft:    String,
   /// The menu's two switches, redrawn with their value on every refresh.
   enabled_switch: Node,
   real_switch:    Node,
   parts:          Vec<Node>,
   timer:          Option<Node>,
   predictions:    Node,
   predicted:      Vec<Node>,
   recents:        Node,
   recent:         Vec<Node>,
   platform_area:  Node,
   platform_grid:  Option<Node>,
   /// What the text boxes hold, kept from their `input` events.
   query:          String,
   manual:         String,
   /// When the search box last changed, and whether a pause is being waited
   /// for.
   typed_at:       u64,
   waiting:        bool,
   /// The games the predictions show, by position.
   shown:          Vec<Game>,
}

/// When the shown game started (`at`, ms), so the elapsed timer keeps counting
/// for as long as game `id` stays shown.
#[derive(Default)]
struct Started {
   id: String,
   at: u64,
}

#[expect(
   clippy::struct_excessive_bools,
   reason = "independent view and session flags, not a state machine"
)]
struct State {
   config:            Config,
   search:            Search,
   /// The name and icon found for a manual ID.
   looked_up:         Game,
   started:           Started,
   /// Games picked here, and games Discord detected being played, newest first.
   recent:            Vec<Game>,
   played:            Vec<Game>,
   /// Steam's listing with portrait art, by Steam app ID (`None`: none).
   portraits:         BTreeMap<String, Option<Listing>>,
   /// Xbox Store products by product ID (`None`: the catalog has none).
   xbox:              BTreeMap<String, Option<XboxItem>>,
   /// Store box art by Discord application ID (`None`: there's none).
   box_art:           BTreeMap<String, Option<BoxArt>>,
   /// The last box art lookup per application ID (see [`ART_RETRY_MS`]).
   art_tries:         BTreeMap<String, ArtAttempt>,
   /// The recents as a grid (`true`) or as a list.
   grid:              bool,
   /// Steam's portrait posters (`true`) or Discord's square icons.
   posters:           bool,
   page:              Option<Page>,
   pages:             u64,
   _send_hook:        Option<SendHook>,
   /// The last presence update (`d`) the client sent, as it sent it.
   client_d:          String,
   /// What went out in its place (the same text when it was kept).
   sent:              String,
   /// How many presence updates the client has sent.
   frames:            u64,
   /// While a status switch applies a change, what friends keep seeing.
   hold:              Option<Hold>,
   /// A status the user picked themselves while a switch ran: it's kept,
   /// not switched back.
   picked:            Option<String>,
   /// Bumped by each apply request; only the newest one runs.
   apply_gen:         u64,
   applying:          bool,
   /// An "Applying…" banner is waiting for its "applied" one.
   announce:          bool,
   /// Why the last change couldn't be shown, in a few words, until the next
   /// try.
   apply_error:       Option<Failure>,
   /// When the last status switch ended.
   last_switch:       u64,
   /// When a poster request (Xbox Store or Steam) last failed: they wait
   /// [`ART_RETRY_MS`] after one, rather than being asked again at once.
   posters_failed_at: u64,
   /// The account bar button, kept so it stays.
   account:           Option<(Node, Mounted)>,
   /// The status its tooltip shows.
   account_shown:     String,
}

impl State {
   /// The update whose status goes out in place of the client's `status`,
   /// while a switch holds one; none once the hold ran past its time.
   /// Before the user picks a status, a status the switch explains (chosen,
   /// shown, temporary) is held, and any other is the user's pick. After a
   /// pick, the statuses the plugin wrote show the pick, and any other is a
   /// newer pick; picks go out as they are.
   fn held(&mut self, status: Option<&str>) -> Option<String> {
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
   fn writing(&mut self, status: &str) {
      if let Some(hold) = self.hold.as_mut() {
         if !hold.ours.iter().any(|ours| ours == status) {
            hold.ours.push(status.to_owned());
         }
         hold.until = now() + HOLD_MAX_MS;
      }
   }

   /// The game that will be shown, with its name and icon if known.
   fn active_game(&self) -> Option<Game> {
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
   fn source_label(&self, game: &Game) -> &'static str {
      if game.id == self.config.searched.id {
         "Game search"
      } else {
         "Application ID"
      }
   }

   /// `game` with what the detectable list knows filled in.
   fn known(&self, game: &Game) -> Game {
      let found = self
         .search
         .games
         .as_ref()
         .and_then(|games| games.iter().find(|known| known.id == game.id));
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
      }
      out
   }

   /// The store box art the activity carries for the active game, if the
   /// badge is one that shows it and Discord took the art.
   fn box_art(&self) -> Option<&BoxArt> {
      if !self.config.wants_box_art() {
         return None;
      }
      self
         .box_art
         .get(self.config.active_id()?)?
         .as_ref()
         .filter(|art| art.asset.is_some())
   }

   /// The Xbox Store art for `game` from its best-matching product: the
   /// tall poster (`poster`) or the square box art.
   fn xbox_art(&self, game: &Game, poster: bool) -> Option<String> {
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
   fn steam_poster(&self, game: &Game) -> Option<String> {
      let listings = game
         .steam
         .iter()
         .filter_map(|id| self.portraits.get(id)?.as_ref());
      best_listing(&game.name, listings).map(|listing| listing.art.clone())
   }

   /// The art for `game` and whether it's a portrait: with posters on, the
   /// Xbox Store's poster, else Steam's; else Discord's square icon.
   fn poster(&self, game: &Game) -> Option<(String, bool)> {
      if self.posters
         && let Some(url) = self
            .xbox_art(game, true)
            .or_else(|| self.steam_poster(game))
      {
         return Some((url, true));
      }
      game.icon_url().map(|url| (url, false))
   }
}

thread_local! {
   static STATE: RefCell<Option<State>> = const { RefCell::new(None) };
}

fn with<R>(f: impl FnOnce(&mut State) -> R) -> Option<R> {
   STATE.with_borrow_mut(|state| state.as_mut().map(f))
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

fn read(key: &str) -> Option<Value> {
   storage::get(key).and_then(|text| Value::parse(&text))
}

/// A saved string.
fn read_text(key: &str) -> Option<String> {
   read(key).and_then(|value| value.text())
}

fn save(key: &str, json: &str) {
   if storage::set(key, json).is_err() {
      write(Level::Warn, &format!("could not save {key}"));
   }
}

fn save_bool(key: &str, on: bool) {
   save(key, if on { "true" } else { "false" });
}

fn save_text(key: &str, text: &str) {
   save(key, &quote(text));
}

fn field(value: &Value, key: &str) -> String {
   value
      .get(key)
      .and_then(|v| v.text().or_else(|| v.unsigned().map(|n| n.to_string())))
      .unwrap_or_default()
}

/// Discord Application IDs are snowflakes: 17 to 20 digits.
fn valid_id(id: &str) -> bool {
   (17..=20).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_digit())
}

/// `text` as a JSON string literal.
fn quote(text: &str) -> String {
   let mut out = String::with_capacity(text.len() + 2);
   out.push('"');
   for c in text.chars() {
      match c {
         '"' => out.push_str("\\\""),
         '\\' => out.push_str("\\\\"),
         '\n' => out.push_str("\\n"),
         '\r' => out.push_str("\\r"),
         '\t' => out.push_str("\\t"),
         c if u32::from(c) < 0x20 => {
            let _ = write!(out, "\\u{:04x}", u32::from(c));
         },
         c => out.push(c),
      }
   }
   out.push('"');
   out
}

/// `text` for a URL's query string.
fn url_encode(text: &str) -> String {
   let mut out = String::with_capacity(text.len() * 3);
   for b in text.bytes() {
      if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
         out.push(char::from(b));
      } else {
         let _ = write!(out, "%{b:02X}");
      }
   }
   out
}

fn save_games(key: &str, games: &[Game]) {
   let list = games
      .iter()
      .map(Game::to_json)
      .collect::<Vec<_>>()
      .join(",");
   save(key, &format!("[{list}]"));
}

fn load_games(key: &str) -> Vec<Game> {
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
fn remember(list: &mut Vec<Game>, game: &Game) -> bool {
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

/// "17:57" or "1:14:56", as Discord shows elapsed time.
fn elapsed(ms: u64) -> String {
   let seconds = ms / 1000;
   let (h, m, s) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
   if h > 0 {
      format!("{h}:{m:02}:{s:02}")
   } else {
      format!("{m:02}:{s:02}")
   }
}

/// A notification banner naming the plugin, with `picture` on its left when
/// given. Plugin banners have no accent colour, duration or close handle, so
/// they all look alike and close on their own. Logged at Debug only, as they
/// can hold what the user typed.
fn banner(title: &str, body: &str, picture: Option<&str>) {
   write(Level::Debug, &format!("banner: {title}: {body}"));
   let body = (!body.is_empty()).then(|| body.to_owned());
   match picture {
      Some(url) => notify_picture(title, body.as_deref(), false, url, PictureShape::Square),
      None => notify(title, body.as_deref(), false),
   }
}

/// The name the profile will show: the custom title, else the game's name.
fn shown_name(game: &Game, title: &str) -> String {
   [title.trim(), game.name.as_str()]
      .into_iter()
      .find(|name| !name.is_empty())
      .map_or_else(|| format!("Application ID {}", game.id), str::to_owned)
}

/// The first of two banners: "Applying… · <name>" and its badge line, no
/// picture yet. `apply_now` follows it with "Game status set" (with the
/// game's thumbnail) once it shows.
fn show_preview(game: &Game, detail: &str, platform: &str, title: &str) {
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
fn announce_applied() {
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
fn preview_active(detail: &str) -> bool {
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

/// A GET for JSON from a public address. Errors are a few words a banner can
/// show; the details go to the log.
async fn get_json(url: String) -> Result<Value, String> {
   let response = fetch(Request {
      method: Method::Get,
      url,
      headers: vec![],
      body: None,
   })
   .await
   .map_err(|err| {
      write(Level::Debug, &format!("fetch: {err:?}"));
      match err {
         FetchError::BadUrl => "bad address",
         FetchError::Timeout => "the request timed out",
         FetchError::TooLarge => "the reply was too large",
         FetchError::Network(_) => "couldn't connect",
      }
      .to_owned()
   })?;
   if response.status >= 400 {
      return Err(format!("HTTP {}", response.status));
   }
   Value::parse(&String::from_utf8_lossy(&response.body))
      .ok_or_else(|| "Unexpected response".to_owned())
}

/// Discord's public API, for the endpoints that need no account: they go
/// through plain `http`, not the user's session.
const PUBLIC_API: &str = "https://discord.com/api/v10";

/// How long quiet loads wait after the game list failed to download.
const LIST_RETRY_MS: u64 = 60_000;
/// How often a load looks whether the download already under way has ended.
const DOWNLOAD_POLL_MS: u32 = 200;

/// What `detectable_games` does after looking at the state.
enum Load {
   /// Nothing to download: the list is there, or it failed a moment ago.
   Done(Result<(), String>),
   Download,
}

/// Discord's list of detectable games, downloaded once. `quiet` skips the
/// "Searching…" banner, for the download the menu starts on its own.
async fn detectable_games(quiet: bool) -> Result<(), String> {
   // Already on its way: wait for that download instead of starting another.
   while with(|state| state.search.loading).unwrap_or(false) {
      sleep(DOWNLOAD_POLL_MS).await;
   }
   let load = with(|state| {
      let search = &mut state.search;
      if search.games.is_some() {
         return Load::Done(Ok(()));
      }
      // Typing retries on every pause: after a failure, only the Search
      // button (not quiet) tries again straight away.
      if quiet && search.failed && now().saturating_sub(search.failed_at) < LIST_RETRY_MS {
         return Load::Done(Err("Discord's game list failed to load".to_owned()));
      }
      search.loading = true;
      search.failed = false;
      Load::Download
   })
   .unwrap_or(Load::Done(Ok(())));
   if let Load::Done(result) = load {
      return result;
   }
   if !quiet {
      banner(
         "Searching…",
         "Downloading Discord's game database (first search only)…",
         None,
      );
   }
   let games = get_json(format!("{PUBLIC_API}/applications/detectable"))
      .await
      .and_then(|list| detectable_list(&list));
   // Every failure (no answer, or one with no games) holds off quiet retries.
   with(|state| {
      state.search.loading = false;
      state.search.failed = games.is_err();
      if games.is_err() {
         state.search.failed_at = now();
      }
   });
   let games = games?;
   // Prepared once here, not on every keystroke.
   let keys = games.iter().map(|game| SearchKey::of(&game.name)).collect();
   with(|state| {
      state.search.keys = keys;
      state.search.games = Some(games);
   });
   Ok(())
}

/// The games of Discord's detectable list, with only what the plugin uses
/// (the full objects take several MB).
fn detectable_list(list: &Value) -> Result<Vec<Game>, String> {
   let games = list
      .items()
      .iter()
      .filter_map(|item| {
         // The detectable list calls the icon `icon_hash`; /rpc calls it
         // `icon`.
         let mut icon = field(item, "icon_hash");
         if icon.is_empty() {
            icon = field(item, "icon");
         }
         let skus = item
            .get("third_party_skus")
            .map_or_default(|skus| skus.items());
         // Every ID a store has for the game; which one is the game itself
         // is decided later from the store's titles.
         let ids = |distributor: &str| {
            skus
               .iter()
               .filter(|sku| field(sku, "distributor") == distributor)
               .map(|sku| field(sku, "id"))
               .filter(|id| safe(id))
               .take(MAX_STORE_IDS)
               .collect::<Vec<_>>()
         };
         // Steam app IDs go into a JSON request as numbers, so only real
         // ones are kept, written plainly ("0123" isn't a JSON number).
         let steam = ids("steam")
            .iter()
            .filter_map(|id| id.parse::<u32>().ok().filter(|&n| n > 0))
            .map(|n| n.to_string())
            .collect();
         let game = Game {
            id: field(item, "id"),
            name: field(item, "name"),
            icon,
            steam,
            // Upper case, like the catalog's ProductId they're matched to.
            xbox: ids("xbox")
               .iter()
               .map(|id| id.to_ascii_uppercase())
               .collect(),
         };
         (valid_id(&game.id) && !game.name.is_empty()).then_some(game)
      })
      .collect::<Vec<_>>();
   if games.is_empty() {
      return Err("Unexpected detectable response".to_owned());
   }
   Ok(games)
}

/// The game's name and icon from Discord's /rpc endpoint, if it answers.
async fn rpc_game(id: &str) -> Option<Game> {
   let data = match get_json(format!("{PUBLIC_API}/applications/{id}/rpc")).await {
      Ok(data) => data,
      Err(err) => {
         write(Level::Warn, &format!("game {id}: {err}"));
         return None;
      },
   };
   Some(Game {
      id: id.to_owned(),
      name: field(&data, "name"),
      icon: field(&data, "icon"),
      ..Game::default()
   })
}

/// Finds a manual ID's name and icon, in the downloaded list or from Discord.
async fn look_up(id: String) {
   let known = with(|state| {
      // A lookup that found no name is tried again.
      if state.looked_up.id == id && !state.looked_up.name.is_empty() {
         return Some(state.looked_up.clone());
      }
      state
         .search
         .games
         .as_ref()
         .and_then(|games| games.iter().find(|game| game.id == id))
         .cloned()
   })
   .flatten();
   let game = match known {
      Some(game) => game,
      None => {
         rpc_game(&id).await.unwrap_or_else(|| {
            Game {
               id,
               ..Game::default()
            }
         })
      },
   };
   with(|state| state.looked_up = game);
}

/// Picks saved by the plugin's 1.13.0 to 1.13.2 have no icon: fetch it once
/// and save it.
async fn backfill_icon(id: String) {
   let Some(found) = rpc_game(&id).await else {
      return;
   };
   if found.icon.is_empty() {
      return;
   }
   let updated = with(|state| {
      (state.config.searched.id == id).then(|| {
         state.config.searched.icon = found.icon;
         state.config.searched.clone()
      })
   })
   .flatten();
   if let Some(game) = updated {
      save(SEARCHED_KEY, &game.to_json());
      refresh_page();
   }
}

/// Fetches Steam's portrait art for the recents that don't have it yet.
async fn fetch_portraits() {
   let games = with(|state| {
      state
         .recent
         .iter()
         .chain(&state.played)
         .map(|game| state.known(game))
         .collect::<Vec<_>>()
   })
   .unwrap_or_default();
   fetch_portraits_for(&games).await;
}

/// Fetches the posters for `games` that don't have them yet: the Xbox
/// Store's first, then Steam's, in one request to Steam's store API, for
/// the games the Xbox Store has no poster for. Does nothing while square
/// art is chosen.
async fn fetch_portraits_for(games: &[Game]) {
   let go =
      with(|state| state.posters && now().saturating_sub(state.posters_failed_at) >= ART_RETRY_MS);
   if go != Some(true) {
      return;
   }
   let failed = || with(|state| state.posters_failed_at = now());
   let xbox = games
      .iter()
      .flat_map(|game| game.xbox.iter().cloned())
      .collect::<Vec<_>>();
   if let Err(err) = fetch_xbox(&xbox).await {
      write(Level::Warn, &format!("Xbox posters: {err}"));
      // Steam may still have posters for these games.
      failed();
   }
   let wanted = with(|state| {
      // Every Steam ID of every game without an Xbox poster: which one is
      // the game is decided from Steam's titles when it's drawn.
      let mut ids = games
         .iter()
         .filter(|game| state.xbox_art(game, true).is_none())
         .flat_map(|game| game.steam.iter().cloned())
         .filter(|steam| !state.portraits.contains_key(steam))
         .collect::<Vec<_>>();
      ids.sort();
      ids.dedup();
      ids
   })
   .unwrap_or_default();
   if wanted.is_empty() {
      return;
   }
   let ids = wanted
      .iter()
      .map(|id| format!(r#"{{"appid":{id}}}"#))
      .collect::<Vec<_>>()
      .join(",");
   let input = format!(r#"{{"ids":[{ids}],{STEAM_REQUEST}}}"#);
   let url = format!("{STEAM_ITEMS}?input_json={}", url_encode(&input));
   // On a failed request nothing is recorded, so it's asked again later
   // instead of being taken as "Steam has no art".
   let data = match get_json(url).await {
      Ok(data) => data,
      Err(err) => {
         write(Level::Warn, &format!("Steam posters: {err}"));
         failed();
         return;
      },
   };
   let items = data
      .get("response")
      .and_then(|r| r.get("store_items"))
      .map_or_default(|i| i.items());
   let mut found = BTreeMap::new();
   for item in items {
      let Some(assets) = item.get("assets") else {
         continue;
      };
      let format = field(&assets, "asset_url_format");
      let capsule = field(&assets, "library_capsule");
      // A path under Steam's asset host, like "steam/apps/730/${FILENAME}?t=…"
      // (the query is Steam's own cache key).
      let usable = format.contains("${FILENAME}")
         && !capsule.is_empty()
         && ![&format, &capsule]
            .iter()
            .any(|part| part.contains("..") || part.contains('\\') || part.starts_with('/'));
      if usable {
         found.insert(field(&item, "appid"), Listing {
            title: field(&item, "name"),
            // Steam's item type: 0 is a game; 4 is DLC.
            game:  item.get("type").and_then(|t| t.integer()).unwrap_or(0) == 0,
            art:   format!("{STEAM_ASSETS}/{}", format.replace("${FILENAME}", &capsule)),
         });
      }
   }
   with(|state| {
      for id in wanted {
         let listing = found.remove(&id);
         state.portraits.insert(id, listing);
      }
   });
}

/// Steam's store API, and what's asked of it besides the app IDs.
const STEAM_ITEMS: &str = "https://api.steampowered.com/IStoreBrowseService/GetItems/v1/";
const STEAM_REQUEST: &str = concat!(
   r#""context":{"language":"english","country_code":"US"},"#,
   r#""data_request":{"include_assets":true}"#
);
/// Where Steam's store art is served from.
const STEAM_ASSETS: &str = "https://shared.akamai.steamstatic.com/store_item_assets";
/// The Xbox Store's product catalog.
const XBOX_CATALOG: &str = "https://displaycatalog.mp.microsoft.com/v7.0/products";

/// Product IDs per catalog request. The catalog takes more, but this keeps
/// the address short.
const XBOX_BATCH: usize = 50;

/// Looks up the Xbox Store products `skus` not looked up yet, in batches,
/// and keeps their titles, kinds and pictures (square box art, the same art
/// the `PlayStation` Store uses for most games, and the tall poster). Which
/// product is the game itself is decided from the titles when the art is
/// used ([`State::xbox_art`]). A failed batch is asked again next time.
async fn fetch_xbox(skus: &[String]) -> Result<(), String> {
   let mut wanted = with(|state| {
      skus
         .iter()
         .filter(|sku| !state.xbox.contains_key(*sku))
         .cloned()
         .collect::<Vec<_>>()
   })
   .unwrap_or_default();
   wanted.sort();
   wanted.dedup();
   for batch in wanted.chunks(XBOX_BATCH) {
      let data = get_json(format!(
         "{XBOX_CATALOG}?bigIds={}&market=US&languages=en-us",
         batch.join(",")
      ))
      .await?;
      let mut found = BTreeMap::new();
      for product in data.get("Products").map_or_default(|p| p.items()) {
         let Some(props) = product
            .get("LocalizedProperties")
            .and_then(|p| p.items().into_iter().next())
         else {
            continue;
         };
         let images = props.get("Images").map_or_default(|images| images.items());
         let image = |purpose: &str, size: &str| {
            images
               .iter()
               .filter(|image| field(image, "ImagePurpose") == purpose)
               .map(|image| field(image, "Uri"))
               .find(|uri| {
                  uri.starts_with("//store-images.s-microsoft.com/") && !uri.contains(['?', '#'])
               })
               .map_or_default(|uri| format!("https:{uri}?{size}"))
         };
         found.insert(
            field(&product, "ProductId").to_ascii_uppercase(),
            XboxItem {
               title:   field(&props, "ProductTitle"),
               game:    field(&product, "ProductKind") == "Game",
               // Plenty for Discord's 120px activity art, and the 80x120
               // posters.
               box_art: image("BoxArt", "w=512&h=512"),
               // Twice the recents' 80x120 tile, for sharp HiDPI screens;
               // quality 80 keeps it about a quarter of the 300x450 size.
               poster:  image("Poster", "w=160&h=240&q=80"),
            },
         );
      }
      with(|state| {
         for sku in batch {
            state.xbox.insert(sku.clone(), found.remove(sku));
         }
      });
   }
   Ok(())
}

/// Has Discord take `url` as an external asset of application `app`, so an
/// activity can show it: activities only take `mp:` keys, not plain URLs.
async fn external_asset(app: &str, url: &str) -> Option<String> {
   let response = api_send(ApiWrite {
      method: WriteMethod::Post,
      path:   format!("/applications/{app}/external-assets"),
      body:   Some(format!(r#"{{"urls":[{}]}}"#, quote(url))),
   })
   .await;
   let response = match response {
      Ok(response) if response.status < 400 => response,
      Ok(response) => {
         write(
            Level::Warn,
            &format!("external-assets: HTTP {}", response.status),
         );
         return None;
      },
      Err(err) => {
         write(Level::Warn, &format!("external-assets: {err:?}"));
         return None;
      },
   };
   let path = Value::parse(&response.body)
      .and_then(|data| {
         data
            .items()
            .first()
            .map(|item| field(item, "external_asset_path"))
      })
      .unwrap_or_default();
   if path.is_empty() {
      write(Level::Warn, "external-assets: unexpected reply");
      return None;
   }
   Some(format!("mp:{path}"))
}

/// Finds the active game's box art and has Discord take it, when the badge is
/// one that shows box art. A game is looked up once; a lookup that's still
/// running or failed (network, or Discord refusing the art) holds off the
/// next for [`ART_RETRY_MS`], since this runs after every menu event.
/// Returns whether it found art Discord took, which the profile doesn't
/// show until the next update.
async fn fetch_box_art() -> bool {
   let wanted = with(|state| {
      let config = &state.config;
      if !config.enabled || !config.wants_box_art() {
         return None;
      }
      let game = state.known(&state.active_game()?);
      if matches!(
         state.box_art.get(&game.id),
         Some(None | Some(BoxArt { asset: Some(_), .. }))
      ) || !valid_id(&game.id)
      {
         return None;
      }
      let now = now();
      if state
         .art_tries
         .get(&game.id)
         .is_some_and(|tried| now.saturating_sub(tried.at) < ART_RETRY_MS)
      {
         return None;
      }
      // Marked before the first request, so the next keystroke's call
      // doesn't start a second lookup while this one runs.
      state.art_tries.insert(game.id.clone(), ArtAttempt {
         at:     now,
         failed: false,
      });
      Some(game)
   })
   .flatten();
   let Some(game) = wanted else {
      return false;
   };
   let found = box_art_for(game.clone()).await;
   let taken = matches!(&found, Ok(Some(BoxArt { asset: Some(_), .. })));
   with(|state| {
      match found {
         Ok(art) => {
            let refused = art.as_ref().is_some_and(|art| art.asset.is_none());
            state.box_art.insert(game.id.clone(), art);
            if !refused {
               state.art_tries.remove(&game.id);
               return;
            }
         },
         Err(err) => write(Level::Warn, &format!("box art: {err}")),
      }
      if let Some(tried) = state.art_tries.get_mut(&game.id) {
         tried.failed = true;
      }
   });
   refresh_page();
   taken
}

/// The box art for `game` and Discord's key for it: `Ok(None)` when the
/// stores have none, `Err` when a request failed.
async fn box_art_for(mut game: Game) -> Result<Option<BoxArt>, String> {
   if game.xbox.is_empty() {
      // The game list is what links a game to the Xbox Store.
      detectable_games(true).await?;
      game = with(|state| state.known(&game)).unwrap_or(game);
      if game.xbox.is_empty() {
         return Ok(None);
      }
   }
   // Art found before but refused by Discord: only Discord is asked again.
   let known = with(|state| state.box_art.get(&game.id).cloned().flatten()).flatten();
   let url = if let Some(art) = known {
      art.url
   } else {
      fetch_xbox(&game.xbox).await?;
      // Matched by the official name, not a custom title, to find the
      // standard edition rather than an Ultimate one or a DLC pack.
      let Some(url) = with(|state| state.xbox_art(&game, false)).flatten() else {
         return Ok(None);
      };
      url
   };
   let asset = external_asset(&game.id, &url).await;
   Ok(Some(BoxArt { url, asset }))
}

// ---------------------------------------------------------------------------
// Presence rewrite
// ---------------------------------------------------------------------------

/// Discord refuses an activity name over this many characters.
const MAX_ACTIVITY_NAME: usize = 128;
/// The fewest characters Discord takes for a picture's hover text.
const MIN_LARGE_TEXT: usize = 2;

/// `text` trimmed and cut to what Discord takes as an activity name.
fn clip_name(text: &str) -> String {
   text.trim().chars().take(MAX_ACTIVITY_NAME).collect()
}

/// Whether an activity is a game ("Playing", type 0).
fn is_game(item: &Value) -> bool {
   item.get("type").and_then(|t| t.integer()) == Some(0)
}

/// Notes the real games Discord detected in the presence update `d`, for the
/// menu's "Games you played".
fn note_played(d: &str) {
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
fn rewrite(d: &str) -> Option<String> {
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

// ---------------------------------------------------------------------------
// Applying a change
// ---------------------------------------------------------------------------
//
// Discord sends a presence update (which `rewrite` changes) only when
// something in it changes, like the status. So to show a change right away,
// the status is switched in the account's settings for a moment and back:
// Discord answers each switch with an update. While that runs, this client's
// updates keep the status friends saw before (`keep_status`), so here only
// the game changes. The setting is the account's, though: its other signed-in
// devices may show the temporary status for that moment.
//
// Thanks to @viniwalkersp (on Discord) for the idea of switching the status
// for the user instead of asking them to set Idle.

/// The account's `PreloadedUserSettings`.
const SETTINGS_PATH: &str = "/users/@me/settings-proto/1";
/// How long a burst of changes is waited out before they're applied.
const APPLY_PAUSE_MS: u32 = 700;
/// How long Discord gets to send its update after a status switch.
const SWITCH_WAIT_MS: u64 = 4000;
/// The waits before trying a failed switch again: three tries in all.
const RETRY_MS: [u32; 2] = [2000, 5000];
/// The waits before trying the switch back again, unless Discord asks for
/// longer.
const RESTORE_RETRY_MS: [u32; 5] = [1000, 3000, 5000, 10_000, 20_000];
/// The longest wait Discord's rate limit gets before a try is given up.
const MAX_WAIT_MS: u32 = 60_000;
/// The least time between two status switches.
const SWITCH_GAP_MS: u64 = 3000;
/// The most switches one apply makes: changes made while one runs get the
/// next, and failed tries count too.
const MAX_ROUNDS: usize = 6;
/// Added to the wait Discord asks for when it rate limits.
const RATE_MARGIN_MS: u32 = 500;
/// The longest a switch keeps friends seeing the old status, even while the
/// switch back is still being retried.
const HOLD_MAX_MS: u64 = 15_000;
/// Storage key (then `:` and the account's ID) of a switch that may not be
/// switched back yet: `{"chosen": …, "temp": …, "at": …}`. It stays until the
/// account is known to be off the temporary status, so a switch back that
/// failed, or one Discord or the plugin stopped half way, is finished later (by
/// the next switch, or right after the next start).
const PENDING_SWITCH_KEY: &str = "pendingSwitch";
/// How often a waiting apply looks whether the running one has ended.
const BUSY_POLL_MS: u32 = 200;
/// How long recovery waits while Discord has no session to ask with yet
/// (before its own first request).
const NOT_READY_RETRY_MS: u32 = 15_000;
/// How old an unfinished switch's note may get before it's dropped.
const PENDING_MAX_MS: u64 = 10 * 60 * 1000;
/// How often recovery at start tries before leaving it to the next switch.
const RECOVER_TRIES: u32 = 8;
/// The statuses Discord's settings know.
const STATUSES: [&str; 4] = ["online", "idle", "dnd", "invisible"];

/// What a running status switch keeps friends seeing.
struct Hold {
   /// The update whose status, `since` and `afk` go out in place of the
   /// client's.
   d:        String,
   /// The statuses the client may send while the switch runs, until the
   /// user picks one: the chosen, the shown and the temporary one.
   expected: [String; 3],
   /// The statuses the switch wrote (or is writing).
   ours:     Vec<String>,
   /// When the hold lapses (`now()`, ms): [`HOLD_MAX_MS`] after the last
   /// write.
   until:    u64,
}

/// `d` with the status, `since` and `afk` of the update `hold`.
fn keep_status(d: &str, hold: &str) -> Option<String> {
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
fn out_of_date() -> bool {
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

/// Shows the latest changes on the profile, once they stop coming. A switch
/// that fails is tried again after [`RETRY_MS`], or after as long as Discord
/// asks when it rate limits (429); if every try fails, the user is told how
/// to do it by hand, and the next change tries again.
async fn apply_now() {
   let Some(generation) = with(|state| {
      state.apply_gen += 1;
      state.apply_gen
   }) else {
      return;
   };
   sleep(APPLY_PAUSE_MS).await;
   // The newest request waits for a running apply (or recovery) to end,
   // rather than counting on it to catch this change.
   loop {
      let turn = with(|state| {
         if state.apply_gen != generation {
            Some(false)
         } else if state.applying {
            None
         } else {
            state.applying = true;
            state.apply_error = None;
            Some(true)
         }
      });
      match turn {
         Some(Some(true)) => break,
         Some(None) => sleep(BUSY_POLL_MS).await,
         _ => return,
      }
   }
   refresh_page();
   let mut failures = 0;
   let mut ended = false;
   // Changes made while a switch runs are caught by the next round.
   for _ in 0..MAX_ROUNDS {
      if !out_of_date() {
         ended = true;
         break;
      }
      match switch_status().await {
         Switch::Done => failures = 0,
         Switch::Skipped => {
            ended = true;
            break;
         },
         Switch::Stuck { status, failure } => {
            ended = true;
            with(|state| {
               state.announce = false;
               state.apply_error = Some(failure);
            });
            banner(
               "Status not switched back",
               &format!(
                  "Couldn't switch your status back to {}. Please set it again.",
                  status_name(&status)
               ),
               None,
            );
            break;
         },
         Switch::Failed {
            failure,
            retry_after,
         } => {
            write(
               Level::Warn,
               &format!("apply try {} failed: {}", failures + 1, failure.reason),
            );
            let wait = RETRY_MS
               .get(failures)
               .map(|&wait| retry_after.map_or(wait, |asked| wait.max(asked + RATE_MARGIN_MS)))
               .filter(|&wait| wait <= MAX_WAIT_MS);
            let Some(wait) = wait else {
               not_shown(failure);
               ended = true;
               break;
            };
            failures += 1;
            sleep(wait).await;
         },
      }
   }
   // Out of rounds while still out of date, and no newer request waiting
   // to take over.
   if !ended && with(|state| state.apply_gen == generation).unwrap_or(false) && out_of_date() {
      not_shown(Failure {
         code:   "Not shown".to_owned(),
         reason: "Discord didn't show the change after several tries (Not shown)".to_owned(),
      });
   }
   with(|state| state.applying = false);
   announce_applied();
   refresh_page();
}

/// Tells the user a change didn't show, and how to show it by hand.
fn not_shown(failure: Failure) {
   with(|state| {
      state.announce = false;
      state.apply_error = Some(failure);
   });
   banner(
      "Change not shown yet",
      &format!("{MANUAL_APPLY} The next change tries again by itself."),
      None,
   );
}

/// Why a change couldn't be shown: a code short enough for the Status
/// Details row ("HTTP 429", "No network", "No reply"), and a few words for the
/// card's timer line and the log.
#[derive(Clone)]
struct Failure {
   code:   String,
   reason: String,
}

/// A Discord request that failed: its short code (for the Status Details
/// row), what that means (for the card), and how long Discord asked to wait
/// before the next one (429).
struct ApiError {
   code:   String,
   why:    &'static str,
   wait:   Option<u32>,
   /// The request may have reached Discord anyway (no answer, or a server
   /// error).
   unsure: bool,
}

impl ApiError {
   /// From an answer with an error status.
   #[expect(
      clippy::cast_possible_truncation,
      clippy::cast_sign_loss,
      reason = "clamped to 0..=MAX_WAIT_MS first"
   )]
   fn answer(status: u16, body: &str) -> Self {
      let why = match status {
         401 => "not signed in",
         403 => "not allowed",
         404 => "settings not found",
         429 => "rate limited, try again later",
         500.. => "Discord's servers had a problem",
         _ => "Discord refused the request",
      };
      // `retry_after` is in seconds, with a fraction.
      let wait = (status == 429).then(|| {
         let seconds = Value::parse(body)
            .and_then(|body| body.get("retry_after"))
            .and_then(|value| value.number())
            .unwrap_or(5.0);
         (seconds * 1000.0).clamp(0.0, f64::from(MAX_WAIT_MS)).ceil() as u32
      });
      Self {
         code: format!("HTTP {status}"),
         why,
         wait,
         unsure: status >= 500,
      }
   }

   /// From a request that got no answer.
   fn unsent(err: RequestError) -> Self {
      let unsure = matches!(err, RequestError::Network);
      let (code, why) = match err {
         RequestError::NoSessionYet => ("No session", "Discord isn't connected yet"),
         RequestError::BadPath => ("Bad path", "the plugin asked for a wrong address"),
         RequestError::Network => ("No network", "couldn't reach Discord"),
      };
      Self {
         code: code.to_owned(),
         why,
         wait: None,
         unsure,
      }
   }

   /// Settings the plugin can't read.
   fn bad_settings() -> Self {
      Self {
         code:   "Bad settings".to_owned(),
         why:    "couldn't read your settings",
         wait:   None,
         unsure: false,
      }
   }

   /// While doing `what`, like "switching status".
   fn failure(&self, what: &str) -> Failure {
      Failure {
         code:   self.code.clone(),
         reason: format!("{what}: {} ({})", self.why, self.code),
      }
   }
}

/// How a status switch went.
enum Switch {
   Done,
   /// Nothing to do: the user is invisible (nobody sees their activities,
   /// and going visible sends an update anyway).
   Skipped,
   /// Worth trying again, after `retry_after` ms if Discord asked for a wait.
   Failed {
      failure:     Failure,
      retry_after: Option<u32>,
   },
   /// The status couldn't be switched back to `status`.
   Stuck {
      status:  String,
      failure: Failure,
   },
}

impl Switch {
   /// A try that failed while doing `what`, like "switching status".
   fn failed(err: &ApiError, what: &str) -> Self {
      Self::Failed {
         failure:     err.failure(what),
         retry_after: err.wait,
      }
   }
}

/// How often a switch looks whether Discord has sent its update.
const FRAME_POLL_MS: u32 = 100;

/// Waits until the client has sent more than `seen` presence updates.
async fn update_after(seen: u64) -> bool {
   let start = now();
   while now().saturating_sub(start) < SWITCH_WAIT_MS {
      if with(|state| state.frames > seen).unwrap_or(true) {
         return true;
      }
      sleep(FRAME_POLL_MS).await;
   }
   false
}

/// Switches the status for a moment and back, so Discord sends a fresh
/// presence update. Switches are kept [`SWITCH_GAP_MS`] apart, so a burst
/// of changes doesn't run into Discord's rate limit. A switch an earlier one
/// left unfinished is finished first.
async fn switch_status() -> Switch {
   let since = now().saturating_sub(with(|state| state.last_switch).unwrap_or(0));
   if let Some(left) = SWITCH_GAP_MS
      .checked_sub(since)
      .and_then(|left| u32::try_from(left).ok())
   {
      sleep(left).await;
   }
   let seen = with(|state| state.frames).unwrap_or(0);
   match settle_pending().await {
      Err(err) => return Switch::failed(&err, "switching back"),
      // Putting the status back made Discord send a fresh update with the
      // game: that's this round's switch.
      Ok(true) => {
         update_after(seen).await;
         with(|state| state.last_switch = now());
         return Switch::Done;
      },
      Ok(false) => {},
   }
   let chosen = match chosen_status().await {
      Ok(status) => status,
      Err(err) => return Switch::failed(&err, "reading your status"),
   };
   if chosen == "invisible" {
      return Switch::Skipped;
   }
   let Some((mut hold, seen)) = with(|state| (state.client_d.clone(), state.frames)) else {
      return Switch::Skipped;
   };
   if hold.is_empty() {
      hold = format!(r#"{{"status":{},"since":0,"afk":false}}"#, quote(&chosen));
   }
   let shown = Value::parse(&hold)
      .and_then(|d| d.get("status"))
      .and_then(|status| status.text())
      .unwrap_or_else(|| chosen.clone());
   // A status that differs from both the chosen and the shown one (they
   // differ when Discord set Idle because the user is away).
   let Some(temp) = ["idle", "dnd", "online"]
      .into_iter()
      .find(|status| *status != chosen && *status != shown)
   else {
      return Switch::Skipped;
   };

   with(|state| {
      state.hold = Some(Hold {
         d:        hold,
         expected: [chosen.clone(), shown, temp.to_owned()],
         ours:     vec![temp.to_owned()],
         until:    now() + HOLD_MAX_MS,
      });
      state.picked = None;
   });
   save_pending(&chosen, temp);
   let switched = set_status(temp).await;
   with(|state| state.writing(temp));
   let (answered, unsure) = match switched {
      Ok(()) => (update_after(seen).await, false),
      // The answer got lost, so the switch may have gone through: give it
      // time to show, then look.
      Err(err) if err.unsure => {
         update_after(seen).await;
         (false, true)
      },
      Err(err) => {
         end_switch(true);
         return Switch::failed(&err, "switching status");
      },
   };
   let restored = put_back(&chosen, temp, unsure).await;
   // A switch back that failed stays pending, to be finished later.
   end_switch(restored.is_ok());

   match restored {
      Err((status, err)) => {
         let failure = err.failure("switching back");
         write(Level::Warn, &failure.reason);
         return Switch::Stuck { status, failure };
      },
      Ok(None) => {
         // The user's own status change sent an update with the game too.
         write(
            Level::Info,
            "status changed during the switch; left as it is",
         );
         return Switch::Done;
      },
      Ok(Some(_)) => {},
   }
   if !answered {
      return Switch::Failed {
         failure:     Failure {
            code:   "No reply".to_owned(),
            reason: "switching status: Discord sent no update (No reply)".to_owned(),
         },
         retry_after: None,
      };
   }
   write(
      Level::Info,
      &format!("applied ({chosen} → {temp} → {chosen})"),
   );
   Switch::Done
}

/// Ends a switch: friends see the client's own status again. `settled`: the
/// account is known to be off the temporary status, so nothing is left to
/// put back.
fn end_switch(settled: bool) {
   with(|state| {
      state.hold = None;
      state.last_switch = now();
   });
   if settled {
      storage::delete(&pending_key());
   }
}

/// Storage key of the signed-in account's unfinished switch.
fn pending_key() -> String {
   current_user().map_or_else(
      || PENDING_SWITCH_KEY.to_owned(),
      |id| format!("{PENDING_SWITCH_KEY}:{id}"),
   )
}

/// Notes that the account may be on `temp` and should go back to `chosen`.
fn save_pending(chosen: &str, temp: &str) {
   save(
      &pending_key(),
      &format!(
         r#"{{"chosen":{},"temp":{},"at":{}}}"#,
         quote(chosen),
         quote(temp),
         now()
      ),
   );
}

/// Finishes a switch of this account that wasn't switched back: if the
/// account still has the temporary status, the one to go back to is set
/// (`Ok(true)`). A note older than [`PENDING_MAX_MS`] is dropped, as the
/// user may have picked that status themselves since.
async fn settle_pending() -> Result<bool, ApiError> {
   let key = pending_key();
   let Some(pending) = read(&key) else {
      return Ok(false);
   };
   let (chosen, temp) = (field(&pending, "chosen"), field(&pending, "temp"));
   let at = pending.get("at").and_then(|at| at.unsigned()).unwrap_or(0);
   let fresh = now().saturating_sub(at) < PENDING_MAX_MS;
   let wrote = fresh && STATUSES.contains(&chosen.as_str()) && chosen_status().await? == temp;
   if wrote {
      set_status(&chosen).await?;
      write(
         Level::Info,
         &format!("put the status back to {chosen} after an unfinished switch"),
      );
   }
   storage::delete(&key);
   Ok(wrote)
}

/// Switches back after a switch to `temp` (see [`switch_back`]), then waits
/// for the update that brings. A status the user picks during that wait is
/// looked at too.
async fn put_back(
   chosen: &str,
   temp: &str,
   check: bool,
) -> Result<Option<String>, (String, ApiError)> {
   let mut check = check;
   loop {
      let seen = with(|state| state.frames).unwrap_or(0);
      let restored = switch_back(chosen, temp, check).await;
      if matches!(restored, Ok(Some(_))) {
         update_after(seen).await;
      }
      let picked = with(|state| state.picked.clone()).flatten();
      if let (Ok(Some(set)), Some(pick)) = (&restored, &picked)
         && set != pick
      {
         check = true;
         continue;
      }
      return restored;
   }
}

/// Puts the status back to `chosen` after a switch to `temp`; `Ok` with the
/// status the account was left on, or `Ok(None)` when the user changed it
/// themselves and it was left alone. A status the user picks meanwhile
/// wins. One picked in this Discord shows in its updates (`picked`): then
/// `chosen` isn't written any more, and a status the plugin wrote is
/// replaced with the pick, in case it landed after the pick. One picked on
/// another device is caught by reading the status before each retry; `check`
/// reads it before the first try too (the first try normally follows the
/// read before the switch by a few seconds). Retries wait
/// [`RESTORE_RETRY_MS`], or as long as Discord asks when it rate limits;
/// when they run out, the error comes with the status that was meant to be
/// set.
///
/// The settings carry no sign of who set a status, so a pick that equals a
/// status the plugin wrote (the temporary one, or `chosen` once the switch
/// back went out) can't be told apart from it.
async fn switch_back(
   chosen: &str,
   temp: &str,
   check: bool,
) -> Result<Option<String>, (String, ApiError)> {
   let mut waits = RESTORE_RETRY_MS.into_iter();
   let mut check = check;
   let mut noted = chosen.to_owned();
   loop {
      let pick = with(|state| state.picked.clone()).flatten();
      let target = pick.clone().unwrap_or_else(|| chosen.to_owned());
      if target != noted {
         save_pending(&target, temp);
         noted.clone_from(&target);
      }
      let err = 'attempt: {
         if check || pick.is_some() {
            match chosen_status().await {
               Ok(now) if now == target => return Ok(Some(target)),
               Ok(now) => {
                  let ours = with(|state| {
                     state
                        .hold
                        .as_ref()
                        .is_some_and(|hold| hold.ours.contains(&now))
                  })
                  .unwrap_or(false);
                  // Changed on another device, or by the user after a pick.
                  if now != temp && !ours {
                     return Ok(None);
                  }
               },
               Err(err) => break 'attempt err,
            }
         }
         with(|state| state.writing(&target));
         let written = set_status(&target).await;
         with(|state| state.writing(&target));
         match written {
            Ok(()) => return Ok(Some(target)),
            Err(err) => err,
         }
      };
      let Some(wait) = waits.next() else {
         return Err((target, err));
      };
      sleep(err.wait.map_or(wait, |asked| asked + RATE_MARGIN_MS)).await;
      check = true;
   }
}

/// Right after start: finishes a switch that Discord or the plugin stopped
/// half way, taking turns with applies. Waits while Discord has no session
/// (or account) yet; after [`RECOVER_TRIES`], the next switch finishes it.
async fn recover_switch() {
   for _ in 0..RECOVER_TRIES {
      if current_user().is_none() {
         sleep(NOT_READY_RETRY_MS).await;
         continue;
      }
      if read(&pending_key()).is_none() {
         return;
      }
      loop {
         match with(|state| !std::mem::replace(&mut state.applying, true)) {
            Some(true) => break,
            Some(false) => sleep(BUSY_POLL_MS).await,
            None => return,
         }
      }
      let settled = settle_pending().await;
      with(|state| state.applying = false);
      let wait = match settled {
         Ok(_) => return,
         Err(err) => {
            write(
               Level::Warn,
               &err.failure("finishing an unfinished switch").reason,
            );
            err.wait
               .map_or(NOT_READY_RETRY_MS, |asked| asked + RATE_MARGIN_MS)
         },
      };
      sleep(wait).await;
   }
}

fn status_name(status: &str) -> &str {
   match status {
      "online" => "Online",
      "idle" => "Idle",
      "dnd" => "Do Not Disturb",
      other => other,
   }
}

/// The status picked in Discord (online, idle, dnd or invisible).
async fn chosen_status() -> Result<String, ApiError> {
   let response = api_get(SETTINGS_PATH.to_owned())
      .await
      .map_err(ApiError::unsent)?;
   if response.status >= 400 {
      return Err(ApiError::answer(response.status, &response.body));
   }
   let proto = Value::parse(&response.body)
      .and_then(|body| body.get("settings"))
      .and_then(|settings| settings.text())
      .and_then(|text| from_base64(&text))
      .ok_or_else(ApiError::bad_settings)?;
   // status (11) → status (1) → value (1); left out, it's online. Settings
   // that can't be read are an error, not online: the switch back would
   // otherwise set an Idle or Do Not Disturb user to Online.
   let text = proto_path(&proto, &[11, 1, 1]).map_err(|BadProto| ApiError::bad_settings())?;
   let status = match text {
      None | Some(b"") => "online",
      Some(text) => std::str::from_utf8(text).map_err(|_| ApiError::bad_settings())?,
   };
   if STATUSES.contains(&status) {
      Ok(status.to_owned())
   } else {
      Err(ApiError::bad_settings())
   }
}

/// Sets the status in the account's settings, which every Discord the
/// account is signed in to follows.
async fn set_status(status: &str) -> Result<(), ApiError> {
   // A length-delimited field: key, length as a varint, bytes.
   let wrap = |number: u8, inner: &[u8]| {
      let mut out = vec![(number << 3) | 2];
      let mut len = inner.len();
      while len >= 0x80 {
         out.push(u8::try_from(len & 0x7F).unwrap_or(0) | 0x80);
         len >>= 7;
      }
      out.push(u8::try_from(len).unwrap_or(0));
      out.extend_from_slice(inner);
      out
   };
   let proto = wrap(11, &wrap(1, &wrap(1, status.as_bytes())));
   let response = api_send(ApiWrite {
      method: WriteMethod::Patch,
      path:   SETTINGS_PATH.to_owned(),
      body:   Some(format!(r#"{{"settings":{}}}"#, quote(&to_base64(&proto)))),
   })
   .await
   .map_err(ApiError::unsent)?;
   if response.status >= 400 {
      return Err(ApiError::answer(response.status, &response.body));
   }
   Ok(())
}

/// Protobuf the plugin can't read: cut short, or with a wire type Discord's
/// settings don't use (groups).
struct BadProto;

/// The last length-delimited field `number` of protobuf `proto`, if it has
/// one. Mirrors the SDK's private reader behind `UserSettings`, which doesn't
/// expose the status yet.
fn proto_bytes(mut proto: &[u8], number: u64) -> Result<Option<&[u8]>, BadProto> {
   fn varint(proto: &mut &[u8]) -> Result<u64, BadProto> {
      let mut value = 0u64;
      for shift in (0..64).step_by(7) {
         let (&byte, rest) = proto.split_first().ok_or(BadProto)?;
         *proto = rest;
         value |= u64::from(byte & 0x7F) << shift;
         if byte < 0x80 {
            return Ok(value);
         }
      }
      Err(BadProto)
   }
   let mut found = None;
   while !proto.is_empty() {
      let key = varint(&mut proto)?;
      match key & 7 {
         0 => {
            varint(&mut proto)?;
         },
         1 => proto = proto.get(8..).ok_or(BadProto)?,
         5 => proto = proto.get(4..).ok_or(BadProto)?,
         2 => {
            let len = usize::try_from(varint(&mut proto)?).map_err(|_| BadProto)?;
            let (bytes, rest) = proto.split_at_checked(len).ok_or(BadProto)?;
            proto = rest;
            if key >> 3 == number {
               found = Some(bytes);
            }
         },
         _ => return Err(BadProto),
      }
   }
   Ok(found)
}

/// The field at `path` (field numbers, outermost first) of protobuf `proto`,
/// each an embedded message of the one before.
fn proto_path<'a>(proto: &'a [u8], path: &[u64]) -> Result<Option<&'a [u8]>, BadProto> {
   let mut at = Some(proto);
   for &number in path {
      match at {
         Some(inner) => at = proto_bytes(inner, number)?,
         None => break,
      }
   }
   Ok(at)
}

const BASE64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

fn to_base64(bytes: &[u8]) -> String {
   let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
   for chunk in bytes.chunks(3) {
      let n = chunk
         .iter()
         .enumerate()
         .fold(0u32, |n, (at, &byte)| n | u32::from(byte) << (16 - 8 * at));
      for at in 0..4 {
         out.push(if at <= chunk.len() {
            char::from(BASE64[(n >> (18 - 6 * at)) as usize & 63])
         } else {
            '='
         });
      }
   }
   out
}

fn from_base64(text: &str) -> Option<Vec<u8>> {
   let mut out = Vec::with_capacity(text.len() / 4 * 3);
   let (mut n, mut bits) = (0u32, 0u32);
   for byte in text
      .bytes()
      .filter(|byte| !byte.is_ascii_whitespace() && *byte != b'=')
   {
      let digit = BASE64.iter().position(|&c| c == byte)?;
      n = (n << 6) | u32::try_from(digit).ok()?;
      bits += 6;
      if bits >= 8 {
         bits -= 8;
         out.push(u8::try_from((n >> bits) & 0xFF).ok()?);
      }
   }
   Some(out)
}

// ---------------------------------------------------------------------------
// Building blocks
// ---------------------------------------------------------------------------

fn node(tag: u32, component: &Component) -> Result<Node, String> {
   Node::create(tag, component).map_err(|err| err.name().to_owned())
}

/// A column whose items are lined up by `align` across it.
fn aligned_column(gap: Space, align: Align) -> Result<Node, String> {
   node(
      STATIC,
      &Component::Column(Stack {
         gap,
         align,
         wrap: false,
      }),
   )
}

fn column(gap: Space) -> Result<Node, String> {
   aligned_column(gap, Align::Stretch)
}

/// A row, its items centred on its middle line.
fn row(gap: Space) -> Result<Node, String> {
   node(
      STATIC,
      &Component::Row(Stack {
         gap,
         align: Align::Center,
         wrap: false,
      }),
   )
}

/// An invisible box that holds a width or height open.
fn spacer(width: u32, height: u32) -> Result<Node, String> {
   picture(String::new(), width, height)
}

fn colored(value: &str, style: TextStyle, color: Option<u32>) -> Result<Node, String> {
   node(
      STATIC,
      &Component::Text(Text {
         value: value.to_owned(),
         style,
         color,
      }),
   )
}

fn text(value: &str, style: TextStyle) -> Result<Node, String> {
   colored(value, style, None)
}

/// How a frame's line is drawn. Sunbird draws every icon in its muted grey,
/// so a line can only be fainter or stronger, not another colour.
#[derive(Clone, Copy)]
enum Paint {
   /// The recents divider's faint grey.
   Faint,
   /// The grey at full strength, bolder: the selected platform's square.
   Strong,
}

/// How big a frame piece is drawn, in pixels: the size Sunbird gives icons.
const PIECE_PX: u32 = 20;

/// A frame piece: an SVG in a 24-unit box (drawn [`PIECE_PX`] wide), its line
/// through the middle of the box, so pieces meet seamlessly side by side
/// (icons stack without gaps).
#[derive(Clone, Copy)]
enum Piece {
   Across,
   Down,
   /// A side line on the piece's left edge instead of its middle, so a
   /// frame's left side can sit on the page's margin.
   DownFlush,
   /// ┬ and ┴: where a divider meets the top and bottom edges.
   TeeDown,
   TeeUp,
   /// A quarter circle joining the middles of two edges, as an SVG arc.
   Corner(&'static str),
}

fn piece_svg(piece: Piece, paint: Paint) -> String {
   let (opacity, width) = match paint {
      Paint::Faint => ("0.28", 1.2_f32),
      Paint::Strong => ("1", 2.0),
   };
   let fill = format!(r#"fill="currentColor" fill-opacity="{opacity}""#);
   let from = 12.0 - width / 2.0;
   let shape = match piece {
      Piece::Across => format!(r#"<rect x="0" y="{from}" width="24" height="{width}" {fill}/>"#),
      Piece::Down => format!(r#"<rect x="{from}" y="0" width="{width}" height="24" {fill}/>"#),
      Piece::DownFlush => format!(r#"<rect x="0" y="0" width="{width}" height="24" {fill}/>"#),
      // One path each, so the crossing isn't painted twice (darker).
      Piece::TeeDown => {
         let to = from + width;
         format!(r#"<path d="M0 {from}H24V{to}H{to}V24H{from}V{to}H0z" {fill}/>"#)
      },
      Piece::TeeUp => {
         let to = from + width;
         format!(r#"<path d="M0 {from}H{from}V0H{to}V{from}H24V{to}H0z" {fill}/>"#)
      },
      Piece::Corner(arc) => {
         let stroke =
            format!(r#"stroke="currentColor" stroke-width="{width}" stroke-opacity="{opacity}""#);
         format!(r#"<path d="{arc}" fill="none" {stroke}/>"#)
      },
   };
   format!("{PIECE_OPEN}{shape}</svg>")
}

/// The start of a frame piece's SVG.
const PIECE_OPEN: &str = concat!(
   r#"<svg xmlns="http://www.w3.org/2000/svg" "#,
   r#"width="24" height="24" viewBox="0 0 24 24">"#
);

fn frame_piece(piece: Piece, paint: Paint) -> Result<Node, String> {
   node(STATIC, &Component::Icon(Icon::Svg(piece_svg(piece, paint))))
}

const TOP_LEFT: Piece = Piece::Corner("M12 24A12 12 0 0 1 24 12");
const TOP_RIGHT: Piece = Piece::Corner("M0 12A12 12 0 0 1 12 24");
const BOTTOM_LEFT: Piece = Piece::Corner("M24 12A12 12 0 0 1 12 0");
const BOTTOM_RIGHT: Piece = Piece::Corner("M12 0A12 12 0 0 1 0 12");
/// The left corners for a side on the piece's left edge ([`Piece::DownFlush`]):
/// the same rounding, then a straight run to meet the middle of the edge.
const TOP_LEFT_FLUSH: Piece = Piece::Corner("M0.6 24A12 12 0 0 1 12.6 12H24");
const BOTTOM_LEFT_FLUSH: Piece = Piece::Corner("M0.6 0A12 12 0 0 0 12.6 12H24");

/// A frame's top or bottom: a corner, `across` straight pieces, a corner.
fn frame_edge(left: Piece, across: u32, right: Piece, paint: Paint) -> Result<Node, String> {
   let line = row(Space::None)?;
   line.insert(&frame_piece(left, paint)?, None);
   for _ in 0..across {
      line.insert(&frame_piece(Piece::Across, paint)?, None);
   }
   line.insert(&frame_piece(right, paint)?, None);
   Ok(line)
}

/// A gapless vertical line about `height` pixels tall.
fn rule(height: u32, paint: Paint) -> Result<Node, String> {
   rule_of(Piece::Down, height, paint)
}

fn rule_of(piece: Piece, height: u32, paint: Paint) -> Result<Node, String> {
   let rule = column(Space::None)?;
   for _ in 0..(height / PIECE_PX).max(2) {
      rule.insert(&frame_piece(piece, paint)?, None);
   }
   Ok(rule)
}

/// `content` inside a rounded box `wide` x `tall` pieces ([`PIECE_PX`]
/// each), `wide` counting both corners. The box is a column inside a row, so
/// it takes the edges' width.
fn framed(
   content: &Node,
   wide: u32,
   tall: u32,
   align: Align,
   paint: Paint,
) -> Result<Node, String> {
   debug_assert!(wide >= 2, "a frame is at least its two corners wide");
   let across = wide.saturating_sub(2);
   let frame = column(Space::None)?;
   frame.insert(&frame_edge(TOP_LEFT, across, TOP_RIGHT, paint)?, None);
   let middle = row(Space::None)?;
   middle.insert(&rule(tall * PIECE_PX, paint)?, None);
   let inner = aligned_column(Space::None, align)?;
   // Exactly as wide as the edges between the corners, so the right side
   // lands under the right corner (the row doesn't stretch what's between
   // its sides).
   inner.insert(&spacer(across * PIECE_PX, 1)?, None);
   inner.insert(content, None);
   middle.insert(&inner, None);
   middle.insert(&rule(tall * PIECE_PX, paint)?, None);
   frame.insert(&middle, None);
   frame.insert(&frame_edge(BOTTOM_LEFT, across, BOTTOM_RIGHT, paint)?, None);
   let fit = row(Space::None)?;
   fit.insert(&frame, None);
   let place = aligned_column(Space::None, align)?;
   place.insert(&fit, None);
   Ok(place)
}

/// The two panes of the top frame, in pieces: with the corners and the
/// divider, 46 pieces, about the sections' width.
const LIVE_PANE: u32 = 27;
const STATUS_PANE: u32 = 16;
/// The "PREVIEW" pill beside "Live Activity": Discord's neutral grey.
const PREVIEW_PILL: u32 = 0x4E_50_58;

/// One rounded frame split into panes side by side, each `(content, width
/// in pieces)`, with a divider between them that meets the top and bottom
/// edges in ┬ and ┴. The sides are `tall` pieces high. Its left side sits on
/// the frame's left edge (so on the page's margin); its right side, in the
/// middle of the last piece, lands on the right margin when the frame is 10px
/// wider than the page.
fn framed_split(panes: &[(Node, u32)], tall: u32, paint: Paint) -> Result<Node, String> {
   let edge = |left: Piece, tee: Piece, right: Piece| -> Result<Node, String> {
      let line = row(Space::None)?;
      line.insert(&frame_piece(left, paint)?, None);
      for (at, (_, width)) in panes.iter().enumerate() {
         if at > 0 {
            line.insert(&frame_piece(tee, paint)?, None);
         }
         for _ in 0..*width {
            line.insert(&frame_piece(Piece::Across, paint)?, None);
         }
      }
      line.insert(&frame_piece(right, paint)?, None);
      Ok(line)
   };
   let frame = column(Space::None)?;
   frame.insert(&edge(TOP_LEFT_FLUSH, Piece::TeeDown, TOP_RIGHT)?, None);
   let middle = row(Space::None)?;
   middle.insert(&rule_of(Piece::DownFlush, tall * PIECE_PX, paint)?, None);
   for (content, width) in panes {
      let inner = aligned_column(Space::None, Align::Start)?;
      // Exactly as wide as the pane, so the next line lands under its ┬
      // (the row doesn't stretch what's between its lines).
      inner.insert(&spacer(width * PIECE_PX, 1)?, None);
      inner.insert(content, None);
      middle.insert(&inner, None);
      middle.insert(&rule(tall * PIECE_PX, paint)?, None);
   }
   frame.insert(&middle, None);
   frame.insert(&edge(BOTTOM_LEFT_FLUSH, Piece::TeeUp, BOTTOM_RIGHT)?, None);
   let fit = row(Space::None)?;
   fit.insert(&frame, None);
   let place = aligned_column(Space::None, Align::Start)?;
   place.insert(&fit, None);
   Ok(place)
}

/// The gap between search results, both across and between rows.
const RESULT_GAP: Space = Space::Xl;
/// [`RESULT_GAP`] in pixels.
const RESULT_GAP_PX: u32 = 24;
/// The search box's width in frame pieces: the same 46 as the top frame.
const RESULTS_PANE: u32 = 44;

/// About how many rows the results wrap to. Each is its art, then its name
/// as a button (text plus 16px padding each side). Discord's button font
/// averages about 5.1px a character; 5.8 leaves a little room so a guess
/// errs towards a taller box.
///
/// The box's content is as wide as it wants (it sits in a row), so a
/// wrapping stack would never wrap: the results are split into rows here.
/// Returns how many results go on each row.
#[expect(
   clippy::cast_precision_loss,
   reason = "pixel and character counts, far under f32's range"
)]
fn result_rows(names: &[String]) -> Vec<usize> {
   // The pane, less a 40px margin, so a guess errs towards more rows.
   let room = (RESULTS_PANE * PIECE_PX - 40) as f32;
   let gap = RESULT_GAP_PX as f32;
   let mut rows = vec![];
   let (mut count, mut used) = (0, 0.0);
   for name in names {
      #[expect(
         clippy::suboptimal_flops,
         reason = "a rough estimate; mul_add is a libm call on wasm"
      )]
      let width = PREDICTION_ART as f32 + 4.0 + 32.0 + 5.8 * name.chars().count() as f32;
      if count > 0 && used + gap + width > room {
         rows.push(count);
         (count, used) = (0, 0.0);
      }
      used += if count > 0 { gap + width } else { width };
      count += 1;
   }
   if count > 0 {
      rows.push(count);
   }
   rows
}

/// The longest a result's name gets before it's cut short with "…", so one
/// result always fits on a row.
const RESULT_NAME_MAX: usize = 60;

fn result_name(name: &str) -> String {
   if name.chars().count() <= RESULT_NAME_MAX {
      return name.to_owned();
   }
   let cut: String = name.chars().take(RESULT_NAME_MAX - 1).collect();
   format!("{}…", cut.trim_end())
}

/// `content` in a rounded box as wide as the page, like a search bar's
/// dropdown: `rows` rows of results under a label, or one line if `rows` is 0.
fn results_box(content: &Node, rows: u32) -> Result<Node, String> {
   // At most one row per result, which also keeps the sum below small.
   let rows = rows.min(u32::try_from(PREDICTED).unwrap_or(u32::MAX));
   // A line of text alone; else the label line and its gap, then the rows
   // and the gaps between them.
   let height = if rows == 0 {
      19
   } else {
      25 + rows * PREDICTION_ART + (rows - 1) * RESULT_GAP_PX
   };
   // Plus the padding above and below.
   let tall = (height + 12).div_ceil(PIECE_PX).max(2);
   let padded = column(Space::None)?;
   padded.insert(&spacer(0, 6)?, None);
   padded.insert(content, None);
   framed_split(
      &[(pane(&padded, LIVE_X - PIECE_PX)?, RESULTS_PANE)],
      tall,
      Paint::Faint,
   )
}

/// Puts `fresh` in `parent` in place of the child kept in `slot`.
fn swap_child(parent: &Node, slot: &mut Option<Node>, fresh: Node) {
   if let Some(old) = slot.take() {
      parent.remove(&old);
   }
   parent.insert(&fresh, None);
   *slot = Some(fresh);
}

/// `content` in a start-aligned column, so a row in it keeps its natural
/// width. (A stretched row makes a column inside it take 100% of the row,
/// which shoves its other items about.)
fn unstretched(content: &Node) -> Result<Node, String> {
   let holder = aligned_column(Space::None, Align::Start)?;
   holder.insert(content, None);
   Ok(holder)
}

/// Where the live pane's content starts, from the frame's left edge: 26px in
/// from the line on its left, which is on the frame's edge, so 6px past its
/// 20px side piece. The status pane's content is [`STATUS_X`] past the
/// divider's piece, which the line runs through the middle of: 26px too.
const LIVE_X: u32 = 26;
const STATUS_X: u32 = 16;
/// How tall the top frame's sides are, in pieces.
const TOP_FRAME_TALL: u32 = 7;

/// A pane of the top frame: its content, `pad` past the piece on its left.
fn pane(content: &Node, pad: u32) -> Result<Node, String> {
   let padded = row(Space::None)?;
   padded.insert(&spacer(pad, 0)?, None);
   padded.insert(content, None);
   Ok(padded)
}

/// How wide the status labels' column is (icon, gap, "Status Priority").
const STATUS_LABEL_W: u32 = 132;

/// Which row of Status Details a [`StatusLine`] is.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Detail {
   Status,
   Source,
   Platform,
   Title,
   Art,
   Priority,
}

/// One row of Status Details: icon, label, value and the value's colour, if
/// any.
struct StatusLine {
   detail: Detail,
   icon:   Icon,
   label:  &'static str,
   value:  String,
   color:  Option<u32>,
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
fn status_lines(state: &State) -> Vec<StatusLine> {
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
      StatusLine::new(
         Detail::Title,
         icon(PEN),
         "Title",
         if title.is_empty() {
            "Official name".to_owned()
         } else {
            format!("“{title}”")
         },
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
      cells.insert(&name_cell, None);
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
      line.insert(&cell, None);
   }
   Ok(line)
}

fn glyph(path: &str) -> Result<Node, String> {
   node(STATIC, &Component::Icon(icon(path)))
}

/// A button. Sunbird's menu pages draw only a button's label; its icon shows
/// on the account bar button (`ButtonStyle::Icon`). The menu's field buttons
/// still carry a fitting icon, for a host that draws it.
fn button_component(
   label: &str,
   path: Option<&str>,
   style: ButtonStyle,
   active: bool,
) -> Component {
   Component::Button(Button {
      label: label.to_owned(),
      icon: path.map(icon),
      style,
      active,
      disabled: false,
   })
}

fn button(tag: u32, label: &str, path: &str, style: ButtonStyle) -> Result<Node, String> {
   node(tag, &button_component(label, Some(path), style, false))
}

fn input(tag: u32, initial: &str, placeholder: &str, style: InputStyle) -> Result<Node, String> {
   node(
      tag,
      &Component::Input(Input {
         initial: initial.to_owned(),
         placeholder: placeholder.to_owned(),
         style,
         multiline: false,
      }),
   )
}

fn toggle(tag: u32, label: &str, on: bool) -> Result<Node, String> {
   node(
      tag,
      &Component::Toggle(Toggle {
         label: label.to_owned(),
         on,
      }),
   )
}

fn picture(url: String, width: u32, height: u32) -> Result<Node, String> {
   node(STATIC, &Component::Image(Image { url, width, height }))
}

/// A section: an uppercase label over its rows, like Discord's settings.
fn section(label: &str) -> Result<Node, String> {
   let block = column(Space::Sm)?;
   block.insert(&text(label, TextStyle::Label)?, None);
   Ok(block)
}

/// A text box with its button on the right.
fn field_row(input_node: &Node, button: &Node) -> Result<Node, String> {
   let line = row(Space::Sm)?;
   line.insert(input_node, None);
   line.insert(button, None);
   Ok(line)
}

/// A switch with a muted line under it: the block and its switch. Sunbird
/// doesn't flip a switch on its own (only checkboxes), so the switch is kept
/// and redrawn with the new value.
fn switch_block(tag: u32, label: &str, on: bool, note: &str) -> Result<(Node, Node), String> {
   let block = column(Space::Xs)?;
   let switch = toggle(tag, label, on)?;
   block.insert(&switch, None);
   block.insert(&text(note, TextStyle::Muted)?, None);
   Ok((block, switch))
}

const ENABLED_LABEL: &str = "Show my custom game";
const REAL_GAMES_LABEL: &str = "Let real games take over";

/// Discord's coloured badge, or plain text on a build without one.
fn badge(label: &str, color: u32) -> Result<Node, String> {
   Node::create_badge(STATIC, &Badge {
      text:  label.to_owned(),
      color: Some(color),
   })
   .or_else(|_| text(label, TextStyle::Body))
}

// ---------------------------------------------------------------------------
// Settings: the switch, and the way into the menu
// ---------------------------------------------------------------------------

fn define_settings(config: &Config) {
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
struct CardView {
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
   fn of(state: &State) -> Self {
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
   const fn time_color(&self) -> u32 {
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
   fn time(&self) -> String {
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
      body.insert(&info, None);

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
   titles.insert(&first, None);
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
/// short line each (a long one runs off the page).
fn support_lines() -> Result<Node, String> {
   let lines = column(Space::Xs)?;
   let tested = format!("Tested on Sunbird v0.8.2 and Discord {TESTED_DISCORD}.");
   for (path, note) in [(MONITOR, WORKS_ON), (INFO, tested.as_str())] {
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
   block.insert(&activity_art_row(menu.box_art)?, None);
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
fn open(generation: u64) -> Result<(), String> {
   let menu = with(|state| MenuSnapshot::of(state)).ok_or("not started")?;

   let root = node(
      ROOT,
      &Component::Column(Stack {
         gap:   Space::Lg,
         align: Align::Stretch,
         wrap:  false,
      }),
   )?;

   let top = now_playing(&menu)?;
   root.insert(&top.block, None);
   root.insert(&node(STATIC, &Component::Divider)?, None);

   let (game, predictions, recents) = game_section(menu.grid, menu.posters)?;
   root.insert(&game, None);
   root.insert(&manual_section(&menu.manual)?, None);
   root.insert(&node(STATIC, &Component::Divider)?, None);

   // Display: the badge, the title, real games
   let display = section("PLATFORM BADGE")?;
   // The grid is rebuilt on refresh, so the outline follows the pick.
   let platform_area = column(Space::None)?;
   let grid = platform_grid(&menu.platform)?;
   platform_area.insert(&grid, None);
   display.insert(&platform_area, None);
   root.insert(&display, None);
   root.insert(&title_section(&menu.title)?, None);
   let (block, real_switch) = switch_block(
      REAL_GAMES,
      REAL_GAMES_LABEL,
      menu.real_first,
      "When Discord detects a game you're actually playing, show that instead.",
   )?;
   root.insert(&block, None);
   root.insert(&node(STATIC, &Component::Divider)?, None);

   // About, then where it works at the very foot
   root.insert(&about_section()?, None);
   root.insert(&node(STATIC, &Component::Divider)?, None);
   root.insert(&support_lines()?, None);

   let mounted = open_page(PAGE_TITLE, &root).map_err(|err| err.name().to_owned())?;
   with(|state| {
      state.page = Some(Page {
         _mounted: mounted,
         _root: root,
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
      });
   });
   refresh_page();
   Ok(())
}

/// Redraws the card, the platform buttons and the recents.
fn refresh_page() {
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
      let posters = |games: &[Game]| {
         games
            .iter()
            .map(|game| (game.clone(), state.poster(game)))
            .collect::<Vec<_>>()
      };
      let (recent, played) = (posters(&recent), posters(&played));
      let grid = state.grid;
      let Some(page) = state.page.as_mut() else {
         return;
      };

      // Built before the old parts go, so a failure leaves the card as it was.
      match view.parts() {
         Ok((parts, timer)) => {
            for old in page.parts.drain(..) {
               page.card.remove(&old);
            }
            for part in &parts {
               page.card.insert(part, None);
            }
            page.parts = parts;
            page.timer = timer;
         },
         Err(err) => write(Level::Warn, &format!("card: {err}")),
      }

      for (switch, label, on) in [
         (&page.enabled_switch, ENABLED_LABEL, enabled),
         (&page.real_switch, REAL_GAMES_LABEL, real_first),
      ] {
         let toggle = Component::Toggle(Toggle {
            label: label.to_owned(),
            on,
         });
         if let Err(err) = switch.update(&toggle) {
            write(Level::Warn, &format!("{label}: {}", err.name()));
         }
      }

      if let Ok(fresh) = status_grid(&lines) {
         swap_child(&page.status, &mut page.status_grid, fresh);
      }
      if let Ok(fresh) = platform_grid(&platform) {
         swap_child(&page.platform_area, &mut page.platform_grid, fresh);
      }

      for old in page.recent.drain(..) {
         page.recents.remove(&old);
      }
      page.drawn_recent = recent.iter().map(|(game, _)| game.id.clone()).collect();
      page.drawn_played = played.iter().map(|(game, _)| game.id.clone()).collect();
      if (!recent.is_empty() || !played.is_empty())
         && let Ok(label) = text("RECENTS", TextStyle::Label)
      {
         page.recents.insert(&label, None);
         page.recent.push(label);
      }
      for (label, base, games) in [
         ("Your custom games", RECENT_BASE, &recent),
         ("Games you played", PLAYED_BASE, &played),
      ] {
         if games.is_empty() {
            continue;
         }
         let Ok(block) = shelf(label, base, games, grid) else {
            continue;
         };
         page.recents.insert(&block, None);
         page.recent.push(block);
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

/// "Activity art: Game icon | Box art", right under the preview: what the
/// activity itself shows (the recents' Art switch only changes the menu).
/// The note sits on its own line, so the switch keeps its natural width
/// instead of being squeezed (its labels wrapped beside a long note).
fn activity_art_row(box_art: bool) -> Result<Node, String> {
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
   block.insert(&unstretched(&line)?, None);
   block.insert(
      &text(
         "Box art shows with any platform badge except None and Desktop, for games on the Xbox \
          Store.",
         TextStyle::Muted,
      )?,
      None,
   );
   Ok(block)
}

/// One game in a grid: its art, its full name, then its buttons.
fn tile(game: &Game, art: Option<&(String, bool)>, buttons: &[Node]) -> Result<Node, String> {
   let item = aligned_column(Space::Xs, Align::Center)?;
   if let Some((url, portrait)) = art {
      let height = if *portrait { POSTER_H } else { POSTER_W };
      item.insert(&picture(url.clone(), POSTER_W, height)?, None);
   }
   item.insert(&text(game.display_name(), TextStyle::Body)?, None);
   let line = row(Space::Xs)?;
   for button in buttons {
      line.insert(button, None);
   }
   item.insert(&line, None);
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
      line.insert(tile, None);
      let last_in_row = at % columns == columns - 1 || at + 1 == tiles.len();
      if !last_in_row {
         line.insert(&rule(height, Paint::Faint)?, None);
      }
      cell.insert(&line, None);
      grid.insert(&cell, None);
   }
   for _ in 0..filler {
      grid.insert(&column(Space::Xs)?, None);
   }
   Ok(grid)
}

/// About how tall a grid tile's name and buttons are, under its art.
const TILE_TEXT_H: u32 = 60;

/// One recents group: as a grid, posters side by side with the name and the
/// Load / Remove buttons under each; as a list, one game per row with its
/// buttons after its name.
fn shelf(
   label: &str,
   base: u32,
   games: &[(Game, Option<(String, bool)>)],
   grid: bool,
) -> Result<Node, String> {
   let block = column(Space::Sm)?;
   let heading = row(Space::Xs)?;
   heading.insert(&glyph(CLOCK)?, None);
   heading.insert(&text(label, TextStyle::Body)?, None);
   block.insert(&heading, None);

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

   if grid {
      let mut tiles = Vec::with_capacity(games.len());
      for (at, (game, poster)) in (0u32..).zip(games) {
         tiles.push(tile(game, poster.as_ref(), &[load(at)?, remove(at)?])?);
      }
      // The art, the name and the buttons under it.
      let tallest = games
         .iter()
         .map(|(_, poster)| {
            if poster.as_ref().is_some_and(|(_, portrait)| *portrait) {
               POSTER_H
            } else {
               POSTER_W
            }
         })
         .max()
         .unwrap_or(POSTER_W);
      block.insert(&grid_of(&tiles, tallest + TILE_TEXT_H)?, None);
   } else {
      let list = column(Space::Sm)?;
      for (at, (game, poster)) in (0u32..).zip(games) {
         let line = row(Space::Md)?;
         if let Some((url, portrait)) = poster {
            let height = if *portrait {
               PREDICTION_ART * 3 / 2
            } else {
               PREDICTION_ART
            };
            line.insert(&picture(url.clone(), PREDICTION_ART, height)?, None);
         }
         let info = column(Space::Xs)?;
         info.insert(&text(game.display_name(), TextStyle::Body)?, None);
         info.insert(&text(&format!("ID {}", game.id), TextStyle::Muted)?, None);
         line.insert(&info, None);
         line.insert(&load(at)?, None);
         line.insert(&remove(at)?, None);
         list.insert(&line, None);
      }
      block.insert(&list, None);
   }
   Ok(block)
}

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

/// The Activity art switch. Box art is fetched by `handle` after this, if
/// it's needed; then the change is applied like any other.
fn set_activity_art(box_art: bool) {
   with(|state| state.config.box_art = box_art);
   save_text(
      ACTIVITY_ART_KEY,
      if box_art {
         ACTIVITY_BOX_ART
      } else {
         ACTIVITY_ICON
      },
   );
   refresh_page();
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

/// A name prepared for fuzzy search: plain lowercase words, with Roman
/// numerals as digits ("Grand Theft Auto VI" → "grand theft auto 6").
#[derive(Clone, Default)]
struct SearchKey {
   words:    Vec<String>,
   /// The words joined by single spaces.
   joined:   String,
   /// The words run together, so "farcry5" finds "Far Cry 5".
   compact:  String,
   /// Each word's first character, so "gta" or "rdr2" find their games.
   initials: String,
}

impl SearchKey {
   fn of(text: &str) -> Self {
      let words = simplify(text)
         .split(' ')
         .filter(|word| !word.is_empty())
         .map(|word| {
            // "i" and "x" stay letters: too often a word ("I Am Bread").
            let number = match word {
               "ii" => "2",
               "iii" => "3",
               "iv" => "4",
               "v" => "5",
               "vi" => "6",
               "vii" => "7",
               "viii" => "8",
               "ix" => "9",
               word => word,
            };
            number.to_owned()
         })
         .collect::<Vec<_>>();
      Self {
         joined: words.join(" "),
         compact: words.concat(),
         initials: words
            .iter()
            .filter_map(|word| word.chars().next())
            .collect(),
         words,
      }
   }
}

/// The fewest single-letter edits (insert, delete, change, or swap two
/// neighbours) between `a` and `b`.
fn edits(a: &[char], b: &[char]) -> usize {
   let mut rows = vec![(0..=b.len()).collect::<Vec<_>>(); 3];
   for i in 1..=a.len() {
      let (older, rest) = rows.split_at_mut(1);
      let (prev, cur) = rest.split_at_mut(1);
      let (older, prev, cur) = (&older[0], &prev[0], &mut cur[0]);
      cur[0] = i;
      for j in 1..=b.len() {
         let change = usize::from(a[i - 1] != b[j - 1]);
         cur[j] = (prev[j] + 1).min(cur[j - 1] + 1).min(prev[j - 1] + change);
         if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
            cur[j] = cur[j].min(older[j - 2] + 1);
         }
      }
      rows.rotate_left(1);
   }
   rows[1][b.len()]
}

/// How many typos turn the typed word `typed` into `word` (or the start of
/// it, for a word still being typed), if few enough for its length: none
/// for up to 3 letters, 1 for up to 7, else 2. Numbers must match exactly.
fn word_typos(typed: &str, word: &str) -> Option<usize> {
   if word.starts_with(typed) {
      return Some(0);
   }
   // Counted in characters, not bytes: "é" or "ゲ" is one letter.
   let typed_len = typed.chars().count();
   let allowed = match typed_len {
      0..=3 => return None,
      4..=7 => 1,
      _ => 2,
   };
   // Cheap checks first (this runs for every word of every game): typos
   // rarely hit the first letter, except two first letters swapped, and a
   // word far shorter than what's typed can't be it.
   let mut letters = typed.chars();
   let (first, second) = (letters.next(), letters.next());
   let start = word.chars().next();
   if start != first && start != second {
      return None;
   }
   if word.chars().count() + allowed < typed_len || typed.bytes().all(|b| b.is_ascii_digit()) {
      return None;
   }
   let typed = typed.chars().collect::<Vec<_>>();
   let word = word.chars().collect::<Vec<_>>();
   let start = &word[..word.len().min(typed.len())];
   let typos = edits(&typed, &word).min(edits(&typed, start));
   (typos <= allowed).then_some(typos)
}

/// Whether `needle`'s letters appear in `hay` in order ("mncrft" in
/// "minecraft").
fn in_order(needle: &str, hay: &str) -> bool {
   let mut hay = hay.chars();
   needle.chars().all(|c| hay.any(|h| h == c))
}

/// How well the name `name` matches what was typed, `typed`: lower is
/// better, `None` is no match.
fn search_score(typed: &SearchKey, name: &SearchKey) -> Option<usize> {
   if typed.compact.is_empty() {
      return None;
   }
   if name.joined == typed.joined {
      return Some(0);
   }
   if name.joined.starts_with(&typed.joined) {
      return Some(1);
   }
   // Starting one of the name's words ("ops 6" in "... Black Ops 6").
   if name.joined.contains(&format!(" {}", typed.joined)) {
      return Some(2);
   }
   if typed.compact.len() >= 2 && name.initials.starts_with(&typed.compact) {
      return Some(3);
   }
   if name.joined.contains(&typed.joined) {
      return Some(4);
   }
   if name.compact.contains(&typed.compact) {
      return Some(5);
   }
   // Every typed word somewhere in the name, in any order, with a typo or
   // two allowed in longer words.
   let typos = typed.words.iter().try_fold(0, |sum, typed| {
      name
         .words
         .iter()
         .filter_map(|word| word_typos(typed, word))
         .min()
         .map(|typos| sum + typos)
   });
   if let Some(typos) = typos {
      return Some(6 + typos);
   }
   (typed.compact.len() >= 4 && in_order(&typed.compact, &name.compact)).then_some(12)
}

/// The detectable games matching `query`, best first (see [`search_score`]),
/// shorter names first among equals. `keys` are the games' [`SearchKey`]s.
fn matches_for(games: &[Game], keys: &[SearchKey], query: &str) -> Vec<usize> {
   let typed = SearchKey::of(query);
   let mut found = keys
      .iter()
      .enumerate()
      .filter_map(|(at, key)| search_score(&typed, key).map(|score| (at, score)))
      .collect::<Vec<_>>();
   found.sort_by_key(|&(at, score)| (score, games.get(at).map_or(0, |game| game.name.len())));
   found.into_iter().map(|(at, _)| at).collect()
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
         Some(games) if query.chars().count() >= 2 => {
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
      let note = if !shown.is_empty() || query.chars().count() < 2 {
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

/// The search results in their box: compact chips (small square art and the
/// name as a button), side by side over as many rows as they need, in a
/// rounded box like a search bar's dropdown. They look nothing like the
/// recents' poster tiles, so the two don't mix.
fn results_block(shown: &[Game], chosen: &str) -> Result<Node, String> {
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
               &button_component(name, None, ButtonStyle::Pill, picked),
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

/// Makes `game` the shown game, remembers it, and says so.
fn choose(game: &Game, detail: &str) {
   let settings = with(|state| {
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
   with(|state| value.clone_into(&mut state.config.platform));
   save_text(PLATFORM_KEY, value);
   refresh_page();
   // Preview the new badge on the chosen game.
   preview_active("");
}

/// The switch on the menu and the one in settings both land here. Sunbird
/// keeps showing what the settings switch was last set to there, so after a
/// flip on the menu the two can disagree until the settings one is touched.
fn set_enabled(on: bool) {
   with(|state| {
      state.config.enabled = on;
      // Turned off, the game stops showing: turned back on, its timer
      // starts over instead of counting the time it was off.
      if !on {
         state.started = Started::default();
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
async fn show_page() {
   let Some((generation, stale)) = with(|state| {
      state.pages += 1;
      (state.pages, state.page.take())
   }) else {
      return;
   };
   // Dropped outside `with`: closing it may call back into the host.
   drop(stale);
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
fn presence_sent() -> bool {
   with(|state| !state.client_d.is_empty()).unwrap_or(false)
}

/// How often the menu's elapsed timer is redrawn.
const TIMER_TICK_MS: u32 = 1000;

/// Keeps the menu's elapsed timer ticking while menu `generation` is open.
async fn tick_timer(generation: u64) {
   loop {
      sleep(TIMER_TICK_MS).await;
      let alive = with(|state| {
         let view = CardView::of(state);
         let page = state
            .page
            .as_ref()
            .filter(|page| page.generation == generation)?;
         if let Some(timer) = &page.timer {
            let _ = timer.update(&Component::Text(Text {
               value: view.time(),
               style: TextStyle::Body,
               color: Some(view.time_color()),
            }));
         }
         Some(())
      })
      .flatten();
      if alive.is_none() {
         return;
      }
   }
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
fn refresh_account() {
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
   with(|state| state.account = fresh);
}

fn account_button(label: &str) -> Option<(Node, Mounted)> {
   let button = node(
      ACCOUNT_BUTTON,
      &button_component(label, Some(JOYSTICK), ButtonStyle::Icon, false),
   )
   .ok()?;
   match mount(Slot::AccountActions.name(), &button) {
      Ok(mounted) => Some((button, mounted)),
      Err(err) => {
         write(
            Level::Info,
            &format!("no account bar button: {}", err.name()),
         );
         None
      },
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

// ---------------------------------------------------------------------------
// Plugin
// ---------------------------------------------------------------------------

struct CustomGameActivity;

// `host::defer` tags: work started once the current call returns.
/// Box art and an unfinished switch, after start.
const DEFER_START: u32 = 0;
/// An apply that shouldn't hold up the call that asked for it.
const DEFER_APPLY: u32 = 1;
/// The open menu's timer (`id` = the menu's generation).
const DEFER_TIMER: u32 = 2;
/// The recents' posters, after a pick.
const DEFER_POSTERS: u32 = 3;

/// The gateway op of the presence updates the client sends.
const PRESENCE_UPDATE: u32 = 3;
/// The tag of the hook on them (the plugin's only gateway hook).
const PRESENCE_HOOK: u32 = 0;

// The macro takes literals only: the description is `ABOUT_TEXT` without its
// full stop, the author is `AUTHOR`, and the version must match Cargo.toml's
// (the About line shows that one).
#[sunbird_sdk::plugin(
   grants: [gateway_send, http, discord_write],
   platform: "desktop",
   description: "Show any game as your Playing status, with game search, console badges and \
                 custom titles",
   version: "2.0.2",
   author: "the_steb",
)]
impl Plugin for CustomGameActivity {
   async fn init() -> Result<(), String> {
      let config = Config::load();
      let manual = config
         .active_id()
         .filter(|id| *id != config.searched.id)
         .map(str::to_owned);
      let backfill = (!config.searched.id.is_empty() && config.searched.icon.is_empty())
         .then(|| config.searched.id.clone());
      let hook = intercept(PRESENCE_HOOK, PRESENCE_UPDATE)
         .map_err(|err| format!("presence hook refused: {err:?}"))?;
      define_settings(&config);
      let mut recent = load_games(RECENT_KEY);
      if recent.is_empty() && !config.searched.id.is_empty() {
         recent.push(config.searched.clone());
      }
      STATE.set(Some(State {
         config,
         search: Search::default(),
         looked_up: Game::default(),
         started: Started::default(),
         recent,
         played: load_games(PLAYED_KEY),
         portraits: BTreeMap::new(),
         xbox: BTreeMap::new(),
         box_art: BTreeMap::new(),
         art_tries: BTreeMap::new(),
         grid: read_text(VIEW_KEY).as_deref() != Some(VIEW_LIST),
         posters: read_text(ART_KEY).as_deref() != Some(ART_SQUARE),
         page: None,
         pages: 0,
         _send_hook: Some(hook),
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
         account: account_button(PAGE_TITLE),
         account_shown: PAGE_TITLE.to_owned(),
      }));
      if let Some(id) = manual {
         look_up(id).await;
      }
      if let Some(id) = backfill {
         backfill_icon(id).await;
      }
      refresh_account();
      // Box art and an unfinished switch wait for after start.
      defer(DEFER_START, 0);
      Ok(())
   }

   async fn deferred(tag: u32, id: u64) {
      match tag {
         DEFER_APPLY => apply_now().await,
         DEFER_TIMER => tick_timer(id).await,
         DEFER_POSTERS => {
            fetch_portraits().await;
            refresh_page();
         },
         _ => {
            // After start: art found once the client has sent an update
            // needs a fresh one; then an unfinished switch is finished.
            if fetch_box_art().await && presence_sent() {
               apply_now().await;
            }
            if storage::keys()
               .iter()
               .any(|key| key.starts_with(PENDING_SWITCH_KEY))
            {
               recover_switch().await;
            }
         },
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

   fn gateway_send(_tag: u32, op: u32, d: String) -> Verdict {
      if op != PRESENCE_UPDATE {
         return Verdict::Keep;
      }
      note_played(&d);
      let mut out = rewrite(&d);
      let status = Value::parse(&d)
         .and_then(|payload| payload.get("status"))
         .and_then(|status| status.text());
      let hold = with(|state| {
         state.frames += 1;
         state.held(status.as_deref())
      })
      .flatten();
      if let Some(hold) = hold {
         out = keep_status(out.as_deref().unwrap_or(&d), &hold).or(out);
      }
      with(|state| {
         state.sent = out.clone().unwrap_or_else(|| d.clone());
         state.client_d = d;
      });
      out.map_or(Verdict::Keep, Verdict::Replace)
   }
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
async fn handle(tag: u32, event: Event) {
   match (tag, event) {
      (ROOT, Event::Dismissed) => {
         // Dropped outside `with`, like in `show_page`.
         let page = with(|state| state.page.take()).flatten();
         drop(page);
      },
      (ACCOUNT_BUTTON, Event::Press) => show_page().await,
      (ENABLED, Event::Toggled(on)) => set_enabled(on),
      (REAL_GAMES, Event::Toggled(on)) => {
         with(|state| state.config.real_first = on);
         save_bool(REAL_FIRST_KEY, on);
         refresh_page();
      },
      (SEARCH_INPUT, Event::Input(text)) => typed(text).await,
      (SEARCH_INPUT, Event::Submit(text)) => {
         with_page(|page| page.query = text);
         search().await;
      },
      (SEARCH_BUTTON, Event::Press) => search().await,
      (MANUAL_INPUT, Event::Input(text)) => with_page(|page| page.manual = text),
      (MANUAL_INPUT, Event::Submit(text)) => {
         with_page(|page| page.manual = text);
         use_manual().await;
      },
      (MANUAL_BUTTON, Event::Press) => use_manual().await,
      // The title only takes effect on Apply or Enter, not as it's typed.
      (TITLE_INPUT, Event::Input(text)) => with_page(|page| page.title_draft = text),
      (TITLE_INPUT, Event::Submit(text)) => {
         with_page(|page| page.title_draft = text);
         apply_title();
      },
      (TITLE_BUTTON, Event::Press) => apply_title(),
      (VIEW_SWITCH, Event::Input(value)) => set_view(value != VIEW_LIST),
      (ART_SWITCH, Event::Input(value)) => set_art(value != ART_SQUARE).await,
      (ACTIVITY_ART_SWITCH, Event::Input(value)) => set_activity_art(value != ACTIVITY_ICON),
      (tag, Event::Press) => pressed(tag),
      _ => {},
   }
   // A new game, badge or on/off may need box art. Already-known art costs
   // nothing, so this runs after every event.
   fetch_box_art().await;
   // Then, if what friends see is now out of date, update it.
   apply_now().await;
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
