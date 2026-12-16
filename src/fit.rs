//! EXPERIMENT (local only): photos made into rounded SVGs Sunbird will file.
//!
//! Sunbird files no icon SVG over 64 KiB. A photo small enough goes in as it
//! is; a bigger one is decoded, cropped to the shape it's shown at, scaled to
//! exactly its size on screen and encoded again as a JPEG, cut into strips
//! side by side when one SVG can't hold it all. The outer strips carry the
//! rounded corners, so the strips together look like one rounded photo.

use std::io::Cursor;

use jpeg_decoder::{
   CodingProcess,
   Decoder as JpegDecoder,
   PixelFormat,
};
use jpeg_encoder::{
   ColorType,
   Encoder,
};

use crate::proto::to_base64;

/// Sunbird files no icon SVG over this (`icons::register`).
pub const MAX_SVG_BYTES: usize = 64 * 1024;
/// What an SVG needs past its photo's base64: the tags, the clip path.
const SVG_OVERHEAD: usize = 1024;
/// The most JPEG bytes one SVG holds: base64 makes 4 bytes of every 3.
const MAX_JPEG_BYTES: usize = (MAX_SVG_BYTES - SVG_OVERHEAD) / 4 * 3;
/// How many strips a photo may be cut into: each takes one of Sunbird's
/// icon slots, so past this the quality goes down instead.
const MAX_STRIPS: u32 = 4;
/// The JPEG qualities tried, best first.
const QUALITIES: [u8; 4] = [88, 80, 70, 60];
/// The most pixels a picture is made at twice its drawn size: a 300x300
/// icon, a 240x360 poster, a 344x160 banner, under it; the game page's
/// 910x294 banner over.
const SHARP_PIXELS: u64 = 400_000;
/// The most pixels a photo may have to be decoded: Steam's 3840x1240 hero
/// art is well under it, and a bigger one would take too much memory and
/// time (Sunbird stops a plugin that runs 5 s of CPU at a stretch).
const MAX_PIXELS: u64 = 12_000_000;
/// What a picture with see-through parts is laid on before it's a JPEG:
/// Discord's dark page.
const BACKDROP: [u8; 3] = [0x2B, 0x2D, 0x31];

/// One rounded SVG and how wide it's drawn: a photo is one or more side by
/// side, each `height` tall.
pub struct Strip {
   pub svg:   String,
   pub width: u32,
}

/// The photo in `bytes` as rounded SVGs of `width` x `height` together, its
/// corners `radius` round. `icon`: a game's icon, rounded only when it's a
/// full square; one of another shape, or with see-through corners (a shape
/// of its own), is refused, and stays as it is.
pub fn rounded(
   bytes: &[u8],
   width: u32,
   height: u32,
   radius: u32,
   icon: bool,
) -> Result<Vec<Strip>, String> {
   let mime = image_type(bytes).ok_or("not a PNG, JPEG, GIF or WebP")?;
   let size = dimensions(bytes, mime);
   if icon {
      let (from_w, from_h) = size.ok_or("an icon of unknown size")?;
      if !same_shape(from_w, from_h, 1, 1) {
         return Err(format!("a {from_w}x{from_h} icon isn't square"));
      }
   }
   // A picture that may have see-through parts is looked at, for an icon's
   // corners, or to be made smaller.
   let see_through = mime != "image/jpeg";
   // Small enough as it is, and already the shape it's shown at (else the
   // SVG would have to crop it, and a renderer that doesn't leaves bars at
   // its sides): it goes in untouched.
   let fits_as_is = bytes.len() <= MAX_JPEG_BYTES
      && size.is_none_or(|(from_w, from_h)| same_shape(from_w, from_h, width, height))
      && !(icon && see_through);
   if fits_as_is {
      let svg = svg(
         mime,
         bytes,
         width,
         height,
         &clip(width, height, radius, true, true),
         true,
      );
      if svg.len() <= MAX_SVG_BYTES {
         return Ok(vec![Strip { svg, width }]);
      }
   }
   let sharp = sharpness(width, height);
   let (raw, channels, from_w, from_h) = decode(bytes, mime, width * sharp, height * sharp)?;
   if icon && !corners_solid(&raw, channels, from_w, from_h) {
      return Err("an icon with see-through corners".to_owned());
   }
   let pixels = to_rgb(&raw, channels);
   drop(raw);
   let scale = sharpness(width, height);
   let (pixels_w, pixels_h) = (width * scale, height * scale);
   let fitted = fill(&pixels, from_w, from_h, pixels_w, pixels_h)?;
   drop(pixels);
   for quality in QUALITIES {
      // As many strips as the whole photo's JPEG needs, a strip's share of
      // it each (strips come out a little bigger: each has its own headers).
      let whole = encode(&fitted, pixels_w, pixels_h, quality)?.len();
      let fewest = u32::try_from(whole.div_ceil(MAX_JPEG_BYTES))
         .unwrap_or(u32::MAX)
         .max(1);
      for strips in fewest..=MAX_STRIPS {
         if let Some(made) = cut(&fitted, width, height, scale, radius, strips, quality)? {
            return Ok(made);
         }
      }
   }
   Err(format!("{width}x{height} doesn't fit {MAX_STRIPS} SVGs"))
}

