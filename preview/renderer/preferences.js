const fontSizes = [11, 12, 13, 14, 15, 16, 18, 20];
const tabWidths = [1, 2, 3, 4, 5, 6, 7, 8];
const shades = ["Midnight", "Ink", "Slate", "Graphite", "Charcoal"];
const defaults = {
  shade: "Midnight",
  start: "My Scripts",
  language: "English",
  details: true,
  views: {
    "My Scripts": "List",
    Favorites: "List",
    Updates: "Compact",
    Community: "Grid",
    "Code Editor": "Compact",
  },
  folder: "~/Documents/My Scripts",
  watched: ["~/Documents/Studio Tools"],
  repos: [],
  sync: true,
  width: 2,
  size: 13,
  tabs: false,
  indent: false,
  wrap: true,
  featured: true,
};
const prefKey = "preview.settings.v1";
function readPreferences(raw) {
  const prefs = structuredClone(defaults);
  let saved;
  try {
    saved = JSON.parse(raw);
  } catch {
    return prefs;
  }
  if (!saved || typeof saved !== "object") return prefs;
  for (const [key, value] of Object.entries(defaults)) {
    const entry = saved[key];
    if (key === "views") {
      for (const name of Object.keys(value)) {
        const view = entry?.[name];
        if (["List", "Grid", "Compact"].includes(view))
          prefs.views[name] = view;
      }
    } else if (Array.isArray(value)) {
      if (
        Array.isArray(entry) &&
        entry.every((item) => typeof item === "string")
      )
        prefs[key] = entry;
    } else if (typeof entry === typeof value) prefs[key] = entry;
  }
  if (!Object.hasOwn(defaults.views, prefs.start)) prefs.start = defaults.start;
  if (!fontSizes.includes(prefs.size)) prefs.size = defaults.size;
  if (!tabWidths.includes(prefs.width)) prefs.width = defaults.width;
  if (!shades.includes(prefs.shade)) prefs.shade = defaults.shade;
  return prefs;
}
export { fontSizes, tabWidths, shades, defaults, readPreferences, prefKey };
