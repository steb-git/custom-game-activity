//! Photos with rounded corners.
//!
//! Sunbird draws a page picture with square corners and has no radius
//! option. But a picture whose source isn't a URL is read through Discord's
//! asset loader, which Sunbird hooks to serve the SVG icons plugins hand it,
//! filed under `sunbird/icons/<FNV-1a of the SVG, hex>.svg` when Discord
//! first draws one. So a photo can be downloaded, put in an SVG with a
//! rounded clip ([`crate::fit`]), drawn once as an icon (which files it),
//! and from then on shown as a picture from that path: one, or a few side by
//! side for a big photo.
//!
//! The icons are drawn in the page's warm-up row ([`crate::state::Page`]'s
//! `warm`), a child of the page's root that follows it through every view,
//! so whatever shows (the settings or a game's page) it's on screen.
//!
//! Kept quick: photos download a few at a time, each address once whatever
//! sizes it's shown at; pictures are drawn in batches, each shown after one
//! short wait. Kept light: big photos are made one at a time, with a pause
//! after each so Sunbird's CPU allowance starts over, and photos and pictures
//! unused for a while are let go.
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
      sharpness,
   },
   layout::PIECE_PX,
   menu::{
      STATIC,
      refresh_page,
      show_details,
   },
   state::{
      read,
      save,
      with,
   },
   strings::quote,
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
         Space,
      },
   },
   ui::column,
};

/// Where Sunbird files plugin icons.
const ICON_PREFIX: &str = "sunbird/icons/";

/// The corners' radius, the menu's frames' own: their corner piece is a
/// quarter circle of 12 in a 24-unit box drawn [`PIECE_PX`] wide.
const RADIUS_PX: u32 = PIECE_PX / 2;
/// The largest photo downloaded: Steam's hero art is well under it.
const MAX_DOWNLOAD_BYTES: usize = 6 * 1024 * 1024;
/// How many photos download at once.
const DOWNLOADERS: u64 = 4;
/// `host::defer` ids: below [`DOWNLOADERS`] a downloader; these the maker
/// and the filer.
const MAKER: u64 = u64::MAX - 1;
const FILER: u64 = u64::MAX;
/// How long drawn icons stay before their paths are used: Sunbird files an
/// icon when Discord first draws it, a frame or two after it's added.
const FILE_WAIT_MS: u32 = 120;
/// A task that hasn't checked in for this long is taken as never run
/// (Sunbird drops callbacks past its queue), and started again.
const STALE_MS: u64 = 10_000;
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
/// Where rounded pictures are saved, so a Discord restart only files them
/// again instead of downloading and making them again.
const SAVED_KEY: &str = "roundedPictures";
/// How much of them is saved at most: Sunbird keeps a plugin's saved data in
/// one file it writes whole on every save (stats and settings too), so it
/// stays small; the ones shown least lately go first.
const MAX_SAVED_BYTES: usize = 1024 * 1024;
/// How often they're written while a menu is open, at most.
const SAVE_EVERY_MS: u64 = 30 * 1000;
/// The XBOX Store resizes its pictures: asked for the size they're drawn at,
/// cropped to it, they fit as they are, with nothing to decode.
const XBOX_IMAGES: &str = "https://store-images.s-microsoft.com/";

