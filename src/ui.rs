//! Building blocks for the menu: stacks, text, buttons, and the frames drawn
//! from icon pieces.

use crate::{
   icons::{
      icon,
      icon_tile,
      placeholder_tile,
   },
   layout::{
      LABEL_LINE_PX,
      LIVE_X,
      PIECE_PX,
      PREDICTED,
      PREDICTION_ART,
      RESULT_GAP_PX,
      RESULTS_PAD_PX,
      RESULTS_PANE,
      TEXT_LINE_PX,
   },
   menu::STATIC,
   sunbird::plugin::{
      types::Icon,
      ui::{
         Align,
         Badge,
         Button,
         ButtonStyle,
         Component,
         Image,
         Input,
         InputStyle,
         Node,
         Scroll,
         Space,
         Stack,
         Text,
         TextStyle,
         Toggle,
      },
   },
};

pub fn node(tag: u32, component: &Component) -> Result<Node, String> {
   Node::create(tag, component).map_err(|err| err.name().to_owned())
}

/// A column whose items are lined up by `align` across it.
pub fn aligned_column(gap: Space, align: Align) -> Result<Node, String> {
   node(
      STATIC,
      &Component::Column(Stack {
         gap,
         align,
         wrap: false,
      }),
   )
}

pub fn column(gap: Space) -> Result<Node, String> {
   aligned_column(gap, Align::Stretch)
}

/// A row, its items centred on its middle line.
pub fn row(gap: Space) -> Result<Node, String> {
   node(
      STATIC,
      &Component::Row(Stack {
         gap,
         align: Align::Center,
         wrap: false,
      }),
   )
}

/// `content`, a column about to go in a row, held to at least its content's
/// width. Since v0.8.5 Sunbird lets a column shrink to nothing, so those in a
/// row all end up equally wide, whatever they hold (frames, tiles and panes
/// slide out of line). A one-column scroll area without a height is still
/// laid out as columns were before: the full width, never narrower than
/// what's in it. On older versions it changes nothing.
pub fn firm(content: &Node) -> Result<Node, String> {
   let holder = node(
      STATIC,
      &Component::Scroll(Scroll {
         max_height: None,
         columns:    1,
      }),
   )?;
   holder.insert(content, None);
   Ok(holder)
}

/// An invisible box that holds a width or height open.
pub fn spacer(width: u32, height: u32) -> Result<Node, String> {
   picture(String::new(), width, height)
}

pub fn colored(value: &str, style: TextStyle, color: Option<u32>) -> Result<Node, String> {
   node(
      STATIC,
      &Component::Text(Text {
         value: value.to_owned(),
         style,
         color,
      }),
   )
}

pub fn text(value: &str, style: TextStyle) -> Result<Node, String> {
   colored(value, style, None)
}

/// How a frame's line is drawn. Sunbird draws every icon in its muted grey,
/// so a line can only be fainter or stronger, not another colour.
#[derive(Clone, Copy)]
pub enum Paint {
   /// The recents divider's faint grey.
   Faint,
   /// The grey at full strength, bolder: the selected platform's square.
   Strong,
}