/// How many pixels a picture gets per pixel it's drawn at: twice for a small
/// one (posters, banners, icons), sharp on a HiDPI screen and smoother on any;
/// once for a big one (the game page's banner), which twice would cut into
/// more strips, each one more of Sunbird's icon slots.
pub const fn sharpness(width: u32, height: u32) -> u32 {
   if width as u64 * height as u64 * 4 <= SHARP_PIXELS {
      2
   } else {
      1
   }
}

/// `pixels` (RGB, `width` x `height` drawn, `scale` times that in pixels)
/// cut into `strips` strips, each a rounded SVG, or `None` when one of them is
/// too big.
fn cut(
   pixels: &[u8],
   width: u32,
   height: u32,
   scale: u32,
   radius: u32,
   strips: u32,
   quality: u8,
) -> Result<Option<Vec<Strip>>, String> {
   let mut made = Vec::new();
   let mut left = 0;
   for at in 0..strips {
      // Even widths; the last takes what's left.
      let right = if at + 1 == strips {
         width
      } else {
         width * (at + 1) / strips
      };
      let strip_w = right - left;
      if strip_w == 0 {
         return Ok(None);
      }
      // The strip's pixels: its drawn columns, `scale` times over.
      let (part_w, part_h, from) = (strip_w * scale, height * scale, left * scale);
      let mut part = Vec::with_capacity((part_w * part_h * 3) as usize);
      for y in 0..part_h {
         let row = ((y * width * scale + from) * 3) as usize;
         part.extend_from_slice(&pixels[row..row + (part_w * 3) as usize]);
      }
      let jpeg = encode(&part, part_w, part_h, quality)?;
      if jpeg.len() > MAX_JPEG_BYTES {
         return Ok(None);
      }
      let shape = clip(strip_w, height, radius, at == 0, at + 1 == strips);
      let svg = svg("image/jpeg", &jpeg, strip_w, height, &shape, false);
      if svg.len() > MAX_SVG_BYTES {
         return Ok(None);
      }
      made.push(Strip {
         svg,
         width: strip_w,
      });
      left = right;
   }
   Ok(Some(made))
}

/// An SVG of `width` x `height` showing `bytes` (a `mime` picture) through
/// the clip path `shape`. `crop`: the picture isn't that shape yet, so it's
/// scaled to cover it and cut down the middle.
fn svg(mime: &str, bytes: &[u8], width: u32, height: u32, shape: &str, crop: bool) -> String {
   let aspect = if crop { "xMidYMid slice" } else { "none" };
   format!(
      concat!(
         r#"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" "#,
         r#"width="{w}" height="{h}" viewBox="0 0 {w} {h}">"#,
         r#"<clipPath id="r"><path d="{shape}"/></clipPath>"#,
         r#"<image width="{w}" height="{h}" preserveAspectRatio="{aspect}" "#,
         r#"clip-path="url(#r)" xlink:href="data:{mime};base64,{data}"/></svg>"#
      ),
      w = width,
      h = height,
      shape = shape,
      aspect = aspect,
      mime = mime,
      data = to_base64(bytes),
   )
}