/// How to draw a picture: its address, or its rounded strips' filed paths
/// and widths, side by side.
pub enum Shown {
   /// Nothing yet, at the picture's size: for the moment before even its
   /// placeholder is filed.
   Blank,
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

/// A picture at one size, by `<w>x<h>:<mode>:<url>` (mode `p` a photo, `i` an
/// icon, rounded only when it's a full square).
enum Round {
   /// Waiting for its photo, or to be made.
   Waiting,
   /// Made, waiting to be drawn in an open menu.
   Made(Vec<Piece>),
   /// Drawn as icons in batch `.0`, shown once that batch's wait is over.
   Filing(u64, Vec<Piece>),
   /// Filed: the paths to show instead of the URL.
   Filed(Vec<(String, u32)>),
   /// Not an image, too big, or over the slots: stays square.
   Failed,
}

/// A background task's state: how many run, and when one last checked in.
#[derive(Default)]
struct Task {
   running: u64,
   seen_at: u64,
}

impl Task {
   /// How many more to start for `wanted` running, counting ones silent for
   /// [`STALE_MS`] as gone.
   fn more(&mut self, wanted: u64, at: u64) -> u64 {
      if self.running > 0 && at.saturating_sub(self.seen_at) >= STALE_MS {
         self.running = 0;
      }
      let more = wanted.saturating_sub(self.running);
      if more > 0 {
         self.running += more;
         self.seen_at = at;
      }
      more
   }
}

#[derive(Default)]
struct Rounding {
   photos:      BTreeMap<String, Photo>,
   rounds:      BTreeMap<String, Round>,
   downloads:   Vec<String>,
   /// Keys of pictures to make from their downloaded photos.
   makes:       Vec<String>,
   downloaders: Task,
   maker:       Task,
   filer:       Task,
   /// Whether a menu is open (its page's `warm` row is there to draw in), and
   /// which opening, so a batch drawn in a menu since closed isn't shown.
   open:        bool,
   opening:     u64,
   batch:       u64,
   /// The icons drawn in the warm-up row and not taken out yet, by batch:
   /// each batch's holder (put in and taken out whole, so Sunbird copies the
   /// page twice a batch, not twice an icon) and its icons.
   drawn:       Vec<(u64, Node, Vec<Node>)>,
   /// When each address was last shown (`now()`, ms).
   used:        BTreeMap<String, u64>,
   /// The icon paths filed so far: the Sunbird slots taken.
   slots:       BTreeSet<String>,
   swept_at:    u64,
   /// The saved pictures (`SAVED_KEY`), read on first use: when each was
   /// last shown, and its strips (SVG, width).
   saved:       Option<BTreeMap<String, Saved>>,
   /// Whether `saved` changed since it was last written, and when it was.
   unsaved:     bool,
   saved_at:    u64,
}

/// A saved picture: when it was last shown (`now()`, ms) and its strips
/// (SVG, width).
type Saved = (u64, Vec<(String, u32)>);

thread_local! {
   static ROUNDING: RefCell<Rounding> = RefCell::default();
}

/// How to draw `url` at `width` x `height`: its rounded strips once filed,
/// else the URL itself (and the rounded copy is made). Called while the menu
/// is built, inside [`with`]: it only schedules work.
pub fn source(url: &str, width: u32, height: u32, icon: bool) -> Shown {
   if !url.starts_with("https://") || width < MIN_SIDE || height < MIN_SIDE {
      return Shown::Url(url.to_owned());
   }
   // An XBOX Store picture at the size it's drawn: its own address. Drawn
   // square meanwhile (or if it can't be rounded), it's the address asked
   // for, often twice the size for sharp HiDPI screens.
   let asked = url;
   let sized;
   let url = if url.starts_with(XBOX_IMAGES) {
      let base = url.split('?').next().unwrap_or(url);
      // At twice the size for a small picture, like the ones made here.
      let sharp = sharpness(width, height);
      sized = format!(
         "{base}?w={}&h={}&q=85&mode=crop",
         width * sharp,
         height * sharp
      );
      sized.as_str()
   } else {
      url
   };
   let mode = if icon { 'i' } else { 'p' };
   let key = format!("{width}x{height}:{mode}:{url}");
   let filed = ROUNDING.with_borrow_mut(|rounding| {
      let at = now();
      rounding.used.insert(url.to_owned(), at);
      sweep(rounding, at);
      match rounding.rounds.get(&key) {
         Some(Round::Filed(strips)) => return Some(strips.clone()),
         // Can't be rounded: shown as it is.
         Some(Round::Failed) => return Some(Vec::new()),
         _ => {},
      }
      if !rounding.rounds.contains_key(&key) {
         // Saved from an earlier run: only filed again.
         if let Some((used, strips)) = saved(rounding).get_mut(&key) {
            *used = at;
            let pieces = strips
               .iter()
               .map(|(svg, width)| {
                  Piece {
                     path:  filed_path(svg),
                     svg:   svg.clone(),
                     width: *width,
                  }
               })
               .collect();
            rounding.rounds.insert(key.clone(), Round::Made(pieces));
         }
      }
      if !rounding.rounds.contains_key(&key) {
         let round = match rounding.photos.get(url) {
            None => {
               rounding.photos.insert(url.to_owned(), Photo::Loading);
               rounding.downloads.push(url.to_owned());
               Round::Waiting
            },
            Some(Photo::Ready(_)) => {
               rounding.makes.push(key.clone());
               Round::Waiting
            },
            // Made when its photo lands.
            Some(Photo::Loading) => Round::Waiting,
            Some(Photo::Failed) => Round::Failed,
         };
         let failed = matches!(round, Round::Failed);
         rounding.rounds.insert(key, round);
         if failed {
            return Some(Vec::new());
         }
      }
      // On its way: its placeholder meanwhile, so the square photo never
      // shows.
      placeholder(rounding, width, height)
   });
   kick();
   match filed {
      Some(strips) if !strips.is_empty() => Shown::Strips(strips),
      // Not filed yet, even the placeholder: nothing, at its size.
      None => Shown::Blank,
      Some(_) => Shown::Url(asked.to_owned()),
   }
}

/// The filed placeholder for a `width` x `height` picture, or `None` (it's
/// made, to be filed with the next batch).
fn placeholder(rounding: &mut Rounding, width: u32, height: u32) -> Option<Vec<(String, u32)>> {
   let key = format!("{width}x{height}:h:");
   match rounding.rounds.get(&key) {
      Some(Round::Filed(strips)) => Some(strips.clone()),
      Some(_) => None,
      None => {
         let svg = placeholder_svg(width, height);
         let piece = Piece {
            path: filed_path(&svg),
            svg,
            width,
         };
         rounding.rounds.insert(key, Round::Made(vec![piece]));
         None
      },
   }
}

/// A placeholder: a faint grey box with the photos' rounded corners.
fn placeholder_svg(width: u32, height: u32) -> String {
   let radius = RADIUS_PX.min(width / 2).min(height / 2);
   format!(
      concat!(
         r#"<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}" "#,
         r#"viewBox="0 0 {w} {h}"><rect width="{w}" height="{h}" rx="{r}" "#,
         r##"fill="#80848E" fill-opacity="0.18"/></svg>"##
      ),
      w = width,
      h = height,
      r = radius,
   )
}

/// A menu opened: what's made is drawn in its warm-up row.
pub fn page_opened() {
   ROUNDING.with_borrow_mut(|rounding| {
      rounding.open = true;
      rounding.opening += 1;
   });
   kick();
}

/// The menu closed: icons drawn in it were never filed, so they're drawn
/// again in the next one. What's been rounded is saved.
pub fn page_closed() {
   ROUNDING.with_borrow_mut(|rounding| {
      write_saved(rounding);
      rounding.open = false;
      rounding.opening += 1;
      // Gone with the page's row.
      rounding.drawn.clear();
      for round in rounding.rounds.values_mut() {
         if let Round::Filing(_, pieces) = round {
            *round = Round::Made(std::mem::take(pieces));
         }
      }
   });
}

/// A downloader, the maker or the filer, by `host::defer` id.
pub async fn run(id: u64) {
   match id {
      FILER => file().await,
      MAKER => make_all().await,
      _ => download_all().await,
   }
}

/// Starts whatever has work and isn't running. Only schedules: it may be
/// called while the menu is built.
fn kick() {
   let (downloaders, maker, filer) = ROUNDING.with_borrow_mut(|rounding| {
      let at = now();
      let downloads = (rounding.downloads.len() as u64).min(DOWNLOADERS);
      let makes = u64::from(!rounding.makes.is_empty());
      let drawable = rounding.open
         && rounding
            .rounds
            .values()
            .any(|round| matches!(round, Round::Made(_) | Round::Filing(..)));
      (
         rounding.downloaders.more(downloads, at),
         rounding.maker.more(makes, at),
         rounding.filer.more(u64::from(drawable), at),
      )
   });
   for downloader in 0..downloaders {
      defer(DEFER_ROUND, downloader);
   }
   if maker > 0 {
      defer(DEFER_ROUND, MAKER);
   }
   if filer > 0 {
      defer(DEFER_ROUND, FILER);
   }
}

/// One downloader: downloads queued photos until none are left, then queues
/// their waiting pictures to be made.
async fn download_all() {
   loop {
      let next = ROUNDING.with_borrow_mut(|rounding| {
         rounding.downloaders.seen_at = now();
         rounding.downloads.pop()
      });
      let Some(url) = next else {
         break;
      };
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
               rounding.makes.push(key);
            }
         }
      });
      kick();
   }
   ROUNDING.with_borrow_mut(|rounding| {
      rounding.downloaders.running = rounding.downloaders.running.saturating_sub(1);
   });
}

