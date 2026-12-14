//! The platform badges Discord shows beside a game, and how the plugin
//! names and colours them.

use crate::layout::{
   BLURPLE,
   GREY,
};

/// `(value, label)`; the value is what Discord's `platform` field takes.
pub const PLATFORMS: [(&str, &str); 10] = [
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
pub fn platform_name(platform: &str) -> Option<&'static str> {
   PLATFORMS
      .iter()
      .find(|(value, _)| !value.is_empty() && *value == platform)
      .map(|(_, label)| *label)
}

/// The platform badge's colour (0xRRGGBB), each in its brand's colour.
pub fn platform_color(platform: &str) -> u32 {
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
pub fn playing_line(platform: &str) -> String {
   platform_name(platform).map_or_else(|| "Playing".to_owned(), |name| format!("Playing on {name}"))
}

/// The banners' badge line: [`playing_line`], saying so when there's no badge.
pub fn badge_line(platform: &str) -> String {
   if platform_name(platform).is_some() {
      playing_line(platform)
   } else {
      "Playing (no console badge)".to_owned()
   }
}

/// Whether the badge is one whose real activities carry the game's box art
/// (console and device badges do; a PC activity shows the app's icon).
pub fn shows_box_art(platform: &str) -> bool {
   !platform.is_empty() && platform != "desktop"
}

/// What Activity art starts on when the badge is picked: Box art for the
/// PS5 and PS4 badges, whose real activities show it, and the game's icon
/// for the rest. The switch can still change it afterwards.
pub fn box_art_by_default(platform: &str) -> bool {
   matches!(platform, "ps5" | "ps4")
}

#[cfg(test)]
mod tests {
   use super::*;

   #[test]
   fn badge_lines() {
      assert_eq!(platform_name("xbox"), Some("XBOX"));
      assert_eq!(platform_name(""), None);
      assert_eq!(platform_name("switch"), None);
      assert_eq!(playing_line("ps5"), "Playing on PS5");
      assert_eq!(playing_line(""), "Playing");
      assert_eq!(badge_line("meta_quest"), "Playing on Meta Quest");
      assert_eq!(badge_line(""), "Playing (no console badge)");
   }

   #[test]
   fn every_badge_has_a_name() {
      // "None" (the empty value) has no badge; `badge_lines` checks that.
      for (value, label) in PLATFORMS.iter().filter(|(value, _)| !value.is_empty()) {
         assert_eq!(platform_name(value), Some(*label));
      }
   }

   #[test]
   fn colours_and_box_art() {
      assert_eq!(platform_color(""), GREY);
      assert_eq!(platform_color("desktop"), BLURPLE);
      assert_eq!(platform_color("xbox"), 0x10_7C_10);
      assert!(shows_box_art("xbox"));
      assert!(shows_box_art("ps5"));
      assert!(!shows_box_art("desktop"));
      assert!(!shows_box_art(""));
   }

   #[test]
   fn box_art_starts_on_for_playstation_only() {
      assert!(box_art_by_default("ps5"));
      assert!(box_art_by_default("ps4"));
      for (value, _) in PLATFORMS
         .iter()
         .filter(|(value, _)| !value.starts_with("ps"))
      {
         assert!(!box_art_by_default(value), "{value}");
      }
   }
}
