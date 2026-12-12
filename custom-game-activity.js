// @description Show any game as your Playing status, with game search, console badges and custom titles
// @version 1.12.0
// @author the_steb
// @platform desktop
// @permissions hooks http

/* =====================================================================
 * State
 * ===================================================================== */
let detectableCache = null; // [{ id, name }] once downloaded
let lastQuery = "";
let lastMatches = [];
let matchIndex = 0;
let searchedGame = { id: "", name: "" };
let cachedId = "";
let cachedName = "";
let activityStart = { id: "", ts: 0 }; // keeps the "elapsed" timer stable per game

const APPLY_REMINDER = "Press \"Reload\", then change your status to show it (see Step 4).";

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

function showNotice(msg) {
  phoenix.log.info("[CustomRPC] " + msg);
  if (phoenix.ui && typeof phoenix.ui.toast === "function") phoenix.ui.toast(msg);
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
  showNotice("Downloading Discord's game database (first search only)...");
  const url = ["https://discord.com", "api", "v10", "applications", "detectable"].join("/");
  const res = await phoenix.fetch(url);
  if (!res.ok) throw new Error("HTTP " + res.status);
  const list = await res.json();
  if (!Array.isArray(list)) throw new Error("Unexpected detectable response");
  // Keep only what the plugin uses; the full objects take several MB.
  detectableCache = list
    .filter((g) => g && g.id && typeof g.name === "string")
    .map((g) => ({ id: String(g.id), name: g.name }));
  return detectableCache;
}

/* =====================================================================
 * Name lookup for manual IDs
 * ===================================================================== */
async function resolveGameName(id) {
  if (!id || id === cachedId) return;
  cachedId = id;
  cachedName = "";
  if (detectableCache) {
    const found = detectableCache.find((g) => g.id === id);
    if (found) {
      cachedName = found.name;
      return;
    }
  }
  const url = ["https://discord.com", "api", "v10", "applications", id, "rpc"].join("/");
  try {
    const res = await phoenix.fetch(url);
    if (!res.ok) return;
    const data = await res.json();
    if (data && data.name) cachedName = data.name;
  } catch (_) {}
}

/* =====================================================================
 * Settings UI
 * ===================================================================== */
const settings = phoenix.settings.define({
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
      showNotice(
        on
          ? "Custom game turned on. " + APPLY_REMINDER
          : "Custom game turned off. Change your status (Online -> Idle -> Online) to clear it."
      );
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
        showNotice("Enter a game name in the search bar first.");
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
          showNotice("No games found matching '" + raw + "'.");
          return;
        }
        const picked = lastMatches[matchIndex];
        saveSearchedGame({ id: picked.id, name: picked.name });
        cachedId = picked.id;
        cachedName = picked.name;
        showNotice(
          "Selected (" + (matchIndex + 1) + "/" + lastMatches.length + "): " +
          picked.name + " [" + picked.id + "]. " + APPLY_REMINDER
        );
      } catch (err) {
        showNotice("Search failed: " + String(err));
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
        showNotice("That doesn't look like a Game ID. It should be 17 to 20 digits.");
        return;
      }
      // A new manual ID takes over from the searched game.
      saveSearchedGame({ id: "", name: "" });
      resolveGameName(id);
    },
  },
  useManualButton: {
    type: "button",
    title: "Use Manual Game ID",
    async onPress() {
      const raw = (settings.gameId || "").trim();
      if (!raw) {
        showNotice("Paste an Application ID in the field above first.");
        return;
      }
      if (!isValidId(raw)) {
        showNotice("That doesn't look like a Game ID. It should be 17 to 20 digits.");
        return;
      }
      saveSearchedGame({ id: "", name: "" });
      await resolveGameName(raw);
      showNotice("Using " + (cachedName || "Application ID " + raw) + ". " + APPLY_REMINDER);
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
  },
  fallbackName: {
    type: "text",
    title: "Custom Title Override (Optional)",
    description: "Leave blank to display the official game title from Discord's database",
    default: "",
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
      "2. In home, tap your profile info, and change your status to trigger an activity refresh.\n\n" +
      "> - Alternate your status from ONLINE -> IDLE -> ONLINE, then set it back with your preferred status.",
  },
});

/* =====================================================================
 * Startup
 * ===================================================================== */
if (searchedGame.id) {
  cachedId = searchedGame.id;
  cachedName = searchedGame.name;
} else if (manualId()) {
  resolveGameName(manualId());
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