/// The maker: makes the queued pictures one at a time. A big photo is
/// decoded and encoded again, which takes a while: Sunbird stops a plugin
/// that runs 5 s of CPU before every task waits on it, so it pauses after
/// each (the downloaders only wait on the network meanwhile).
async fn make_all() {
   loop {
      let next = ROUNDING.with_borrow_mut(|rounding| {
         rounding.maker.seen_at = now();
         rounding.makes.pop()
      });
      let Some(key) = next else {
         break;
      };
      make(&key);
      kick();
      sleep(1).await;
   }
   ROUNDING.with_borrow_mut(|rounding| rounding.maker.running = 0);
}

/// Makes the picture at `key` from its downloaded photo.
fn make(key: &str) {
   let Some((width, height, icon, url)) = parse_key(key) else {
      return;
   };
   let bytes = ROUNDING.with_borrow(|rounding| {
      match (rounding.rounds.get(key), rounding.photos.get(url)) {
         (Some(Round::Waiting), Some(Photo::Ready(bytes))) => Some(Rc::clone(bytes)),
         _ => None,
      }
   });
   let Some(bytes) = bytes else {
      // Let go or made meanwhile: a waiting one is forgotten, so asked for
      // again it starts over.
      ROUNDING.with_borrow_mut(|rounding| {
         if matches!(rounding.rounds.get(key), Some(Round::Waiting)) {
            rounding.rounds.remove(key);
         }
      });
      return;
   };
   let round = match rounded(&bytes, width, height, RADIUS_PX, icon) {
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

/// The filer: draws what's made as icons in the open menu's warm-up row, a
/// batch at a time; after each batch's wait, shows the batch's pictures
/// with one redraw and takes its icons out. Runs while there's something to
/// draw and a menu is open.
async fn file() {
   loop {
      let batch = ROUNDING.with_borrow_mut(|rounding| {
         rounding.filer.seen_at = now();
         if !rounding.open {
            return None;
         }
         rounding.batch += 1;
         let batch = rounding.batch;
         draw(rounding, batch);
         let filing = rounding
            .rounds
            .values()
            .any(|round| matches!(round, Round::Filing(..)));
         filing.then_some((batch, rounding.opening))
      });
      let Some((batch, opening)) = batch else {
         break;
      };
      sleep(FILE_WAIT_MS).await;
      let shown = ROUNDING.with_borrow_mut(|rounding| {
         // The menu closed (and maybe opened again) meanwhile: the batch
         // went with it, and is drawn again.
         if rounding.opening != opening {
            return false;
         }
         // Filed, and kept to be saved.
         let mut keep = Vec::new();
         for (key, round) in &mut rounding.rounds {
            if let Round::Filing(drawn_in, pieces) = round
               && *drawn_in <= batch
            {
               let strips = pieces
                  .iter()
                  .map(|piece| (piece.path.clone(), piece.width))
                  .collect();
               let svgs = pieces
                  .iter_mut()
                  .map(|piece| (std::mem::take(&mut piece.svg), piece.width))
                  .collect();
               *round = Round::Filed(strips);
               keep.push((key.clone(), svgs));
            }
         }
         if !keep.is_empty() {
            let at = now();
            let saved = saved(rounding);
            for (key, svgs) in keep {
               // Placeholders are made again in no time.
               if url_of(&key) != Some("") {
                  saved.insert(key, (at, svgs));
               }
            }
            rounding.unsaved = true;
         }
         let (done, left): (Vec<_>, Vec<_>) = std::mem::take(&mut rounding.drawn)
            .into_iter()
            .partition(|(drawn_in, ..)| *drawn_in <= batch);
         rounding.drawn = left;
         with(|state| {
            if let Some(page) = state.page.as_ref() {
               for (_, holder, _) in &done {
                  page.warm.remove(holder);
               }
            }
         });
         true
      });
      if shown {
         redraw();
      }
   }
   // Saved once the batches are in, not only when the menu closes (Discord
   // may quit with it open), but at most every `SAVE_EVERY_MS`: it's up to a
   // megabyte to write out.
   ROUNDING.with_borrow_mut(|rounding| {
      rounding.filer.running = 0;
      if now().saturating_sub(rounding.saved_at) >= SAVE_EVERY_MS {
         write_saved(rounding);
      }
   });
}

/// Draws every made picture as icons in the open menu's warm-up row, as
/// batch `batch`.
fn draw(rounding: &mut Rounding, batch: u64) {
   if with(|state| state.page.is_some()) != Some(true) {
      return;
   }
   let made: Vec<String> = rounding
      .rounds
      .iter()
      .filter(|(_, round)| matches!(round, Round::Made(_)))
      .map(|(key, _)| key.clone())
      .collect();
   if made.is_empty() {
      return;
   }
   // Filled while it's on no page (which Sunbird doesn't redraw), then put
   // in the warm-up row once.
   let Ok(holder) = column(Space::None) else {
      return;
   };
   let mut all = Vec::new();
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
      let icons: Option<Vec<Node>> = pieces
         .iter()
         .map(|piece| Node::create(STATIC, &Component::Icon(Icon::Svg(piece.svg.clone()))).ok())
         .collect();
      let Some(icons) = icons else {
         rounding.rounds.insert(key, Round::Failed);
         continue;
      };
      for icon in &icons {
         holder.insert(icon, None);
      }
      all.extend(icons);
      for piece in &pieces {
         rounding.slots.insert(piece.path.clone());
      }
      rounding.rounds.insert(key, Round::Filing(batch, pieces));
   }
   if all.is_empty() {
      return;
   }
   let placed = with(|state| {
      let page = state.page.as_ref()?;
      page.warm.insert(&holder, None);
      Some(())
   })
   .flatten();
   if placed.is_none() {
      // No page to draw in after all: drawn in the next one.
      for round in rounding.rounds.values_mut() {
         if let Round::Filing(drawn_in, pieces) = round
            && *drawn_in == batch
         {
            *round = Round::Made(std::mem::take(pieces));
         }
      }
      return;
   }
   rounding.drawn.push((batch, holder, all));
}
/// Redraws whatever the menu shows, so its pictures pick up their rounded
/// copies: the settings' card and recents, or a game's page when one shows.
fn redraw() {
   // A game's page: only it is redrawn; the settings behind it are when
   // they show again (`close_details`).
   let viewing = with(|state| {
      let page = state.page.as_mut()?;
      let viewing = page.details.is_some();
      if viewing {
         page.settings_stale = true;
      }
      Some(viewing)
   })
   .flatten();
   match viewing {
      Some(true) => show_details(),
      Some(false) => refresh_page(),
      None => {},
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
      let busy = |round: &Round| matches!(round, Round::Waiting | Round::Filing(..));
      // One being downloaded, or with pictures waiting on it or drawn for the
      // filer, is kept, and looked at again next time.
      let keep = matches!(rounding.photos.get(url), Some(Photo::Loading))
         || rounding
            .rounds
            .iter()
            .any(|(key, round)| url_of(key) == Some(url.as_str()) && busy(round));
      if keep {
         rounding.used.insert(url.clone(), at);
         continue;
      }
      rounding.used.remove(url);
      rounding.photos.remove(url);
      rounding
         .rounds
         .retain(|key, _| url_of(key) != Some(url.as_str()));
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

/// The saved pictures, read from [`SAVED_KEY`] the first time.
fn saved(rounding: &mut Rounding) -> &mut BTreeMap<String, Saved> {
   rounding.saved.get_or_insert_with(|| {
      // {"<key>": {"u": <last shown, ms>, "s": [[<width>, "<svg>"], …]}, …}
      read(SAVED_KEY).map_or_default(|map| {
         map.entries()
            .into_iter()
            .filter_map(|(key, entry)| {
               let used = entry.get("u")?.unsigned()?;
               let strips = entry
                  .get("s")?
                  .items()
                  .into_iter()
                  .map(|strip| {
                     let parts = strip.items();
                     let width = u32::try_from(parts.first()?.unsigned()?).ok()?;
                     Some((parts.get(1)?.text()?, width))
                  })
                  .collect::<Option<Vec<_>>>()?;
               (!strips.is_empty()).then_some((key, (used, strips)))
            })
            .collect()
      })
   })
}

/// Writes the saved pictures if they changed and the last write was at least
/// [`SAVE_EVERY_MS`] ago: called every second while a menu is open, so a
/// write the filer put off still happens if Discord quits with it open.
pub fn save_if_due() {
   ROUNDING.with_borrow_mut(|rounding| {
      if rounding.unsaved && now().saturating_sub(rounding.saved_at) >= SAVE_EVERY_MS {
         write_saved(rounding);
      }
   });
}

/// Writes the saved pictures if they changed, the ones shown least lately
/// dropped first to stay under [`MAX_SAVED_BYTES`].
fn write_saved(rounding: &mut Rounding) {
   if !std::mem::take(&mut rounding.unsaved) {
      return;
   }
   rounding.saved_at = now();
   let saved = saved(rounding);
   let mut by_use: Vec<(&String, &Saved)> = saved.iter().collect();
   by_use.sort_by_key(|(_, (used, _))| std::cmp::Reverse(*used));
   let mut total = 0;
   let mut entries = Vec::new();
   let mut kept = BTreeSet::new();
   for (key, (used, strips)) in by_use {
      let parts: Vec<String> = strips
         .iter()
         .map(|(svg, width)| format!("[{width},{}]", quote(svg)))
         .collect();
      let entry = format!(r#"{}:{{"u":{used},"s":[{}]}}"#, quote(key), parts.join(","));
      total += entry.len();
      if total > MAX_SAVED_BYTES {
         break;
      }
      entries.push(entry);
      kept.insert(key.clone());
   }
   save(SAVED_KEY, &format!("{{{}}}", entries.join(",")));
   // The ones left out are let go here too.
   saved.retain(|key, _| kept.contains(key));
}

/// `<w>x<h>:<mode>:<url>` split up: the size, whether it's an icon, the
/// address.
fn parse_key(key: &str) -> Option<(u32, u32, bool, &str)> {
   let (size, rest) = key.split_once(':')?;
   let (mode, url) = rest.split_once(':')?;
   let (width, height) = size.split_once('x')?;
   Some((width.parse().ok()?, height.parse().ok()?, mode == "i", url))
}

/// The address in a key.
fn url_of(key: &str) -> Option<&str> {
   parse_key(key).map(|(_, _, _, url)| url)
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