/// A `width` x `height` rectangle's outline, its left corners `radius` round
/// when `left`, its right ones when `right`.
fn clip(width: u32, height: u32, radius: u32, left: bool, right: bool) -> String {
   let radius = radius.min(width / 2).min(height / 2);
   let l = if left { radius } else { 0 };
   let r = if right { radius } else { 0 };
   let (w, h) = (width, height);
   format!(
      "M{l} 0H{}A{r} {r} 0 0 1 {w} {r}V{}A{r} {r} 0 0 1 {} {h}H{l}A{l} {l} 0 0 1 0 {}V{l}A{l} {l} \
       0 0 1 {l} 0Z",
      w - r,
      h - r,
      w - r,
      h - l,
   )
}

/// The image type `bytes` start like.
pub fn image_type(bytes: &[u8]) -> Option<&'static str> {
   match bytes {
      [0x89, b'P', b'N', b'G', ..] => Some("image/png"),
      [0xFF, 0xD8, ..] => Some("image/jpeg"),
      [b'G', b'I', b'F', ..] => Some("image/gif"),
      [
         b'R',
         b'I',
         b'F',
         b'F',
         _,
         _,
         _,
         _,
         b'W',
         b'E',
         b'B',
         b'P',
         ..,
      ] => Some("image/webp"),
      _ => None,
   }
}

/// Refuses a photo of `width` x `height` too big to decode.
fn check_size(width: u32, height: u32) -> Result<(), String> {
   if width == 0 || height == 0 || u64::from(width) * u64::from(height) > MAX_PIXELS {
      return Err(format!("{width}x{height}, too big to decode"));
   }
   Ok(())
}

/// Whether `from_w` x `from_h` is the shape of `width` x `height`, give or
/// take 1%.
fn same_shape(from_w: u32, from_h: u32, width: u32, height: u32) -> bool {
   let picture = u64::from(from_w) * u64::from(height);
   let wanted = u64::from(from_h) * u64::from(width);
   picture.abs_diff(wanted) * 100 <= wanted
}

/// The size `bytes` (a `mime` picture) says it is, read from its header.
fn dimensions(bytes: &[u8], mime: &str) -> Option<(u32, u32)> {
   match mime {
      "image/jpeg" => {
         let mut decoder = JpegDecoder::new(bytes);
         decoder.read_info().ok()?;
         let info = decoder.info()?;
         Some((u32::from(info.width), u32::from(info.height)))
      },
      "image/png" => {
         let reader = png::Decoder::new(Cursor::new(bytes)).read_info().ok()?;
         Some((reader.info().width, reader.info().height))
      },
      // WebP isn't decoded: its size isn't needed.
      "image/webp" => None,
      // GIF: its logical screen size, two little-endian u16s after "GIF89a".
      _ => {
         let size = bytes.get(6..10)?;
         Some((
            u32::from(u16::from_le_bytes([size[0], size[1]])),
            u32::from(u16::from_le_bytes([size[2], size[3]])),
         ))
      },
   }
}

/// Whether all four corners of `pixels` (`channels` per pixel, `width` x
/// `height`) are solid: a square icon's are, a shaped one's see-through.
fn corners_solid(pixels: &[u8], channels: usize, width: u32, height: u32) -> bool {
   // Only grey + alpha and RGBA have see-through parts.
   if channels != 2 && channels != 4 {
      return true;
   }
   let (w, h) = (width as usize, height as usize);
   [(0, 0), (w - 1, 0), (0, h - 1), (w - 1, h - 1)]
      .iter()
      .all(|(x, y)| {
         pixels
            .get((y * w + x) * channels + channels - 1)
            .is_some_and(|alpha| *alpha >= 250)
      })
}

