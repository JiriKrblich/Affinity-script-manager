import { readPreferences, prefKey } from "./preferences.js";
const pages = {
  "My Scripts": "folder",
  Favorites: "star",
  Updates: "download",
  Community: "compass",
  "Code Editor": "code",
};
const layouts = ["List", "Grid", "Compact"];
const supportPages = {
  "Affinity Status": "plug",
  Documentation: "book",
  "Useful links": "link",
  Issues: "external",
};
const scripts = [];
const linkCards = [];
const visited = new Map();
const prefs = readPreferences(localStorage.getItem(prefKey));
const routes = {
  links: "Useful links",
  settings: "Settings",
  community: "Community",
  status: "Affinity Status",
};
const initialPage = routes[location.hash.slice(1)] ?? prefs.start;
const state = {
  page: initialPage,
  selected: 0,
  filter: "All",
  sort: "Default",
  inspector: prefs.details && initialPage !== "Community",
  log: "",
  layout: null,
  source: "Local",
  ownership: "All scripts",
  featuredIndex: 0,
  category: "General",
  hasCatalog: false,
};
const current = () => scripts[state.selected];
const savePrefs = () => {
  visited.clear();
  localStorage.setItem(prefKey, JSON.stringify(prefs));
};
export {
  current,
  state,
  scripts,
  visited,
  pages,
  prefs,
  savePrefs,
  linkCards,
  supportPages,
  layouts,
};
