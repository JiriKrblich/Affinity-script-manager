import { esc, icon } from "./elements.js";
import { state, layouts, prefs } from "./state.js";
// One visual language for section navigation, filters and layout choices.
function tabButton(action, label, active, count) {
  return `<button data-a="${esc(action)}" aria-pressed="${active}">${esc(label)}${count === undefined ? "" : "<span>" + count + "</span>"}</button>`;
}
function tabLine(name, content, cls = "") {
  return `<div class="tabLine ${cls}" role="group" aria-label="${name}">${content}</div>`;
}
function picker(id, label, options, selected, symbol) {
  const content = options
    .map(
      ([value, name]) =>
        `<option value="${esc(value)}" ${value === selected ? "selected" : ""}>${esc(name)}</option>`,
    )
    .join("");
  const selectedLabel =
    options.find(([value]) => value === selected)?.[1] || options[0][1];
  return `<label class="picker">${symbol}<span>${esc(selectedLabel)}</span>${icon("chevronD", 12)}<select id="${id}" aria-label="${label}">${content}</select></label>`;
}
function filtersMenu(options, current, id = "statusFilter") {
  const sliders =
    '<svg width="15" height="15" viewBox="0 0 16 16" stroke="currentColor" fill="none" stroke-width="1.3" stroke-linecap="round"><path d="M2 5h4m3 0h5M2 11h7m3 0h2"/><circle cx="7.5" cy="5" r="1.5"/><circle cx="10.5" cy="11" r="1.5"/></svg>';
  return picker(id, "Filter scripts", options, current, sliders);
}
function sortingMenu() {
  const options = [
    ["Default", state.page === "Community" ? "Recommended" : "Sort by"],
    ["A–Z", "A–Z"],
    ["Favorites", "Favorites first"],
  ];
  if (state.page === "Community")
    options.push(["Recently added", "Recently added"]);
  const arrows =
    '<svg width="15" height="15" viewBox="0 0 16 16" stroke="currentColor" fill="none" stroke-width="1.3" stroke-linecap="round" stroke-linejoin="round"><path d="M5 13V3L2 6m3-3 3 3m3-3v10l3-3m-3 3-3-3"/></svg>';
  return picker("sort", "Sort scripts", options, state.sort, arrows);
}
function layoutButtons(target = state.page, settings = false) {
  const views = target === "Code Editor" ? ["List", "Compact"] : layouts;
  const glyphs = {
    List: '<path d="M5 3.5h9M5 8h9M5 12.5h9M2 3.5h.2M2 8h.2M2 12.5h.2"/>',
    Grid: '<rect x="2" y="2" width="4.6" height="4.6" rx="1"/><rect x="9.4" y="2" width="4.6" height="4.6" rx="1"/><rect x="2" y="9.4" width="4.6" height="4.6" rx="1"/><rect x="9.4" y="9.4" width="4.6" height="4.6" rx="1"/>',
    Compact: '<path d="M2 3h12M2 6.3h12M2 9.7h12M2 13h12"/>',
  };
  return `<div class="views" role="group" aria-label="${target} layout">${views.map((v) => `<button data-a="layout:${v}" data-view-page="${target}" aria-pressed="${prefs.views[target] === v}" title="${v}" aria-label="${v}"><svg width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.35" stroke-linecap="round">${glyphs[v]}</svg>${settings ? v : ""}</button>`).join("")}</div>`;
}
document.addEventListener("keydown", (e) => {
  if (!["ArrowLeft", "ArrowRight", "Home", "End"].includes(e.key)) return;
  const group = e.target.closest(".tabLine,.views");
  if (!group) return;
  e.preventDefault();
  const items = [...group.querySelectorAll("button")];
  const index = items.indexOf(e.target);
  const next =
    e.key === "Home"
      ? 0
      : e.key === "End"
        ? items.length - 1
        : (index + (e.key === "ArrowRight" ? 1 : -1) + items.length) %
          items.length;
  items[next].focus();
});
export { filtersMenu, sortingMenu, layoutButtons, tabLine, tabButton };
