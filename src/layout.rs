//! The menu's colours and sizes, and how the search results wrap into rows.

/// Discord's green for the elapsed time.
pub const GREEN: u32 = 0x23_A5_5A;
/// Discord's warning yellow: a change on its way to the profile. Grouped
/// differently, as clippy reads `0xF0_B2_32` as 0xF0B2 with an `i32` suffix.
pub const YELLOW: u32 = 0x00F0_B232;
/// Discord's danger red: a change that couldn't be shown.
pub const RED: u32 = 0xF2_3F_43;
/// Discord's muted grey: turned off.
pub const GREY: u32 = 0x80_84_8E;
/// Discord's blurple.
pub const BLURPLE: u32 = 0x58_65_F2;
/// How tall one of Discord's small buttons is, in pixels.
pub const BUTTON_H: u32 = 32;

/// Sizes, in pixels.
pub const CARD_ART: u32 = 72;
pub const PREDICTION_ART: u32 = 36;
/// A grid tile's 2:3 poster: nearly the tile's width, and a whole number of
/// placeholder icons (6 x 9) for a game with none.
pub const POSTER_W: u32 = 120;
pub const POSTER_H: u32 = 180;
/// A grid tile's square icon, when Art is Square or a game has no poster.
pub const TILE_ICON: u32 = 80;
/// The recents as a list, with Art on Poster: a banner, about Steam's 460x215
/// store header shape.
pub const LIST_BANNER_W: u32 = 172;
pub const LIST_BANNER_H: u32 = 80;

/// How many predictions show under the search box.
pub const PREDICTED: usize = 5;
/// How many games each recents row keeps.
pub const RECENTS: usize = 5;

/// How big a frame piece is drawn, in pixels: the size Sunbird gives icons.
pub const PIECE_PX: u32 = 20;

/// The two panes of the top frame, in pieces: with the corners and the
/// divider, 46 pieces, about the sections' width.
pub const LIVE_PANE: u32 = 27;
pub const STATUS_PANE: u32 = 16;
/// The "PREVIEW" pill beside "Live Activity": Discord's neutral grey.
pub const PREVIEW_PILL: u32 = 0x4E_50_58;

