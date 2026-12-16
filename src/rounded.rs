//! EXPERIMENT (local only, not for release): photos with rounded corners.
//!
//! Sunbird draws a page picture with square corners and has no radius
//! option. But a picture whose source isn't a URL is read through Discord's
//! asset loader, which Sunbird hooks to serve the SVG icons plugins hand it,
//! filed under `sunbird/icons/<FNV-1a of the SVG, hex>.svg` when one is first
//! drawn. So a photo can be downloaded, put in an SVG with a rounded clip,
//! drawn once as an icon (which files it), and from then on shown as a
//! picture from that path.
//!
//! Kept quick: photos download a few at a time, each address once whatever
//! sizes it's shown at; each SVG is drawn as soon as its photo is in, and all
//! the ones drawn meanwhile are shown together after one short wait.
//!
//! This leans on Sunbird's private icon path and on Discord's SVG renderer
//! drawing an embedded raster `<image>`: either may change with any update.

use std::{
   cell::RefCell,
   collections::{
      BTreeMap,
      BTreeSet,
   },
   rc::Rc,
};

use crate::{
   DEFER_ROUND,
   layout::PIECE_PX,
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
         now,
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
/// The corners' radius, the menu's frames' own: their corner piece is a
/// quarter circle of 12 in a 24-unit box drawn [`PIECE_PX`] wide.
const RADIUS_PX: u32 = PIECE_PX / 2;
/// How many photos download at once.
const WORKERS: u64 = 4;
/// `host::defer` id of the pass that shows filed SVGs (below it, workers).
const FILER: u64 = u64::MAX;
/// How long drawn icons stay before their paths are used: Sunbird files an
/// icon when Discord first draws it, a frame or two after it's added.
const FILE_WAIT_MS: u32 = 120;
/// Sunbird keeps every icon filed until Discord closes, in 1,024 slots shared
/// by all plugins, and a plugin can't take one back: past this many, new
/// pictures stay square, and the ones already rounded keep theirs.
const MAX_SLOTS: usize = 300;
/// A downloaded photo unused this long is let go (its rounded copies stay):
/// a new size of it downloads it again.
const PHOTO_IDLE_MS: u64 = 5 * 60 * 1000;
/// A picture unused this long is forgotten. Shown again, it's made again,
/// and as the same SVG it gets the slot it had, not a new one.
const FORGET_IDLE_MS: u64 = 30 * 60 * 1000;
/// How often the idle ones are looked for.
const SWEEP_EVERY_MS: u64 = 60 * 1000;
/// The smallest picture worth rounding (spacers are blank 0-1px pictures).
const MIN_SIDE: u32 = 24;

/// A photo's download, by address.
enum Photo {
   Loading,
   Ready(Rc<Vec<u8>>),
   Failed,
}

/// A picture at one size, by `<w>x<h>:<url>`.
enum Round {
   /// Waiting for its photo (or for a menu to draw it in).
   Waiting,
   /// Drawn as an icon: the path it's filed under, used after the wait.
   Filing(String),
   /// Filed: the path to show instead of the URL.
   Filed(String),
   /// Too big or not an image: stays square.
   Failed,
}

#[derive(Default)]
struct Rounding {
   photos:   BTreeMap<String, Photo>,
   rounds:   BTreeMap<String, Round>,
   /// The size each address was first asked at, for a smaller copy when its
   /// photo is too big.
   sizes:    BTreeMap<String, (u32, u32)>,
   queue:    Vec<String>,
   workers:  u64,
   filing:   bool,
   /// A row at the foot of the open menu where SVGs are drawn as icons once,
   /// and the icons drawn there for the batch being filed.
   warm:     Option<Node>,
   drawn:    Vec<Node>,
   /// When each address was last shown (`now()`, ms).
   used:     BTreeMap<String, u64>,
   /// The icon paths filed so far: the Sunbird slots taken.
   slots:    BTreeSet<String>,
   swept_at: u64,
}

thread_local! {
   static ROUNDING: RefCell<Rounding> = RefCell::default();
}

/// The source to draw `url` from at `width` x `height`: its rounded copy once
/// filed, else the URL itself (and the rounded copy is made).
pub fn source(url: &str, width: u32, height: u32) -> String {
   if !url.starts_with("https://") || width < MIN_SIDE || height < MIN_SIDE {
      return url.to_owned();
   }
   let key = format!("{width}x{height}:{url}");
   let filed = ROUNDING.with_borrow_mut(|rounding| {
      let at = now();
      rounding.used.insert(url.to_owned(), at);
      sweep(rounding, at);
      if let Some(Round::Filed(path)) = rounding.rounds.get(&key) {
         return Some(path.clone());
      }
      if !rounding.rounds.contains_key(&key) {
         rounding.rounds.insert(key, Round::Waiting);
         rounding
            .sizes
            .entry(url.to_owned())
            .or_insert((width, height));
         if !rounding.photos.contains_key(url) {
            rounding.photos.insert(url.to_owned(), Photo::Loading);
            rounding.queue.push(url.to_owned());
         }
      }
      None
   });
   filed.unwrap_or_else(|| {
      start();
      url.to_owned()
   })
}

/// The menu's warm-up row (or `None` once the menu is gone).
pub fn set_warm(row: Option<Node>) {
   ROUNDING.with_borrow_mut(|rounding| {
      rounding.warm = row;
      rounding.drawn.clear();
      // Icons drawn in a closed menu were never filed: draw them again.
      for round in rounding.rounds.values_mut() {
         if matches!(round, Round::Filing(_)) {
            *round = Round::Waiting;
         }
      }
   });
   start();
}

/// A download worker or the filer, by `host::defer` id.
pub async fn run(id: u64) {
   if id == FILER {
      file_drawn().await;
   } else {
      download_queued().await;
   }
}

/// Starts workers for what's queued, and draws what's ready.
fn start() {
   let (workers, file) = ROUNDING.with_borrow_mut(|rounding| {
      let wanted = (rounding.queue.len() as u64).min(WORKERS);
      let more = wanted.saturating_sub(rounding.workers);
      rounding.workers += more;
      (more, draw_ready(rounding))
   });
   for worker in 0..workers {
      defer(DEFER_ROUND, worker);
   }
   if file {
      defer(DEFER_ROUND, FILER);
   }
}

/// One worker: downloads queued photos until none are left, drawing each
/// picture as soon as its photo is in.
async fn download_queued() {
   loop {
      let next = ROUNDING.with_borrow_mut(|rounding| {
         let url = rounding.queue.pop()?;
         let size = rounding.sizes.get(&url).copied();
         Some((url, size))
      });
      let Some((url, size)) = next else {
         break;
      };
      let photo = match photo_bytes(&url, size).await {
         Ok(bytes) => Photo::Ready(Rc::new(bytes)),
         Err(err) => {
            write(Level::Debug, &format!("rounded {url}: {err}"));
            Photo::Failed
         },
      };
      let file = ROUNDING.with_borrow_mut(|rounding| {
         rounding.photos.insert(url, photo);
         draw_ready(rounding)
      });
      if file {
         defer(DEFER_ROUND, FILER);
      }
   }
   ROUNDING.with_borrow_mut(|rounding| rounding.workers = rounding.workers.saturating_sub(1));
}

/// Draws every waiting picture whose photo is in as an icon in the warm-up
/// row. Gives whether the filer should start: something was drawn and it
/// isn't running.
fn draw_ready(rounding: &mut Rounding) -> bool {
   let Some(warm) = rounding.warm.take() else {
      return false;
   };
   let waiting: Vec<String> = rounding
      .rounds
      .iter()
      .filter(|(_, round)| matches!(round, Round::Waiting))
      .map(|(key, _)| key.clone())
      .collect();
   let mut drew = false;
   for key in waiting {
      let Some((width, height, url)) = parse_key(&key) else {
         continue;
      };
      let svg = match rounding.photos.get(url) {
         Some(Photo::Ready(bytes)) => build_svg(bytes, width, height),
         Some(Photo::Failed) => Err("no photo".to_owned()),
         _ => continue,
      };
      let round = match svg {
         Ok(svg) => {
            let path = filed_path(&svg);
            if rounding.slots.len() >= MAX_SLOTS && !rounding.slots.contains(&path) {
               Round::Failed
            } else if let Ok(icon) = Node::create(STATIC, &Component::Icon(Icon::Svg(svg))) {
               warm.insert(&icon, None);
               rounding.drawn.push(icon);
               rounding.slots.insert(path.clone());
               drew = true;
               Round::Filing(path)
            } else {
               continue;
            }
         },
         Err(err) => {
            write(Level::Debug, &format!("rounded {url}: {err}"));
            Round::Failed
         },
      };
      rounding.rounds.insert(key, round);
   }
   rounding.warm = Some(warm);
   let start = drew && !rounding.filing;
   if start {
      rounding.filing = true;
   }
   start
}

/// Lets go of photos and pictures that have gone unused, so memory goes to
/// the ones shown all the time.
fn sweep(rounding: &mut Rounding, at: u64) {
   if at.saturating_sub(rounding.swept_at) < SWEEP_EVERY_MS {
      return;
   }
   rounding.swept_at = at;
   let idle = |limit: u64| -> Vec<String> {
      rounding
         .used
         .iter()
         .filter(|(_, used)| at.saturating_sub(**used) >= limit)
         .map(|(url, _)| url.clone())
         .collect()
   };
   let forgotten = idle(FORGET_IDLE_MS);
   let resting = idle(PHOTO_IDLE_MS);
   let of = |key: &str, url: &str| parse_key(key).is_some_and(|(_, _, of)| of == url);
   for url in &forgotten {
      rounding.used.remove(url);
      rounding.sizes.remove(url);
      rounding.photos.remove(url);
      // One being filed is kept: the filer still has it to show.
      rounding
         .rounds
         .retain(|key, round| !of(key, url) || matches!(round, Round::Filing(_)));
   }
   for url in resting {
      let waiting = rounding
         .rounds
         .iter()
         .any(|(key, round)| matches!(round, Round::Waiting) && of(key, &url));
      if !waiting && matches!(rounding.photos.get(&url), Some(Photo::Ready(_))) {
         rounding.photos.remove(&url);
      }
   }
}
/// `<w>x<h>:<url>` split up.
fn parse_key(key: &str) -> Option<(u32, u32, &str)> {
   let (size, url) = key.split_once(':')?;
   let (width, height) = size.split_once('x')?;
   Some((width.parse().ok()?, height.parse().ok()?, url))
}

/// Waits for the drawn icons to be filed, then shows them all with one
/// redraw and clears the warm-up row. Anything drawn during the wait goes in
/// the next pass.
async fn file_drawn() {
   sleep(FILE_WAIT_MS).await;
   let again = ROUNDING.with_borrow_mut(|rounding| {
      for round in rounding.rounds.values_mut() {
         if let Round::Filing(path) = round {
            *round = Round::Filed(std::mem::take(path));
         }
      }
      if let Some(warm) = rounding.warm.as_ref() {
         for icon in rounding.drawn.drain(..) {
            warm.remove(&icon);
         }
      }
      rounding.filing = false;
      draw_ready(rounding)
   });
   refresh_page();
   if again {
      defer(DEFER_ROUND, FILER);
   }
}

/// The photo at `url`, or a smaller copy at `size` when it's too big to fit.
async fn photo_bytes(url: &str, size: Option<(u32, u32)>) -> Result<Vec<u8>, String> {
   let bytes = download(url).await?;
   if bytes.len() <= MAX_PHOTO_BYTES {
      return Ok(bytes);
   }
   let (width, height) = size.ok_or("too big, and no size to shrink it to")?;
   let small = smaller(url, width, height)
      .await
      .ok_or_else(|| format!("{} bytes, too big, and no smaller copy", bytes.len()))?;
   let bytes = download(&small).await?;
   if bytes.len() > MAX_PHOTO_BYTES {
      return Err(format!("{} bytes even made smaller", bytes.len()));
   }
   Ok(bytes)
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

/// `bytes` (a photo) in an SVG of `width` x `height`, its corners rounded like
/// the menu's frames.
fn build_svg(bytes: &[u8], width: u32, height: u32) -> Result<String, String> {
   let mime = image_type(bytes).ok_or("not a PNG, JPEG, GIF or WebP")?;
   let radius = RADIUS_PX.min(width.min(height) / 2);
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