/// The least size `from_w` x `from_h` can be scaled to that, cropped to the
/// shape of `width` x `height`, still covers it.
fn cover(from_w: u32, from_h: u32, width: u32, height: u32) -> (u32, u32) {
   let (from_w, from_h) = (u64::from(from_w.max(1)), u64::from(from_h.max(1)));
   let (width, height) = (u64::from(width), u64::from(height));
   // Scaled by the larger of width / from_w and height / from_h.
   let (w, h) = if width * from_h >= height * from_w {
      (width, (from_h * width).div_ceil(from_w))
   } else {
      ((from_w * height).div_ceil(from_h), height)
   };
   (
      u32::try_from(w).unwrap_or(u32::MAX),
      u32::try_from(h).unwrap_or(u32::MAX),
   )
}

/// `bytes` (a `mime` picture) as pixels, how many channels each (grey, grey
/// + alpha, RGB or RGBA), and their width and height: a size too big to
/// decode is refused before anything is decoded. A JPEG is decoded straight
/// at a half, a quarter or an eighth of its size when that still covers
/// `width` x `height`, which takes a fraction of the time and memory. WebP
/// isn't decoded (Steam and the XBOX Store don't serve it, and it would add
/// a decoder): one too big to go in as it is stays square.
fn decode(
   bytes: &[u8],
   mime: &str,
   width: u32,
   height: u32,
) -> Result<(Vec<u8>, usize, u32, u32), String> {
   let (pixels, channels, width, height) = match mime {
      "image/jpeg" => {
         let mut decoder = JpegDecoder::new(bytes);
         decoder.read_info().map_err(|err| format!("JPEG: {err}"))?;
         let info = decoder.info().ok_or("JPEG: no size")?;
         let (from_w, from_h) = (u32::from(info.width), u32::from(info.height));
         check_size(from_w, from_h)?;
         // Scaling a lossless JPEG garbles it in this decoder: left as it is.
         if info.coding_process == CodingProcess::Lossless {
            return Err("JPEG: lossless".to_owned());
         }
         // The least size that, cropped to the shape, still covers the
         // target, then the smallest of the decoder's scales (eighths: 1, 2,
         // 4, 8) that gives at least that on both sides. Asked for its exact
         // size, the decoder picks that scale (its own rule only needs one
         // side to cover).
         let (cover_w, cover_h) = cover(from_w, from_h, width, height);
         for eighths in [1, 2, 4, 8] {
            let (w, h) = (
               (from_w * eighths).div_ceil(8),
               (from_h * eighths).div_ceil(8),
            );
            if eighths == 8 || (w >= cover_w && h >= cover_h) {
               let to_u16 = |side: u32| u16::try_from(side).unwrap_or(u16::MAX);
               decoder
                  .scale(to_u16(w), to_u16(h))
                  .map_err(|err| format!("JPEG: {err}"))?;
               break;
            }
         }
         let pixels = decoder.decode().map_err(|err| format!("JPEG: {err}"))?;
         let info = decoder.info().ok_or("JPEG: no size")?;
         let channels = match info.pixel_format {
            PixelFormat::L8 => 1,
            PixelFormat::RGB24 => 3,
            // Rare in store art: left as it is.
            PixelFormat::L16 | PixelFormat::CMYK32 => {
               return Err(format!("JPEG: {:?} pixels", info.pixel_format));
            },
         };
         (
            pixels,
            channels,
            u32::from(info.width),
            u32::from(info.height),
         )
      },
      "image/png" => {
         let mut decoder = png::Decoder::new(Cursor::new(bytes));
         decoder.set_transformations(png::Transformations::normalize_to_color8());
         let mut reader = decoder.read_info().map_err(|err| format!("PNG: {err}"))?;
         check_size(reader.info().width, reader.info().height)?;
         let mut pixels = vec![0; reader.output_buffer_size()];
         let frame = reader
            .next_frame(&mut pixels)
            .map_err(|err| format!("PNG: {err}"))?;
         pixels.truncate(frame.buffer_size());
         let channels = match frame.color_type {
            png::ColorType::Grayscale => 1,
            png::ColorType::GrayscaleAlpha => 2,
            png::ColorType::Rgb => 3,
            png::ColorType::Rgba => 4,
            png::ColorType::Indexed => return Err("PNG: palette left".to_owned()),
         };
         (pixels, channels, frame.width, frame.height)
      },
      _ => return Err(format!("{mime} can't be made smaller")),
   };
   // Exactly the pixels the size says, or it's not used: anything else
   // would read past their end.
   let wanted = u64::from(width) * u64::from(height) * channels as u64;
   if !(1..=4).contains(&channels) || pixels.len() as u64 != wanted {
      return Err(format!(
         "{width}x{height}x{channels} decoded as {} bytes",
         pixels.len()
      ));
   }
   Ok((pixels, channels, width, height))
}

