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

/// Sizes, in pixels.
pub const CARD_ART: u32 = 72;
pub const PREDICTION_ART: u32 = 36;
pub const POSTER_W: u32 = 80;
pub const POSTER_H: u32 = 120;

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
/// How tall the top frame's sides are, in pieces.
pub const TOP_FRAME_TALL: u32 = 7;

/// How wide the status labels' column is (icon, gap, "Status Priority").
pub const STATUS_LABEL_W: u32 = 132;

/// About how tall a grid tile's name and buttons are, under its art.
pub const TILE_TEXT_H: u32 = 60;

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