/// The gap between search results (`ui::RESULT_GAP`) in pixels.
pub const RESULT_GAP_PX: u32 = 24;
/// The search box's width between its corners, in frame pieces: with them,
/// 46, like the top frame.
pub const RESULTS_PANE: u32 = 44;
/// How tall a line of body text is, in pixels: a note alone in the box.
pub const TEXT_LINE_PX: u32 = 19;
/// How tall the results' label line is with the gap under it, in pixels.
pub const LABEL_LINE_PX: u32 = 25;
/// The space above the results in their box, in pixels, and about as much is
/// left below, so they don't touch the frame.
pub const RESULTS_PAD_PX: u32 = 6;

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
pub fn result_rows(names: &[String]) -> Vec<usize> {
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

pub fn result_name(name: &str) -> String {
   if name.chars().count() <= RESULT_NAME_MAX {
      return name.to_owned();
   }
   let cut: String = name.chars().take(RESULT_NAME_MAX - 1).collect();
   format!("{}…", cut.trim_end())
}

/// Where the live pane's content starts, from the frame's left edge: 26px in
/// from the line on its left, which is on the frame's edge, so 6px past its
/// 20px side piece. The status pane's content is [`STATUS_X`] past the
/// divider's piece, which the line runs through the middle of: 26px too.
pub const LIVE_X: u32 = 26;
pub const STATUS_X: u32 = 16;
/// How tall the top frame's sides are, in pieces: Status Details' seven
/// 20px rows and a little room.
pub const TOP_FRAME_TALL: u32 = 8;

/// How wide the status labels' column is (icon, gap, "Status Priority").
pub const STATUS_LABEL_W: u32 = 132;

/// How wide every grid tile is, in pixels: its Load and Remove buttons
/// (about 136px) with a little room, and five to a row with the rules
/// between them still fit the menu (about 910px).
pub const TILE_W: u32 = 150;
/// About how tall a grid tile's two name lines and its two rows of buttons
/// are, under its art (the width spacer adds a gap too).
pub const TILE_TEXT_H: u32 = 116;
/// About how many pixels one unit of [`char_units`] takes in Discord's body
/// text, measured on the recents: "Crazy Taxi: World Tour" 125px, "Minecraft
/// Dungeons II" 126px, "Street Fighter X Tekken" 134px and "Grand Theft
/// Auto: San Andreas" 178px all come out within a few pixels, a little over
/// rather than under.
const UNIT_PX: f32 = 6.3;

/// About how wide `ch` is, in units of a lowercase letter: capitals are
/// wider, M and W wider still, spaces and thin letters narrower, CJK and
/// emoji about twice, and marks that join the letter before them nothing.
const fn char_units(ch: char) -> f32 {
   if is_joining(ch) {
      0.0
   } else if is_wide(ch) {
      2.0
   } else {
      match ch {
         ' ' | '\u{a0}' => 0.55,
         'i' | 'l' | 'j' | 'I' | '!' | '.' | ',' | ':' | ';' | '\'' | '|' => 0.5,
         'M' | 'W' => 1.7,
         'm' | 'w' => 1.4,
         _ if ch.is_uppercase() => 1.35,
         _ => 1.0,
      }
   }
}

/// Whether `ch` is drawn about twice as wide as a Latin letter: Hangul,
/// CJK, kana, full-width forms and emoji (punctuation like "…" isn't).
const fn is_wide(ch: char) -> bool {
   matches!(
      ch,
      '\u{1100}'..='\u{115F}'
         | '\u{2600}'..='\u{27BF}'
         | '\u{2E80}'..='\u{A4CF}'
         | '\u{AC00}'..='\u{D7A3}'
         | '\u{F900}'..='\u{FAFF}'
         | '\u{FE30}'..='\u{FE4F}'
         | '\u{FF00}'..='\u{FF60}'
         | '\u{FFE0}'..='\u{FFE6}'
         | '\u{1F000}'..='\u{1FAFF}'
         | '\u{20000}'..='\u{3FFFD}'
   )
}

/// Whether `ch` belongs to the character before it (an accent, a variation
/// selector, a skin tone, a zero-width joiner), so a line never breaks
/// right before it.
const fn is_joining(ch: char) -> bool {
   matches!(
      ch,
      '\u{300}'..='\u{36F}'
         | '\u{200D}'
         | '\u{20E3}'
         | '\u{FE00}'..='\u{FE0F}'
         | '\u{1F3FB}'..='\u{1F3FF}'
   )
}

/// About how wide `text` is in body text, in pixels.
#[expect(
   clippy::cast_possible_truncation,
   clippy::cast_sign_loss,
   reason = "a small pixel count"
)]
pub fn text_px(text: &str) -> u32 {
   width_px(text) as u32
}

/// The same, unrounded.
fn width_px(text: &str) -> f32 {
   text.chars().map(char_units).sum::<f32>() * UNIT_PX
}

/// A tile's width, in pixels.
#[expect(
   clippy::cast_precision_loss,
   reason = "a pixel count, far under f32's range"
)]
const fn tile_px() -> f32 {
   TILE_W as f32
}

/// Whether `text` fits a tile's line.
fn fits(text: &str) -> bool {
   width_px(text) <= tile_px()
}

/// The longest start of `text` at most `room` pixels wide, never ending
/// right before a joining mark or right after a joiner.
fn prefix_within(text: &str, room: f32) -> String {
   let chars = text.chars().collect::<Vec<_>>();
   let mut used = 0.0;
   let mut end = 0;
   while let Some(&ch) = chars.get(end) {
      let px = char_units(ch) * UNIT_PX;
      if used + px > room {
         break;
      }
      used += px;
      end += 1;
   }
   while end > 0 && end < chars.len() && (is_joining(chars[end]) || chars[end - 1] == '\u{200D}') {
      end -= 1;
   }
   chars[..end].iter().collect()
}