/// Pixels of `channels` (grey, grey + alpha, RGB or RGBA) as RGB, see-through
/// parts laid on [`BACKDROP`].
fn to_rgb(pixels: &[u8], channels: usize) -> Vec<u8> {
   if channels == 3 {
      return pixels.to_vec();
   }
   let mut rgb = Vec::with_capacity(pixels.len() / channels * 3);
   for pixel in pixels.chunks_exact(channels) {
      let (colour, alpha) = match channels {
         1 => ([pixel[0]; 3], 255),
         2 => ([pixel[0]; 3], pixel[1]),
         _ => ([pixel[0], pixel[1], pixel[2]], pixel[3]),
      };
      for (value, under) in colour.iter().zip(BACKDROP) {
         let mixed = (u32::from(*value) * u32::from(alpha)
            + u32::from(under) * (255 - u32::from(alpha))
            + 127)
            / 255;
         rgb.push(u8::try_from(mixed).unwrap_or(u8::MAX));
      }
   }
   rgb
}

/// `pixels` (RGB, `from_w` x `from_h`) scaled to cover `width` x `height`
/// and cut down the middle to it: each pixel the average of the ones it
/// covers.
fn fill(
   pixels: &[u8],
   from_w: u32,
   from_h: u32,
   width: u32,
   height: u32,
) -> Result<Vec<u8>, String> {
   if (pixels.len() as u64) < u64::from(from_w) * u64::from(from_h) * 3 {
      return Err("fewer pixels than the size says".to_owned());
   }
   let (from_w, from_h) = (u64::from(from_w.max(1)), u64::from(from_h.max(1)));
   let (to_w, to_h) = (u64::from(width.max(1)), u64::from(height.max(1)));
   // The part of the source that's kept, the photo's middle, in the
   // target's shape.
   let (crop_w, crop_h) = if from_w * to_h > from_h * to_w {
      (from_h * to_w / to_h, from_h)
   } else {
      (from_w, from_w * to_h / to_w)
   };
   let (crop_w, crop_h) = (crop_w.max(1), crop_h.max(1));
   let (crop_x, crop_y) = ((from_w - crop_w) / 2, (from_h - crop_h) / 2);
   let mut out = Vec::with_capacity((to_w * to_h * 3) as usize);
   for y in 0..to_h {
      let top = crop_y + y * crop_h / to_h;
      let bottom = (crop_y + (y + 1) * crop_h / to_h).max(top + 1).min(from_h);
      for x in 0..to_w {
         let left = crop_x + x * crop_w / to_w;
         let right = (crop_x + (x + 1) * crop_w / to_w).max(left + 1).min(from_w);
         let mut sum = [0u64; 3];
         for sy in top..bottom {
            let row = (sy * from_w) as usize * 3;
            for sx in left..right {
               let at = row + sx as usize * 3;
               for (total, value) in sum.iter_mut().zip(&pixels[at..at + 3]) {
                  *total += u64::from(*value);
               }
            }
         }
         let count = (bottom - top) * (right - left);
         for total in sum {
            out.push(u8::try_from((total + count / 2) / count).unwrap_or(u8::MAX));
         }
      }
   }
   Ok(out)
}

