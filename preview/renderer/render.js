import {
  tabLine,
  tabButton,
  filtersMenu,
  sortingMenu,
  layoutButtons,
} from "./widgets.js";
import { sources, matchesSource, queryLibrary } from "./library.js";
import {
  state,
  scripts,
  prefs,
  visited,
  supportPages,
  current,
} from "./state.js";
import { $, btn, icon, notify } from "./elements.js";
import { renderChrome } from "./navigation.js";
import { renderSupport } from "./support.js";
import { renderSettings } from "./settings.js";
import { renderCatalog } from "./community.js";
import { row } from "./rows.js";
import { paintInspector } from "./inspector.js";
function sourceTabs() {
  return tabLine(
    "Script source",
    sources
      .map((v, i) =>
        tabButton(
          "extra:source" + i,
          v,
          state.source === v,
          scripts.filter((s) => matchesSource(s, v, prefs.watched.length > 0))
            .length,
        ),
      )
      .join(""),
  );
}
function render(reset = false, fromSidebar = false) {
  if (!fromSidebar) visited.clear();
  const main = $("main"),
    side = $("aside"),
    top = reset ? 0 : main.scrollTop;
  const community = state.page === "Community";
  renderChrome();
  main.onscroll = null;
  main.onchange = null;
  side.replaceChildren();
  if (reset) side.scrollTop = 0;
  if (state.page in supportPages) {
    side.hidden = true;
    side.innerHTML = "";
    return renderSupport();
  }
  if (state.page === "Settings") {
    side.hidden = true;
    side.innerHTML = "";
    return renderSettings(reset);
  }
  const query = $("#search input").value.trim().toLowerCase();
  const { list, counts } = queryLibrary(
    scripts,
    state,
    query,
    prefs.watched.length > 0,
  );
  const tabs = community
    ? counts
        .map(([c, n]) => tabButton("filter:" + c, c, state.filter === c, n))
        .join("")
    : filtersMenu(
        counts.map(([c, n]) => [
          c,
          {
            All: "All scripts",
            Installed: "Installed",
            Local: "Not installed",
          }[c] +
            " (" +
            n +
            ")",
        ]),
        state.filter,
      );
  if (list.length && !list.includes(current())) state.selected = list[0].id;
  const s = current(),
    editor = state.page === "Code Editor";
  side.hidden = !state.inspector || !list.length || editor;
  main.className = state.layout + (community ? " catalog" : "");
  const catsLeft = main.querySelector(".categories")?.scrollLeft || 0;
  if (community) renderCatalog(main, list, tabs, catsLeft, reset);
  else {
    const sourceBar =
      state.page === "My Scripts"
        ? `<div class="sectionBar">${sourceTabs()}<div class="line">${btn("extra:folder", icon("folder"), "", "Open demo folder")}${btn("extra:add", icon("plus") + "Add script", "primary")}</div></div>`
        : "";
    const actionButton =
      state.page === "Updates" && list.length
        ? btn("all", icon("download") + "Update shown", "primary")
        : "";
    main.innerHTML = `<section>${sourceBar}
     ${editor ? btn("new", icon("plus") + "New script", "primary createDraft") : ""}
     <div class="filterBar">${tabs}${sortingMenu()}<div class="spacer"></div>${editor ? "" : layoutButtons()}${actionButton}</div>
    </section><div class="cards">${list.map((item) => row(item, editor)).join("")}</div>`;
  }
  if (!list.length)
    main.innerHTML +=
      '<div class="empty">' +
      icon("folder", 36) +
      "<h2>" +
      (state.page === "Updates" && !scripts.some((x) => x.update)
        ? "All up to date"
        : query
          ? "No matching scripts"
          : "No scripts here") +
      "</h2>" +
      btn(
        "resetSearch",
        query || state.filter !== "All" || state.ownership !== "All scripts"
          ? "Clear filters"
          : "Back to library",
        "secondary",
      ) +
      "</div>";
  main.scrollTop = top;
  if (list.length && (editor || state.inspector)) paintInspector(s);
  if (editor && reset && list.indexOf(s) > 3)
    main.querySelector(".selected")?.scrollIntoView({
      block: "center",
    });
  if ($("#statusFilter"))
    $("#statusFilter").onchange = (e) => {
      state.filter = e.target.value;
      render(true);
      $("#statusFilter").focus({
        preventScroll: true,
      });
    };
  if ($("#ownership"))
    $("#ownership").onchange = (e) => {
      state.ownership = e.target.value;
      render(true);
    };
  $("#sort").onchange = (e) => {
    state.sort = e.target.value;
    render(true);
  };
  main.querySelector('[data-a="all"]')?.addEventListener("click", () => {
    list.forEach(update);
    notify("Demo updates applied");
    render();
  });
}
function update(s) {
  s.previous = s.version;
  s.version = s.update;
  s.update = null;
}
// Cache the DOM with its own selection and filters. Library and preference
// changes invalidate visited views so cached controls cannot show stale data.
const viewKeys = [
  "selected",
  "inspector",
  "filter",
  "source",
  "ownership",
  "sort",
  "log",
];
function switchPage(p) {
  if (p === state.page) return;
  const main = $("main"),
    side = $("aside");
  const cached = visited.get(p);
  visited.delete(p);
  visited.set(state.page, {
    main,
    side,
    view: Object.fromEntries(viewKeys.map((key) => [key, state[key]])),
    query: $("#search input").value,
    scroll: main.scrollTop,
    sideScroll: side.scrollTop,
  });
  main.replaceWith(cached?.main || document.createElement("main"));
  side.replaceWith(cached?.side || document.createElement("aside"));
  if (!cached) return navigate(p, true);
  state.page = p;
  Object.assign(state, cached.view);
  $("#search input").value = cached.query;
  renderChrome();
  if (state.page === "Affinity Status") renderSupport();
  if (cached.scroll) cached.main.scrollTop = cached.scroll;
  if (cached.sideScroll) cached.side.scrollTop = cached.sideScroll;
}
function navigate(p, fromSidebar = false) {
  if (p === "My Scripts") state.source = "Local";
  state.ownership = "All scripts";
  state.page = p;
  if (p !== "Community" && state.sort === "Recently added")
    state.sort = "Default";
  state.filter = "All";
  $("#search input").value = "";
  state.inspector = prefs.details && state.page !== "Community";
  state.log = "";
  render(true, fromSidebar);
}
export { render, navigate, switchPage, update };
