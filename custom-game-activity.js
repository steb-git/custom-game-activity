// @description Show any game as your Playing status, with game search, console badges and custom titles
// @version 1.13.4
// @author the_steb
// @platform desktop
// @permissions hooks http

/*
 * NO LONGER MAINTAINED: 1.13.4 is the final JavaScript release. Development
 * has moved to the Rust edition (2.0): github.com/steb-git/custom-game-activity
 *
 * Supported: Sunbird desktop (Windows, macOS, Linux).
 * Not on Android or iOS: the plugin works through phoenix.gateway.onSend,
 * which Sunbird only provides on desktop. Mobile has no outgoing gateway hook.
 */

/* =====================================================================
 * State
 * ===================================================================== */
let detectableCache = null; // [{ id, name, icon }] once downloaded
let lastQuery = "";
let lastMatches = [];
let matchIndex = 0;
let searchedGame = { id: "", name: "", icon: "" };
let cachedId = "";
let cachedName = "";
let cachedIcon = "";
let dismissBanner = null; // closes the last notification banner
let activityStart = { id: "", ts: 0 }; // keeps the "elapsed" timer stable per game

const APPLY_REMINDER = "Press \"Reload\", then set your status to Idle once to show it (see Step 4).";
const BAD_ID = "That doesn't look like a Game ID. It should be 17 to 20 digits.";

function storageGet(key) {
  try {
    if (phoenix.storage && typeof phoenix.storage.get === "function") return phoenix.storage.get(key);
  } catch (_) {}
  return undefined;
}
function storageSet(key, value) {
  try {
    if (phoenix.storage && typeof phoenix.storage.set === "function") phoenix.storage.set(key, value);
  } catch (_) {}
}

const savedGame = storageGet("searchedGame");
if (savedGame && savedGame.id) searchedGame = savedGame;

function saveSearchedGame(obj) {
  searchedGame = obj;
  storageSet("searchedGame", obj);
}

/* =====================================================================
 * Notification banners
 * ===================================================================== */
// 32-bit ARGB colours for the banner's accent dot, from Discord's palette.
const BLURPLE = 0xff5865f2;
const GREEN = 0xff23a55a;
const YELLOW = 0xfff0b232;
const RED = 0xffda373c;
const GREY = 0xff80848e;

/**
 * Shows a styled notification banner, one at a time so they don't stack.
 * `fallback` is the plain message shown as a toast where banners aren't
 * available. Returns a function that closes the banner.
 */
function banner(options, fallback) {
  phoenix.log.info("[CustomRPC] " + fallback);
  if (!phoenix.ui || typeof phoenix.ui.notify !== "function") {
    if (typeof phoenix.ui?.toast === "function") phoenix.ui.toast(fallback);
    return () => {};
  }
  if (dismissBanner) {
    try { dismissBanner(); } catch (_) {}
    dismissBanner = null;
  }
  const shown = Object.assign({ accent: BLURPLE, durationMs: 5000 }, options);
  if (!shown.image) {
    delete shown.image;
    delete shown.imageShape;
  }
  try {
    const close = phoenix.ui.notify(shown);
    dismissBanner = close;
    return () => {
      if (dismissBanner === close) dismissBanner = null;
      try { close(); } catch (_) {}
    };
  } catch (_) {
    if (typeof phoenix.ui.toast === "function") phoenix.ui.toast(fallback);
    return () => {};
  }
}

/** A short heads-up: something the user needs to do first (yellow). */
function warn(title, message) {
  banner({ title: title, body: message, accent: YELLOW }, message);
}

/** Something went wrong (red). */
function fail(title, message) {
  banner({ title: title, body: message, accent: RED, durationMs: 7000 }, message);
}

/* =====================================================================
 * Preview: the game's thumbnail, title and badge
 * ===================================================================== */
const PLATFORM_NAMES = {
  xbox: "Xbox",
  ps5: "PS5",
  ps4: "PS4",
  meta_quest: "Meta Quest",
  samsung: "Samsung",
  desktop: "Desktop",
  android: "Android",
  ios: "iOS",
  embedded: "Embedded",
};
const PLATFORM_ACCENTS = {
  xbox: 0xff107c10,
  ps5: 0xff0070d1,
  ps4: 0xff003791,
  meta_quest: 0xff0081fb,
  samsung: 0xff1428a0,
};

