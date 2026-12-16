//! A game as the plugin keeps it, and the store listings its box art and
//! posters are picked from.

use std::collections::BTreeSet;

use crate::strings::{
   quote,
   safe,
   simplify,
};

#[derive(Clone, Default, PartialEq, Eq)]
pub struct Game {
   pub id:    String,
   pub name:  String,
   /// The icon's hash on Discord's CDN, or empty when it has none.
   pub icon:  String,
   /// The game's Steam app ID, from Discord's detectable list, if it has one.
   pub steam: Vec<String>,
   /// The game's Xbox Store product IDs, from the same list. A game often
   /// has several (editions, bundles, DLC) in no useful order, so the right
   /// one is picked by its title ([`best_listing`]).
   pub xbox:  Vec<String>,
   /// The hash of the game's cover on Discord's CDN (a square picture,
   /// often with its logo), from the same list, or empty.
   pub cover: String,
}

impl Game {
   /// The icon at 512px, for where it's drawn large: Discord's CDN serves
   /// it at the size asked, and 128 is blurry past about 100px on a scaled
   /// screen.
   pub fn large_icon_url(&self) -> Option<String> {
      self
         .icon_url()
         .map(|url| url.replace("?size=128", "?size=512"))
   }
   /// Discord's CDN address for the game's cover, or `None` when it has
   /// none: for where there's no store art.
   pub fn cover_url(&self) -> Option<String> {
      (safe(&self.id) && safe(&self.cover)).then(|| {
         format!(
            "https://cdn.discordapp.com/app-icons/{}/{}.png?size=512",
            self.id, self.cover
         )
      })
   }

   /// Discord's CDN address for the game's icon, or `None` when it has none.
   pub fn icon_url(&self) -> Option<String> {
      (safe(&self.id) && safe(&self.icon)).then(|| {
         format!(
            "https://cdn.discordapp.com/app-icons/{}/{}.png?size=128",
            self.id, self.icon
         )
      })
   }

   pub fn to_json(&self) -> String {
      format!(
         r#"{{"id":{},"name":{},"icon":{}}}"#,
         quote(&self.id),
         quote(&self.name),
         quote(&self.icon)
      )
   }

   /// Only what's saved ([`Game::to_json`]): the store IDs come from the
   /// game list again when needed.
   pub fn stored(&self) -> Self {
      Self {
         id: self.id.clone(),
         name: self.name.clone(),
         icon: self.icon.clone(),
         ..Self::default()
      }
   }

   /// The game's name, or "Unknown game" when it has none.
   pub fn display_name(&self) -> &str {
      if self.name.is_empty() {
         "Unknown game"
      } else {
         &self.name
      }
   }
}

/// What the details view shows about a game: from Steam or the Xbox Store
/// when it's listed there, with Discord's own description as the fallback.
/// Empty fields aren't shown.
#[derive(Clone, Default)]
pub struct Details {
   pub description: String,
   pub developer:   String,
   pub publisher:   String,
   pub released:    String,
   pub genres:      String,
   /// Up to [`crate::layout::SCREENSHOTS`] screenshot addresses.
   pub screenshots: Vec<String>,
   /// A wide banner in the view's shape (about 3.1:1), or empty.
   pub banner:      String,
   /// A tall 2:3 poster, or empty.
   pub poster:      String,
   /// The game's transparent wordmark logo and its size in pixels, if it has
   /// one.
   pub logo:        Option<(String, u32, u32)>,
   /// Whether the Xbox Store filled in art Steam didn't have.
   pub xbox_art:    bool,
   /// The store's facts at a glance (score, reviews, price, ...), as label
   /// and value, those it has.
   pub glance:      Vec<(String, String)>,
   /// The game's Steam app and Xbox Store product, for their store pages,
   /// or empty.
   pub steam_id:    String,
   pub xbox_id:     String,
   /// Where the store details came from ("Steam", "Xbox Store"), or empty.
   pub source:      &'static str,
}

/// One store listing under a game's store IDs: its title, whether it's the
/// game itself (not DLC, a pack or an app), and its art.
#[derive(Clone)]
pub struct Listing {
   pub title: String,
   pub game:  bool,
   pub art:   String,
}

/// An Xbox Store product, as the catalog lists it: what [`Listing`] needs,
/// with both of its pictures.
#[derive(Clone)]
pub struct XboxItem {
   pub title:   String,
   /// A game, not an add-on ("Durable": DLC, packs).
   pub game:    bool,
   /// Square box art (the activity, the preview card); empty if none.
   pub box_art: String,
   /// Tall 2:3 poster (the recents); empty if none.
   pub poster:  String,
   /// Wide hero art (the recents as a list); empty if none.
   pub banner:  String,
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
pub fn best_listing<'a>(
   name: &str,
   listings: impl Iterator<Item = &'a Listing>,
) -> Option<&'a Listing> {
   listings
      .filter(|listing| listing.game && !listing.art.is_empty())
      .min_by_key(|listing| listing_score(name, listing))
}

