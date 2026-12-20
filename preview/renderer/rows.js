import { esc, btn, play, icon, $, star } from "./elements.js";
import { cover } from "./art.js";
import { state } from "./state.js";
function artwork(s, eager = false) {
  return s.image
    ? `<img decoding="async" class="art" loading="${eager ? "eager" : "lazy"}" src="${esc(s.image)}" alt="">`
    : cover(s.id);
}
document.addEventListener(
  "error",
  (e) => {
    if (e.target.matches?.("img.art")) e.target.outerHTML = cover(0);
  },
  true,
);
function statusLabel(s) {
  return s.installed
    ? '<i class="dot"></i>Installed'
    : s.owned
      ? "Local"
      : "Community";
}
function action(s) {
  return btn(
    (s.installed ? "run:" : "install:") + s.id,
    s.installed ? play + "Run script" : icon("download") + "Install",
    "primary",
  );
}
function row(s, editor) {
  const a =
    state.page === "Updates" ? "update" : s.installed ? "run" : "install";
  return `<article data-script="${s.id}" class="${s.id === state.selected && (editor || !$("aside").hidden) ? "selected" : ""}">
 ${btn("select:" + s.id, artwork(s) + `<div class="name"><strong>${esc(s.name)}</strong><span>${esc(s.cat)} · ${esc(s.author)}</span></div>`, "item")}
 <div class="meta">${s.update ? `<span class="badge">↑ ${esc(s.update)}</span>` : ""}<span class="version">v${esc(s.version)}</span><span class="state">${statusLabel(s)}</span>
 ${star(s)}${editor ? "" : btn(a + ":" + s.id, a === "run" ? play : icon("download"), "quick", a + " " + s.name)}</div></article>`;
}
export { artwork, row, action, statusLabel };
