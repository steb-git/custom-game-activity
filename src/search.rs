//! Fuzzy game search over Discord's detectable list: typos, run-together
//! words, initials and Roman numerals. Pure, so it's unit tested.

use crate::{
   game::Game,
   strings::simplify,
};

/// The fewest characters typed before initials count, and before the menu
/// predicts anything: one letter starts too many names.
pub const MIN_QUERY_CHARS: usize = 2;
/// The fewest characters typed before letters merely in order count: fewer
/// are in nearly every name.
const MIN_IN_ORDER_CHARS: usize = 4;

/// A name prepared for fuzzy search: plain lowercase words, with Roman
/// numerals as digits ("Grand Theft Auto VI" → "grand theft auto 6").
#[derive(Clone, Default)]
pub struct SearchKey {
   words:    Vec<String>,
   /// The words joined by single spaces.
   joined:   String,
   /// The words run together, so "farcry5" finds "Far Cry 5".
   compact:  String,
   /// Each word's first character, so "gta" or "rdr2" find their games.
   initials: String,
}

impl SearchKey {
   pub fn of(text: &str) -> Self {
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
   // In characters, like `word_typos`: "é" or "ゲ" is one letter.
   let typed_len = typed.compact.chars().count();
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
   if typed_len >= MIN_QUERY_CHARS && name.initials.starts_with(&typed.compact) {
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
   (typed_len >= MIN_IN_ORDER_CHARS && in_order(&typed.compact, &name.compact)).then_some(12)
}

/// The detectable games matching `query`, best first (see [`search_score`]),
/// shorter names first among equals. `keys` are the games' [`SearchKey`]s.
pub fn matches_for(games: &[Game], keys: &[SearchKey], query: &str) -> Vec<usize> {
   let typed = SearchKey::of(query);
   let mut found = keys
      .iter()
      .enumerate()
      .filter_map(|(at, key)| search_score(&typed, key).map(|score| (at, score)))
      .collect::<Vec<_>>();
   found.sort_by_key(|&(at, score)| (score, games.get(at).map_or(0, |game| game.name.len())));
   found.into_iter().map(|(at, _)| at).collect()
}

#[cfg(test)]
mod tests {
   use super::*;

   fn score(typed: &str, name: &str) -> Option<usize> {
      search_score(&SearchKey::of(typed), &SearchKey::of(name))
   }

   fn chars(text: &str) -> Vec<char> {
      text.chars().collect()
   }

   const NAMES: [&str; 10] = [
      "Grand Theft Auto V",
      "Grand Theft Auto VI",
      "Minecraft Dungeons",
      "Minecraft",
      "Red Dead Redemption",
      "Red Dead Redemption 2",
      "Far Cry® 5",
      "Far Cry 6",
      "Halo Infinite",
      "I Am Bread",
   ];

   /// The names matching `query`, best first.
   fn found(query: &str) -> Vec<&'static str> {
      let games = NAMES
         .iter()
         .map(|name| {
            Game {
               name: (*name).to_owned(),
               ..Game::default()
            }
         })
         .collect::<Vec<_>>();
      let keys = NAMES
         .iter()
         .map(|name| SearchKey::of(name))
         .collect::<Vec<_>>();
      matches_for(&games, &keys, query)
         .into_iter()
         .map(|at| NAMES[at])
         .collect()
   }

   #[test]
   fn keys_turn_roman_numerals_into_digits() {
      let key = SearchKey::of("Grand Theft Auto VI");
      assert_eq!(key.joined, "grand theft auto 6");
      assert_eq!(key.compact, "grandtheftauto6");
      assert_eq!(key.initials, "gta6");
      // "I" and "X" stay words.
      assert_eq!(SearchKey::of("I Am Bread").joined, "i am bread");
      assert_eq!(SearchKey::of("Far Cry® 5").compact, "farcry5");
   }

   #[test]
   fn edits_counts_single_letter_changes() {
      assert_eq!(edits(&chars(""), &chars("")), 0);
      assert_eq!(edits(&chars(""), &chars("abc")), 3);
      assert_eq!(edits(&chars("abc"), &chars("")), 3);
      assert_eq!(edits(&chars("halo"), &chars("halo")), 0);
      assert_eq!(edits(&chars("kitten"), &chars("sitting")), 3);
      // Two neighbours swapped are one edit.
      assert_eq!(edits(&chars("ab"), &chars("ba")), 1);
      assert_eq!(edits(&chars("minecarft"), &chars("minecraft")), 1);
      // Optimal string alignment: a swapped pair isn't edited again.
      assert_eq!(edits(&chars("ca"), &chars("abc")), 3);
   }

   #[test]
   fn word_typos_allows_more_in_longer_words() {
      // The start of a word is no typo at all.
      assert_eq!(word_typos("min", "minecraft"), Some(0));
      assert_eq!(word_typos("minecraft", "minecraft"), Some(0));
      // Up to 3 letters: none allowed.
      assert_eq!(word_typos("mni", "minecraft"), None);
      // 4 to 7 letters: one.
      assert_eq!(word_typos("halp", "halo"), Some(1));
      assert_eq!(word_typos("hxxo", "halo"), None);
      // 8 or more: two.
      assert_eq!(word_typos("mincraft", "minecraft"), Some(1));
      assert_eq!(word_typos("mincarft", "minecraft"), Some(2));
      assert_eq!(word_typos("mnicarft", "minecraft"), None);
      // Typed past the end of the word.
      assert_eq!(word_typos("halox", "halo"), Some(1));
   }

   #[test]
   fn word_typos_quick_checks() {
      // A wrong first letter only counts as the first two swapped.
      assert_eq!(word_typos("xalo", "halo"), None);
      assert_eq!(word_typos("ahlo", "halo"), Some(1));
      // Far shorter than what's typed.
      assert_eq!(word_typos("minecraft", "mine"), None);
      // Numbers must match exactly.
      assert_eq!(word_typos("2078", "2077"), None);
   }

   #[test]
   fn word_typos_counts_characters_not_bytes() {
      // Three letters (five bytes): none allowed.
      assert_eq!(word_typos("ééx", "ééy"), None);
      assert_eq!(word_typos("éééx", "éééy"), Some(1));
   }

   #[test]
   fn in_order_finds_letters_in_order() {
      assert!(in_order("mncrft", "minecraft"));
      assert!(in_order("", "minecraft"));
      assert!(!in_order("mnfrct", "minecraft"));
      assert!(!in_order("minecrafts", "minecraft"));
   }

   #[test]
   fn search_score_ranks_kinds_of_match() {
      assert_eq!(score("Halo Infinite", "Halo Infinite"), Some(0));
      assert_eq!(score("halo", "Halo Infinite"), Some(1));
      assert_eq!(score("infinite", "Halo Infinite"), Some(2));
      assert_eq!(score("hi", "Halo Infinite"), Some(3));
      assert_eq!(score("alo", "Halo Infinite"), Some(4));
      assert_eq!(score("haloinf", "Halo Infinite"), Some(5));
      assert_eq!(score("infinte halo", "Halo Infinite"), Some(7));
      assert_eq!(score("hlinf", "Halo Infinite"), Some(12));
      assert_eq!(score("zzz", "Halo Infinite"), None);
      assert_eq!(score("", "Halo Infinite"), None);
      assert_eq!(score("®", "Halo Infinite"), None);
   }

   #[test]
   fn search_score_counts_characters_not_bytes() {
      // Two letters (four bytes) are too few for letters merely in order.
      assert_eq!(score("éé", "Été Fée"), None);
      assert_eq!(score("ét", "Été Fée"), Some(1));
   }

   #[test]
   fn search_score_known_cases() {
      assert_eq!(score("gta 6", "Grand Theft Auto VI"), Some(3));
      assert_eq!(score("gta 6", "Grand Theft Auto V"), None);
      assert_eq!(score("rdr2", "Red Dead Redemption 2"), Some(3));
      assert_eq!(score("farcry5", "Far Cry® 5"), Some(5));
      assert_eq!(score("minecarft", "Minecraft"), Some(7));
      assert_eq!(score("mncrft", "Minecraft"), Some(12));
   }

   #[test]
   fn matches_for_puts_the_best_first() {
      assert_eq!(found("gta 6"), ["Grand Theft Auto VI"]);
      assert_eq!(found("gta vi"), ["Grand Theft Auto VI"]);
      assert_eq!(found("rdr2"), ["Red Dead Redemption 2"]);
      assert_eq!(found("farcry5"), ["Far Cry® 5"]);
      assert_eq!(found("far cry 6"), ["Far Cry 6"]);
      // Equal scores: the shorter name first.
      assert_eq!(found("minecarft"), ["Minecraft", "Minecraft Dungeons"]);
      assert_eq!(found("mncrft"), ["Minecraft", "Minecraft Dungeons"]);
      assert_eq!(found("minecraft"), ["Minecraft", "Minecraft Dungeons"]);
      assert_eq!(found("dungeons")[0], "Minecraft Dungeons");
      assert_eq!(found("zzzz"), Vec::<&str>::new());
   }
}
