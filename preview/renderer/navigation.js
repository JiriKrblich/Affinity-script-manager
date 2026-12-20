import { $, btn, icon } from "./elements.js";
import { pages, state, supportPages, scripts, prefs } from "./state.js";
import { match } from "./library.js";
import { defaults } from "./preferences.js";
const appearance = $("#appearance");
function setAppearance(classic) {
  $("#graphite").disabled = classic;
  appearance.title = classic
    ? "Use new graphite design"
    : "Return to original dark design";
  appearance.setAttribute("aria-label", appearance.title);
  appearance.innerHTML =
    '<svg width="17" height="17" viewBox="0 0 20 20" fill="none" stroke="currentColor" stroke-width="1.5"><circle cx="10" cy="10" r="8"/><path d="M10 2a8 8 0 0 1 0 16Z" fill="currentColor"/></svg>';
}
setAppearance(localStorage.previewGraphiteAppearance === "classic");
appearance.onclick = () => {
  const classic = !$("#graphite").disabled;
  localStorage.previewGraphiteAppearance = classic ? "classic" : "graphite";
  setAppearance(classic);
};
function updateNavigation() {
  const nav = $("nav");
  if (!nav.childElementCount) {
    $("nav").innerHTML =
      Object.entries(pages)
        .map(
          ([p, i], n) =>
            (["Library", "", "", "Discover", "Workspace"][n]
              ? "<h5>" +
                ["Library", "", "", "Discover", "Workspace"][n] +
                "</h5>"
              : "") +
            btn(
              "page:" + p,
              icon(i) + p + (n === 4 ? "" : "<em></em>"),
              p === state.page ? "chosen" : "",
            ),
        )
        .join("") +
      "<h5>Support</h5>" +
      Object.entries(supportPages)
        .map(([key, i]) =>
          btn("page:" + key, icon(i) + key, state.page === key ? "chosen" : ""),
        )
        .join("") +
      '<div class="bottom">' +
      btn("help", icon("book") + "Preview guide") +
      btn(
        "page:Settings",
        icon("gear") + "Settings",
        state.page === "Settings" ? "chosen" : "",
      ) +
      "</div>";
    $("footer").innerHTML =
      '<button data-a="page:Affinity Status" id="healthSummary">Affinity · Not checked</button><span class="spacer"></span>' +
      "Preview · Simulated actions";
  }
  for (const button of nav.querySelectorAll('button[data-a^="page:"]')) {
    const p = button.dataset.a.slice(5);
    button.classList.toggle("chosen", p === state.page);
    if (p === state.page) button.setAttribute("aria-current", "page");
    else button.removeAttribute("aria-current");
    const counter = button.querySelector("em");
    if (counter) {
      const count = String(scripts.filter((x) => match(x, p)).length);
      if (counter.textContent !== count) counter.textContent = count;
    }
  }
}
function renderChrome() {
  $("#pageTitle").textContent =
    state.page === "Community" ? "Community Scripts" : state.page;
  document.body.dataset.page = state.page;
  document.body.dataset.shade = prefs.shade || defaults.shade;
  state.layout = prefs.views[state.page];
  updateNavigation();
  const input = $("#search input");
  input.placeholder =
    state.page === "Settings"
      ? "Search settings…"
      : state.page in supportPages
        ? "Search this page…"
        : "Search scripts…";
  input.setAttribute("aria-label", input.placeholder);
}
export { updateNavigation, renderChrome };