/** Discord's CDN address for a game's icon, or "" when it has none. */
function iconUrl(id, hash) {
  if (!id || !hash || !/^[0-9a-f_]+$/i.test(hash)) return "";
  return "https://cdn.discordapp.com/app-icons/" + id + "/" + hash + ".png?size=128";
}

/** The badge line as Discord words it. */
function badgeLine(platform) {
  return PLATFORM_NAMES[platform] ? "Playing on " + PLATFORM_NAMES[platform] : "Playing (no console badge)";
}

/**
 * "Game status set · <name>": the game's thumbnail on the left, then its badge
 * line and how to apply, roughly as it will look on the profile.
 */
function showPreview(game, detail, fallback, platform) {
  if (platform === undefined) platform = settings.platform || "";
  const name = (settings.fallbackName || "").trim() || game.name || "Application ID " + game.id;
  const badge = badgeLine(platform) + (detail ? "  •  " + detail : "");
  banner(
    {
      title: "Game status set · " + name,
      body: badge + "\n" + APPLY_REMINDER,
      accent: PLATFORM_ACCENTS[platform] || BLURPLE,
      durationMs: 8000,
      image: iconUrl(game.id, game.icon),
      imageShape: "square",
    },
    fallback
  );
}

/** The game that will be shown, with its name and icon if known, or null. */
function activeGame() {
  if (searchedGame.id) return searchedGame;
  const id = manualId();
  if (!id) return null;
  return { id: id, name: id === cachedId ? cachedName : "", icon: id === cachedId ? cachedIcon : "" };
}

/** Discord Application IDs are snowflakes: 17 to 20 digits. */
function isValidId(id) {
  return /^\d{17,20}$/.test(id);
}

/** The manual Game ID from settings, or "" when empty or invalid. */
function manualId() {
  const id = (settings.gameId || "").trim();
  return isValidId(id) ? id : "";
}

/* =====================================================================
 * Discord detectable games database
 * ===================================================================== */
async function getDetectableGames() {
  if (detectableCache) return detectableCache;
  const message = "Downloading Discord's game database (first search only)...";
  const close = banner({ title: "Searching…", body: message, durationMs: 15000 }, message);
  try {
    const url = ["https://discord.com", "api", "v10", "applications", "detectable"].join("/");
    const res = await phoenix.fetch(url);
    if (!res.ok) throw new Error("HTTP " + res.status);
    const list = await res.json();
    if (!Array.isArray(list)) throw new Error("Unexpected detectable response");
    // Keep only what the plugin uses; the full objects take several MB.
    detectableCache = list
      .filter((g) => g && g.id && typeof g.name === "string")
      // The detectable list calls the icon `icon_hash`; /rpc calls it `icon`.
      .map((g) => ({ id: String(g.id), name: g.name, icon: g.icon_hash || g.icon || "" }));
    return detectableCache;
  } finally {
    close();
  }
}

/* =====================================================================
 * Name lookup for manual IDs
 * ===================================================================== */
async function resolveGameName(id) {
  if (!id || id === cachedId) return;
  cachedId = id;
  cachedName = "";
  cachedIcon = "";
  if (detectableCache) {
    const found = detectableCache.find((g) => g.id === id);
    if (found) {
      cachedName = found.name;
      cachedIcon = found.icon;
      return;
    }
  }
  const url = ["https://discord.com", "api", "v10", "applications", id, "rpc"].join("/");
  try {
    const res = await phoenix.fetch(url);
    if (!res.ok) return;
    const data = await res.json();
    if (data && data.name) cachedName = data.name;
    if (data && typeof data.icon === "string") cachedIcon = data.icon;
  } catch (_) {}
}

/* =====================================================================
 * Settings UI
 * ===================================================================== */
