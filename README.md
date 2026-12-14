# custom-game-activity

A Discord Phoenix plugin that lets you show any game as your **"Playing"** status on Discord Phoenix.

<img width="453" height="246" alt="image" src="https://github.com/user-attachments/assets/9bc74819-1015-4535-b4a9-b571a7e2c801" />

 *This is a plugin that covers GAME RPC queries, requires Discord Phoenix, Sunbird to be installed.*
 > [!WARNING]
 > This plugin is experimental, and may carry adverse effects (although it's unlikely); thus is provided as a proof of concept, as-is.
>
> This is meant to be used as a fundamental reference about the basics of the Discord Status RPC API in the pretense of education and game development testing purposes, and any use cases that leads to abuse is highly discouraged and is not condoned by the developer of the plugin, and the creators of Sunbird.
>
> As such, the developer, and the creators of Sunbird will not be liable.
>
> Use at your own risk.

---

## What's new in 2.0 (Rust edition)

Version 2.0 is a full rewrite in Rust, and it feels like a different plugin. Instead of a long list of settings, everything now lives in one menu that opens with a single click from your account bar. You can see your activity card exactly as your friends will before it goes out, find games as you type, bring back recent picks in one click, and pick a console badge from a row of logos.

<!-- 📸 SCREENSHOT 1 · The whole 2.0 menu (hero shot).
     Show: the menu open with a game picked (e.g. GTA VI), a console badge selected (XBOX or PS5),
     the Live Activity card + Status Details at the top, and a few games in Recents.
     Tip: a wide window, so the platform row fits on one line. -->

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
> Version 2.0 is only tested on Discord **v2.0.1000825**. On other versions, the quick settings joystick in your account bar may not show up. If it's missing, open the menu from the plugin's settings instead: **Sunbird Settings** > **Plugins** > **Custom Game Activity** > **Open menu**.

<!-- 📸 SCREENSHOT 2 (optional) · Where to see your Sunbird version.
     Show: Sunbird Settings > Updater (or wherever the version shows), with v0.8.2 visible,
     so people can check before installing. -->

---

## *b-but what does it even do?*

- 🎮 **Everything in one menu**

  A little joystick button sits in your account bar, right next to mute and deafen. One click opens the whole plugin in a single, tidy menu. Hover over it first and it quietly tells you what's going on: whether it's on, which game is showing, and how you picked it.

  <!-- 📸 SCREENSHOT 3 · The joystick button in the account bar, with its tooltip.
       Show: the bottom-left account bar (mute / deafen / settings + the joystick), mouse hovering
       the joystick so the tooltip reads e.g. "Custom Game Activity: On · GTA VI · Game search · PS5".
       Crop tight: just the account bar and the tooltip. -->

- 👀 **See it before everyone else does**

  The top of the menu shows your activity card the way your friends will see it, with *"Playing on XBOX"*, the game's art, its name and a ticking timer. Beside it, **Status Details** sums everything up at a glance, including **Activity Art**: whether your activity is showing the game's **Box art** or Discord's **Game icon** (and why, if the box art couldn't be used). And every time you pick a game or change the badge, an **Applying… · *game name*** notification pops up, followed by **Game status set** with the game's picture and a quick rundown (custom title, activity art, which game wins) once it's on your profile. In between, the card's timer and the **Status** row say **Applying…**.

  <!-- 📸 SCREENSHOT 4 · The Live Activity card + Status Details.
       Show: the top frame of the menu only, with a console badge picked so Activity Art reads "Box art"
       and the card shows the box art. Crop to the frame and its two titles, plus the
       "Show my custom game" switch and the "Activity art: Game icon | Box art" switch below it. -->

  <!-- 📸 SCREENSHOT 5 · The "Applying…" / "Game status set" notifications.
       Show: the banners that pop up after picking a game ("Applying… · <name>", then "Game status set · <name>" with thumbnail + rundown).
       Crop to the banner. -->