/// A grid tile's name on two lines at most, so every tile keeps the same
/// width and its buttons stay in line: broken between words where it can
/// (inside a word too long for a line), and cut short with "…" past the
/// second line. The second line is empty when one is enough.
pub fn tile_lines(name: &str) -> (String, String) {
   let name = name.split_whitespace().collect::<Vec<_>>().join(" ");
   // A name on one line is centred between two blank lines a non-breaking
   // space wide on each side (see `menu::tile`), so it leaves room for them.
   if width_px(&name) + width_px("\u{a0}\u{a0}") <= tile_px() {
      return (name, String::new());
   }
   // The first line: as many whole words as fit, else as much of the
   // first word as fits.
   let mut first = String::new();
   for word in name.split(' ') {
      let tried = if first.is_empty() {
         word.to_owned()
      } else {
         format!("{first} {word}")
      };
      if !fits(&tried) {
         break;
      }
      first = tried;
   }
   if first.is_empty() {
      first = prefix_within(&name, tile_px());
   }
   let rest = name[first.len()..].trim_start();
   let second = if fits(rest) {
      rest.to_owned()
   } else {
      let cut = prefix_within(rest, tile_px() - width_px("…"));
      format!("{}…", cut.trim_end())
   };
   (first, second)
}

/// The details view's frames, in pieces, each the same 46 wide as the top
/// frame (so they line up with the menu's margins): two corners, a divider
/// between panes, and the panes. The poster's pane, the info's and the "at
/// a glance" facts' beside it; the stats' and the links' panes; the
/// screenshots' one.
pub const DETAILS_POSTER_PANE: u32 = 10;
pub const GLANCE_PANE: u32 = 9;
pub const DETAILS_INFO_PANE: u32 = LIVE_PANE + STATUS_PANE - DETAILS_POSTER_PANE - GLANCE_PANE - 1;
pub const STAT_PANE: u32 = 6;
pub const STAT_PANES: u32 = 4;
pub const LINKS_PANE: u32 = LIVE_PANE + STATUS_PANE - STAT_PANE * STAT_PANES - (STAT_PANES - 1);
pub const SHOTS_PANE: u32 = LIVE_PANE + STATUS_PANE + 1;
/// The top frame's width in pieces, which those match.
const FRAME_PIECES: u32 = LIVE_PANE + STATUS_PANE + 3;
const _: () = assert!(
   DETAILS_POSTER_PANE + DETAILS_INFO_PANE + GLANCE_PANE + 4 == FRAME_PIECES
      && STAT_PANE * STAT_PANES + LINKS_PANE + STAT_PANES + 2 == FRAME_PIECES
      && SHOTS_PANE + 2 == FRAME_PIECES
);
/// The banner across the top, the menu's width at Steam's library banner's
/// shape (1920x620).
pub const BANNER_W: u32 = 910;
pub const BANNER_H: u32 = 294;
/// The padding on a details frame pane's left, in pixels (the frame's own
/// line already leaves room above and below).
pub const PANE_PAD: u32 = 12;
/// How wide the details view's text runs, in pixels: the info pane less its
/// padding and a little room.
pub const DETAILS_TEXT_PX: u32 = DETAILS_INFO_PANE * PIECE_PX - PANE_PAD - 16;
/// The largest a game's wordmark logo is drawn, in pixels, keeping its
/// shape.
/// As wide as the info pane's text: its transparent margins are room around
/// it.
pub const LOGO_MAX_W: u32 = DETAILS_TEXT_PX;
pub const LOGO_MAX_H: u32 = 160;

/// How tall Sunbird draws its text and badges, in half pixels (a line is the
/// font size plus 5px: body 13.5px, heading 17px, label 12px), and the 2px
/// between the lines of one text.
pub const BODY_LINE: u32 = 37;
pub const HEADING_LINE: u32 = 44;
pub const LABEL_LINE: u32 = 34;
const LINE_GAP: u32 = 4;
/// A Discord badge pill's height, in pixels.
pub const BADGE_PX: u32 = 16;
/// Sunbird's spacing scale, in pixels (`Space::Xs` to `Space::Md`).
pub const GAP_XS: u32 = 4;
pub const GAP_SM: u32 = 8;
pub const GAP_MD: u32 = 12;

