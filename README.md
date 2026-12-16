<h1 align=center>custom-game-activity</h1>

<p align=center>A Discord Phoenix plugin that lets you show any game as your <b>"Playing"</b> status on Discord Phoenix.</p>

<img width="972" height="941" alt="image" src="https://github.com/user-attachments/assets/a1c2afe8-1282-4796-ba4a-48a4155e361b" />


 <p align=center><i>This is a plugin that covers GAME RPC queries, requires Discord Phoenix, Sunbird to be installed.*</i></p>
 
 > [!WARNING]
 > This plugin is experimental, and may carry adverse effects (although it's unlikely); thus is provided as a proof of concept, as-is.
>
> This is meant to be used as a fundamental reference about the basics of the Discord Status RPC API in the pretense of education and game development testing purposes, and any use cases that leads to abuse is highly discouraged and is not condoned by the developer of the plugin, and the creators of Sunbird.
>
> As such, the developer, and the creators of Sunbird will not be liable.
>
> Use at your own risk.

---

## What's new in 2.3

Every recent game now has its own **Game Details** page, right inside the menu. Press **View Game Page** under a game in your recents and you get something like a store page: the game's banner, poster and logo, its genres, developer, publisher, release date and description, a few store facts at a glance, screenshots, and quick links to its store pages, Steam Community, PCGamingWiki and trailers. It also shows **your stats** for that game: how often you've played it, how often you've set it, how long it's been shown as your status, and which badge you set it with most.

<!-- 📸 SCREENSHOT A · Game Details, top half.
     Show: a Steam game with a wordmark logo (e.g. Left 4 Dead 2 or Balatro): the banner,
     the poster with "Load custom game activity" / "Remove from recent" under it, the logo,
     name, STEAM pill, genre pills, facts, description, and the "At a glance" pane with the icon. -->

<!-- 📸 SCREENSHOT B · Game Details, bottom half.
     Show: the four stat panes (Times played, Times set as your game, Shown as your status,
     Platform set most) beside the Links pane, then the Screenshots row and the blurple
     "Back to custom game activity settings" button. Ideally a game you've used a few times,
     so the stats have numbers and pills like "TOP GAME". -->

## What's new in 2.0 (Rust edition)

Version 2.0 is a full rewrite in Rust, and it feels like a different plugin. Instead of a long list of settings, everything now lives in one menu that opens with a single click from your account bar. You can see your activity card exactly as your friends will before it goes out, find games as you type, bring back recent picks in one click, and pick a console badge from a row of logos.

> [!CAUTION]
> The Rust edition is **experimental**. It's built against Sunbird's SDK at stable [**v0.8.2**](https://github.com/sunbird-tools/sunbird/releases/tag/v0.8.2). Other Sunbird builds may refuse it or behave differently.

If you'd rather stay on the original JavaScript version, it's still here as [`custom-game-activity.js`](custom-game-activity.js), on the [`js-legacy`](https://github.com/steb-git/custom-game-activity/tree/js-legacy) branch (the repo as it was before 2.0), and in the [`js_prerust_FINAL`](https://github.com/steb-git/custom-game-activity/releases/tag/js_prerust_FINAL) release (1.13.4). It won't get new features.

---

## Compatibility

| Platform | Supported |
|---|---|
| Windows | Yes |
| macOS | Yes |
| Linux | Yes |
| Android | Not yet |
| iOS | Not yet |

> [!IMPORTANT]
> **Why not on phones?**
>
> The plugin sets your game by tweaking the status update Discord sends when your status changes. Sunbird only lets plugins do that on desktop clients; its Android and iOS versions don't have that hook it needs to change the status yet.
>
> *(This is about the device **you** run the plugin on. Your friends see your game on any device.)*
>
> **Which Sunbird do I need?**
>
> Version 2.0 needs Sunbird **v0.8.2** or newer, the first stable release that lets plugins adjust that status update. Older builds, including v0.8.1, refuse to install it with a message about `gateway-send`; if you see that, update Sunbird first. Still on an older Sunbird? Use the JavaScript version ([`js_prerust_FINAL`](https://github.com/steb-git/custom-game-activity/releases/tag/js_prerust_FINAL)).

> [!WARNING]
> **Which Discord version?**
>
> Version 2.0 is only tested on Discord **v2.0.100825**. On other versions, the quick settings joystick in your account bar may not show up. If it's missing, open the menu from the plugin's settings instead: **Sunbird Settings** > **Plugins** > **Custom Game Activity** > **Open menu**.
---

## *b-but what does it even do?*

### 🎮 **Everything in one menu**
  
<img width="366" height="117" alt="image" src="https://github.com/user-attachments/assets/fcc6518d-1a80-4a12-9e15-30735c87a23e" />

  A little joystick button sits in your account bar, right next to mute and deafen. One click opens the whole plugin in a single, tidy menu. Hover over it first and it quietly tells you what's going on: whether it's on, which game is showing, and how you picked it. 

### 👀 **See it before everyone else does**
  
<img width="937" height="222" alt="image" src="https://github.com/user-attachments/assets/f71c7b53-c545-4d49-8a06-5a234838db4c" />

  The top of the menu shows your activity card the way your friends will see it, with *"Playing on XBOX"*, the game's art, its name and a ticking timer. Beside it, **Status Details** sums everything up at a glance, including **Activity Art**: whether your activity is showing the game's **Box art** or Discord's **Game icon** (and why, if the box art couldn't be used), and **Timer**: whether the elapsed time **Keeps running** or **Restarts each time**. 
  
  And every time you pick a game or change the badge, an **Applying… · *game name*** notification pops up, followed by **Game status set** with the game's picture and a quick rundown (custom title, activity art, which game wins) once it's on your profile. In between, the card's timer and the **Status** row say **Applying…**.

<img width="416" height="124" alt="image" src="https://github.com/user-attachments/assets/d0775af6-c0c1-4d10-9160-f3a6c52536a8" />

### 🔍 **Find any game in seconds**
  
<img width="950" height="325" alt="image" src="https://github.com/user-attachments/assets/43d98e9e-95d4-400f-8db5-8f5e8ee31b77" />

  Start typing a name like "Halo" or "Minecraft" and suggestions appear as you type, each with its icon, straight from Discord's own list of games. Click one and you're set. No need to spell it perfectly: typos ("minecarft"), initials ("gta", "rdr2"), numbers for Roman numerals ("gta 6"), words in any order and missing letters ("mncrft") all find it. 
  
  Prefer the button? Press **Search**, and press it again to jump to the next match.

### 🕘 **Your recent games, one click away**

<img width="937" height="662" alt="image" src="https://github.com/user-attachments/assets/805d4319-8eed-4136-8dba-3bb618168d0f" />

  Every game you set is kept under **Your custom games**, and the games Discord sees you actually playing are kept under **Games you played**, including games you play on a linked console (PlayStation or XBOX) while Discord is open. **Load** brings one back instantly, **Remove** clears it out. Show them as a **Grid** or a **List**, with Discord's **Square** icons or tall **Poster** art (from the Xbox Store, or Steam when the Xbox Store doesn't have it; for games on neither, like PlayStation exclusives, Discord's own cover, or a gray placeholder when there's none). 
  
  Each game gets the art of its standard edition, not an Ultimate edition or a DLC pack.

  <!-- 📸 SCREENSHOT 7 · Recents.
       Show: "Your custom games" and "Games you played" as a Grid with Poster art.
       Optional second shot (side by side): the same recents as a List with Square art,
       to show off the Layout / Art switches. -->

### 📖 **A details page for every game**

  Press **View Game Page** under any game in your recents and the menu turns into a little store page for it (marked **BETA**). Up top: the game's banner, its poster, its logo (when the store has one) and name, with a **STEAM** or **XBOX** pill showing where the details came from. Then its genres, developer, publisher, release date and description, and an **At a glance** pane with things like its Metacritic score, Steam reviews, achievements, platforms and price. Further down are screenshots, and **Load custom game activity** / **Remove from recent** sit right under the poster.

  The **Links** pane opens the game's **Steam Store Page** or **XBOX Store Page**, its **Steam Community** hub, its **PCGamingWiki** page, and **Trailers on YouTube** in your browser.

  Details come from Steam first, then the XBOX Store, then Discord. Games that aren't on either store (PlayStation exclusives, for example) still get a page, with what Discord knows about them: its cover where the poster goes, or a gray placeholder if it has none.

<!-- 📸 SCREENSHOT C · The "View Game Page" button.
     Show: a recents tile (Grid layout) with Load / Remove and the "View Game Page" button under them. -->

<!-- 📸 SCREENSHOT D · Links pane (optional close-up).
     Show: the Links pane with the Steam / XBOX logos beside each button. -->

### 📊 **Your stats for each game**

  Each game's page counts, on your device only:
  - **Times played**: how often Discord saw you actually playing it.
  - **Times set as your game**: how often you picked it here.
  - **Shown as your status**: how long it's been on your profile as your custom game.
  - **Platform set most**: the badge you used with it most, in that badge's colour with its logo.

  Pills beside them show where the game stands among all your games, like **TOP GAME** or **#3 OF 8**.

<!-- 📸 SCREENSHOT E · Stats close-up (optional).
     Show: the four stat panes with real numbers, a "TOP GAME" pill and a coloured platform name (e.g. XBOX in green). -->

### 🆔 **Already know the game's ID? Skip the search**

  Every game on Discord has an Application ID. If you have one, paste it in and you're good to go.

### 🕹️ **Show off a console badge**

<img width="446" height="186" alt="image" src="https://github.com/user-attachments/assets/0c8a3418-24d7-4cbc-a5ee-84b36f81b3fb" />

  Make it look like you're playing on XBOX, PS5, PS4, Meta Quest, Samsung, Desktop, Android, iOS or Embedded, so your profile says something like *"Playing on XBOX"*. Each platform has its own logo, and the one you pick gets a bright outline. With the PS5 and PS4 badges, your activity shows the game's store box art, just like a real PlayStation activity, instead of Discord's small app icon (for games sold on the Xbox Store). Other badges start on the game's icon.
  
  Want the other one? Flip **Activity art**, just below the preview and **Show my custom game**, between **Box art** and **Game icon**. Box art works with any badge except None and Desktop. Picking a new badge sets it back to what suits that badge.

<img width="946" height="177" alt="image" src="https://github.com/user-attachments/assets/b0fb2cf4-0f09-418c-9f6e-a17362dd66f5" />


### ✏️ **Name it whatever you want**

  Don't like the official title? Swap it for any text you like.

### 🎯 **Let real games take over (if you want)**

  Switch this on and, whenever Discord spots a game you're actually playing, that game shows instead of your custom one. **Status Details** shows which one wins under **Status Priority**.

### 🎧 **Your other statuses are safe**

  Your custom status and Spotify are untouched and won't disappear, and the "time played" counter keeps going instead of starting over.

### ⏱️ **Keep the timer, or start it over**

  Next to **Activity art** under the preview, the **Timer** switch picks what happens to the elapsed time. **Keep running** (the default) keeps counting when you change the badge or restart Discord. **Restart** starts it over each time. Picking another game, or turning the plugin off, always starts it over.

### 💾 **It remembers everything**

  Close Discord, open it again, and your game, badge, title, recents, layout, stats and (with **Keep running**) the timer are all still there.

---

## Installation

### 1. **Have it installed**

<img width="916" height="346" alt="image" src="https://github.com/user-attachments/assets/f5173d17-315a-41b9-8bd1-937f62374a75" />

> [!IMPORTANT]
> ⚠️ If you already have the plugin catalog added, and are currently facing **hash-related installation errors**, please click <kbd>Refresh</kbd> in the Plugin Catalog menu.

   **From the Plugin Catalog (recommended: you get updates; Windows, macOS and Linux)**
   - Open **Sunbird Settings**, go to **Plugin Catalog** and click <kbd>+ Repository</kbd>.
   - Type `steb-git/custom-game-activity` and add it.
   <img width="372" height="169" alt="image" src="https://github.com/user-attachments/assets/e5ce68cb-610f-4827-a3b7-fd3b87c83db4" />

   - Find **custom-game-activity** at the last part of the catalog and click **Install**. New versions then come through Sunbird's updates, like any other plugin.

   **Or from a file**
   - Download `custom-game-activity.wasm` from the [Releases](https://github.com/steb-git/custom-game-activity/releases) page.
   - Open **Sunbird Settings**, go to **Plugins**, click <kbd>+File</kbd> and pick the file you downloaded. A plugin added this way doesn't update by itself; reinstall it from the Plugin Catalog to get updates.

   Then make sure **Show my custom game** is switched on in the plugin's settings.
> [!NOTE]
> Sunbird will ask you to allow five permissions. See [What it asks for](#what-it-asks-for) for what each one is used for.

### 2. **Pick your game**
   - Click the joystick button in your account bar (or press **Open menu** in the plugin's settings) to open the menu.
   - Start typing a game's name and click one of the suggestions that appear. Pressing **Search** or <kbd>Enter</kbd> works too.
   - An **Applying…** notification shows the game it picked. A **Game status set** one, with the game's picture, follows once it's on your profile.
> [!TIP]
>  Not the one you wanted? Press **Search** again to cycle through the other matches.
   - Played it before? Press **Load** on it under **Recents**.
   - Or, if you have a Game ID (which you can look up online), paste it under **Or use an Application ID** and press **Use ID**.

### 3. **Make it yours (optional)**
   - Click a console under **Platform badge** to show a badge.
   - Below the preview, under **Show my custom game**, **Activity art** picks what your activity shows with a console badge: the game's **Box art** (where PS5 and PS4 start) or its **Game icon** (where the other badges start).
   - Type something under **Custom title** if you want a different name to show, then press **Apply**. Leave it empty to go back to the official name.

### 4. **That's it!**
   - Your game shows on your profile by itself a moment later, just like the preview at the top of the menu. The same goes for every change to the game, badge or title, and for turning the plugin off.
   - Your own status dot may blink to another status for a second while it does that. Friends keep seeing your usual status.

<!-- 📸 SCREENSHOT 13 · Setting Idle by hand (only the fallback now; optional).
     Show: the status menu opened from your profile with "Idle" highlighted (an arrow on it helps). -->
> [!IMPORTANT]
> **Why the blink?**
>
> Due to technical limitations, Discord only updates your activity when your status changes. So the plugin switches your status for a moment and back, which makes Discord send your new game right away. While it does, it keeps your usual status in what goes out, so friends see only the new game.
>
> If a switch fails, the plugin tries again by itself (three tries; when Discord says it's too busy, error 429, it waits as long as Discord asks). If none work, a **Change not shown yet** notification tells you, and you can do it by hand (your next change still tries by itself): tap your profile info and set your status to **Idle** once, then switch back. You're set to Invisible? Then there's nothing to show: friends don't see an invisible user's game.

---

## What it asks for

When you install it, Sunbird lists five permissions. Here's what each one is for:

| Permission | Why the plugin needs it |
|---|---|
| **Gateway events** | Listens to one event only, Discord's list of your account's sessions (`SESSIONS_REPLACE`), so games you play on another device, such as a linked PlayStation or XBOX, show up under **Games you played** and in your stats. No other event is read, and the message cache Sunbird includes with this permission is never touched. |
| **Gateway send** | Adds your chosen game to the status update Discord sends, and keeps your usual status in it while a change is being shown. This is the heart of the plugin. |
| **HTTP** | Loads Discord's public list of games for the search, the Xbox Store's box art and posters, and Steam's posters for games the Xbox Store doesn't have. For a game's details page, it also loads the game's public store details from Steam (`store.steampowered.com`, `api.steampowered.com`) and the XBOX Store, its logo from Steam's CDN, and, for newer Steam games whose logo Steam only names in its app info, that app info from the public mirror `api.steamcmd.net`. |
| **Discord read** | Reads which status you picked (Online, Idle, Do Not Disturb or Invisible) from your settings (`/users/@me/settings-proto/1`), so the plugin can put it back after showing a change. Nothing else is read. Sunbird always asks for it together with Discord write. |
| **Discord write** | Hands the box art's address to Discord (`/applications/<game>/external-assets`), so your activity can show it, and does the same once for each recent game's Steam poster, so Discord can serve it smaller in the menu. It also switches your status for a moment and back (`/users/@me/settings-proto/1`) to show a change. Nothing is posted, and no other setting is changed. |

---

## Where the pictures come from

The plugin doesn't ship any game art of its own. Everything you see is loaded from public sources when it's needed:

| Picture | Source |
|---|---|
| **Square** game icons (search suggestions, recents, the preview card and notifications) | Discord's own app icons, from Discord's CDN (`cdn.discordapp.com`) |
| **Poster** art (the tall covers in recents) | First the Xbox Store's public catalog (`displaycatalog.mp.microsoft.com`, images from `store-images.s-microsoft.com`); for games it doesn't have, Steam's public store data (`api.steampowered.com`, images from `shared.akamai.steamstatic.com`). Only for games Discord links to those stores; for anything else, Discord's own cover (`cdn.discordapp.com`), or a gray placeholder drawn by the plugin. |
| **Box art** (your activity and the preview card, with any badge except Desktop) | The Xbox Store's public catalog (`displaycatalog.mp.microsoft.com`, images from `store-images.s-microsoft.com`), only for games Discord links to the Xbox Store. Discord then serves it to your friends through its own image proxy. Anything else keeps Discord's square icon. |
| **Game Details** page (banner, poster, logo, screenshots, description and facts) | Steam's public store data (`store.steampowered.com`, `api.steampowered.com`, images from `shared.akamai.steamstatic.com`), with the logo's file name for newer games from `api.steamcmd.net`; for games Steam doesn't have, the XBOX Store's public catalog; and Discord's own app details. Blank logos are skipped. |
| Platform logos (XBOX, PlayStation, Meta, Android, Apple, Steam) | [Simple Icons](https://simpleicons.org), released under CC0 and built into the plugin |
| Other menu icons (joystick, controller, clock and so on) | Drawn for this plugin |

> [!NOTE]
> Game art, names and platform logos belong to their respective owners. They're shown only so you can recognise the game or platform you're picking.

---

## Building it yourself

The Rust source lives right here in the repo (`src/`). To build it you'll need:

- [rustup](https://rustup.rs). The exact nightly toolchain is pinned in `rust-toolchain.toml` and installs itself on the first build.
- Sunbird's `plugin-pack`, from the same SDK revision:
  ```powershell
  cargo install --locked --git https://github.com/sunbird-tools/sunbird --tag v0.8.2 plugin-pack
  ```
- Binaryen's `wasm-opt`, either on your PATH or passed to the script.

Then run:

```powershell
.\build.ps1 -WasmOpt <folder holding wasm-opt>
```

The finished plugin lands in `dist/custom-game-activity.wasm`, ready for <kbd>+File</kbd>.

To run the unit tests (search, protobuf and the other parts that don't call Sunbird), use `.\build.ps1 -Test`. It needs only rustup.

---
## Credits
- **@viniwalkersp** on Discord ([GitHub](https://github.com/viniwalkersp)), for the idea behind applying changes automatically (switching your status for a moment instead of asking you to set Idle).

---

## Privacy notice
No personal data is collected or stored. 

The only things saved are your selected game (its ID, name and icon), your recent games, the games Discord saw you play (here or on a linked console), your per-game stats (how often each was played, set and shown, and with which badge), when your shown game's timer started, and your plugin settings, all kept locally on your device. 

Game info comes from Discord's public game list, box art and posters from the Xbox Store's public catalog, and other posters from Steam's public store data; a game's details page also asks Steam, the XBOX Store and `api.steamcmd.net` about that game. None of those requests include anything about you. The links on a details page open in your browser only when you press them. With a console badge, the box art's address is also sent to Discord so your activity can show it, and each recent game's Steam poster address is sent to Discord once, so the menu can load a smaller copy. 

To show a change, the plugin reads which status you picked in your Discord settings and switches it for a moment and back; no other setting is read or changed. It only changes what others see on your profile and never installs, launches or runs the game.

> [!NOTE]
> This only changes what other people see on your profile. It doesn't install, launch or run the game.
