//! Game data from outside the plugin: Discord's detectable list and /rpc,
//! the Xbox Store, Steam, and Discord's external assets for box art.

use std::collections::BTreeMap;

use crate::{
   DEFER_SHRINK,
   banners::banner,
   game::{
      Details,
      Game,
      Listing,
      XboxItem,
      best_listing,
   },
   layout::SCREENSHOTS,
   menu::refresh_page,
   search::SearchKey,
   state::{
      SEARCHED_KEY,
      field,
      save,
      save_small_posters,
      with,
   },
   strings::{
      plain_text,
      quote,
      safe,
      short_date,
      url_encode,
      valid_id,
   },
   sunbird::plugin::{
      discord_write::{
         Write as ApiWrite,
         WriteMethod,
         send as api_send,
      },
      host::{
         defer,
         now,
         sleep,
      },
      http::{
         FetchError,
         Method,
         Request,
         fetch,
      },
      json::Value,
      log::{
         Level,
         write,
      },
   },
};

/// A game's store box art: its address, and the `mp:` asset key Discord gave
/// it (`None` until Discord has taken it, or if it refused).
#[derive(Clone)]
pub struct BoxArt {
   pub url:   String,
   pub asset: Option<String>,
}

/// A box art lookup for one game: when it started (ms), and whether it
/// failed (a network error, or Discord refusing the art).
#[derive(Clone, Copy)]
pub struct ArtAttempt {
   at:         u64,
   pub failed: bool,
}

/// How long a box art lookup that's running or failed holds off the next
/// one for the same game. Lookups start after every change on the menu, so
/// without this a slow or failing one would be repeated on every click.
pub const ART_RETRY_MS: u64 = 60_000;

/// At most this many store IDs are kept per game (a big series can list
/// several, for its editions and bundles).
const MAX_STORE_IDS: usize = 12;

/// Discord's public API, for the endpoints that need no account: they go
/// through plain `http`, not the user's session.
const PUBLIC_API: &str = "https://discord.com/api/v10";

/// How long quiet loads wait after the game list failed to download.
pub const LIST_RETRY_MS: u64 = 60_000;
/// How often a load looks whether the download already under way has ended.
const DOWNLOAD_POLL_MS: u32 = 200;

/// Steam's store API, and what's asked of it besides the app IDs.
const STEAM_ITEMS: &str = "https://api.steampowered.com/IStoreBrowseService/GetItems/v1/";
const STEAM_REQUEST: &str = concat!(
   r#""context":{"language":"english","country_code":"US"},"#,
   r#""data_request":{"include_assets":true}"#
);
/// Where Steam's store art is served from.
const STEAM_ASSETS: &str = "https://shared.akamai.steamstatic.com/store_item_assets";
/// The Xbox Store's product catalog.
const XBOX_CATALOG: &str = "https://displaycatalog.mp.microsoft.com/v7.0/products";

/// Product IDs per catalog request. The catalog takes more, but this keeps
/// the address short.
const XBOX_BATCH: usize = 50;

/// A GET for JSON from a public address. Errors are a few words a banner can
/// show; the details go to the log.
async fn get_json(url: String) -> Result<Value, String> {
   let response = fetch(Request {
      method: Method::Get,
      url,
      headers: vec![],
      body: None,
   })
   .await
   .map_err(|err| {
      write(Level::Debug, &format!("fetch: {err:?}"));
      match err {
         FetchError::BadUrl => "bad address",
         FetchError::Timeout => "the request timed out",
         FetchError::TooLarge => "the reply was too large",
         FetchError::Network(_) => "couldn't connect",
      }
      .to_owned()
   })?;
   if response.status >= 400 {
      return Err(format!("HTTP {}", response.status));
   }
   Value::parse(&String::from_utf8_lossy(&response.body))
      .ok_or_else(|| "Unexpected response".to_owned())
}

/// A public mirror of Steam's app info, which names where newer apps keep
/// their library logo.
const STEAM_APP_INFO: &str = "https://api.steamcmd.net/v1/info";
/// Where Steam keeps the icons its client puts on the desktop.
const STEAM_ICONS: &str = "https://cdn.fastly.steamstatic.com/steamcommunity/public/images/apps";

/// Steam's store details for one app.
const STEAM_DETAILS: &str = "https://store.steampowered.com/api/appdetails";
/// How many of a game's Steam apps are tried for its details, when there's
/// no poster lookup to say which one is the game.
const STEAM_TRIES: usize = 3;