/// How tall a text of `lines` lines of `line` half pixels each is, in
/// pixels, rounded up.
pub const fn lines_px(lines: u32, line: u32) -> u32 {
   if lines == 0 {
      0
   } else {
      (lines * line + (lines - 1) * LINE_GAP).div_ceil(2)
   }
}

/// The size to draw a `width` x `height` logo at: as large as fits
/// [`LOGO_MAX_W`] x [`LOGO_MAX_H`], never larger than its own size, keeping
/// its shape.
pub fn logo_size(width: u32, height: u32) -> Option<(u32, u32)> {
   if width == 0 || height == 0 {
      return None;
   }
   let (w, h) = (u64::from(width), u64::from(height));
   // The largest scale (as a fraction over `w * h`) that fits both limits.
   let by_width = u64::from(LOGO_MAX_W.min(width)) * h;
   let by_height = u64::from(LOGO_MAX_H.min(height)) * w;
   let scaled = by_width.min(by_height);
   let draw_w = u32::try_from(scaled / h).ok()?;
   let draw_h = u32::try_from(scaled / w).ok()?;
   (draw_w > 0 && draw_h > 0).then_some((draw_w, draw_h))
}
/// The same room for the game's name, drawn as a heading (17px against body
/// text's 13.5px, so each letter is wider than `width_px` reckons).
pub const DETAILS_HEADING_PX: u32 = DETAILS_TEXT_PX * 27 / 34;
/// How wide a fact's value (developer, genres, ...) may run beside its
/// label, in pixels.
pub const FACT_PX: u32 = DETAILS_TEXT_PX - 110;
/// The room the STEAM or XBOX badge and its gap take beside the game's name,
/// in the heading's reckoning (see [`DETAILS_HEADING_PX`]).
pub const SOURCE_BADGE_PX: u32 = 70 * 27 / 34;
/// About how wide a badge pill with `label` is, in pixels: its uppercase
/// letters (12px bold) and its padding.
#[expect(
   clippy::cast_possible_truncation,
   clippy::cast_sign_loss,
   reason = "a small pixel count"
)]
pub fn pill_px(label: &str) -> u32 {
   (width_px(label) * 0.95) as u32 + 16
}
/// How many lines of a game's description the details view shows.
pub const DETAILS_LINES: usize = 6;
/// The game's poster in the details view (2:3), and its icon when it has
/// no poster.
pub const DETAILS_POSTER_W: u32 = 188;
pub const DETAILS_POSTER_H: u32 = 282;
pub const DETAILS_ICON: u32 = 128;
/// How wide the "at a glance" pane's text may run, in pixels.
pub const GLANCE_TEXT_PX: u32 = GLANCE_PANE * PIECE_PX - PANE_PAD - 8;