- 🔍 **Find any game in seconds**

  Start typing a name like "Halo" or "Minecraft" and suggestions appear as you type, each with its icon, straight from Discord's own list of games. Click one and you're set. No need to spell it perfectly: typos ("minecarft"), initials ("gta", "rdr2"), numbers for Roman numerals ("gta 6"), words in any order and missing letters ("mncrft") all find it. Prefer the button? Press **Search**, and press it again to jump to the next match.

  <!-- 📸 SCREENSHOT 6 · Search-as-you-type.
       Show: a few letters typed in the search box (e.g. "halo") and the Search Results box underneath
       with several suggestions and their icons. -->

- 🕘 **Your recent games, one click away**

  Every game you set is kept under **Your custom games**, and the games Discord sees you actually playing are kept under **Games you played**. **Load** brings one back instantly, **Remove** clears it out. Show them as a **Grid** or a **List**, with Discord's **Square** icons or tall **Poster** art (from the Xbox Store, or Steam when the Xbox Store doesn't have it). Each game gets the art of its standard edition, not an Ultimate edition or a DLC pack.

  <!-- 📸 SCREENSHOT 7 · Recents.
       Show: "Your custom games" and "Games you played" as a Grid with Poster art.
       Optional second shot (side by side): the same recents as a List with Square art,
       to show off the Layout / Art switches. -->

- 🆔 **Already know the game's ID? Skip the search**

  Every game on Discord has an Application ID. If you have one, paste it in and you're good to go.

- 🕹️ **Show off a console badge**

  Make it look like you're playing on XBOX, PS5, PS4, Meta Quest, Samsung, Desktop, Android, iOS or Embedded, so your profile says something like *"Playing on XBOX"*. Each platform has its own logo, and the one you pick lights up in its colour. With any badge except Desktop, your activity shows the game's store box art, just like a real console activity, instead of Discord's small app icon (for games sold on the Xbox Store). Prefer the icon? Flip **Activity art**, just below the preview and **Show my custom game**, from **Box art** to **Game icon**.

  <!-- 📸 SCREENSHOT 8 · The platform badge row.
       Show: the ten platform squares with their logos, one selected (outlined in its colour,
       name highlighted). -->

  <!-- 📸 SCREENSHOT 9 · What friends see: box art vs. icon (the best "before / after").
       Show: your profile/activity as seen from a SECOND account, with a console badge:
       "Playing on PlayStation" + GTA VI box art. Next to it, the same game with no badge
       (plain app icon), or with Desktop. Two crops side by side works well. -->

- ✏️ **Name it whatever you want**

  Don't like the official title? Swap it for any text you like.

  <!-- 📸 SCREENSHOT 10 (optional) · A custom title.
       Show: the card with a custom title typed in (the "Custom title for <game>" line under the name),
       or how it looks on your profile from a second account. -->

- 🎯 **Let real games take over (if you want)**

  Switch this on and, whenever Discord spots a game you're actually playing, that game shows instead of your custom one. **Status Details** shows which one wins under **Status Priority**.

- 🎧 **Your other statuses are safe**

  Your custom status and Spotify are untouched and won't disappear, and the "time played" counter keeps going instead of starting over.

- 💾 **It remembers everything**

  Close Discord, open it again, and your game, badge, title, recents and layout are all still there.

---

## How to use it