/// What's known about `game` for the details view: Steam's store details
/// when it's on Steam, else the Xbox Store's, and Discord's own description
/// when neither has one; its Steam app and Xbox product, for their store
/// pages; and whether every lookup answered (else it's worth asking again
/// later). `Err` only when nothing came back at all.
pub async fn fetch_details(game: &Game) -> Result<(Details, bool), String> {
   let mut errors = Vec::new();
   let mut details = None;
   for id in steam_candidates(game) {
      match steam_details(&id).await {
         Ok(Some((found, banner_error))) => {
            if let Some(err) = banner_error {
               errors.push(format!("Steam banner: {err}"));
            }
            details = Some(found);
            break;
         },
         Ok(None) => {},
         Err(err) => errors.push(format!("Steam: {err}")),
      }
   }
   // Whether the Xbox Store is needed for more than its store page button:
   // its details, or its banner. Only then does a failure there make the
   // lookup worth repeating.
   let needed = details
      .as_ref()
      .is_none_or(|found| found.banner.is_empty() || found.poster.is_empty());
   let xbox = if game.xbox.is_empty() {
      None
   } else {
      match pick_xbox(game).await {
         Ok(id) => id,
         Err(err) if needed => {
            errors.push(format!("Xbox: {err}"));
            None
         },
         Err(err) => {
            write(
               Level::Warn,
               &format!("Xbox store page for {}: {err}", game.id),
            );
            None
         },
      }
   };
   // The Xbox Store's details when Steam has none, or just its banner when
   // Steam has no banner.
   if let Some(id) = &xbox
      && details
         .as_ref()
         .is_none_or(|found| found.banner.is_empty() || found.poster.is_empty())
   {
      match xbox_details(id).await {
         Ok(Some(found)) => {
            match &mut details {
               Some(steam) => {
                  if steam.banner.is_empty() && !found.banner.is_empty() {
                     steam.banner = found.banner;
                     steam.xbox_art = true;
                  }
                  if steam.poster.is_empty() && !found.poster.is_empty() {
                     steam.poster = found.poster;
                     steam.xbox_art = true;
                  }
               },
               None => details = Some(found),
            }
         },
         Ok(None) => {},
         Err(err) => errors.push(format!("Xbox: {err}")),
      }
   }
   let mut details = details.unwrap_or_default();
   details.xbox_id = xbox.unwrap_or_default();
   if details.description.is_empty() && valid_id(&game.id) {
      match get_json(format!("{PUBLIC_API}/applications/{}/rpc", game.id)).await {
         // Plain text the developer typed, not HTML: only its spacing is
         // tidied.
         Ok(data) => {
            details.description = field(&data, "description")
               .split_whitespace()
               .collect::<Vec<_>>()
               .join(" ");
         },
         // An application Discord doesn't know has no description.
         Err(err) if err == "HTTP 404" => {},
         Err(err) => errors.push(format!("Discord: {err}")),
      }
   }
   for err in &errors {
      write(Level::Warn, &format!("details for {}: {err}", game.id));
   }
   let nothing = details.description.is_empty() && details.source.is_empty();
   if nothing && !errors.is_empty() {
      return Err(errors.join("; "));
   }
   Ok((details, errors.is_empty()))
}

/// `game`'s Steam app IDs, the one its poster came from first.
fn steam_candidates(game: &Game) -> Vec<String> {
   let mut ids = game
      .steam
      .iter()
      .filter(|id| !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit()))
      .cloned()
      .collect::<Vec<_>>();
   let best = with(|state| {
      let listings = ids
         .iter()
         .filter_map(|id| Some((id, state.portraits.get(id)?.as_ref()?)))
         .collect::<Vec<_>>();
      let picked = best_listing(&game.name, listings.iter().map(|(_, listing)| *listing))?;
      listings
         .iter()
         .find(|(_, listing)| std::ptr::eq(*listing, picked))
         .map(|(id, _)| (*id).clone())
   })
   .flatten();
   if let Some(best) = best {
      ids.retain(|id| *id != best);
      ids.insert(0, best);
   }
   ids.truncate(STEAM_TRIES);
   ids
}

/// Steam's details for app `id`, if it's a game Steam lists, and why its
/// banner couldn't be looked up, if it couldn't (the details still stand).
async fn steam_details(id: &str) -> Result<Option<(Details, Option<String>)>, String> {
   let data = get_json(format!("{STEAM_DETAILS}?appids={id}&l=english&cc=US")).await?;
   let Some(app) = data.get(id) else {
      return Ok(None);
   };
   let Some(info) = app.get("data") else {
      return Ok(None);
   };
   if app.get("success").and_then(|ok| ok.boolean()) != Some(true) || field(&info, "type") != "game"
   {
      return Ok(None);
   }
   let names = |key: &str| {
      info
         .get(key)
         .map_or_default(|list| list.items())
         .iter()
         .filter_map(Value::text)
         .collect::<Vec<_>>()
         .join(", ")
   };
   let genres = info
      .get("genres")
      .map_or_default(|list| list.items())
      .iter()
      .map(|genre| field(genre, "description"))
      .filter(|name| !name.is_empty())
      .collect::<Vec<_>>()
      .join(", ");
   let screenshots = info
      .get("screenshots")
      .map_or_default(|list| list.items())
      .iter()
      .map(|shot| field(shot, "path_thumbnail"))
      .filter(|url| url.starts_with("https://"))
      .take(SCREENSHOTS)
      .collect();
   let released = info
      .get("release_date")
      .map_or_default(|date| field(&date, "date"));
   let ((banner, poster), banner_error) = match steam_art(id).await {
      Ok(art) => (art, None),
      Err(err) => ((String::new(), String::new()), Some(err)),
   };
   // Only a nicety: a logo that won't load doesn't make the rest worth
   // asking for again.
   let logo = steam_logo(id).await.unwrap_or_else(|err| {
      write(Level::Debug, &format!("logo {id}: {err}"));
      None
   });
   // As much a nicety as the logo.
   let icon = steam_icon(id).await.unwrap_or_else(|err| {
      write(Level::Debug, &format!("icon {id}: {err}"));
      String::new()
   });
   let glance = steam_glance(&info);
   let details = Details {
      description: plain_text(&field(&info, "short_description")),
      developer: names("developers"),
      publisher: names("publishers"),
      released: plain_text(&released),
      genres,
      screenshots,
      banner,
      poster,
      icon,
      logo,
      xbox_art: false,
      glance,
      steam_id: id.to_owned(),
      xbox_id: String::new(),
      source: "Steam",
   };
   Ok(Some((details, banner_error)))
}