/// `label` with non-breaking spaces on both sides, as many as keep its button
/// at most `width` pixels wide: Sunbird's buttons are only as wide as their
/// label, so this is how one spans a line.
pub fn padded_label(label: &str, width: u32) -> String {
   let mut padded = label.to_owned();
   // One space at a time, on the right then the left, for the finest fit.
   for at in 0.. {
      let wider = if at % 2 == 0 {
         format!("{padded}\u{a0}")
      } else {
         format!("\u{a0}{padded}")
      };
      if button_px(&wider) > width {
         break;
      }
      padded = wider;
   }
   padded
}
/// How far a dialog's title may run, in pixels. Measured on a Large dialog
/// (960px): the title starts 40px in and the close button's X 930px in.
/// 848 ends it about 888px in: [`title_px`] is an estimate, and a title that
/// runs over wraps onto a second line (seen with "Red Dead Redemption 2" at
/// 872), so it keeps a word's worth of room.
pub const DIALOG_TITLE_PX: u32 = 848;
/// About how wide `title` is drawn as a dialog's title, in pixels: its text
/// (Discord's 20px semibold against body text's 13.5px) and its no-break
/// spaces. Measured: "Custom Game Activity · Game Page" 307 (reckoned 309),
/// "Call of Duty: Modern Warfare 4" 270 (277), 45 no-break spaces 198.
#[expect(
   clippy::cast_possible_truncation,
   clippy::cast_sign_loss,
   clippy::cast_precision_loss,
   clippy::suboptimal_flops,
   reason = "a small pixel count"
)]
pub fn title_px(title: &str) -> u32 {
   let spaces = title.chars().filter(|&ch| ch == '\u{a0}').count();
   let text: String = title.chars().filter(|&ch| ch != '\u{a0}').collect();
   (width_px(&text) * 1.55 + spaces as f32 * 4.4) as u32
}
/// `left` and `right` on one title line, `right` pushed toward its right end
/// with no-break spaces, as long as the line stays within `width` pixels.
/// Every space becomes a no-break one, so the title can't wrap a word onto a
/// second line, and a ight too long for the line is cut short with "…".
pub fn spread_title(left: &str, right: &str, width: u32) -> String {
   let left = left.replace(' ', "\u{a0}");
   let mut right = right.replace(' ', "\u{a0}");
   let fits = |right: &str| title_px(&format!("{left}\u{a0}\u{a0}{right}")) <= width;
   if !fits(&right) {
      let mut chars: Vec<char> = right.chars().collect();
      while !chars.is_empty() && !fits(&format!("{}…", chars.iter().collect::<String>())) {
         chars.pop();
      }
      right = format!(
         "{}…",
         chars.iter().collect::<String>().trim_end_matches('\u{a0}')
      );
   }
   let mut gap = String::from("\u{a0}\u{a0}");
   while title_px(&format!("{left}{gap}\u{a0}{right}")) <= width {
      gap.push('\u{a0}');
   }
   format!("{left}{gap}{right}")
}

/// About how wide one of Discord's small buttons labelled `label` is, in
/// pixels: its text (a little bolder than body text), its no-break spaces
/// (narrower there than body text's spaces) and padding, 60 at least.
/// Measured: Load 60, Remove 72, "Load custom game activity" 186, "Steam
/// Store Page" with 44 no-break spaces 266.
#[expect(
   clippy::cast_possible_truncation,
   clippy::cast_sign_loss,
   clippy::cast_precision_loss,
   clippy::suboptimal_flops,
   reason = "a small pixel count"
)]
pub fn button_px(label: &str) -> u32 {
   let spaces = label.chars().filter(|&ch| ch == '\u{a0}').count();
   let text: String = label.chars().filter(|&ch| ch != '\u{a0}').collect();
   let px = width_px(&text) * 1.06 + spaces as f32 * 2.95 + 27.0 + measured_fix(&text);
   px.max(60.0) as u32
}

/// How far the details view's fixed button labels came out from
/// [`button_px`]'s reckoning when measured in Discord, in pixels: their
/// letters' widths aren't all in [`char_units`], and a row of them must line
/// up to the pixel.
fn measured_fix(text: &str) -> f32 {
   match text {
      "Steam Community" => 7.0,
      "PCGamingWiki" => 8.0,
      "XBOX Store Page" => 1.0,
      "Steam Store Page" | "Remove from recent" => -2.0,
      "Trailers on YouTube" | "Load custom game activity" => -1.0,
      _ => 0.0,
   }
}
/// Its screenshots: up to four, 16:9, in a 2x2 grid.
const SHOT_COUNT: u32 = 4;
pub const SCREENSHOTS: usize = SHOT_COUNT as usize;
/// How many screenshots share a row of the grid.
pub const SHOT_COLS: usize = 2;
/// The grid's gap, between rows and between the screenshots in a row
/// (`Space::Md`).
pub const SHOT_GAP: u32 = 12;
/// As wide as fills their frame's pane with the panes' padding on both sides
/// and the row's gap between them. The frame's right line runs down the
/// middle of its piece (its left one on its edge), so half a piece less.
#[expect(clippy::cast_possible_truncation, reason = "two columns")]
pub const SCREENSHOT_W: u32 =
   (SHOTS_PANE * PIECE_PX - PIECE_PX / 2 - 2 * PANE_PAD - SHOT_GAP * (SHOT_COLS as u32 - 1))
      / SHOT_COLS as u32;
pub const SCREENSHOT_H: u32 = SCREENSHOT_W * 9 / 16;

