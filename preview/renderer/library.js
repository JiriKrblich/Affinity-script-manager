const sources = ["Local", "Watched", "Just in Affinity"];
function matchesSource(s, source, hasWatched) {
  if (source === "Watched") return hasWatched && s.watched;
  if (source === "Just in Affinity") return s.remote && !s.owned;
  return s.owned;
}
function match(s, p, source = "Local", hasWatched = false) {
  if (p === "Community") return !!s.catalog;
  if (p === "Favorites") return s.fav;
  if (p === "Updates") return s.owned && s.update;
  return p === "My Scripts" ? matchesSource(s, source, hasWatched) : s.owned;
}
function communityFits(s, ownership) {
  return {
    "All scripts": true,
    "In library": s.owned,
    "Not in library": !s.owned,
    Updates: s.update,
    Favorites: s.fav,
  }[ownership];
}
function queryLibrary(
  scripts,
  { page, source, ownership, filter, sort },
  query,
  hasWatched,
) {
  const community = page === "Community";
  let list = scripts.filter(
    (s) =>
      match(s, page, source, hasWatched) &&
      [s.name, s.cat, s.author, s.desc].join(" ").toLowerCase().includes(query),
  );
  if (community) list = list.filter((x) => communityFits(x, ownership));
  const categories =
    page === "Community"
      ? [
          "All",
          "Favorites",
          ...new Set(scripts.filter((x) => x.catalog).map((s) => s.cat)),
        ]
      : ["All", "Installed", "Local"];
  const fits = (s, c) =>
    c === "All" ||
    (page === "Community"
      ? c === "Favorites"
        ? s.fav
        : s.cat === c
      : c === "Installed"
        ? s.installed
        : !s.installed);
  const counts = categories.map((c) => [
    c,
    list.filter((s) => fits(s, c)).length,
  ]);
  list = list.filter((s) => fits(s, filter));
  if (sort === "Recently added") list.sort((a, b) => b.id - a.id);
  if (community && sort === "Default") {
    const order = [
      "artboardresizer",
      "extrudetool",
      "addanchorpoints",
      "advancedframebuilder",
    ];
    const rank = (x) => {
      const i = order.indexOf(x.key?.toLowerCase());
      return i === -1 ? order.length : i;
    };
    list.sort((a, b) => rank(a) - rank(b) || a.name.localeCompare(b.name));
  }
  if (sort === "A–Z") list.sort((a, b) => a.name.localeCompare(b.name));
  if (sort === "Favorites") list.sort((a, b) => b.fav - a.fav);
  return {
    list,
    counts,
  };
}
export { sources, match, matchesSource, queryLibrary };
