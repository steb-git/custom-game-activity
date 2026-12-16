//! EXPERIMENT (local only, not for release): photos with rounded corners.
//!
//! Sunbird draws a page picture with square corners and has no radius
//! option. But a picture whose source isn't a URL is read through Discord's
//! asset loader, which Sunbird hooks to serve the SVG icons plugins hand it,
//! filed under `sunbird/icons/<FNV-1a of the SVG, hex>.svg`. So a photo can be
//! downloaded, put in an SVG with a rounded clip, drawn once as an icon (which
//! files it), and from then on shown as a picture from that path.
//!
//! This leans on Sunbird's private icon path and on Discord's SVG renderer
//! drawing an embedded raster `<image>`: either may change with any update.

use std::{
   cell::RefCell,
   collections::BTreeMap,
};

use crate::{
   DEFER_ROUND,
   menu::{
      STATIC,
      refresh_page,
   },
   proto::to_base64,
   state::with,
   stores::{
      MEDIA_PROXY,
      external_asset,
   },
   sunbird::plugin::{
      host::{
         defer,
         sleep,
      },
      http::{
         Method,
         Request,
         fetch,
      },
      log::{
         Level,
         write,
      },
      types::Icon,
      ui::{
         Component,
         Node,
      },
   },
};

/// Where Sunbird files plugin icons.
const ICON_PREFIX: &str = "sunbird/icons/";
/// Sunbird files no icon SVG over 64 KiB (`icons::register`): one a photo
/// is put in must stay under it, or its path never exists and the picture
/// shows blank.
const MAX_SVG_BYTES: usize = 64 * 1024;
/// Base64 grows a photo by a third, and the SVG around it needs a little
/// room: a photo over this can't fit.
const MAX_PHOTO_BYTES: usize = 48_000;
/// How long a warm-up icon stays drawn before its path is used.
const FILE_WAIT_MS: u32 = 400;
/// The smallest picture worth rounding (spacers are blank 0-1px pictures).
const MIN_SIDE: u32 = 24;

enum Round {
   /// Asked for, not fetched yet.
   Pending,
   /// The SVG, waiting to be drawn once as an icon.
   Ready(String),
   /// Filed: the path to show instead of the URL.
   Filed(String),
   /// Too big, not an image, or the download failed: stays square.
   Failed,
}

#[derive(Default)]
struct Rounding {
   by_key:  BTreeMap<String, Round>,
   queue:   Vec<(String, String, u32, u32)>,
   running: bool,
   /// A row at the foot of the open menu where SVGs are drawn as icons once.
   warm:    Option<Node>,
}

thread_local! {
   static ROUNDING: RefCell<Rounding> = RefCell::default();
}

/// The source to draw `url` from at `width` x `height`: its rounded copy once
/// filed, else the URL itself (and the rounded copy is asked for).
pub fn source(url: &str, width: u32, height: u32) -> String {
   if !url.starts_with("https://") || width < MIN_SIDE || height < MIN_SIDE {
      return url.to_owned();
   }
   let key = format!("{width}x{height}:{url}");
   let (shown, start) = ROUNDING.with_borrow_mut(|rounding| {
      match rounding.by_key.get(&key) {
         Some(Round::Filed(path)) => (path.clone(), false),
         Some(_) => (url.to_owned(), false),
         None => {
            rounding.by_key.insert(key.clone(), Round::Pending);
            rounding.queue.push((key, url.to_owned(), width, height));
            let start = !rounding.running;
            rounding.running = true;
            (url.to_owned(), start)
         },
      }
   });
   if start {
      defer(DEFER_ROUND, 0);
   }
   shown
}

/// The menu's warm-up row (or `None` once the menu is gone).
pub fn set_warm(row: Option<Node>) {
   let start = ROUNDING.with_borrow_mut(|rounding| {
      rounding.warm = row;
      let waiting = rounding
         .by_key
         .values()
         .any(|round| matches!(round, Round::Ready(_)));
      let start = waiting && rounding.warm.is_some() && !rounding.running;
      if start {
         rounding.running = true;
      }
      start
   });
   if start {
      defer(DEFER_ROUND, 0);
   }
}

/// Fetches what's queued, then files the SVGs through the warm-up row.
pub async fn run() {
   loop {
      let next = ROUNDING.with_borrow_mut(|rounding| rounding.queue.pop());
      let Some((key, url, width, height)) = next else {
         break;
      };
      let round = match rounded_svg(&url, width, height).await {
         Ok(svg) => Round::Ready(svg),
         Err(err) => {
            write(Level::Debug, &format!("rounded {url}: {err}"));
            Round::Failed
         },
      };
      ROUNDING.with_borrow_mut(|rounding| rounding.by_key.insert(key, round));
   }
   file_ready().await;
   ROUNDING.with_borrow_mut(|rounding| rounding.running = false);
   // Asked for while this ran.
   let more = ROUNDING.with_borrow(|rounding| !rounding.queue.is_empty());
   if more {
      ROUNDING.with_borrow_mut(|rounding| rounding.running = true);
      defer(DEFER_ROUND, 0);
   }
}