/// `text` broken into lines at most `width` pixels wide (Sunbird's text
/// doesn't wrap by itself), between words where it can and inside a word
/// too long for a line, `max_lines` at most: past them the last line is cut
/// short with "…". The lines are joined with `\n`.
#[expect(
   clippy::cast_precision_loss,
   reason = "a pixel count, far under f32's range"
)]
pub fn wrap(text: &str, width: u32, max_lines: usize) -> String {
   let room = width as f32;
   let mut lines: Vec<String> = Vec::new();
   let mut line = String::new();
   let mut words = text
      .split_whitespace()
      .map(str::to_owned)
      .collect::<Vec<_>>();
   words.reverse();
   let mut cut = false;
   while let Some(word) = words.pop() {
      let tried = if line.is_empty() {
         word.clone()
      } else {
         format!("{line} {word}")
      };
      if width_px(&tried) <= room {
         line = tried;
         continue;
      }
      if line.is_empty() {
         // One word wider than a line: as much as fits, the rest goes on.
         let head = prefix_within(&word, room);
         let head = if head.is_empty() {
            word.chars().take(1).collect()
         } else {
            head
         };
         words.push(word[head.len()..].to_owned());
         line = head;
      } else {
         words.push(word);
      }
      lines.push(std::mem::take(&mut line));
      if lines.len() == max_lines {
         cut = !words.iter().all(String::is_empty);
         break;
      }
   }
   if !line.is_empty() && lines.len() < max_lines {
      lines.push(line);
   }
   if cut && let Some(last) = lines.last_mut() {
      let short = prefix_within(last, room - width_px("…"));
      *last = format!("{}…", short.trim_end());
   }
   lines.join("\n")
}
#[cfg(test)]
mod tests {
   use super::*;

   fn names(count: usize, length: usize) -> Vec<String> {
      vec!["a".repeat(length); count]
   }

   #[test]
   fn short_names_share_a_row() {
      assert_eq!(result_rows(&[]), Vec::<usize>::new());
      assert_eq!(result_rows(&names(1, 10)), [1]);
      assert_eq!(result_rows(&names(5, 10)), [5]);
   }

   /// How wide a row of results named `names` is guessed to be, the same
   /// way `result_rows` guesses it.
   #[expect(clippy::cast_precision_loss, reason = "small counts")]
   fn row_width(names: &[String]) -> f32 {
      let widths = names
         .iter()
         .map(|name| PREDICTION_ART as f32 + 36.0 + 5.8 * name.chars().count() as f32);
      widths.sum::<f32>() + RESULT_GAP_PX as f32 * names.len().saturating_sub(1) as f32
   }

   #[test]
   #[expect(clippy::cast_precision_loss, reason = "small counts")]
   fn long_names_wrap() {
      let room = (RESULTS_PANE * PIECE_PX - 40) as f32;
      for length in [20, 30, 40, 50, 60] {
         let all = names(5, length);
         let rows = result_rows(&all);
         // Every result lands on a row, and no row is empty.
         assert_eq!(rows.iter().sum::<usize>(), all.len());
         assert!(rows.iter().all(|&count| count >= 1));
         // A row with more than one result fits the pane.
         let mut at = 0;
         for &count in &rows {
            let row = &all[at..at + count];
            assert!(count == 1 || row_width(row) <= room, "{length}: {rows:?}");
            at += count;
         }
      }
      // Names this long wrap at all.
      assert!(result_rows(&names(5, 40)).len() > 1);
      // A name too long for any row still gets one.
      assert_eq!(result_rows(&names(2, 500)), [1, 1]);
   }