const settings = phoenix.settings.define({
  legacyNotice: {
    type: "notice",
    title: "No longer maintained",
    description:
      "This JavaScript version won't get any more updates or fixes. Development has moved to the Rust edition (2.0), with a new menu, live preview and box art: get it from github.com/steb-git/custom-game-activity (needs Sunbird v0.8.2 or newer).",
  },
  platformNotice: {
    type: "notice",
    title: "Works on Windows, macOS & Linux",
    description:
      "Not available on Android or iOS yet: Sunbird's mobile app doesn't have the hook this plugin needs to set your game status.",
  },
  step1Notice: {
    type: "notice",
    title: "━━━ STEP 1: ACTIVATION ━━━",
    description: "Turn your custom Game ID presence on or off.",
  },
  enabled: {
    type: "switch",
    title: "Enable Custom Game Status",
    description: "Master toggle for your custom Game ID status",
    default: true,
    onChange(on) {
      // Discord keeps showing the last presence it was sent until the client
      // sends another, so the change only shows after a status switch.
      if (on) {
        const message = "Custom game turned on. " + APPLY_REMINDER;
        const game = activeGame();
        if (game) showPreview(game, "Turned on", message);
        else banner({ title: "Custom game on", body: "Pick a game in Step 2 to show it.", accent: GREEN }, message);
      } else {
        const message = "Custom game turned off. Set your status to Idle once to clear it.";
        banner({ title: "Custom game off", body: message, accent: GREY }, message);
      }
    },
  },

  step2Notice: {
    type: "notice",
    title: "━━━ STEP 2: SELECT GAME ━━━",
    description: "Search Discord's game database by title or paste a specific Application ID.",
  },
  searchQuery: {
    type: "text",
    title: "Search Discord Game Database",
    description: "Type a game title (e.g. 'Halo', 'Minecraft') and tap Search below",
    default: "",
  },
  searchButton: {
    type: "button",
    title: "Search & Select Game (Tap Again for Next Match)",
    async onPress() {
      const raw = (settings.searchQuery || "").trim();
      const q = raw.toLowerCase();
      if (!q) {
        warn("Nothing to search", "Enter a game name in the search bar first.");
        return;
      }
      try {
        const games = await getDetectableGames();
        if (q !== lastQuery) {
          lastQuery = q;
          matchIndex = 0;
          lastMatches = games
            .filter((g) => g.name.toLowerCase().includes(q))
            .sort((a, b) => {
              const an = a.name.toLowerCase();
              const bn = b.name.toLowerCase();
              if (an === q && bn !== q) return -1;
              if (bn === q && an !== q) return 1;
              if (an.startsWith(q) && !bn.startsWith(q)) return -1;
              if (bn.startsWith(q) && !an.startsWith(q)) return 1;
              return an.length - bn.length;
            });
        } else if (lastMatches.length > 0) {
          matchIndex = (matchIndex + 1) % lastMatches.length;
        }
        if (lastMatches.length === 0) {
          warn("No matches", "No games found matching '" + raw + "'.");
          return;
        }
        const picked = lastMatches[matchIndex];
        saveSearchedGame({ id: picked.id, name: picked.name, icon: picked.icon });
        cachedId = picked.id;
        cachedName = picked.name;
        cachedIcon = picked.icon;
        showPreview(
          picked,
          "Match " + (matchIndex + 1) + " of " + lastMatches.length,
          "Selected (" + (matchIndex + 1) + "/" + lastMatches.length + "): " +
            picked.name + " [" + picked.id + "]. " + APPLY_REMINDER
        );
      } catch (err) {
        fail("Search failed", "Search failed: " + String(err));
      }
    },
  },
  gameId: {
    type: "text",
    title: "Manual Game ID Override (Optional)",
    description: "Paste an exact Application ID here if you don't want to use Search",
    default: "",
    onChange(value) {
      const id = (value || "").trim();
      if (!id) return;
      if (!isValidId(id)) {
        fail("Invalid Game ID", BAD_ID);
        return;
      }
      // A new manual ID takes over from the searched game.
      saveSearchedGame({ id: "", name: "", icon: "" });
      resolveGameName(id);
    },
  },
  useManualButton: {
    type: "button",
    title: "Use Manual Game ID",
    async onPress() {
      const raw = (settings.gameId || "").trim();
      if (!raw) {
        warn("No Game ID", "Paste an Application ID in the field above first.");
        return;
      }
      if (!isValidId(raw)) {
        fail("Invalid Game ID", BAD_ID);
        return;
      }
      saveSearchedGame({ id: "", name: "", icon: "" });
      await resolveGameName(raw);
      showPreview(
        { id: raw, name: cachedName, icon: cachedIcon },
        "Manual ID",
        "Using " + (cachedName || "Application ID " + raw) + ". " + APPLY_REMINDER
      );
    },
  },

  step3Notice: {
    type: "notice",
    title: "━━━ STEP 3: PLATFORM & DISPLAY ━━━",
    description: "Customize console badges (Xbox / PlayStation) or override the displayed title.",
  },
  platform: {
    type: "select",
    title: "Platform / Third-Party Service",
    description: "Shows the console or platform badge (e.g. Playing on Xbox / PS5)",
    options: [
      { label: "None (Standard PC / Default)", value: "" },
      { label: "Xbox", value: "xbox" },
      { label: "PlayStation 5 (PS5)", value: "ps5" },
      { label: "PlayStation 4 (PS4)", value: "ps4" },
      { label: "Meta Quest", value: "meta_quest" },
      { label: "Samsung", value: "samsung" },
      { label: "Desktop", value: "desktop" },
      { label: "Android", value: "android" },
      { label: "iOS", value: "ios" },
      { label: "Embedded", value: "embedded" },
    ],
    default: "",
    onChange(value) {
      // Preview the new badge on the chosen game.
      const game = activeGame();
      if (game) showPreview(game, "", badgeLine(value || "") + ". " + APPLY_REMINDER, value || "");
    },
  },
  fallbackName: {
    type: "text",
    title: "Custom Title Override (Optional)",
    description: "Leave blank to display the official game title from Discord's database",
    default: "",
  },
  applyTitleButton: {
    type: "button",
    title: "Apply Custom Title",
    onPress() {
      const game = activeGame();
      if (!game) {
        warn("No game selected", "Pick a game in Step 2 first, then apply your title.");
        return;
      }
      const custom = (settings.fallbackName || "").trim();
      showPreview(
        game,
        custom ? "Custom title" : "Official title",
        (custom ? "Title set to " + custom : "Using the official title") + ". " + APPLY_REMINDER
      );
    },
  },
  realGamesFirst: {
    type: "switch",
    title: "Let Real Games Take Over",
    description: "When Discord detects a game you're actually playing, show that instead of your custom one",
    default: false,
  },

  step4Notice: {
    type: "notice",
    title: "━━━ STEP 4: APPLY YOUR CHANGES ━━━",
    description:
      "Due to technical limitations, Discord doesn't immediately reflect your custom game activity. " +
      "To do this, a workaround is needed to be performed.\n\n" +
      "1. Press \"Reload\" and close the menu.\n" +
      "2. In home, tap your profile info, and set your status to IDLE once to trigger an activity refresh.\n\n" +
      "> - You can switch back to your preferred status afterwards.",
  },
});