/// Steam's facts at a glance for an app's details `info`: its score,
/// reviews, achievements, platforms and price, those it has.
fn steam_glance(info: &Value) -> Vec<(String, String)> {
   let mut glance = Vec::new();
   if let Some(score) = info
      .get("metacritic")
      .and_then(|m| m.get("score"))
      .and_then(|s| s.unsigned())
   {
      glance.push(("Metacritic".to_owned(), score.to_string()));
   }
   if let Some(total) = info
      .get("recommendations")
      .and_then(|r| r.get("total"))
      .and_then(|t| t.unsigned())
   {
      glance.push(("Steam reviews".to_owned(), thousands(total)));
   }
   if let Some(total) = info
      .get("achievements")
      .and_then(|a| a.get("total"))
      .and_then(|t| t.unsigned())
      .filter(|&total| total > 0)
   {
      glance.push(("Achievements".to_owned(), total.to_string()));
   }
   let platforms = info.get("platforms").map_or_default(|p| {
      [("windows", "Windows"), ("mac", "macOS"), ("linux", "Linux")]
         .iter()
         .filter(|(key, _)| p.get(key).and_then(|on| on.boolean()) == Some(true))
         .map(|(_, name)| *name)
         .collect::<Vec<_>>()
         .join(", ")
   });
   if !platforms.is_empty() {
      glance.push(("Platforms".to_owned(), platforms));
   }
   let price = if info.get("is_free").and_then(|f| f.boolean()) == Some(true) {
      "Free to play".to_owned()
   } else {
      info
         .get("price_overview")
         .map_or_default(|p| field(&p, "final_formatted"))
   };
   if !price.is_empty() {
      glance.push(("Price".to_owned(), price));
   }
   glance
}