/// The games in `now` that weren't in `last` (the previous set from the same
/// source) or already counted from `elsewhere` (the other source): the ones
/// that just started, each to be counted as played once.
pub fn newly_started<'a>(
   last: &'a BTreeSet<String>,
   now: &'a BTreeSet<String>,
   elsewhere: &'a BTreeSet<String>,
) -> impl Iterator<Item = &'a String> {
   now.difference(last).filter(|id| !elsewhere.contains(*id))
}

#[cfg(test)]
mod tests {
   use super::*;

   fn ids(list: &[&str]) -> BTreeSet<String> {
      list.iter().map(|id| (*id).to_owned()).collect()
   }

   #[test]
   fn only_games_that_just_started_count() {
      let started = |last, now, elsewhere| {
         newly_started(&ids(last), &ids(now), &ids(elsewhere))
            .cloned()
            .collect::<Vec<_>>()
      };
      // A new game counts; one still running doesn't.
      assert_eq!(started(&["a"], &["a", "b"], &[]), ["b"]);
      // Already counted from the other source: not again, in either order.
      assert_eq!(started(&[], &["b"], &["b"]), Vec::<String>::new());
      // Stopped games aren't counted either.
      assert_eq!(started(&["a"], &[], &[]), Vec::<String>::new());
   }
   fn listing(title: &str, game: bool, art: &str) -> Listing {
      Listing {
         title: title.to_owned(),
         game,
         art: art.to_owned(),
      }
   }

   fn score(name: &str, title: &str) -> u32 {
      listing_score(name, &listing(title, true, "art"))
   }

   #[test]
   fn the_plain_game_scores_lowest() {
      assert_eq!(score("Halo Infinite", "Halo Infinite"), 0);
      assert_eq!(score("Far Cry 5", "Far Cry® 5"), 0);
      assert_eq!(score("Halo Infinite", "Halo Infinite Standard Edition"), 1);
      assert_eq!(score("Halo Infinite", "Halo Infinite (Campaign)"), 3);
      assert_eq!(score("Halo Infinite", "Halo Infinite Ultimate Edition"), 21);
      assert_eq!(score("Halo Infinite", "Halo Infinite - Season Pass"), 40);
   }

   #[test]
   fn other_names_score_highest() {
      assert!(score("Halo Infinite", "Halo: The Master Chief Collection") >= 100);
      // Whole words only: "Doomsday" isn't the game "Doom".
      assert_eq!(score("Doom", "Doomsday"), 103);
   }

   #[test]
   fn best_listing_picks_the_standard_edition() {
      let listings = [
         listing("Forza Horizon 5 Premium Edition", true, "premium"),
         listing("Forza Horizon 5 Standard Edition", true, "standard"),
         listing("Forza Horizon 5", true, ""),
         listing("Forza Horizon 5 Car Pass", false, "dlc"),
      ];
      let best = best_listing("Forza Horizon 5", listings.iter());
      assert_eq!(best.map(|best| best.art.as_str()), Some("standard"));
   }

   #[test]
   fn best_listing_never_picks_dlc_or_missing_art() {
      let listings = [
         listing("Halo Infinite", false, "dlc"),
         listing("Halo Infinite", true, ""),
      ];
      assert!(best_listing("Halo Infinite", listings.iter()).is_none());
      assert!(best_listing("Halo Infinite", [].iter()).is_none());
   }

   #[test]
   fn best_listing_ties_go_to_the_first() {
      let listings = [
         listing("Halo Infinite", true, "first"),
         listing("Halo Infinite", true, "second"),
      ];
      let best = best_listing("Halo Infinite", listings.iter());
      assert_eq!(best.map(|best| best.art.as_str()), Some("first"));
   }

   #[test]
   fn game_json_and_icon() {
      let game = Game {
         id:    "1445160676522856458".to_owned(),
         name:  "A \"quoted\" name".to_owned(),
         icon:  "abc123".to_owned(),
         steam: vec!["730".to_owned()],
         xbox:  vec!["9NBLGGH4R315".to_owned()],
         cover: "def456".to_owned(),
      };
      assert_eq!(
         game.to_json(),
         r#"{"id":"1445160676522856458","name":"A \"quoted\" name","icon":"abc123"}"#
      );
      assert_eq!(
         game.icon_url().as_deref(),
         Some("https://cdn.discordapp.com/app-icons/1445160676522856458/abc123.png?size=128")
      );
      assert_eq!(
         game.cover_url().as_deref(),
         Some("https://cdn.discordapp.com/app-icons/1445160676522856458/def456.png?size=512")
      );
      let stored = game.stored();
      // The cover comes from the game list again, like the store IDs.
      assert!(stored.steam.is_empty() && stored.xbox.is_empty() && stored.cover.is_empty());
      assert_eq!(Game::default().cover_url(), None);
      assert_eq!(stored.name, game.name);
   }

   #[test]
   fn no_icon_url_without_a_safe_icon() {
      let mut game = Game {
         id: "1445160676522856458".to_owned(),
         ..Game::default()
      };
      assert_eq!(game.icon_url(), None);
      game.icon = "../x".to_owned();
      assert_eq!(game.icon_url(), None);
      assert_eq!(game.display_name(), "Unknown game");
   }
}