/* =====================================================================
 * Startup
 * ===================================================================== */
if (searchedGame.id) {
  cachedId = searchedGame.id;
  cachedName = searchedGame.name;
  cachedIcon = searchedGame.icon || "";
  // Picks saved by 1.13.0–1.13.2 have no icon; fetch it once and save it.
  if (!cachedIcon) backfillIcon(searchedGame.id);
} else if (manualId()) {
  resolveGameName(manualId());
}

async function backfillIcon(id) {
  const url = ["https://discord.com", "api", "v10", "applications", id, "rpc"].join("/");
  try {
    const res = await phoenix.fetch(url);
    if (!res.ok) return;
    const data = await res.json();
    if (!data || typeof data.icon !== "string" || searchedGame.id !== id) return;
    cachedIcon = data.icon;
    saveSearchedGame({ id: searchedGame.id, name: searchedGame.name, icon: data.icon });
  } catch (_) {}
}

/* =====================================================================
 * Gateway hook: rewrite outgoing op 3 (Presence Update).
 * Removed by Sunbird automatically when the plugin is turned off.
 * ===================================================================== */
phoenix.gateway.onSend(3, (payload) => {
  if (!settings.enabled) return payload;

  const activeId = searchedGame.id || manualId();
  if (!activeId) return payload;
  if (activeId !== cachedId) resolveGameName(activeId);

  const current = Array.isArray(payload.activities) ? payload.activities : [];
  const realGame = current.some((a) => a && a.type === 0 && a.application_id !== activeId);
  if (settings.realGamesFirst && realGame) return payload;

  const finalName =
    (settings.fallbackName || "").trim() ||
    (searchedGame.id === activeId ? searchedGame.name : "") ||
    cachedName ||
    "Game";

  // Keep the elapsed timer from resetting on every presence update.
  if (activityStart.id !== activeId) activityStart = { id: activeId, ts: Date.now() };

  const activity = {
    application_id: activeId,
    name: finalName,
    type: 0,
    timestamps: { start: activityStart.ts },
  };
  if (settings.platform) activity.platform = settings.platform;

  // Replace only "Playing" activities; keep custom status (type 4), Spotify, etc.
  const others = current.filter((a) => a && a.type !== 0);
  payload.activities = [activity].concat(others);
  return payload;
});