/// Steam's wide library banner (1920x620) and tall library poster (300x450)
/// for app `id`, each empty if it has none.
async fn steam_art(id: &str) -> Result<(String, String), String> {
   let input = format!(r#"{{"ids":[{{"appid":{id}}}],{STEAM_REQUEST}}}"#);
   let url = format!("{STEAM_ITEMS}?input_json={}", url_encode(&input));
   let data = get_json(url).await?;
   let Some(assets) = data
      .get("response")
      .and_then(|r| r.get("store_items"))
      .and_then(|items| items.items().into_iter().next())
      .and_then(|item| item.get("assets"))
   else {
      return Ok((String::new(), String::new()));
   };
   let format = field(&assets, "asset_url_format");
   // A path under Steam's asset host, like "steam/apps/730/${FILENAME}?t=…".
   let art = |key: &str| {
      let file = field(&assets, key);
      let usable = format.contains("${FILENAME}")
         && !file.is_empty()
         && ![&format, &file]
            .iter()
            .any(|part| part.contains("..") || part.contains('\\') || part.starts_with('/'));
      if usable {
         format!("{STEAM_ASSETS}/{}", format.replace("${FILENAME}", &file))
      } else {
         String::new()
      }
   };
   Ok((art("library_hero"), art("library_capsule")))
}

/// Steam's transparent wordmark logo for app `id` and its size, if it has
/// one. Only the start of a file is asked for: a PNG's size is in its first
/// 24 bytes.
async fn steam_logo(id: &str) -> Result<Option<(String, u32, u32)>, String> {
   if let Some(logo) = logo_at(format!("{STEAM_ASSETS}/steam/apps/{id}/logo.png")).await? {
      return Ok(Some(logo));
   }
   // Newer apps keep it in a hashed folder that only their app info names.
   let file = steam_common(id)
      .await?
      .and_then(|common| common.get("library_assets_full"))
      .and_then(|assets| assets.get("library_logo"))
      .and_then(|logo| logo.get("image"))
      .map_or_default(|image| field(&image, "english"));
   // "logo.png" was just tried.
   let usable = !file.is_empty()
      && file != "logo.png"
      && std::path::Path::new(&file)
         .extension()
         .is_some_and(|ext| ext.eq_ignore_ascii_case("png"))
      && !file.contains("..")
      && !file.contains('\\')
      && !file.contains('?')
      && !file.starts_with('/');
   if !usable {
      return Ok(None);
   }
   logo_at(format!("{STEAM_ASSETS}/steam/apps/{id}/{file}")).await
}

/// The common part of app `id`'s app info: Steam's own is for its client
/// only, so this asks a public mirror of it.
async fn steam_common(id: &str) -> Result<Option<Value>, String> {
   let info = get_json(format!("{STEAM_APP_INFO}/{id}")).await?;
   Ok(info
      .get("data")
      .and_then(|data| data.get(id))
      .and_then(|app| app.get("common")))
}

/// Steam's icon for app `id` as its client puts it on the desktop, if it's
/// larger than the 32px one Discord has: an ICO file holding it at several
/// sizes, often up to 256px. Only its header is asked for, to see.
async fn steam_icon(id: &str) -> Result<String, String> {
   let file = steam_common(id)
      .await?
      .map_or_default(|common| field(&common, "clienticon"));
   if file.is_empty() || !file.chars().all(|ch| ch.is_ascii_hexdigit()) {
      return Ok(String::new());
   }
   let url = format!("{STEAM_ICONS}/{id}/{file}.ico");
   let response = fetch(Request {
      method:  Method::Get,
      url:     url.clone(),
      headers: vec![("Range".to_owned(), "bytes=0-1023".to_owned())],
      body:    None,
   })
   .await
   .map_err(|err| {
      write(Level::Debug, &format!("icon: {err:?}"));
      "couldn't load the icon".to_owned()
   })?;
   if response.status >= 400 {
      return Ok(String::new());
   }
   Ok(if ico_largest(&response.body).is_some_and(|px| px > 32) {
      url
   } else {
      String::new()
   })
}

/// How wide the largest picture in an ICO file is, from its header: their
/// count at byte 4, then 16 bytes for each, the first its width (0 for 256).
fn ico_largest(bytes: &[u8]) -> Option<u32> {
   if bytes.get(..4) != Some(&[0, 0, 1, 0]) {
      return None;
   }
   let count = usize::from(u16::from_le_bytes([*bytes.get(4)?, *bytes.get(5)?]));
   (0..count)
      .filter_map(|at| bytes.get(6 + 16 * at))
      .map(|&width| if width == 0 { 256 } else { u32::from(width) })
      .max()
}

/// The PNG at `url` and its size, if it's there.
async fn logo_at(url: String) -> Result<Option<(String, u32, u32)>, String> {
   let response = fetch(Request {
      method:  Method::Get,
      url:     url.clone(),
      headers: vec![("Range".to_owned(), "bytes=0-32".to_owned())],
      body:    None,
   })
   .await
   .map_err(|err| {
      write(Level::Debug, &format!("logo: {err:?}"));
      "couldn't load the logo".to_owned()
   })?;
   // Steam answers a missing logo with 403 or 404.
   if matches!(response.status, 403 | 404) {
      return Ok(None);
   }
   if response.status >= 400 {
      return Err(format!("HTTP {}", response.status));
   }
   Ok(png_size(&response.body).map(|(width, height)| (url, width, height)))
}

/// A PNG's width and height, from its first 24 bytes.
fn png_size(bytes: &[u8]) -> Option<(u32, u32)> {
   let header = bytes.get(..24)?;
   if header.get(..8)? != b"\x89PNG\r\n\x1a\n" || header.get(12..16)? != b"IHDR" {
      return None;
   }
   let read = |at: usize| Some(u32::from_be_bytes(header.get(at..at + 4)?.try_into().ok()?));
   Some((read(16)?, read(20)?))
}

/// `n` with thousands separated by commas: "164,228".
fn thousands(n: u64) -> String {
   let digits = n.to_string();
   let mut out = String::with_capacity(digits.len() + digits.len() / 3);
   for (at, ch) in digits.chars().enumerate() {
      if at > 0 && (digits.len() - at) % 3 == 0 {
         out.push(',');
      }
      out.push(ch);
   }
   out
}

/// `game`'s Xbox Store product that's the game itself, if one is.
async fn pick_xbox(game: &Game) -> Result<Option<String>, String> {
   // Its products' titles and kinds, to tell which one is the game.
   fetch_xbox(&game.xbox).await?;
   let picked = with(|state| {
      let listings = game
         .xbox
         .iter()
         .filter_map(|id| {
            let item = state.xbox.get(id)?.as_ref()?;
            Some((id, Listing {
               title: item.title.clone(),
               game:  item.game,
               // `best_listing` skips listings without art; any will do here.
               art:   "-".to_owned(),
            }))
         })
         .collect::<Vec<_>>();
      let best = best_listing(&game.name, listings.iter().map(|(_, listing)| listing))?;
      listings
         .iter()
         .find(|(_, listing)| std::ptr::eq(listing, best))
         .map(|(id, _)| (*id).clone())
   })
   .flatten();
   Ok(picked.filter(|id| safe(id)))
}

/// The Xbox Store's facts at a glance for `product` (and its US `market`):
/// its rating, age rating and features, those it has.
fn xbox_glance(product: &Value, market: Option<&Value>) -> Vec<(String, String)> {
   let mut glance = Vec::new();
   if let Some(all_time) = market.and_then(|market| {
      market
         .get("UsageData")
         .map_or_default(|usage| usage.items())
         .into_iter()
         .find(|usage| field(usage, "AggregateTimeSpan") == "AllTime")
   }) {
      let average = all_time.get("AverageRating").and_then(|a| a.number());
      let count = all_time
         .get("RatingCount")
         .and_then(|c| c.unsigned())
         .unwrap_or(0);
      if let Some(average) = average.filter(|_| count > 0) {
         glance.push((
            "XBOX rating".to_owned(),
            format!("{average:.1} ★ ({})", thousands(count)),
         ));
      }
   }
   if let Some(esrb) = market.and_then(|market| {
      market
         .get("ContentRatings")
         .map_or_default(|ratings| ratings.items())
         .into_iter()
         .find(|rating| field(rating, "RatingSystem") == "ESRB")
         .map(|rating| field(&rating, "RatingId"))
   }) && let Some(age) = esrb.strip_prefix("ESRB:").filter(|age| !age.is_empty())
   {
      glance.push(("Age rating".to_owned(), format!("ESRB {age}")));
   }
   let attributes = product
      .get("Properties")
      .and_then(|p| p.get("Attributes"))
      .map_or_default(|list| list.items())
      .iter()
      .map(|attribute| field(attribute, "Name"))
      .collect::<Vec<_>>();
   let features = [
      ("XblOnlineMultiPlayer", "Online multiplayer"),
      ("XblCrossPlatformMultiPlayer", "Cross-platform"),
      ("Capability4k", "4K"),
      ("XblCloudSaves", "Cloud saves"),
   ]
   .iter()
   .filter(|(key, _)| attributes.iter().any(|name| name == key))
   .map(|(_, name)| *name)
   .collect::<Vec<_>>();
   if !features.is_empty() {
      glance.push(("Features".to_owned(), features.join(", ")));
   }
   glance
}

/// The Xbox Store's details for product `id`.
async fn xbox_details(id: &str) -> Result<Option<Details>, String> {
   let data = get_json(format!(
      "{XBOX_CATALOG}?bigIds={id}&market=US&languages=en-us"
   ))
   .await?;
   let Some(product) = data
      .get("Products")
      .and_then(|p| p.items().into_iter().next())
   else {
      return Ok(None);
   };
   let Some(props) = product
      .get("LocalizedProperties")
      .and_then(|p| p.items().into_iter().next())
   else {
      return Ok(None);
   };
   let mut description = plain_text(&field(&props, "ShortDescription"));
   if description.is_empty() {
      description = plain_text(&field(&props, "ProductDescription"));
   }
   let images = props.get("Images").map_or_default(|images| images.items());
   let uris = |purpose: &'static str| {
      images
         .iter()
         .filter(move |image| field(image, "ImagePurpose") == purpose)
         .map(|image| field(image, "Uri"))
         .filter(|uri| {
            uri.starts_with("//store-images.s-microsoft.com/") && !uri.contains(['?', '#'])
         })
   };
   // The catalog can list a screenshot more than once.
   let mut screenshots: Vec<String> = Vec::new();
   for uri in uris("Screenshot") {
      // Twice the view's 200x113, for sharp HiDPI screens.
      let url = format!("https:{uri}?w=400&h=225&q=80");
      if !screenshots.contains(&url) {
         screenshots.push(url);
      }
      if screenshots.len() == SCREENSHOTS {
         break;
      }
   }
   // Cut to the banner's shape by the store's own resizer.
   let banner = uris("SuperHeroArt")
      .chain(uris("TitledHeroArt"))
      .next()
      .map_or_default(|uri| format!("https:{uri}?w=1200&h=387&mode=crop&q=80"));
   let poster = uris("Poster")
      .next()
      .map_or_default(|uri| format!("https:{uri}?w=320&h=480&q=80"));
   let market = product
      .get("MarketProperties")
      .and_then(|m| m.items().into_iter().next());
   let released = market
      .as_ref()
      .map_or_default(|market| short_date(&field(market, "OriginalReleaseDate")));
   let glance = xbox_glance(&product, market.as_ref());
   let genres = product.get("Properties").map_or_default(|p| {
      let list = p
         .get("Categories")
         .map_or_default(|list| list.items())
         .iter()
         .filter_map(Value::text)
         .collect::<Vec<_>>();
      if list.is_empty() {
         field(&p, "Category")
      } else {
         list.join(", ")
      }
   });
   Ok(Some(Details {
      description,
      developer: plain_text(&field(&props, "DeveloperName")),
      publisher: plain_text(&field(&props, "PublisherName")),
      released,
      genres,
      screenshots,
      banner,
      poster,
      icon: String::new(),
      logo: None,
      xbox_art: false,
      glance,
      steam_id: String::new(),
      xbox_id: id.to_owned(),
      source: "Xbox Store",
   }))
}
/// What `detectable_games` does after looking at the state.
enum Load {
   /// Nothing to download: the list is there, or it failed a moment ago.
   Done(Result<(), String>),
   Download,
}