### 1. **Have it installed**
   **From the Plugin Catalog (recommended: you get updates; Windows, macOS and Linux)**
   - Open **Sunbird Settings**, go to **Plugin Catalog** and click <kbd>+ Repository</kbd>.
   - Type `steb-git/custom-game-activity` and add it.
   - Find **custom-game-activity** in the catalog and click **Install**. New versions then come through Sunbird's updates, like any other plugin.

   **Or from a file**
   - Download `custom-game-activity.wasm` from the [Releases](https://github.com/steb-git/custom-game-activity/releases) page.
   - Open **Sunbird Settings**, go to **Plugins**, click <kbd>+File</kbd> and pick the file you downloaded. A plugin added this way doesn't update by itself; reinstall it from the Plugin Catalog to get updates.

   Then make sure **Show my custom game** is switched on in the plugin's settings.
> [!NOTE]
> Sunbird will ask you to allow four permissions. See [What it asks for](#what-it-asks-for) for what each one is used for.

<!-- 📸 SCREENSHOT 11 · Installing.
     Show: Sunbird Settings > Plugins with the +File button (an arrow or circle on it helps),
     and/or the permission prompt listing Gateway send, HTTP, Discord read and Discord write. -->

<!-- 📸 SCREENSHOT 12 · The plugin's settings panel.
     Show: the plugin expanded in Sunbird's Plugins list, with the "Show my custom game" switch
     and the "Open menu" button. -->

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
   - Below the preview, under **Show my custom game**, **Activity art** picks what your activity shows with a console badge: the game's **Box art** (default) or its **Game icon**.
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

When you install it, Sunbird lists four permissions. Here's what each one is for:

| Permission | Why the plugin needs it |
|---|---|
| **Gateway send** | Adds your chosen game to the status update Discord sends, and keeps your usual status in it while a change is being shown. This is the heart of the plugin. |
| **HTTP** | Loads Discord's public list of games for the search, the Xbox Store's box art and posters, and Steam's posters for games the Xbox Store doesn't have. |
| **Discord read** | Reads which status you picked (Online, Idle, Do Not Disturb or Invisible) from your settings (`/users/@me/settings-proto/1`), so the plugin can put it back after showing a change. Nothing else is read. |
| **Discord write** | Hands the box art's address to Discord (`/applications/<game>/external-assets`), so your activity can show it, and switches your status for a moment and back (`/users/@me/settings-proto/1`) to show a change. Nothing is posted, and no other setting is changed. |

---

## Where the pictures come from

The plugin doesn't ship any game art of its own. Everything you see is loaded from public sources when it's needed:

| Picture | Source |
|---|---|
| **Square** game icons (search suggestions, recents, the preview card and notifications) | Discord's own app icons, from Discord's CDN (`cdn.discordapp.com`) |
| **Poster** art (the tall covers in recents) | First the Xbox Store's public catalog (`displaycatalog.mp.microsoft.com`, images from `store-images.s-microsoft.com`); for games it doesn't have, Steam's public store data (`api.steampowered.com`, images from `shared.akamai.steamstatic.com`). Only for games Discord links to those stores; anything else falls back to Discord's square icon. |
| **Box art** (your activity and the preview card, with any badge except Desktop) | The Xbox Store's public catalog (`displaycatalog.mp.microsoft.com`, images from `store-images.s-microsoft.com`), only for games Discord links to the Xbox Store. Discord then serves it to your friends through its own image proxy. Anything else keeps Discord's square icon. |
| Platform logos (XBOX, PlayStation, Meta, Android, Apple) | [Simple Icons](https://simpleicons.org), released under CC0 and built into the plugin |
| Other menu icons (joystick, controller, clock and so on) | Drawn for this plugin |

> [!NOTE]
> Game art, names and platform logos belong to their respective owners. They're shown only so you can recognise the game or platform you're picking.

---

## Building it yourself

The Rust source lives right here in the repo (`src/lib.rs`). To build it you'll need:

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

---
## Credits
- **@viniwalkersp** on Discord ([GitHub](https://github.com/viniwalkersp)), for the idea behind applying changes automatically (switching your status for a moment instead of asking you to set Idle).

---

## Privacy notice
No personal data is collected or stored. The only things saved are your selected game (its ID, name and icon), your recent games, the games Discord saw you play, and your plugin settings, all kept locally on your device. Game info comes from Discord's public game list, box art and posters from the Xbox Store's public catalog, and other posters from Steam's public store data; none of those requests include anything about you. With a console badge, the box art's address is also sent to Discord so your activity can show it. To show a change, the plugin reads which status you picked in your Discord settings and switches it for a moment and back; no other setting is read or changed. It only changes what others see on your profile and never installs, launches or runs the game.

> [!NOTE]
> This only changes what other people see on your profile. It doesn't install, launch or run the game.
