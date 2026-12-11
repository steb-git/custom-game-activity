// @name Custom Game ID RPC
// @description Step-by-step Game ID RPC with built-in database search, platform badges, and status refresh guide
// @version 1.9.0
// @author the_steb
// @permissions gateway hooks http

/* =====================================================================
 * State
 * ===================================================================== */
let detectableCache = null;
let lastQuery = "";
let lastMatches = [];
let matchIndex = 0;
let searchedGame = { id: "", name: "" };
let lastManualSettingId = "";
let cachedId = "";
let cachedName = "";
let activityStart = { id: "", ts: 0 }; // keeps the "elapsed" timer stable per game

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

const APPLY_REMINDER = "Press \"Reload\", then change your status to show it (see Step 4).";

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
  detectableCache = list;
  return list;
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
            .filter((g) => g && typeof g.name === "string" && g.name.toLowerCase().includes(q))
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
        saveSearchedGame({ id: String(picked.id), name: picked.name });
        cachedId = searchedGame.id;
        cachedName = searchedGame.name;
        lastManualSettingId = (settings.gameId || "").trim();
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
  },
  useManualButton: {
    type: "button",
    title: "Use Manual Game ID",
    async onPress() {
      const manual = (settings.gameId || "").trim();
      if (!manual) {
        showNotice("Paste an Application ID in the field above first.");
        return;
      }
      lastManualSettingId = manual;
      saveSearchedGame({ id: "", name: "" });
      await resolveGameName(manual);
      showNotice("Using " + (cachedName || "Application ID " + manual) + ". " + APPLY_REMINDER);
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
      { label: "Desktop", value: "desktop" },
      { label: "Android", value: "android" },
      { label: "iOS", value: "ios" },
    ],
    default: "",
  },
  fallbackName: {
    type: "text",
    title: "Custom Title Override (Optional)",
    description: "Leave blank to display the official game title from Discord's database",
    default: "",
  },

  step4Notice: {
    type: "notice",
    title: "━━━ STEP 4: APPLY YOUR CHANGES ━━━",
    description:
      "Due to technical limitations, Discord doesn't immediately reflect your custom game activity. " +
      "\n\n To do this, a workaround needs to be performed.\n\n" +
      "1. Press \"Reload\" and close the menu.\n" +
      "2. In home, tap your profile info, and change your status to trigger an activity refresh.\n\n" +
      "> - Alternate your status from ONLINE -> IDLE -> ONLINE, then set it back with your preferred status.",
  },
});

/* =====================================================================
 * Name resolution for manual IDs
 * ===================================================================== */
lastManualSettingId = (settings.gameId || "").trim();
if (searchedGame.id) {
  cachedId = searchedGame.id;
  cachedName = searchedGame.name;
}

async function resolveGameName(id) {
  if (!id || id === cachedId) return;
  cachedId = id;
  cachedName = "";
  if (detectableCache) {
    const found = detectableCache.find((g) => String(g.id) === id);
    if (found && found.name) {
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

if (lastManualSettingId && !searchedGame.id) resolveGameName(lastManualSettingId);

/* =====================================================================
 * Gateway hook: rewrite outgoing op 3 (Presence Update)
 * ===================================================================== */
const removeHook = phoenix.gateway.onSend(3, (payload) => {
  if (!settings.enabled) return payload;

  const currentManualId = (settings.gameId || "").trim();
  if (currentManualId !== lastManualSettingId) {
    lastManualSettingId = currentManualId;
    if (currentManualId) saveSearchedGame({ id: "", name: "" });
  }

  const activeId = searchedGame.id || currentManualId;
  if (!activeId) return payload;
  if (activeId !== cachedId) resolveGameName(activeId);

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
  const others = Array.isArray(payload.activities)
    ? payload.activities.filter((a) => a && a.type !== 0)
    : [];
  payload.activities = [activity].concat(others);
  return payload;
});