/// Discord's list of detectable games, downloaded once. `quiet` skips the
/// "Searching…" banner, for the download the menu starts on its own.
pub async fn detectable_games(quiet: bool) -> Result<(), String> {
   // Already on its way: wait for that download instead of starting another.
   while with(|state| state.search.loading).unwrap_or(false) {
      sleep(DOWNLOAD_POLL_MS).await;
   }
   let load = with(|state| {
      let search = &mut state.search;
      if search.games.is_some() {
         return Load::Done(Ok(()));
      }
      // Typing retries on every pause: after a failure, only the Search
      // button (not quiet) tries again straight away.
      if quiet && search.failed && now().saturating_sub(search.failed_at) < LIST_RETRY_MS {
         return Load::Done(Err("Discord's game list failed to load".to_owned()));
      }
      search.loading = true;
      search.failed = false;
      Load::Download
   })
   .unwrap_or(Load::Done(Ok(())));
   if let Load::Done(result) = load {
      return result;
   }
   if !quiet {
      banner(
         "Searching…",
         "Downloading Discord's game database (first search only)…",
         None,
      );
   }
   let games = get_json(format!("{PUBLIC_API}/applications/detectable"))
      .await
      .and_then(|list| detectable_list(&list));
   // Every failure (no answer, or one with no games) holds off quiet retries.
   with(|state| {
      state.search.loading = false;
      state.search.failed = games.is_err();
      if games.is_err() {
         state.search.failed_at = now();
      }
   });
   let games = games?;
   // Prepared once here, not on every keystroke.
   let keys = games.iter().map(|game| SearchKey::of(&game.name)).collect();
   let mut by_id = BTreeMap::new();
   for (at, game) in games.iter().enumerate() {
      // The first of a repeated ID wins, as a search from the top would.
      by_id.entry(game.id.clone()).or_insert(at);
   }
   with(|state| {
      state.search.keys = keys;
      state.search.by_id = by_id;
      state.search.games = Some(games);
   });
   Ok(())
}

