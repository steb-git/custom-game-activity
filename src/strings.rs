//! Small text helpers: JSON quoting, URL encoding, ID checks and the elapsed
//! time. They need nothing from the host, so they're unit tested.

use std::fmt::Write as _;

/// `text` lowercased to plain words: letters and digits, single spaces, so
/// "Far Cry® 5" and "Far Cry 5" compare equal. Lowercased like the typed
/// query (all of Unicode, not just ASCII), so "ÉLITE" matches "élite".
pub fn simplify(text: &str) -> String {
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

/// Letters, digits and `_` only, so it's safe in a URL path.
pub fn safe(text: &str) -> bool {
   !text.is_empty() && text.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

/// Discord Application IDs are snowflakes: 17 to 20 digits.
pub fn valid_id(id: &str) -> bool {
   (17..=20).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_digit())
}

/// `text` as a JSON string literal.
pub fn quote(text: &str) -> String {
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
pub fn url_encode(text: &str) -> String {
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

/// Discord refuses an activity name over this many characters.
pub const MAX_ACTIVITY_NAME: usize = 128;

/// `text` trimmed and cut to what Discord takes as an activity name.
/// Counted in characters, as Discord counts them, not bytes.
pub fn clip_name(text: &str) -> String {
   text.trim().chars().take(MAX_ACTIVITY_NAME).collect()
}

/// "17:57" or "1:14:56", as Discord shows elapsed time.
pub fn elapsed(ms: u64) -> String {
   let seconds = ms / 1000;
   let (h, m, s) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
   if h > 0 {
      format!("{h}:{m:02}:{s:02}")
   } else {
      format!("{m:02}:{s:02}")
   }
}

/// A store's description as plain text: tags dropped, the common entities
/// (`&amp;`, `&quot;`, `&#39;`, ...) turned back into characters, and runs of
/// spaces and line breaks made single spaces.
pub fn plain_text(html: &str) -> String {
   let mut out = String::with_capacity(html.len());
   let mut rest = html;
   while let Some(at) = rest.find(['<', '&']) {
      out.push_str(&rest[..at]);
      rest = &rest[at..];
      if rest.starts_with('<') {
         // A tag reads as a space, so "a<br>b" stays two words.
         match rest.find('>') {
            Some(end) => {
               out.push(' ');
               rest = &rest[end + 1..];
            },
            None => {
               rest = "";
            },
         }
         continue;
      }
      let entity = rest.find(';').filter(|&end| end <= 10).and_then(|end| {
         let name = &rest[1..end];
         let ch = match name {
            "amp" => Some('&'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "nbsp" => Some(' '),
            _ => {
               name
                  .strip_prefix("#x")
                  .or_else(|| name.strip_prefix("#X"))
                  .and_then(|hex| u32::from_str_radix(hex, 16).ok())
                  .or_else(|| name.strip_prefix('#').and_then(|dec| dec.parse().ok()))
                  .and_then(char::from_u32)
            },
         };
         ch.map(|ch| (ch, end))
      });
      if let Some((ch, end)) = entity {
         out.push(ch);
         rest = &rest[end + 1..];
      } else {
         out.push('&');
         rest = &rest[1..];
      }
   }
   out.push_str(rest);
   out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// "Nov 15, 2021" from an ISO date like "2021-11-15T18:00:00Z", as Steam
/// writes its own; empty for anything else, and for placeholder dates
/// before 1970 that stores give games without one.
pub fn short_date(iso: &str) -> String {
   const MONTHS: [&str; 12] = [
      "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
   ];
   let mut parts = iso.get(..10).unwrap_or_default().split('-');
   let (Some(year), Some(month), Some(day), None) =
      (parts.next(), parts.next(), parts.next(), parts.next())
   else {
      return String::new();
   };
   let (Ok(year), Ok(month), Ok(day)) = (
      year.parse::<u32>(),
      month.parse::<usize>(),
      day.parse::<u32>(),
   ) else {
      return String::new();
   };
   match MONTHS.get(month.wrapping_sub(1)) {
      Some(name) if year >= 1970 && (1..=31).contains(&day) => format!("{name} {day}, {year}"),
      _ => String::new(),
   }
}

/// How long `ms` is, for a game's stats: "0 min" to "59 min", then hours to
/// one decimal ("1.0 hr", "12.5 hrs").
pub fn shown_time(ms: u64) -> String {
   let minutes = ms / 60_000;
   if minutes < 60 {
      return format!("{minutes} min");
   }
   let tenths = ms / 360_000;
   let (whole, part) = (tenths / 10, tenths % 10);
   let unit = if tenths == 10 { "hr" } else { "hrs" };
   format!("{whole}.{part} {unit}")
}

/// A saved timer start: the shown game's ID and when it started (ms), as
/// `<id>:<ms>`.
pub fn timer_text(id: &str, at: u64) -> String {
   format!("{id}:{at}")
}

/// [`timer_text`] read back, if it holds a valid game ID and a start that
/// isn't after `now` (a clock set back, or a damaged value).
pub fn parse_timer(text: &str, now: u64) -> Option<(&str, u64)> {
   let (id, at) = text.split_once(':')?;
   let at: u64 = at.parse().ok()?;
   (valid_id(id) && at > 0 && at <= now).then_some((id, at))
}

#[cfg(test)]
mod tests {
   use super::*;

   #[test]
   fn timer_starts_round_trip() {
      let id = "1445160676522856458";
      let text = timer_text(id, 1_000);
      assert_eq!(parse_timer(&text, 2_000), Some((id, 1_000)));
      // A start after now, none at all, a bad ID or a damaged value: none.
      assert_eq!(parse_timer(&text, 999), None);
      assert_eq!(parse_timer(&timer_text(id, 0), 2_000), None);
      assert_eq!(parse_timer("12:1000", 2_000), None);
      assert_eq!(parse_timer(id, 2_000), None);
      assert_eq!(parse_timer(&format!("{id}:soon"), 2_000), None);
   }
   #[test]
   fn shown_time_reads_naturally() {
      assert_eq!(shown_time(0), "0 min");
      assert_eq!(shown_time(59_999), "0 min");
      assert_eq!(shown_time(60_000), "1 min");
      assert_eq!(shown_time(3_599_999), "59 min");
      assert_eq!(shown_time(3_600_000), "1.0 hr");
      assert_eq!(shown_time(5_400_000), "1.5 hrs");
      assert_eq!(shown_time(45_000_000), "12.5 hrs");
   }

   #[test]
   fn plain_text_drops_html() {
      assert_eq!(plain_text("Halo"), "Halo");
      assert_eq!(
         plain_text("Tom Clancy&#39;s &quot;Rainbow&quot; &amp; more"),
         "Tom Clancy's \"Rainbow\" & more"
      );
      assert_eq!(plain_text("one<br>two <b>three</b>"), "one two three");
      assert_eq!(plain_text("a &#x2014; b&nbsp;c"), "a \u{2014} b c");
      // Not entities: kept as they are.
      assert_eq!(plain_text("R&D & co; AT&T"), "R&D & co; AT&T");
      assert_eq!(plain_text("&bogus; &#xZZ;"), "&bogus; &#xZZ;");
      // An unclosed tag drops the rest.
      assert_eq!(plain_text("text <img src"), "text");
      assert_eq!(plain_text("  lots \n\n of   space "), "lots of space");
   }

   #[test]
   fn short_date_reads_like_steam() {
      assert_eq!(short_date("2021-11-15T18:00:00.0000000Z"), "Nov 15, 2021");
      assert_eq!(short_date("2024-02-20"), "Feb 20, 2024");
      assert_eq!(short_date("1753-01-01T00:00:00Z"), "");
      assert_eq!(short_date("2021-13-01"), "");
      assert_eq!(short_date("2021-00-01"), "");
      assert_eq!(short_date("soon"), "");
      assert_eq!(short_date(""), "");
   }

   #[test]
   fn quote_escapes_json() {
      assert_eq!(quote(""), r#""""#);
      assert_eq!(quote("Halo"), r#""Halo""#);
      assert_eq!(quote("a\"b\\c"), r#""a\"b\\c""#);
      assert_eq!(quote("a\nb\rc\td"), r#""a\nb\rc\td""#);
   }

   #[test]
   fn quote_writes_other_control_characters_as_codes() {
      assert_eq!(quote("\u{0}\u{1}\u{1F}"), r#""\u0000\u0001\u001f""#);
      // Not control characters in JSON: kept as they are.
      assert_eq!(quote("é ゲ \u{7F}"), "\"é ゲ \u{7F}\"");
   }

   #[test]
   fn url_encode_keeps_only_unreserved() {
      assert_eq!(url_encode("aZ09-_.~"), "aZ09-_.~");
      assert_eq!(url_encode("a b&c=d/e"), "a%20b%26c%3Dd%2Fe");
      assert_eq!(url_encode(r#"{"ids":1}"#), "%7B%22ids%22%3A1%7D");
      assert_eq!(url_encode("é"), "%C3%A9");
   }

   #[test]
   fn simplify_makes_plain_words() {
      assert_eq!(simplify("Far Cry® 5"), "far cry 5");
      assert_eq!(simplify("Far Cry 5"), "far cry 5");
      assert_eq!(simplify("  ÉLITE:  Dangerous "), "élite dangerous");
      assert_eq!(simplify("Tom Clancy's"), "tom clancy s");
      assert_eq!(simplify("®™"), "");
   }

   #[test]
   fn valid_id_takes_snowflakes() {
      assert!(valid_id("12345678901234567"));
      assert!(valid_id("1445160676522856458"));
      assert!(valid_id("12345678901234567890"));
      assert!(!valid_id("1234567890123456"));
      assert!(!valid_id("123456789012345678901"));
      assert!(!valid_id("14451606765228564a8"));
      assert!(!valid_id(" 1445160676522856458"));
      assert!(!valid_id(""));
   }

   #[test]
   fn safe_takes_url_path_parts() {
      assert!(safe("abc_123"));
      assert!(safe("9WZDNCRFJ3TJ"));
      assert!(!safe(""));
      assert!(!safe("a-b"));
      assert!(!safe("../x"));
      assert!(!safe("a/b"));
      assert!(!safe("é"));
   }

   #[test]
   fn clip_name_trims_and_cuts() {
      assert_eq!(clip_name("  Halo \n"), "Halo");
      assert_eq!(clip_name("   "), "");
      let longest = "a".repeat(MAX_ACTIVITY_NAME);
      assert_eq!(clip_name(&longest), longest);
      assert_eq!(clip_name(&"a".repeat(MAX_ACTIVITY_NAME + 1)), longest);
      // Characters, not bytes: each "ゲ" is three bytes but one character.
      let clipped = clip_name(&"ゲ".repeat(130));
      assert_eq!(clipped.chars().count(), MAX_ACTIVITY_NAME);
      assert_eq!(clipped, "ゲ".repeat(MAX_ACTIVITY_NAME));
   }

   #[test]
   fn elapsed_reads_like_discord() {
      assert_eq!(elapsed(0), "00:00");
      assert_eq!(elapsed(999), "00:00");
      assert_eq!(elapsed(59_999), "00:59");
      assert_eq!(elapsed(61_000), "01:01");
      assert_eq!(elapsed(1_077_000), "17:57");
      assert_eq!(elapsed(3_599_000), "59:59");
      assert_eq!(elapsed(3_600_000), "1:00:00");
      assert_eq!(elapsed(4_496_000), "1:14:56");
      assert_eq!(elapsed(36_000_000), "10:00:00");
   }
}