   #[test]
   fn tile_names_take_two_lines_at_most() {
      // Short names: one line.
      assert_eq!(tile_lines("Balatro"), ("Balatro".to_owned(), String::new()));
      assert_eq!(
         tile_lines("Street Fighter X Tekken"),
         ("Street Fighter X Tekken".to_owned(), String::new())
      );
      // Broken between words.
      assert_eq!(
         tile_lines("Grand Theft Auto: San Andreas"),
         ("Grand Theft Auto: San".to_owned(), "Andreas".to_owned())
      );
      // Too long for two lines: cut short, and every line fits.
      let (first, second) = tile_lines(&"Very Long Name ".repeat(10));
      assert!(fits(&first) && fits(&second), "{first} / {second}");
      assert!(second.ends_with('…'));
      // One word too long for a line is broken inside.
      let (first, second) = tile_lines(&"a".repeat(60));
      assert!(!first.is_empty() && fits(&first) && fits(&second));
      // Wide characters count about twice.
      let (first, _) = tile_lines(&"游".repeat(30));
      assert!(fits(&first) && first.chars().count() < 15);
      // "…" is narrow, so a cut line still fits.
      assert!(!is_wide('…') && is_wide('游') && is_wide('한') && is_wide('🎮'));
      // Capitals are wider: an all-caps name this long doesn't pass as one
      // line, though it has as many letters as one that does.
      assert!(fits("Street Fighter X Tekken"));
      assert!(!fits("FINAL FANTASY VII REMAKE"));
      let (first, second) = tile_lines("FINAL FANTASY VII REMAKE");
      assert!(fits(&first) && fits(&second) && !second.is_empty());
      // Emoji count about twice.
      assert!(!fits(&"🎮".repeat(20)));
      // An accent stays with its letter.
      let accented = "e\u{301}".repeat(40);
      let (first, second) = tile_lines(&accented);
      assert!(!first.ends_with('e') || !second.starts_with('\u{301}'));
      assert!(!second.starts_with('\u{301}') && !first.is_empty());
      // Extra spaces don't count.
      assert_eq!(
         tile_lines("  Halo   Infinite "),
         ("Halo Infinite".to_owned(), String::new())
      );
   }

   #[test]
   #[expect(clippy::cast_precision_loss, reason = "a pixel count")]
   fn descriptions_wrap_to_the_width() {
      let room = 200.0;
      let fits_room = |line: &str| width_px(line) <= room;
      // Short text: one line, as it was (extra spaces dropped).
      assert_eq!(wrap("A  short line ", 200, 3), "A short line");
      assert_eq!(wrap("", 200, 3), "");
      // Long text: broken between words, every line fits, no words lost.
      let text = "The poker roguelike. Balatro is a hypnotically satisfying deckbuilder where you \
                  play illegal poker hands.";
      let wrapped = wrap(text, 200, 10);
      assert!(wrapped.lines().count() > 1);
      assert!(wrapped.lines().all(fits_room), "{wrapped}");
      assert_eq!(
         wrapped.split_whitespace().collect::<Vec<_>>(),
         text.split_whitespace().collect::<Vec<_>>()
      );
      // Past the line limit: cut short with "…", the last line still fits.
      let cut = wrap(&"word ".repeat(200), 200, 3);
      assert_eq!(cut.lines().count(), 3);
      assert!(cut.ends_with('…') && cut.lines().all(fits_room), "{cut}");
      // Exactly filling the limit isn't cut.
      assert!(!wrap("one two", 200, 1).ends_with('…'));
      // A word wider than a line is broken inside it, losing nothing.
      let long = "a".repeat(100);
      let broken = wrap(&long, 200, 10);
      assert!(broken.lines().count() > 1 && broken.lines().all(fits_room));
      assert_eq!(broken.replace('\n', ""), long);
      // Wide characters count about twice.
      let wide = wrap(&"游".repeat(40), 200, 10);
      assert!(wide.lines().all(fits_room));
      assert!(room / (2.0 * UNIT_PX) >= wide.lines().next().unwrap().chars().count() as f32);
   }

   #[test]
   fn text_heights_follow_sunbird() {
      assert_eq!(lines_px(0, BODY_LINE), 0);
      // 13.5px + 5, rounded up.
      assert_eq!(lines_px(1, BODY_LINE), 19);
      // Two lines and the 2px between them: 18.5 * 2 + 2.
      assert_eq!(lines_px(2, BODY_LINE), 39);
      assert_eq!(lines_px(1, HEADING_LINE), 22);
      assert_eq!(lines_px(1, LABEL_LINE), 17);
   }