/// The games of Discord's detectable list, with only what the plugin uses
/// (the full objects take several MB).
fn detectable_list(list: &Value) -> Result<Vec<Game>, String> {
   let games = list
      .items()
      .iter()
      .filter_map(|item| {
         // The detectable list calls the icon `icon_hash`; /rpc calls it
         // `icon`.
         let mut icon = field(item, "icon_hash");
         if icon.is_empty() {
            icon = field(item, "icon");
         }
         let skus = item
            .get("third_party_skus")
            .map_or_default(|skus| skus.items());
         // Every ID a store has for the game; which one is the game itself
         // is decided later from the store's titles.
         let ids = |distributor: &str| {
            skus
               .iter()
               .filter(|sku| field(sku, "distributor") == distributor)
               .map(|sku| field(sku, "id"))
               .filter(|id| safe(id))
               .take(MAX_STORE_IDS)
               .collect::<Vec<_>>()
         };
         // Steam app IDs go into a JSON request as numbers, so only real
         // ones are kept, written plainly ("0123" isn't a JSON number).
         let steam = ids("steam")
            .iter()
            .filter_map(|id| id.parse::<u32>().ok().filter(|&n| n > 0))
            .map(|n| n.to_string())
            .collect();
         let game = Game {
            id: field(item, "id"),
            name: field(item, "name"),
            icon,
            steam,
            // Upper case, like the catalog's ProductId they're matched to.
            xbox: ids("xbox")
               .iter()
               .map(|id| id.to_ascii_uppercase())
               .collect(),
         };
         (valid_id(&game.id) && !game.name.is_empty()).then_some(game)
      })
      .collect::<Vec<_>>();
   if games.is_empty() {
      return Err("Unexpected detectable response".to_owned());
   }
   Ok(games)
}

/// The game's name and icon from Discord's /rpc endpoint, if it answers.
async fn rpc_game(id: &str) -> Option<Game> {
   let data = match get_json(format!("{PUBLIC_API}/applications/{id}/rpc")).await {
      Ok(data) => data,
      Err(err) => {
         write(Level::Warn, &format!("game {id}: {err}"));
         return None;
      },
   };
   Some(Game {
      id: id.to_owned(),
      name: field(&data, "name"),
      icon: field(&data, "icon"),
      ..Game::default()
   })
}

/// Finds a manual ID's name and icon, in the downloaded list or from Discord.
pub async fn look_up(id: String) {
   let known = with(|state| {
      // A lookup that found no name is tried again.
      if state.looked_up.id == id && !state.looked_up.name.is_empty() {
         return Some(state.looked_up.clone());
      }
      state.search.game(&id).cloned()
   })
   .flatten();
   let game = match known {
      Some(game) => game,
      None => {
         rpc_game(&id).await.unwrap_or_else(|| {
            Game {
               id,
               ..Game::default()
            }
         })
      },
   };
   with(|state| state.looked_up = game);
}

/// Picks saved by the plugin's 1.13.0 to 1.13.2 have no icon: fetch it once
/// and save it.
pub async fn backfill_icon(id: String) {
   let Some(found) = rpc_game(&id).await else {
      return;
   };
   if found.icon.is_empty() {
      return;
   }
   let updated = with(|state| {
      (state.config.searched.id == id).then(|| {
         state.config.searched.icon = found.icon;
         state.config.searched.clone()
      })
   })
   .flatten();
   if let Some(game) = updated {
      save(SEARCHED_KEY, &game.to_json());
      refresh_page();
   }
}

/// Fetches Steam's portrait art for the recents that don't have it yet.
pub async fn fetch_portraits() {
   let games = with(|state| {
      state
         .recent
         .iter()
         .chain(&state.played)
         .map(|game| state.known(game))
         .collect::<Vec<_>>()
   })
   .unwrap_or_default();
   fetch_portraits_for(&games).await;
   // On its own, so the posters found so far show without waiting for it.
   defer(DEFER_SHRINK, 0);
}

/// Discord's image proxy, which serves a picture Discord has taken at any
/// size.
const MEDIA_PROXY: &str = "https://media.discordapp.net/";
/// The size Steam's posters are shown at: the Xbox Store posters' 160x240
/// (twice the tile's 80x120), where Steam's own are 300x450.
const SMALL_POSTER: &str = "width=160&height=240";

