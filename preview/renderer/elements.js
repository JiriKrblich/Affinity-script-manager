const $ = (s) => document.querySelector(s);
const icons = new Map();
function icon(name, size = 16) {
  const key = name + ":" + size;
  if (!icons.has(key))
    icons.set(
      key,
      Icons.createIcon(name, {
        size,
      }).outerHTML,
    );
  return icons.get(key);
}
const play =
  '<svg width="14" height="14" viewBox="0 0 16 16" fill="currentColor"><path d="M4 2.5v11l9-5.5Z"/></svg>';
const esc = (s) =>
  String(s)
    .replaceAll("&", "&amp;")
    .replaceAll("<", "&lt;")
    .replaceAll(">", "&gt;")
    .replaceAll('"', "&quot;");
const btn = (a, html, cls = "", title = "") =>
  `<button data-a="${esc(a)}" class="${cls}" title="${esc(title)}">${html}</button>`;
const star = (s) =>
  btn(
    "fav:" + s.id,
    icon("star"),
    s.fav ? "gold" : "",
    s.fav ? "Remove favorite" : "Add favorite",
  );
function notify(text) {
  clearTimeout(timer);
  $("#toast").textContent = text;
  timer = setTimeout(() => ($("#toast").textContent = ""), 2900);
}
const extra = (id, label, cls = "secondary") => btn("extra:" + id, label, cls);
function show(html) {
  const dialog = $("dialog");
  dialog.innerHTML = html;
  const actions = document.createElement("div");
  actions.className = "dialog-actions";
  actions.innerHTML = btn("cancel", "Close", "secondary");
  actions.append(...dialog.querySelectorAll(":scope > button"));
  dialog.append(actions);
  dialog.showModal();
}
function setting(label, description, control) {
  return `<div class="setting"><div><strong>${label}</strong><p>${description}</p></div>${control}</div>`;
}
let timer;
export { notify, show, esc, extra, $, btn, icon, star, play, setting };