/// `pixels` (RGB) as a JPEG of `quality`.
fn encode(pixels: &[u8], width: u32, height: u32, quality: u8) -> Result<Vec<u8>, String> {
   let mut jpeg = Vec::new();
   let (w, h) = (
      u16::try_from(width).map_err(|_| "too wide")?,
      u16::try_from(height).map_err(|_| "too tall")?,
   );
   Encoder::new(&mut jpeg, quality)
      .encode(pixels, w, h, ColorType::Rgb)
      .map_err(|err| format!("JPEG out: {err}"))?;
   Ok(jpeg)
}

#[cfg(test)]
mod tests {
   use super::*;

   /// A noisy RGB picture, hard to compress, like a busy photo.
   fn noise(width: u32, height: u32) -> Vec<u8> {
      let mut seed = 0x2545_F491_u32;
      (0..width * height * 3)
         .map(|_| {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            u8::try_from(seed & 0xFF).unwrap_or(0)
         })
         .collect()
   }

   #[test]
   fn a_big_photo_is_cut_into_strips_that_each_fit() {
      // Steam's hero art is 3840x1240; a quarter of that keeps the test quick.
      let photo = encode(&noise(960, 310), 960, 310, 95).unwrap();
      assert!(photo.len() > MAX_JPEG_BYTES);
      let strips = rounded(&photo, 910, 294, 10, false).unwrap();
      assert!(!strips.is_empty() && strips.len() <= MAX_STRIPS as usize);
      assert_eq!(strips.iter().map(|strip| strip.width).sum::<u32>(), 910);
      for strip in &strips {
         assert!(strip.svg.len() <= MAX_SVG_BYTES, "{}", strip.svg.len());
         assert!(strip.svg.contains("data:image/jpeg;base64,"));
      }
   }

   #[test]
   fn a_big_grey_jpeg_is_made_without_a_panic() {
      // A grey JPEG decodes to one channel whatever is asked for.
      let grey: Vec<u8> = noise(400, 300).chunks(3).map(|pixel| pixel[0]).collect();
      let mut photo = Vec::new();
      Encoder::new(&mut photo, 95)
         .encode(&grey, 400, 300, ColorType::Luma)
         .unwrap();
      assert!(photo.len() > MAX_JPEG_BYTES);
      let strips = rounded(&photo, 200, 150, 10, false).unwrap();
      assert_eq!(strips.iter().map(|strip| strip.width).sum::<u32>(), 200);
   }

   #[test]
   fn a_big_jpeg_is_decoded_at_the_least_scale_that_covers() {
      // 1/8 of 1600x900 is 200x113, short of 210 wide: 1/4 (400x225) it is.
      let photo = encode(&noise(1600, 900), 1600, 900, 90).unwrap();
      let (_, channels, w, h) = decode(&photo, "image/jpeg", 210, 100).unwrap();
      assert_eq!((channels, w, h), (3, 400, 225));
      // 1/8 covers 150x80.
      let (_, _, w, h) = decode(&photo, "image/jpeg", 150, 80).unwrap();
      assert_eq!((w, h), (200, 113));
   }

   #[test]
   fn a_photo_too_big_to_decode_is_refused() {
      assert!(check_size(20_000, 20_000).is_err());
      assert!(check_size(0, 10).is_err());
      assert!(check_size(3840, 1240).is_ok());
   }

