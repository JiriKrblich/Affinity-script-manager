import { filtersMenu, sortingMenu, layoutButtons, tabLine } from "./widgets.js";
import { state, prefs, scripts } from "./state.js";
import { btn, icon, $, esc, star, extra } from "./elements.js";
import { artwork, row } from "./rows.js";
function communitySelect() {
  return filtersMenu(
    ["All scripts", "In library", "Not in library", "Updates"].map((v) => [
      v,
      v,
    ]),
    state.ownership,
    "ownership",
  );
}
function libraryAction(s) {
  if (s.update) return btn("update:" + s.id, "↑ Update", "upgrade");
  return s.owned
    ? btn("select:" + s.id, icon("check", 14) + "In library", "owned")
    : btn("install:" + s.id, "Install", "secondary");
}
function featuredBanner(list) {
  if (
    !prefs.featured ||
    state.filter !== "All" ||
    state.ownership !== "All scripts" ||
    $("#search input").value ||
    !list.length
  )
    return "";
  const picks = [
    "bentoboxgenerator",
    "physicsdrop",
    "swiss_grid_generator_en",
    "blendtool_soulmate",
  ]
    .map((key) => list.find((x) => x.key === key))
    .filter(Boolean);
  if (!picks.length) picks.push(...list.slice(0, 4));
  const pos = state.featuredIndex % picks.length,
    s = picks[pos];
  return `<div class="spotlight">${artwork(s, true)}<div><h5>Featured</h5><h2>${esc(s.name)}</h2><span>by ${esc(s.author)}</span><p>${esc(s.desc)}</p><div class="line">${libraryAction(s)}${btn("select:" + s.id, "Details", "secondary")}</div></div></div>
 <div class="slides">${picks.map((entry, i) => btn("slide:" + i, "<i></i>", i === pos ? "here" : "", entry.name)).join("")}</div>`;
}
function catalogCard(s) {
  return `<div data-script="${s.id}" class="product ${s.id === state.selected && !$("aside").hidden ? "focused" : ""}">
 ${btn("select:" + s.id, artwork(s), "poster", s.name)}
 <div class="productBody"><div class="line">${btn("select:" + s.id, esc(s.name), "productName")}<span class="chip">v${esc(s.update || s.version)}</span>${star(s)}</div>
 <span>by ${esc(s.author)}</span><p>${esc(s.desc)}</p>
 <div class="line productFoot"><span class="chip">${esc(s.cat)}</span><div class="spacer"></div>${btn("download:" + s.id, icon("download", 15), "", "Save to library")}${libraryAction(s)}</div></div></div>`;
}
function renderCatalog(main, list, tabs, offset, reset) {
  const cards = state.layout === "Grid";
  // Fill the viewport and a small buffer, including on wide displays.
  const batch = cards
    ? Math.max(
        8,
        Math.floor(innerWidth / 345) * (Math.ceil(innerHeight / 375) + 1),
      )
    : Math.max(28, Math.ceil(innerHeight / 40) + 10);
  const shown = reset
    ? 0
    : main.querySelector(".cards")?.childElementCount || 0;
  let loaded = Math.min(list.length, Math.max(shown, batch));
  function markup(entries) {
    return entries
      .map((s) => (cards ? catalogCard(s) : row(s, false)))
      .join("");
  }
  const count = scripts.filter((x) => x.catalog).length;
  const repo = "https://github.com/JiriKrblich/Affinity-Community-Scripts";
  main.innerHTML = `<div class="line catalogHead"><span>${count} scripts · ${state.hasCatalog ? "1 repository" : "Demo catalog"}</span><div class="spacer"></div>
 ${extra("link" + repo, icon("github", 14) + "Source")}${extra("repos", icon("gear", 14) + "Manage repositories")}${extra("submit", icon("plus", 14) + "Submit script", "primary")}</div>
 <section><div class="filterBar">${communitySelect()}${sortingMenu()}<div class="spacer"></div>${layoutButtons()}</div>
 <div class="line strip">${btn("scrollCats:-1", icon("chevronL", 13), "", "Previous categories")}${tabLine("Categories", tabs, "categories")}${btn("scrollCats:1", icon("chevronR", 13), "", "More categories")}</div></section>
 <div class="recommendations">${featuredBanner(list)}</div><div class="cards">${markup(list.slice(0, loaded))}</div>`;
  const grid = main.querySelector(".cards");
  if (loaded < list.length) {
    main.onscroll = () => {
      if (main.scrollHeight - main.clientHeight - main.scrollTop > 650) return;
      grid.insertAdjacentHTML(
        "beforeend",
        markup(list.slice(loaded, loaded + batch)),
      );
      loaded = Math.min(loaded + batch, list.length);
      if (loaded === list.length) main.onscroll = null;
    };
  }
  if (offset) $(".categories").scrollLeft = offset;
}
export { featuredBanner, renderCatalog };