/// Draws every ready SVG once as an icon, so Sunbird files it, then shows
/// the filed paths.
async fn file_ready() {
   let drawn = ROUNDING.with_borrow(|rounding| {
      let warm = rounding.warm.as_ref()?;
      let mut drawn = Vec::new();
      for (key, round) in &rounding.by_key {
         if let Round::Ready(svg) = round
            && let Ok(icon) = Node::create(STATIC, &Component::Icon(Icon::Svg(svg.clone())))
         {
            warm.insert(&icon, None);
            drawn.push((key.clone(), icon, filed_path(svg)));
         }
      }
      Some(drawn)
   });
   let Some(drawn) = drawn.filter(|drawn| !drawn.is_empty()) else {
      return;
   };
   sleep(FILE_WAIT_MS).await;
   ROUNDING.with_borrow_mut(|rounding| {
      for (key, icon, path) in drawn {
         if let Some(warm) = rounding.warm.as_ref() {
            warm.remove(&icon);
         }
         rounding.by_key.insert(key, Round::Filed(path));
      }
   });
   refresh_page();
}

/// The photo at `url` in an SVG of `width` x `height` with rounded corners.
async fn rounded_svg(url: &str, width: u32, height: u32) -> Result<String, String> {
   let mut bytes = download(url).await?;
   // Too big to fit: the same picture at the size it's shown, as a JPEG.
   if bytes.len() > MAX_PHOTO_BYTES {
      let small = smaller(url, width, height)
         .await
         .ok_or_else(|| format!("{} bytes, too big, and no smaller copy", bytes.len()))?;
      bytes = download(&small).await?;
      if bytes.len() > MAX_PHOTO_BYTES {
         return Err(format!("{} bytes even made smaller", bytes.len()));
      }
   }
   build_svg(&bytes, width, height)
}

/// The address of a smaller copy of `url` at `width` x `height`: the XBOX
/// Store resizes its own pictures; anything else goes through Discord's media
/// proxy, once Discord has taken it as an external asset of the game shown.
async fn smaller(url: &str, width: u32, height: u32) -> Option<String> {
   if url.contains("store-images.s-microsoft.com") {
      let base = url.split('?').next()?;
      return Some(format!("{base}?w={width}&h={height}&q=70&mode=crop"));
   }
   let app = with(|state| {
      state
         .page
         .as_ref()
         .and_then(|page| page.viewing.as_ref())
         .map(|(_, game)| game.id.clone())
         .or_else(|| state.config.active_id().map(str::to_owned))
   })
   .flatten()?;
   let key = external_asset(&app, url).await?;
   let path = key.strip_prefix("mp:")?;
   let joiner = if path.contains('?') { '&' } else { '?' };
   Some(format!(
      "{MEDIA_PROXY}{path}{joiner}width={width}&height={height}&format=jpeg"
   ))
}

/// The bytes at `url`.
async fn download(url: &str) -> Result<Vec<u8>, String> {
   let response = fetch(Request {
      method:  Method::Get,
      url:     url.to_owned(),
      headers: vec![],
      body:    None,
   })
   .await
   .map_err(|err| format!("{err:?}"))?;
   if response.status >= 400 {
      return Err(format!("HTTP {}", response.status));
   }
   Ok(response.body)
}

/// `bytes` (a photo) in an SVG of `width` x `height` with rounded corners.
fn build_svg(bytes: &[u8], width: u32, height: u32) -> Result<String, String> {
   let mime = image_type(bytes).ok_or("not a PNG, JPEG, GIF or WebP")?;
   let radius = (width.min(height) / 10).clamp(4, 16);
   // Drawn at twice the size, so it stays sharp on a high-density screen.
   let svg = format!(
      concat!(
         r#"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" "#,
         r#"width="{w2}" height="{h2}" viewBox="0 0 {w} {h}">"#,
         r#"<clipPath id="r"><rect width="{w}" height="{h}" rx="{r}" ry="{r}"/></clipPath>"#,
         r#"<image width="{w}" height="{h}" preserveAspectRatio="xMidYMid slice" "#,
         // The photo once only: `xlink:href`, which every SVG reader takes.
         r#"clip-path="url(#r)" xlink:href="data:{mime};base64,{data}"/></svg>"#
      ),
      w = width,
      h = height,
      w2 = width * 2,
      h2 = height * 2,
      r = radius,
      mime = mime,
      data = to_base64(bytes),
   );
   if svg.len() > MAX_SVG_BYTES {
      return Err(format!(
         "{} bytes of SVG, over Sunbird's icon limit",
         svg.len()
      ));
   }
   Ok(svg)
}

/// The image type `bytes` start like.
fn image_type(bytes: &[u8]) -> Option<&'static str> {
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

/// Where Sunbird files `svg` (its `icons::register`): FNV-1a of the source.
fn filed_path(svg: &str) -> String {
   let hash = svg.bytes().fold(0xCBF2_9CE4_8422_2325_u64, |hash, byte| {
      (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01B3)
   });
   format!("{ICON_PREFIX}{hash:016x}.svg")
}