   #[test]
   fn logos_keep_their_shape() {
      assert_eq!(LOGO_MAX_W, 432);
      // Elden Ring's 640x98: as wide as the text.
      assert_eq!(logo_size(640, 98), Some((432, 66)));
      // Goose's 640x360 and Minecraft Dungeons II's 640x350: held to the
      // height.
      assert_eq!(logo_size(640, 360), Some((284, 160)));
      assert_eq!(logo_size(640, 350), Some((292, 160)));
      // A small one isn't blown up.
      assert_eq!(logo_size(200, 50), Some((200, 50)));
      assert_eq!(logo_size(0, 10), None);
   }
   #[test]
   fn titles_spread_within_the_line() {
      let title = spread_title(
         "Custom Game Activity · Game Page",
         "Balatro",
         DIALOG_TITLE_PX,
      );
      let px = title_px(&title);
      // Within a space or so of the width, never past it.
      assert!(px <= DIALOG_TITLE_PX && px > DIALOG_TITLE_PX - 8, "{px}");
      assert!(
         title.starts_with("Custom\u{a0}Game\u{a0}Activity\u{a0}·\u{a0}Game\u{a0}Page\u{a0}\u{a0}")
      );
      assert!(title.ends_with("\u{a0}Balatro"));
      // Nothing left to wrap at.
      let rdr2 = spread_title(
         "Custom Game Activity · Game Page",
         "Red Dead Redemption 2",
         DIALOG_TITLE_PX,
      );
      assert!(!rdr2.contains(' '));
      assert!(rdr2.ends_with("Red\u{a0}Dead\u{a0}Redemption\u{a0}2"));
      assert!(title_px(&rdr2) <= DIALOG_TITLE_PX);
      // A name too long for the line is cut short, and still fits.
      let long = "The Legend of Heroes: Trails of Cold Steel IV - The End of Saga, Deluxe";
      let cut = spread_title("Custom Game Activity · Game Page", long, DIALOG_TITLE_PX);
      assert!(cut.ends_with('…'), "{cut}");
      assert!(!cut.contains(' '));
      assert!(title_px(&cut) <= DIALOG_TITLE_PX);
   }
   #[test]
   fn padded_labels_fill_the_line() {
      let label = padded_label("Back to custom game activity settings", 898);
      let px = button_px(&label);
      // Within one space of the width, never past it.
      assert!(px <= 898 && px > 898 - 4, "{px}");
      assert_eq!(
         label.trim_matches('\u{a0}'),
         "Back to custom game activity settings"
      );
      // A label already too wide is left as it is.
      assert_eq!(padded_label("Load", 10), "Load");
   }

   #[test]
   fn button_widths_match_discords() {
      // Measured in Discord.
      let near = |label: &str, px: u32, slack: u32| {
         let est = button_px(label);
         assert!(est.abs_diff(px) <= slack, "{label}: {est} vs {px}");
      };
      near("Load", 60, 0);
      near("Remove", 72, 3);
      near("Load custom game activity", 186, 4);
      let pad = |label: &str, spaces: usize| {
         let side = "\u{a0}".repeat(spaces / 2);
         format!("{side}{label}{side}")
      };
      near(&pad("Steam Store Page", 44), 266, 8);
      near(&pad("PCGamingWiki", 52), 272, 8);
      near(&pad("Remove from recent", 10), 178, 6);
   }
   #[test]
   fn result_names_are_cut_short() {
      assert_eq!(result_name("Halo Infinite"), "Halo Infinite");
      let longest = "a".repeat(RESULT_NAME_MAX);
      assert_eq!(result_name(&longest), longest);
      let cut = result_name(&"a".repeat(RESULT_NAME_MAX + 1));
      assert_eq!(cut.chars().count(), RESULT_NAME_MAX);
      assert!(cut.ends_with('…'));
      // No space left before the "…".
      let spaced = format!("{} {}", "a".repeat(RESULT_NAME_MAX - 2), "b".repeat(10));
      assert_eq!(
         result_name(&spaced),
         format!("{}…", "a".repeat(RESULT_NAME_MAX - 2))
      );
   }
}