   /// An RGBA PNG of `size` x `size`, its corners see-through when `shaped`.
   fn png_icon(size: u32, shaped: bool) -> Vec<u8> {
      let mut pixels = Vec::new();
      for y in 0..size {
         for x in 0..size {
            let corner = (x == 0 || x == size - 1) && (y == 0 || y == size - 1);
            pixels.extend_from_slice(&[200, 100, 50, if shaped && corner { 0 } else { 255 }]);
         }
      }
      let mut out = Vec::new();
      let mut encoder = png::Encoder::new(&mut out, size, size);
      encoder.set_color(png::ColorType::Rgba);
      encoder.set_depth(png::BitDepth::Eight);
      encoder
         .write_header()
         .unwrap()
         .write_image_data(&pixels)
         .unwrap();
      out
   }

   #[test]
   fn a_photo_of_another_shape_is_cropped_to_it() {
      // 16:9 into a 2.15:1 banner: cut to the banner's shape here, so no
      // renderer leaves bars at its sides.
      let photo = encode(&noise(160, 90), 160, 90, 80).unwrap();
      let strips = rounded(&photo, 172, 80, 10, false).unwrap();
      assert_eq!(strips.len(), 1);
      assert!(strips[0].svg.contains(r#"preserveAspectRatio="none""#));
      assert!(!strips[0].svg.contains(&to_base64(&photo)));
   }

   #[test]
   fn only_a_full_square_icon_is_rounded() {
      assert!(rounded(&png_icon(64, false), 156, 156, 10, true).is_ok());
      assert!(rounded(&png_icon(64, true), 156, 156, 10, true).is_err());
      let wide = encode(&noise(80, 40), 80, 40, 80).unwrap();
      assert!(rounded(&wide, 156, 156, 10, true).is_err());
      // A square JPEG has no see-through parts.
      let square = encode(&noise(64, 64), 64, 64, 80).unwrap();
      assert!(rounded(&square, 156, 156, 10, true).is_ok());
   }

   #[test]
   fn a_small_photo_goes_in_as_it_is() {
      let photo = encode(&noise(40, 60), 40, 60, 80).unwrap();
      let strips = rounded(&photo, 120, 180, 10, false).unwrap();
      assert_eq!(strips.len(), 1);
      assert!(strips[0].svg.contains("xMidYMid slice"));
      assert!(strips[0].svg.contains(&to_base64(&photo)));
   }

   #[test]
   fn only_the_outer_corners_are_round() {
      assert_eq!(
         clip(100, 50, 10, true, false),
         "M10 0H100A0 0 0 0 1 100 0V50A0 0 0 0 1 100 50H10A10 10 0 0 1 0 40V10A10 10 0 0 1 10 0Z"
      );
      // A radius past half the short side is cut to it.
      assert!(clip(12, 12, 10, true, true).starts_with("M6 0H6A6 6"));
   }

   #[test]
   fn filling_crops_the_middle() {
      // Left half black, right half white, 4x2 into a 1x1 square: the
      // square's middle (columns 1-2) averages grey.
      let mut pixels = Vec::new();
      for _ in 0..2 {
         pixels.extend_from_slice(&[0; 6]);
         pixels.extend_from_slice(&[255; 6]);
      }
      assert_eq!(fill(&pixels, 4, 2, 1, 1).unwrap(), vec![128, 128, 128]);
      // 2x1 into 2x1 keeps every pixel.
      assert_eq!(fill(&[1, 2, 3, 4, 5, 6], 2, 1, 2, 1).unwrap(), vec![
         1, 2, 3, 4, 5, 6
      ]);
      // Too few pixels for the size is an error, not a read past the end.
      assert!(fill(&[0; 5], 2, 1, 1, 1).is_err());
   }

   #[test]
   fn see_through_parts_lie_on_the_backdrop() {
      assert_eq!(to_rgb(&[10, 20, 30, 0], 4), BACKDROP.to_vec());
      assert_eq!(to_rgb(&[10, 20, 30, 255], 4), vec![10, 20, 30]);
      assert_eq!(to_rgb(&[7], 1), vec![7, 7, 7]);
   }
}
