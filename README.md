# custom-game-activity

A Discord Phoenix plugin that lets you show any game as your **"Playing"** status on Discord Phoenix, even if you're **not** running it.

...best of all, you don't even have to own the game, or own a console for one anymore! 👀

<img width="310" height="225" alt="image" src="https://github.com/user-attachments/assets/70c6d23b-d518-464e-87f5-459234222012" />
 
*finally, at last! this is your one-shot ticket if you need extra larp rights :P*

 *This is a plugin that covers GAME RPC queries, requires Discord Phoenix, Sunbird to be installed.*
 > [!WARNING]
 > *this plugin is experimental, and may carry adverse effects (although it's unlikely); thus is provided as a proof of concept, as-is. This is meant to be used as a fundamental reference about the basics of the Discord Status RPC API in the pretense of education, and any use cases that leads to abuse is highly discouraged and is not condoned by the developer of the plugin, and the creators of Sunbird. Use at your own risk.*
 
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
 
---
 
## *b-but what does it even do?*
 
- 🔍 **Find any game in seconds**

  Type a name like "Halo" or "Minecraft" and the plugin looks it up in Discord's own list of games. Got the wrong one? Just tap **Search** again and it jumps to the next match.
 
- 🆔 **Already know the game's ID? Skip the search**

  Every game on Discord has an Application ID. If you have one, paste it in and you're good to go.
 
- 🎮 **Show off a console badge**

  Make it look like you're playing on Xbox, PS5, PS4, Meta Quest, Samsung, Desktop, Android or iOS, so your profile says something like *"Playing on Xbox"*.
 
- 🖼️ **See it before everyone else does**

  Every time you pick a game or change the badge, a **Game status set · *game name*** notification pops up with the game's thumbnail and badge, so you know exactly what your profile is about to show. *(Pictures show on desktop.)*
 
- ✏️ **Name it whatever you want**

  Don't like the official title? Swap it for any text you like.
 
- 🎧 **Your other statuses are safe**

  Your custom status and Spotify are untouched and won't disappear, and the "time played" counter keeps going instead of starting over.
 
- 💾 **It remembers your pick**

  Close Discord, open it again, and your game is still there.
 
---
 
## How to use it

<img width="1430" height="1008" alt="image" src="https://github.com/user-attachments/assets/0d0e5457-5f88-4f2c-a256-ce8eec4a3e72" />

### 1. **Have it installed**
   - Open **Sunbird Settings** and install it in two ways, either will work:
     
     - Click <kbd>+URL</kbd> and copy the plugin's raw address:
     ```http
     https://raw.githubusercontent.com/steb-git/custom-game-activity/refs/heads/main/custom-game-activity.js
     ```
     - Or, you can install the plugin [from releases](https://github.com/steb-git/custom-game-activity/releases/tag/js_prerust_FINAL), and click <kbd>+File</kbd> to manually import the plugin file.
   - Open the plugin settings and flip on **Enable Custom Game Status**.
 
### 2. **Pick your game**
   - Type a game name in the search box and tap **Search & Select Game**. The plugin will search the Discord game database using the Discord API to match your target game, and it does the work for you.
   - A **Game status set** notification shows the game it picked, with its thumbnail.
> [!TIP]
>  Not the one you wanted? Tap it again to cycle through the other matches.
   - Or, if you have a Game ID (in which, you can look up online), paste it into **Manual Game ID Override** and tap **Use Manual Game ID**.
 
### 3. **Make it yours (optional)**
   - Choose a console from **Platform** to show a badge.
   - Type something into **Custom Title Override** if you want a different name to show, then tap **Apply Custom Title** to preview it.
 
### 4. **Make it show up**
   - Close the menu
   - On the home screen, tap your profile info and set your status to **Idle** once.
   - Want to be Online or Do Not Disturb? Switch back to it after that.
   - That's it! Your game should now show on your profile.
> [!IMPORTANT]
> **Why the status switch?**
> 
> Due to technical limitations, Discord only updates your activity when your status changes, so switching to Idle tells it to show your new game right away. Do it again any time you change the game, badge or title, or after turning the plugin off.
 
---
## Privacy notice
No personal data is collected or stored. The only thing saved is your selected game (its ID, name and icon) and your plugin settings, kept locally on your device. Game info comes from Discord's public game list. It only changes what others see on your profile and never installs, launches or runs the game.
 
> [!NOTE]
> This only changes what other people see on your profile. It doesn't install, launch or run the game.
 
