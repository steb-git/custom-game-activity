//! EXPERIMENT (local only, not for release): photos with rounded corners.
//!
//! Sunbird draws a page picture with square corners and has no radius
//! option. But a picture whose source isn't a URL is read through Discord's
//! asset loader, which Sunbird hooks to serve the SVG icons plugins hand it,
//! filed under `sunbird/icons/<FNV-1a of the SVG, hex>.svg` when one is first
//! drawn. So a photo can be downloaded, put in an SVG with a rounded clip
//! ([`crate::fit`]), drawn once as an icon (which files it), and from then on
//! shown as a picture from that path: one, or a few side by side for a big
//! photo.
//!
//! Kept quick: photos download a few at a time, each address once whatever
//! sizes it's shown at; each picture is drawn as soon as it's made, and the
//! ones drawn meanwhile are shown together after one short wait. Kept small:
//! photos and pictures unused for a while are let go.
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
   fit::{
      Strip,
      rounded,
   },
   layout::PIECE_PX,
   menu::{
      STATIC,
      refresh_page,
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
/// The corners' radius, the menu's frames' own: their corner piece is a
/// quarter circle of 12 in a 24-unit box drawn [`PIECE_PX`] wide.
const RADIUS_PX: u32 = PIECE_PX / 2;
/// The largest photo downloaded: Steam's hero art is well under it.
const MAX_DOWNLOAD_BYTES: usize = 6 * 1024 * 1024;
/// How many photos download (and are made into pictures) at once.
const WORKERS: u64 = 4;
/// `host::defer` id of the pass that shows filed pictures (below it, the
/// workers).
const FILER: u64 = u64::MAX;
/// How long drawn icons stay before their paths are used: Sunbird files an
/// icon when Discord first draws it, a frame or two after it's added.
const FILE_WAIT_MS: u32 = 120;
/// The smallest picture worth rounding (spacers are blank 0-1px pictures).
const MIN_SIDE: u32 = 24;
/// Sunbird keeps every icon filed until Discord closes, in 1,024 slots shared
/// by all plugins, and a plugin can't take one back: past this many, new
/// pictures stay square, and the ones already rounded keep theirs.
const MAX_SLOTS: usize = 300;
/// A downloaded photo unused this long is let go (its pictures stay): a new
/// size of it downloads it again.
const PHOTO_IDLE_MS: u64 = 5 * 60 * 1000;
/// A picture unused this long is forgotten. Shown again, it's made again,
/// and as the same SVGs it gets the slots it had, not new ones.
const FORGET_IDLE_MS: u64 = 30 * 60 * 1000;
/// How often the idle ones are looked for.
const SWEEP_EVERY_MS: u64 = 60 * 1000;

/// How to draw a picture: its address, or its rounded strips' filed paths
/// and widths, side by side.
pub enum Shown {
   Url(String),
   Strips(Vec<(String, u32)>),
}

/// A photo's download, by address.
enum Photo {
   Loading,
   Ready(Rc<Vec<u8>>),
   Failed,
}

/// One rounded SVG to file, where it'll be filed, and how wide it's drawn.
struct Piece {
   svg:   String,
   path:  String,
   width: u32,
}

/// A picture at one size, by `<w>x<h>:<url>`.
enum Round {
   /// Waiting for its photo, or to be made.
   Waiting,
   /// Made, waiting for a menu to draw it in.
   Made(Vec<Piece>),
   /// Drawn as icons, shown after the filer's wait.
   Filing(Vec<Piece>),
   /// Filed: the paths to show instead of the URL.
   Filed(Vec<(String, u32)>),
   /// Not an image, too big, or over the slots: stays square.
   Failed,
}

/// Work for the download workers.
enum Job {
   Download(String),
   /// Make the picture at this key from its downloaded photo.
   Make(String),
}

#[derive(Default)]
struct Rounding {
   photos:   BTreeMap<String, Photo>,
   rounds:   BTreeMap<String, Round>,
   jobs:     Vec<Job>,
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

/// How to draw `url` at `width` x `height`: its rounded strips once filed,
/// else the URL itself (and the rounded copy is made).
pub fn source(url: &str, width: u32, height: u32) -> Shown {
   if !url.starts_with("https://") || width < MIN_SIDE || height < MIN_SIDE {
      return Shown::Url(url.to_owned());
   }
   let key = format!("{width}x{height}:{url}");
   let filed = ROUNDING.with_borrow_mut(|rounding| {
      let at = now();
      rounding.used.insert(url.to_owned(), at);
      sweep(rounding, at);
      if let Some(Round::Filed(strips)) = rounding.rounds.get(&key) {
         return Some(strips.clone());
      }
      if !rounding.rounds.contains_key(&key) {
         let round = match rounding.photos.get(url) {
            None => {
               rounding.photos.insert(url.to_owned(), Photo::Loading);
               rounding.jobs.push(Job::Download(url.to_owned()));
               Round::Waiting
            },
            Some(Photo::Ready(_)) => {
               rounding.jobs.push(Job::Make(key.clone()));
               Round::Waiting
            },
            // Made when its photo lands.
            Some(Photo::Loading) => Round::Waiting,
            Some(Photo::Failed) => Round::Failed,
         };
         rounding.rounds.insert(key, round);
      }
      None
   });
   filed.map_or_else(
      || {
         start();
         Shown::Url(url.to_owned())
      },
      Shown::Strips,
   )
}

/// The menu's warm-up row (or `None` once the menu is gone).
pub fn set_warm(row: Option<Node>) {
   ROUNDING.with_borrow_mut(|rounding| {
      rounding.warm = row;
      rounding.drawn.clear();
      // Icons drawn in a closed menu were never filed: draw them again.
      for round in rounding.rounds.values_mut() {
         if let Round::Filing(pieces) = round {
            *round = Round::Made(std::mem::take(pieces));
         }
      }
   });
   start();
}

/// A worker or the filer, by `host::defer` id.
pub async fn run(id: u64) {
   if id == FILER {
      file_drawn().await;
   } else {
      work().await;
   }
}

/// Starts workers for the jobs waiting, and draws what's made.
fn start() {
   let (workers, file) = ROUNDING.with_borrow_mut(|rounding| {
      let wanted = (rounding.jobs.len() as u64).min(WORKERS);
      let more = wanted.saturating_sub(rounding.workers);
      rounding.workers += more;
      (more, draw_made(rounding))
   });
   for worker in 0..workers {
      defer(DEFER_ROUND, worker);
   }
   if file {
      defer(DEFER_ROUND, FILER);
   }
}

/// One worker: does jobs until none are left.
async fn work() {
   loop {
      let Some(job) = ROUNDING.with_borrow_mut(|rounding| rounding.jobs.pop()) else {
         break;
      };
      match job {
         Job::Download(url) => download_photo(url).await,
         Job::Make(key) => {
            make(&key);
            // Sunbird stops a plugin that runs 5 s of CPU without every
            // task waiting on it: a pause after each picture made (a big
            // one is decoded and encoded again) keeps the run short.
            sleep(1).await;
         },
      }
      let file = ROUNDING.with_borrow_mut(draw_made);
      if file {
         defer(DEFER_ROUND, FILER);
      }
   }
   ROUNDING.with_borrow_mut(|rounding| rounding.workers = rounding.workers.saturating_sub(1));
}

/// Downloads the photo at `url`, then queues its waiting pictures to be made.
async fn download_photo(url: String) {
   let photo = match download(&url).await {
      Ok(bytes) => Photo::Ready(Rc::new(bytes)),
      Err(err) => {
         write(Level::Debug, &format!("rounded {url}: {err}"));
         Photo::Failed
      },
   };
   ROUNDING.with_borrow_mut(|rounding| {
      let failed = matches!(photo, Photo::Failed);
      rounding.photos.insert(url.clone(), photo);
      let waiting: Vec<String> = rounding
         .rounds
         .iter()
         .filter(|(key, round)| {
            matches!(round, Round::Waiting) && url_of(key) == Some(url.as_str())
         })
         .map(|(key, _)| key.clone())
         .collect();
      for key in waiting {
         if failed {
            rounding.rounds.insert(key, Round::Failed);
         } else {
            rounding.jobs.push(Job::Make(key));
         }
      }
   });
}

/// Makes the picture at `key` from its downloaded photo.
fn make(key: &str) {
   let Some((width, height, url)) = parse_key(key) else {
      return;
   };
   let bytes = ROUNDING.with_borrow(|rounding| {
      match rounding.photos.get(url) {
         Some(Photo::Ready(bytes)) => Some(Rc::clone(bytes)),
         _ => None,
      }
   });
   // Let go meanwhile: asked for again, it's downloaded again.
   let Some(bytes) = bytes else {
      ROUNDING.with_borrow_mut(|rounding| rounding.rounds.remove(key));
      return;
   };
   let round = match rounded(&bytes, width, height, RADIUS_PX) {
      Ok(strips) => {
         Round::Made(
            strips
               .into_iter()
               .map(|Strip { svg, width }| {
                  Piece {
                     path: filed_path(&svg),
                     svg,
                     width,
                  }
               })
               .collect(),
         )
      },
      Err(err) => {
         write(Level::Debug, &format!("rounded {url}: {err}"));
         Round::Failed
      },
   };
   ROUNDING.with_borrow_mut(|rounding| rounding.rounds.insert(key.to_owned(), round));
}

/// Draws every made picture as icons in the warm-up row. Gives whether the
/// filer should start: something was drawn and it isn't running.
fn draw_made(rounding: &mut Rounding) -> bool {
   let Some(warm) = rounding.warm.take() else {
      return false;
   };
   let made: Vec<String> = rounding
      .rounds
      .iter()
      .filter(|(_, round)| matches!(round, Round::Made(_)))
      .map(|(key, _)| key.clone())
      .collect();
   let mut drew = false;
   for key in made {
      let Some(Round::Made(pieces)) = rounding.rounds.remove(&key) else {
         continue;
      };
      let new_slots = pieces
         .iter()
         .filter(|piece| !rounding.slots.contains(&piece.path))
         .count();
      if rounding.slots.len() + new_slots > MAX_SLOTS {
         rounding.rounds.insert(key, Round::Failed);
         continue;
      }
      let mut icons = Vec::with_capacity(pieces.len());
      for piece in &pieces {
         match Node::create(STATIC, &Component::Icon(Icon::Svg(piece.svg.clone()))) {
            Ok(icon) => icons.push(icon),
            Err(_) => break,
         }
      }
      if icons.len() < pieces.len() {
         rounding.rounds.insert(key, Round::Failed);
         continue;
      }
      for icon in icons {
         warm.insert(&icon, None);
         rounding.drawn.push(icon);
      }
      for piece in &pieces {
         rounding.slots.insert(piece.path.clone());
      }
      drew = true;
      rounding.rounds.insert(key, Round::Filing(pieces));
   }
   rounding.warm = Some(warm);
   let start = drew && !rounding.filing;
   if start {
      rounding.filing = true;
   }
   start
}

/// Waits for the drawn icons to be filed, then shows them all with one
/// redraw and clears the warm-up row. Anything drawn during the wait goes in
/// the next pass.
async fn file_drawn() {
   sleep(FILE_WAIT_MS).await;
   let again = ROUNDING.with_borrow_mut(|rounding| {
      for round in rounding.rounds.values_mut() {
         if let Round::Filing(pieces) = round {
            let strips = pieces
               .iter()
               .map(|piece| (piece.path.clone(), piece.width))
               .collect();
            *round = Round::Filed(strips);
         }
      }
      if let Some(warm) = rounding.warm.as_ref() {
         for icon in rounding.drawn.drain(..) {
            warm.remove(&icon);
         }
      }
      rounding.filing = false;
      draw_made(rounding)
   });
   refresh_page();
   if again {
      defer(DEFER_ROUND, FILER);
   }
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
   for url in &forgotten {
      rounding.used.remove(url);
      // One being downloaded is kept: its worker still has it.
      if !matches!(rounding.photos.get(url), Some(Photo::Loading)) {
         rounding.photos.remove(url);
      }
      // So are pictures waiting on a job, or drawn for the filer.
      rounding.rounds.retain(|key, round| {
         url_of(key) != Some(url.as_str()) || matches!(round, Round::Waiting | Round::Filing(_))
      });
   }
   for url in resting {
      let waiting = rounding
         .rounds
         .iter()
         .any(|(key, round)| matches!(round, Round::Waiting) && url_of(key) == Some(url.as_str()));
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

/// The address in a `<w>x<h>:<url>` key.
fn url_of(key: &str) -> Option<&str> {
   parse_key(key).map(|(_, _, url)| url)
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
   if response.body.len() > MAX_DOWNLOAD_BYTES {
      return Err(format!("{} bytes, too big to decode", response.body.len()));
   }
   Ok(response.body)
}

/// Where Sunbird files `svg` (its `icons::register`): FNV-1a of the source.
fn filed_path(svg: &str) -> String {
   let hash = svg.bytes().fold(0xCBF2_9CE4_8422_2325_u64, |hash, byte| {
      (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01B3)
   });
   format!("{ICON_PREFIX}{hash:016x}.svg")
}