/// Has Discord take each recent's Steam poster once, and keeps the address
/// of its copy at [`SMALL_POSTER`] size: Steam has no smaller poster and
/// doesn't resize its own, Discord's proxy does. One run at a time. A
/// poster Discord refuses is skipped until restart, and a refusal pauses the
/// rest for [`ART_RETRY_MS`] (on a timer of its own, so poster lookups for
/// new recents go on). Saved, so each poster is asked about once.
pub async fn shrink_posters() {
   let wanted = with(|state| {
      if state.shrinking
         || !state.posters
         || now().saturating_sub(state.shrink_failed_at) < ART_RETRY_MS
      {
         return None;
      }
      let mut wanted = state
         .recent
         .iter()
         .chain(&state.played)
         .map(|game| state.known(game))
         .filter(|game| state.xbox_art(game, true).is_none())
         .filter_map(|game| Some((state.steam_poster(&game)?, game.id)))
         .filter(|(url, _)| {
            !state.small_posters.contains_key(url) && !state.shrink_refused.contains(url)
         })
         .collect::<Vec<_>>();
      wanted.sort();
      wanted.dedup_by(|a, b| a.0 == b.0);
      state.shrinking = !wanted.is_empty();
      Some(wanted)
   })
   .flatten()
   .unwrap_or_default();
   if wanted.is_empty() {
      return;
   }
   for (url, app) in wanted {
      let small = external_asset(&app, &url).await.and_then(|key| {
         let path = key.strip_prefix("mp:")?;
         let joiner = if path.contains('?') { '&' } else { '?' };
         Some(format!("{MEDIA_PROXY}{path}{joiner}{SMALL_POSTER}"))
      });
      let Some(small) = small else {
         with(|state| {
            state.shrink_refused.insert(url);
            state.shrink_failed_at = now();
         });
         break;
      };
      with(|state| state.small_posters.insert(url, small));
   }
   // Only the recents' posters are kept, so the saved list stays small.
   with(|state| {
      let kept = state
         .recent
         .iter()
         .chain(&state.played)
         .filter_map(|game| state.steam_poster(&state.known(game)))
         .collect::<Vec<_>>();
      state.small_posters.retain(|url, _| kept.contains(url));
      save_small_posters(&state.small_posters);
      state.shrinking = false;
   });
   refresh_page();
}
/// Fetches the posters for `games` that don't have them yet: the Xbox
/// Store's first, then Steam's, in one request to Steam's store API, for
/// the games the Xbox Store has no poster for. Does nothing while square
/// art is chosen.
async fn fetch_portraits_for(games: &[Game]) {
   let go =
      with(|state| state.posters && now().saturating_sub(state.posters_failed_at) >= ART_RETRY_MS);
   if go != Some(true) {
      return;
   }
   let failed = || with(|state| state.posters_failed_at = now());
   let xbox = games
      .iter()
      .flat_map(|game| game.xbox.iter().cloned())
      .collect::<Vec<_>>();
   if let Err(err) = fetch_xbox(&xbox).await {
      write(Level::Warn, &format!("Xbox posters: {err}"));
      // Steam may still have posters for these games.
      failed();
   }
   let wanted = with(|state| {
      // Every Steam ID of every game without an Xbox poster: which one is
      // the game is decided from Steam's titles when it's drawn.
      let mut ids = games
         .iter()
         .filter(|game| state.xbox_art(game, true).is_none())
         .flat_map(|game| game.steam.iter().cloned())
         .filter(|steam| !state.portraits.contains_key(steam))
         .collect::<Vec<_>>();
      ids.sort();
      ids.dedup();
      ids
   })
   .unwrap_or_default();
   if wanted.is_empty() {
      return;
   }
   let ids = wanted
      .iter()
      .map(|id| format!(r#"{{"appid":{id}}}"#))
      .collect::<Vec<_>>()
      .join(",");
   let input = format!(r#"{{"ids":[{ids}],{STEAM_REQUEST}}}"#);
   let url = format!("{STEAM_ITEMS}?input_json={}", url_encode(&input));
   // On a failed request nothing is recorded, so it's asked again later
   // instead of being taken as "Steam has no art".
   let data = match get_json(url).await {
      Ok(data) => data,
      Err(err) => {
         write(Level::Warn, &format!("Steam posters: {err}"));
         failed();
         return;
      },
   };
   let items = data
      .get("response")
      .and_then(|r| r.get("store_items"))
      .map_or_default(|i| i.items());
   let mut found = BTreeMap::new();
   for item in items {
      let Some(assets) = item.get("assets") else {
         continue;
      };
      let format = field(&assets, "asset_url_format");
      let capsule = field(&assets, "library_capsule");
      // A path under Steam's asset host, like "steam/apps/730/${FILENAME}?t=…"
      // (the query is Steam's own cache key).
      let usable = format.contains("${FILENAME}")
         && !capsule.is_empty()
         && ![&format, &capsule]
            .iter()
            .any(|part| part.contains("..") || part.contains('\\') || part.starts_with('/'));
      if usable {
         found.insert(field(&item, "appid"), Listing {
            title: field(&item, "name"),
            // Steam's item type: 0 is a game; 4 is DLC.
            game:  item.get("type").and_then(|t| t.integer()).unwrap_or(0) == 0,
            art:   format!("{STEAM_ASSETS}/{}", format.replace("${FILENAME}", &capsule)),
         });
      }
   }
   with(|state| {
      for id in wanted {
         let listing = found.remove(&id);
         state.portraits.insert(id, listing);
      }
   });
}

/// Looks up the Xbox Store products `skus` not looked up yet, in batches,
/// and keeps their titles, kinds and pictures (square box art, the same art
/// the `PlayStation` Store uses for most games, and the tall poster). Which
/// product is the game itself is decided from the titles when the art is
/// used ([`crate::state::State::xbox_art`]). A failed batch is asked again next
/// time.
async fn fetch_xbox(skus: &[String]) -> Result<(), String> {
   let mut wanted = with(|state| {
      skus
         .iter()
         .filter(|sku| !state.xbox.contains_key(*sku))
         .cloned()
         .collect::<Vec<_>>()
   })
   .unwrap_or_default();
   wanted.sort();
   wanted.dedup();
   for batch in wanted.chunks(XBOX_BATCH) {
      let data = get_json(format!(
         "{XBOX_CATALOG}?bigIds={}&market=US&languages=en-us",
         batch.join(",")
      ))
      .await?;
      let mut found = BTreeMap::new();
      for product in data.get("Products").map_or_default(|p| p.items()) {
         let Some(props) = product
            .get("LocalizedProperties")
            .and_then(|p| p.items().into_iter().next())
         else {
            continue;
         };
         let images = props.get("Images").map_or_default(|images| images.items());
         let image = |purpose: &str, size: &str| {
            images
               .iter()
               .filter(|image| field(image, "ImagePurpose") == purpose)
               .map(|image| field(image, "Uri"))
               .find(|uri| {
                  uri.starts_with("//store-images.s-microsoft.com/") && !uri.contains(['?', '#'])
               })
               .map_or_default(|uri| format!("https:{uri}?{size}"))
         };
         found.insert(
            field(&product, "ProductId").to_ascii_uppercase(),
            XboxItem {
               title:   field(&props, "ProductTitle"),
               game:    field(&product, "ProductKind") == "Game",
               // Plenty for Discord's 120px activity art, and the 80x120
               // posters.
               box_art: image("BoxArt", "w=512&h=512"),
               // Twice the recents' 80x120 tile, for sharp HiDPI screens;
               // quality 80 keeps it about a quarter of the 300x450 size.
               poster:  image("Poster", "w=160&h=240&q=80"),
            },
         );
      }
      with(|state| {
         for sku in batch {
            state.xbox.insert(sku.clone(), found.remove(sku));
         }
      });
   }
   Ok(())
}

/// Has Discord take `url` as an external asset of application `app`, so an
/// activity can show it: activities only take `mp:` keys, not plain URLs.
async fn external_asset(app: &str, url: &str) -> Option<String> {
   let response = api_send(ApiWrite {
      method: WriteMethod::Post,
      path:   format!("/applications/{app}/external-assets"),
      body:   Some(format!(r#"{{"urls":[{}]}}"#, quote(url))),
   })
   .await;
   let response = match response {
      Ok(response) if response.status < 400 => response,
      Ok(response) => {
         write(
            Level::Warn,
            &format!("external-assets: HTTP {}", response.status),
         );
         return None;
      },
      Err(err) => {
         write(Level::Warn, &format!("external-assets: {err:?}"));
         return None;
      },
   };
   let path = Value::parse(&response.body)
      .and_then(|data| {
         data
            .items()
            .first()
            .map(|item| field(item, "external_asset_path"))
      })
      .unwrap_or_default();
   if path.is_empty() {
      write(Level::Warn, "external-assets: unexpected reply");
      return None;
   }
   Some(format!("mp:{path}"))
}

/// Finds the active game's box art and has Discord take it, when the badge is
/// one that shows box art. A game is looked up once; a lookup that's still
/// running or failed (network, or Discord refusing the art) holds off the
/// next for [`ART_RETRY_MS`], since this runs after every menu event.
/// Returns whether it found art Discord took, which the profile doesn't
/// show until the next update.
pub async fn fetch_box_art() -> bool {
   let wanted = with(|state| {
      let config = &state.config;
      if !config.enabled || !config.wants_box_art() {
         return None;
      }
      let game = state.known(&state.active_game()?);
      if matches!(
         state.box_art.get(&game.id),
         Some(None | Some(BoxArt { asset: Some(_), .. }))
      ) || !valid_id(&game.id)
      {
         return None;
      }
      let now = now();
      if state
         .art_tries
         .get(&game.id)
         .is_some_and(|tried| now.saturating_sub(tried.at) < ART_RETRY_MS)
      {
         return None;
      }
      // Marked before the first request, so the next keystroke's call
      // doesn't start a second lookup while this one runs.
      state.art_tries.insert(game.id.clone(), ArtAttempt {
         at:     now,
         failed: false,
      });
      Some(game)
   })
   .flatten();
   let Some(game) = wanted else {
      return false;
   };
   let found = box_art_for(game.clone()).await;
   let taken = matches!(&found, Ok(Some(BoxArt { asset: Some(_), .. })));
   with(|state| {
      match found {
         Ok(art) => {
            let refused = art.as_ref().is_some_and(|art| art.asset.is_none());
            state.box_art.insert(game.id.clone(), art);
            if !refused {
               state.art_tries.remove(&game.id);
               return;
            }
         },
         Err(err) => write(Level::Warn, &format!("box art: {err}")),
      }
      if let Some(tried) = state.art_tries.get_mut(&game.id) {
         tried.failed = true;
      }
   });
   refresh_page();
   taken
}

/// The box art for `game` and Discord's key for it: `Ok(None)` when the
/// stores have none, `Err` when a request failed.
async fn box_art_for(mut game: Game) -> Result<Option<BoxArt>, String> {
   if game.xbox.is_empty() {
      // The game list is what links a game to the Xbox Store.
      detectable_games(true).await?;
      game = with(|state| state.known(&game)).unwrap_or(game);
      if game.xbox.is_empty() {
         return Ok(None);
      }
   }
   // Art found before but refused by Discord: only Discord is asked again.
   let known = with(|state| state.box_art.get(&game.id).cloned().flatten()).flatten();
   let url = if let Some(art) = known {
      art.url
   } else {
      fetch_xbox(&game.xbox).await?;
      // Matched by the official name, not a custom title, to find the
      // standard edition rather than an Ultimate one or a DLC pack.
      let Some(url) = with(|state| state.xbox_art(&game, false)).flatten() else {
         return Ok(None);
      };
      url
   };
   let asset = external_asset(&game.id, &url).await;
   Ok(Some(BoxArt { url, asset }))
}

#[cfg(test)]
mod tests {
   use super::*;

   #[test]
   fn ico_sizes_come_from_the_header() {
      let mut ico = vec![0, 0, 1, 0, 3, 0];
      for width in [16_u8, 0, 48] {
         ico.push(width);
         ico.extend([0; 15]);
      }
      assert_eq!(ico_largest(&ico), Some(256));
      assert_eq!(ico_largest(&ico[..6 + 16]), Some(16));
      assert_eq!(ico_largest(b"\x89PNG\r\n"), None);
      assert_eq!(ico_largest(&[0, 0, 1]), None);
   }

   #[test]
   fn reads_png_sizes() {
      let mut png = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec();
      png.extend_from_slice(&640u32.to_be_bytes());
      png.extend_from_slice(&98u32.to_be_bytes());
      assert_eq!(png_size(&png), Some((640, 98)));
      assert_eq!(png_size(&png[..20]), None);
      assert_eq!(png_size(b"GIF89a not a png at all..."), None);
      assert_eq!(thousands(164_228), "164,228");
      assert_eq!(thousands(999), "999");
      assert_eq!(thousands(1_000_000), "1,000,000");
   }
}
