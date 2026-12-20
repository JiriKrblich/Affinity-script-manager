import { extra, btn, $, esc, play, icon, star } from "./elements.js";
import { state, prefs } from "./state.js";
import { artwork, action, statusLabel } from "./rows.js";
function detailButtons(s) {
  return (
    '<div class="line more">' +
    (!s.owned
      ? extra(
          "copy",
          s.remote ? "Download to My Scripts" : "Save to library",
          "",
        )
      : "") +
    (!s.installed ? btn("run:" + s.id, "Run without install") : "") +
    (s.owned
      ? extra("rename", "Rename", "") + extra("delete", "Delete", "")
      : "") +
    extra("export", "Export", "") +
    extra("submit", "Share", "") +
    (s.author !== "You" ? extra("history", "History", "") : "") +
    "</div>"
  );
}
function paintInspector(s) {
  const side = $("aside"),
    editor = state.page === "Code Editor";
  side.hidden = false;
  if (editor) {
    side.innerHTML = `<div class="line"><strong>${esc(s.name)}.js</strong></div><textarea spellcheck="false" aria-label="Demo code">${esc(s.code)}</textarea><div class="line">${btn("run:" + s.id, play + "Simulate run", "primary")}${btn("save", "Save draft", "secondary")}</div><p>Session draft only. Code never runs.</p><pre>${esc(state.log)}</pre>`;
    side
      .querySelector(".line")
      .insertAdjacentHTML(
        "beforeend",
        btn("extra:reload", "Reload", "secondary"),
      );
    const area = side.querySelector("textarea");
    area.style.tabSize = prefs.width;
    area.style.fontSize = prefs.size + "px";
    area.wrap = prefs.wrap ? "soft" : "off";
    area.style.whiteSpace = prefs.wrap ? "pre-wrap" : "pre";
    area.onkeydown = (e) => {
      if (e.key === "Tab" && !e.shiftKey && prefs.indent) {
        e.preventDefault();
        area.setRangeText(
          prefs.tabs ? "\t" : " ".repeat(prefs.width),
          area.selectionStart,
          area.selectionEnd,
          "end",
        );
        s.code = area.value;
      }
    };
    area.oninput = (e) => (s.code = e.target.value);
  } else {
    side.innerHTML = `<div class="line"><h5>Script details</h5><div class="spacer"></div>${btn("close", icon("close"), "", "Close details")}</div>
   ${artwork(s)}<div class="line title"><h2>${esc(s.name)}</h2>${star(s)}</div>
   <span>by ${esc(s.author)}</span><p>${esc(s.desc)}</p>
   <div class="line actions">${action(s)}${s.owned ? btn("edit:" + s.id, icon("code") + "Edit", "secondary") : ""}</div>
   <details class="otherActions"><summary>More actions</summary>${detailButtons(s)}</details>
   ${s.update ? btn("update:" + s.id, icon("download") + "Update to v" + esc(s.update), "update") : ""}
   <dl>${Object.entries({
     Status: statusLabel(s),
     Version: "v" + s.version,
     Category: s.cat,
     Source: s.author === "You" ? "Local" : "Community",
   })
     .map(
       ([k, v]) =>
         "<dt>" + k + "</dt><dd>" + (k === "Status" ? v : esc(v)) + "</dd>",
     )
     .join("")}</dl>
   <details><summary>File information</summary><p>${esc(s.name.toLowerCase().replaceAll(" ", "-"))}.js<br>JavaScript · Demo library</p></details>
   <details><summary>Version history</summary><p>${s.update ? "v" + esc(s.update) + " · Available<br>" : ""}v${esc(s.version)} · Current${s.previous ? "<br>v" + esc(s.previous) + " · Previous" : ""}</p></details>`;
  }
}
// Keep the grid, decoded previews, scroll position and editor drafts alive.
function selectScript(s) {
  const side = $("aside");
  if (s.id === state.selected && !side.hidden) return;
  $("main .cards .selected, main .cards .focused")?.classList.remove(
    "selected",
    "focused",
  );
  state.selected = s.id;
  state.inspector = true;
  state.log = "";
  const item = $('main [data-script="' + state.selected + '"]');
  if (item)
    item.classList.add(
      item.classList.contains("product") ? "focused" : "selected",
    );
  paintInspector(s);
  side.scrollTop = 0;
}
function closeInspector() {
  const side = $("aside");
  if (side.hidden || state.page === "Code Editor") return;
  state.inspector = false;
  side.hidden = true;
  side.replaceChildren();
  $("main .cards .selected, main .cards .focused")?.classList.remove(
    "selected",
    "focused",
  );
}
export { closeInspector, selectScript, paintInspector };