/// A frame piece: an SVG in a 24-unit box (drawn [`PIECE_PX`] wide), its line
/// through the middle of the box, so pieces meet seamlessly side by side
/// (icons stack without gaps).
#[derive(Clone, Copy)]
pub enum Piece {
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

pub fn frame_piece(piece: Piece, paint: Paint) -> Result<Node, String> {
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

/// A gapless horizontal line about `width` pixels long: the same pieces, so
/// the same grey, as the vertical ones.
pub fn hrule(width: u32, paint: Paint) -> Result<Node, String> {
   let rule = row(Space::None)?;
   for _ in 0..(width / PIECE_PX).max(2) {
      rule.insert(&frame_piece(Piece::Across, paint)?, None);
   }
   Ok(rule)
}

/// A gapless vertical line about `height` pixels tall, for a row.
pub fn rule(height: u32, paint: Paint) -> Result<Node, String> {
   rule_of(Piece::Down, height, paint)
}

fn rule_of(piece: Piece, height: u32, paint: Paint) -> Result<Node, String> {
   let rule = column(Space::None)?;
   for _ in 0..(height / PIECE_PX).max(2) {
      rule.insert(&frame_piece(piece, paint)?, None);
   }
   firm(&rule)
}

/// `content` inside a rounded box `wide` x `tall` pieces ([`PIECE_PX`]
/// each), `wide` counting both corners. The box is a column inside a row, so
/// it takes the edges' width.
pub fn framed(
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
   middle.insert(&firm(&inner)?, None);
   middle.insert(&rule(tall * PIECE_PX, paint)?, None);
   frame.insert(&middle, None);
   frame.insert(&frame_edge(BOTTOM_LEFT, across, BOTTOM_RIGHT, paint)?, None);
   let fit = row(Space::None)?;
   fit.insert(&firm(&frame)?, None);
   let place = aligned_column(Space::None, align)?;
   place.insert(&fit, None);
   Ok(place)
}

/// One rounded frame split into panes side by side, each `(content, width
/// in pieces)`, with a divider between them that meets the top and bottom
/// edges in ┬ and ┴. The sides are `tall` pieces high. Its left side sits on
/// the frame's left edge (so on the page's margin); its right side, in the
/// middle of the last piece, lands on the right margin when the frame is 10px
/// wider than the page.
pub fn framed_split(panes: &[(Node, u32)], tall: u32, paint: Paint) -> Result<Node, String> {
   framed_split_aligned(panes, tall, paint, Align::Center)
}

/// [`framed_split`] with its panes' content set along the frame's height by
/// `align`: `Align::Start` keeps every pane's top level.
pub fn framed_split_aligned(
   panes: &[(Node, u32)],
   tall: u32,
   paint: Paint,
   align: Align,
) -> Result<Node, String> {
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
   let middle = node(
      STATIC,
      &Component::Row(Stack {
         gap: Space::None,
         align,
         wrap: false,
      }),
   )?;
   middle.insert(&rule_of(Piece::DownFlush, tall * PIECE_PX, paint)?, None);
   for (content, width) in panes {
      let inner = aligned_column(Space::None, Align::Start)?;
      // Exactly as wide as the pane, so the next line lands under its ┬
      // (the row doesn't stretch what's between its lines).
      inner.insert(&spacer(width * PIECE_PX, 1)?, None);
      inner.insert(content, None);
      middle.insert(&firm(&inner)?, None);
      middle.insert(&rule(tall * PIECE_PX, paint)?, None);
   }
   frame.insert(&middle, None);
   frame.insert(&edge(BOTTOM_LEFT_FLUSH, Piece::TeeUp, BOTTOM_RIGHT)?, None);
   let fit = row(Space::None)?;
   fit.insert(&firm(&frame)?, None);
   let place = aligned_column(Space::None, Align::Start)?;
   place.insert(&fit, None);
   Ok(place)
}

/// The gap between search results, both across and between rows.
pub const RESULT_GAP: Space = Space::Xl;

/// `content` in a rounded box as wide as the page, like a search bar's
/// dropdown: `rows` rows of results under a label, or one line if `rows` is 0.
pub fn results_box(content: &Node, rows: u32) -> Result<Node, String> {
   // At most one row per result, which also keeps the sum below small.
   let rows = rows.min(u32::try_from(PREDICTED).unwrap_or(u32::MAX));
   // A line of text alone; else the label line and its gap, then the rows
   // and the gaps between them.
   let height = if rows == 0 {
      TEXT_LINE_PX
   } else {
      LABEL_LINE_PX + rows * PREDICTION_ART + (rows - 1) * RESULT_GAP_PX
   };
   // Plus the padding above and below.
   let tall = (height + 2 * RESULTS_PAD_PX).div_ceil(PIECE_PX).max(2);
   let padded = column(Space::None)?;
   padded.insert(&spacer(0, RESULTS_PAD_PX)?, None);
   padded.insert(content, None);
   framed_split(
      &[(pane(&padded, LIVE_X - PIECE_PX)?, RESULTS_PANE)],
      tall,
      Paint::Faint,
   )
}

/// Puts `fresh` in `parent` in place of the child kept in `slot`.
pub fn swap_child(parent: &Node, slot: &mut Option<Node>, fresh: Node) {
   // In before the old one goes out, in its place: the page never gets
   // shorter in between, which would jump a page scrolled down.
   if let Some(old) = slot.take() {
      parent.insert(&fresh, Some(&old));
      parent.remove(&old);
   } else {
      parent.insert(&fresh, None);
   }
   *slot = Some(fresh);
}

/// `content` in a start-aligned column, so a row in it keeps its natural
/// width. (A stretched row makes a column inside it take 100% of the row,
/// which shoves its other items about.)
pub fn unstretched(content: &Node) -> Result<Node, String> {
   let holder = aligned_column(Space::None, Align::Start)?;
   holder.insert(content, None);
   Ok(holder)
}

/// A frame's pane: its content (a column), `pad` past the piece on its left.
pub fn pane(content: &Node, pad: u32) -> Result<Node, String> {
   let padded = row(Space::None)?;
   padded.insert(&spacer(pad, 0)?, None);
   padded.insert(&firm(content)?, None);
   Ok(padded)
}

/// `icon` drawn `tiles` times an icon's size, out of a grid of tiles.
pub fn big_icon(icon: &Icon, tiles: u32) -> Result<Node, String> {
   // Rows as wide as their tiles, in the middle: a stretched row would
   // hold its tiles at its left.
   let grid = aligned_column(Space::None, Align::Center)?;
   for y in 0..tiles {
      let line = row(Space::None)?;
      for x in 0..tiles {
         line.insert(
            &node(STATIC, &Component::Icon(icon_tile(icon, x, y, tiles)))?,
            None,
         );
      }
      grid.insert(&line, None);
   }
   Ok(grid)
}

/// The placeholder for a game without art, `cols` x `rows` icons in size
/// ([`placeholder_tile`]).
pub fn placeholder(cols: u32, rows: u32) -> Result<Node, String> {
   let grid = aligned_column(Space::None, Align::Center)?;
   for y in 0..rows {
      let line = row(Space::None)?;
      for x in 0..cols {
         let tile = placeholder_tile(cols, rows, x, y);
         line.insert(&node(STATIC, &Component::Icon(tile))?, None);
      }
      grid.insert(&line, None);
   }
   Ok(grid)
}

/// An icon made elsewhere, like a store's logo.
pub fn icon_node(icon: Icon) -> Result<Node, String> {
   node(STATIC, &Component::Icon(icon))
}

pub fn glyph(path: &str) -> Result<Node, String> {
   node(STATIC, &Component::Icon(icon(path)))
}

/// A button. Sunbird's menu pages draw only a button's label; its icon shows
/// on the account bar button (`ButtonStyle::Icon`). The menu's field buttons
/// still carry a fitting icon, for a host that draws it.
pub fn button_component(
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

pub fn button(tag: u32, label: &str, path: &str, style: ButtonStyle) -> Result<Node, String> {
   node(tag, &button_component(label, Some(path), style, false))
}

pub fn input(
   tag: u32,
   initial: &str,
   placeholder: &str,
   style: InputStyle,
) -> Result<Node, String> {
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

/// A picture kept as it is, never rounded: for art with its own shape, like
/// a game's icon or its logo.
pub fn square_picture(url: String, width: u32, height: u32) -> Result<Node, String> {
   node(STATIC, &Component::Image(Image { url, width, height }))
}

pub fn picture(url: String, width: u32, height: u32) -> Result<Node, String> {
   rounded_picture(url, width, height, false)
}

/// A game's icon, rounded like a photo only when it's a full square: one
/// with see-through corners (a shape of its own) is kept as it is.
pub fn icon_picture(url: String, width: u32, height: u32) -> Result<Node, String> {
   rounded_picture(url, width, height, true)
}

/// The rounded copy of `url` once it's filed, in strips side by
/// side for a big photo; `icon`: only if it's a full square.
fn rounded_picture(url: String, width: u32, height: u32, icon: bool) -> Result<Node, String> {
   match crate::rounded::source(&url, width, height, icon) {
      crate::rounded::Shown::Blank => spacer(width, height),
      crate::rounded::Shown::Url(url) => {
         node(STATIC, &Component::Image(Image { url, width, height }))
      },
      crate::rounded::Shown::Strips(strips) if strips.len() == 1 => {
         let (url, _) = strips.into_iter().next().unwrap_or_default();
         node(STATIC, &Component::Image(Image { url, width, height }))
      },
      crate::rounded::Shown::Strips(strips) => {
         let line = row(Space::None)?;
         for (url, strip_w) in strips {
            line.insert(
               &node(
                  STATIC,
                  &Component::Image(Image {
                     url,
                     width: strip_w,
                     height,
                  }),
               )?,
               None,
            );
         }
         Ok(line)
      },
   }
}

/// A section: an uppercase label over its rows, like Discord's settings.
pub fn section(label: &str) -> Result<Node, String> {
   let block = column(Space::Sm)?;
   block.insert(&text(label, TextStyle::Label)?, None);
   Ok(block)
}

/// A text box with its button on the right.
pub fn field_row(input_node: &Node, button: &Node) -> Result<Node, String> {
   let line = row(Space::Sm)?;
   line.insert(input_node, None);
   line.insert(button, None);
   Ok(line)
}

/// A switch with a muted line under it: the block and its switch. Sunbird
/// doesn't flip a switch on its own (only checkboxes), so the switch is kept
/// and redrawn with the new value.
pub fn switch_block(tag: u32, label: &str, on: bool, note: &str) -> Result<(Node, Node), String> {
   let block = column(Space::Xs)?;
   let switch = toggle(tag, label, on)?;
   block.insert(&switch, None);
   block.insert(&text(note, TextStyle::Muted)?, None);
   Ok((block, switch))
}

/// Discord's coloured badge, or plain text on a build without one.
pub fn badge(label: &str, color: u32) -> Result<Node, String> {
   Node::create_badge(STATIC, &Badge {
      text:  label.to_owned(),
      color: Some(color),
   })
   .or_else(|_| text(label, TextStyle::Body))
}
