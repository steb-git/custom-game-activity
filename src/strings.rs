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

#[cfg(test)]
mod tests {
   use super::*;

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
