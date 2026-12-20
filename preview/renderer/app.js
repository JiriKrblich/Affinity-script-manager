import {
  visited,
  state,
  pages,
  scripts,
  prefs,
  savePrefs,
  current,
  linkCards,
} from "./state.js";
import { render, navigate, switchPage, update } from "./render.js";
import { $, icon, notify, show, esc, btn } from "./elements.js";
import { updateNavigation } from "./navigation.js";
import { closeInspector, selectScript } from "./inspector.js";
import { featuredBanner } from "./community.js";
import { extraAction, bindImport } from "./actions.js";
import { settingsAction } from "./settings.js";
import { cover } from "./art.js";
import { createScripts } from "./demo.js";
function toggleFavorite(s) {
  s.fav = !s.fav;
  visited.clear();
  if (
    state.page === "Favorites" ||
    state.filter === "Favorites" ||
    state.sort === "Favorites"
  ) {
    render();
    return;
  }
  document.querySelectorAll('[data-a="fav:' + s.id + '"]').forEach((button) => {
    button.classList.toggle("gold", s.fav);
    button.title = s.fav ? "Remove favorite" : "Add favorite";
  });
  const count = $('[data-a="filter:Favorites"] span');
  if (count) count.textContent = Number(count.textContent) + (s.fav ? 1 : -1);
  updateNavigation();
}
function bindEvents() {
  $("#search input").oninput = () => render(true);
  $("#search").insertAdjacentHTML("afterbegin", icon("search"));
  document.addEventListener("keydown", (e) => {
    if (
      (e.metaKey || e.ctrlKey) &&
      e.key === "s" &&
      state.page === "Code Editor" &&
      !$("dialog").open
    ) {
      e.preventDefault();
      document.querySelector('[data-a="save"]')?.click();
      return;
    }
    if ((e.metaKey || e.ctrlKey) && e.key === "," && !$("dialog").open) {
      e.preventDefault();
      return navigate("Settings");
    }
    if (
      !$("dialog").open &&
      (e.metaKey || e.ctrlKey) &&
      e.key.toLowerCase() === "k"
    ) {
      e.preventDefault();
      $("#search input").select();
    }
    if (
      e.key === "Escape" &&
      !$("dialog").open &&
      document.activeElement !== $("#search input") &&
      state.page in pages &&
      state.page !== "Code Editor"
    ) {
      closeInspector();
    }
  });
  document.onclick = (e) => {
    const b = e.target.closest("button");
    if (!b) {
      const card = e.target.closest("main [data-script]");
      if (card) selectScript(scripts[Number(card.dataset.script)]);
      return;
    }
    if (!b.dataset.a) return;
    const [a, v] = b.dataset.a.split(/:(.*)/s),
      s = scripts[Number(v)];
    switch (a) {
      case "slide":
        state.featuredIndex = Number(v);
        const zone = $(".recommendations");
        if (zone)
          zone.innerHTML = featuredBanner(scripts.filter((x) => x.catalog));
        return;
      case "download":
        s.owned = true;
        notify("Saved to demo library");
        break;
      case "scrollCats":
        $(".categories").scrollBy({
          left: Number(v) * 290,
          behavior: "instant",
        });
        return;
      case "extra":
        return extraAction(v);
      case "resetSearch":
        return navigate(
          $("#search input").value ||
            state.filter !== "All" ||
            state.ownership !== "All scripts"
            ? state.page
            : "My Scripts",
        );
      case "page":
        return switchPage(v);
      case "setting":
        return settingsAction(v, b);
      case "layout": {
        const target = b.dataset.viewPage;
        if (prefs.views[target] === v) return;
        prefs.views[target] = v;
        savePrefs();
        if (state.page === "Settings") {
          b.closest(".views")
            .querySelectorAll("button")
            .forEach((item) =>
              item.setAttribute("aria-pressed", String(item === b)),
            );
        } else render(true);
        return;
      }
      case "filter":
        state.filter = v;
        render(true);
        $('.categories [aria-pressed="true"]')?.scrollIntoView({
          block: "nearest",
          inline: "nearest",
        });
        return;
      case "select":
        return selectScript(s);
      case "close":
        return closeInspector();
      case "fav":
        return toggleFavorite(s);
      case "all":
        return;
      case "install":
        s.installed = true;
        if (!(
          s.watched &&
          state.source === "Watched" &&
          state.page === "My Scripts"
        ))
          s.owned = true;
        notify(s.name + " · Demo install complete");
        break;
      case "update":
        update(s);
        notify("Demo updated to v" + s.version);
        break;
      case "run":
        state.log = "✓ Simulated run · " + s.name;
        show(
          "<h2>" +
            esc(s.name) +
            "</h2>" +
            cover(s.id) +
            "<strong>Simulated output</strong><p>Sample preview only. No script was executed.</p>",
        );
        notify(state.log);
        if (state.page === "Code Editor") $("pre").textContent = state.log;
        return;
      case "edit":
        state.selected = s.id;
        return navigate("Code Editor");
      case "save":
        current().saved = current().code;
        return notify(
          "Draft saved in memory" +
            (prefs.sync && current().installed ? " · Sync simulated" : ""),
        );
      case "cancel":
        return $("dialog").close();
      case "reset":
        return show(
          "<h2>Reset demo?</h2><p>Discard session changes and drafts. Your settings will be kept.</p>" +
            btn("confirm", "Reset demo", "primary"),
        );
      case "confirm":
        return location.reload();
      case "help":
        return show(
          "<h2>Explore the preview</h2><p>Choose List, Grid or Compact in the toolbar. Open Settings to change defaults. Select a script to inspect it. Use ⌘/Ctrl K to search the current section.</p><p>Settings stay on this device. Script edits last for this session. Runs, installations and updates are simulated. Only Check connection on Affinity Status contacts the local MCP server.</p>",
        );
      case "new":
        $("dialog").close();
        return show(
          '<h2>New demo script</h2><input autofocus id="name" maxlength="44" placeholder="Script name">' +
            btn("create", "Create draft", "primary"),
        );
      case "create": {
        const name = $("#name").value.trim();
        if (!name) return $("#name").focus();
        state.selected = scripts.length;
        scripts.push({
          id: state.selected,
          saved: "// New script\n",
          name,
          author: "You",
          owned: true,
          version: "1.0",
          desc: "Session draft",
          cat: "Custom",
          code: "// New script\n",
        });
        $("dialog").close();
        return navigate("Code Editor");
      }
    }
    render();
  };
}
async function start() {
  const data = await window.preview.load();
  state.hasCatalog = data.catalog.length > 0;
  linkCards.push(...data.resources);
  scripts.push(...createScripts(data.catalog));
  bindEvents();
  bindImport();
  render();
}
start().catch((error) => {
  console.error(error);
  $("main").textContent =
    "Preview could not load. Reload the window to try again.";
});
