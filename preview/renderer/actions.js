import { notify, show, esc, extra, $, btn } from "./elements.js";
import { current, state, scripts } from "./state.js";
import { sources } from "./library.js";
import { render, navigate } from "./render.js";
import { docs, refreshHealth } from "./support.js";
let staged = [];
function bindImport() {
  document.ondragover = (e) => e.preventDefault();
  document.ondrop = async (e) => {
    e.preventDefault();
    const files = Array.from(e.dataTransfer?.files || []);
    if (files.length) await stage(files);
  };
}
async function stage(files) {
  const accepted = files.filter(
    (f) => f.name.toLowerCase().endsWith(".js") && f.size <= 2 * 1024 * 1024,
  );
  if (!accepted.length) return notify("Choose .js files up to 2 MB each");
  try {
    staged = await Promise.all(
      accepted.map(async (f) => ({
        name: f.name.slice(0, -3),
        code: await f.text(),
      })),
    );
    show(
      "<h2>Import to demo</h2><p>" +
        staged.map((x) => esc(x.name) + ".js").join("<br>") +
        "</p><p>Session only · " +
        (files.length - staged.length) +
        " skipped. No disk writes.</p>" +
        extra("saveOnly", "Save only") +
        extra("saveInstall", "Save & install", "primary"),
    );
  } catch {
    notify("Unable to read the selected files");
  }
}
function extraAction(key) {
  const s = current(),
    dialog = $("dialog");
  if (key.startsWith("source")) {
    state.source = sources[Number(key.at(-1))];
    state.filter = "All";
    return render(true);
  }
  if (key.startsWith("doc")) {
    const [title, text] = docs[Number(key.at(-1))];
    return show(
      "<h2>" + title + "</h2><p>" + text + "</p><p>Sample SDK topic</p>",
    );
  }
  if (key.startsWith("link"))
    return show(
      '<h2>Resource URL</h2><p style="user-select:text">' +
        esc(key.slice(4)) +
        "</p>",
    );
  switch (key) {
    case "repos":
      state.category = "Community";
      return navigate("Settings");
    case "folder":
      state.category = "Script folders";
      return navigate("Settings");
    case "check":
      return refreshHealth();
    case "sdk":
      return show(
        "<h2>Markdown preview</h2><pre>" +
          docs.map(([a, b]) => "## " + a + "\n" + b).join("\n\n") +
          "</pre>",
      );
    case "scan":
      return show(
        "<h2>Sample API comparison</h2><p>One changed method · Review how Artboard Resizer reads document bounds. No local code was scanned.</p>",
      );
    case "issue":
    case "submit":
      return show(
        "<h2>" +
          (key === "issue" ? "Issue draft" : "Community submission") +
          '</h2><textarea style="height:150px" aria-label="Draft">' +
          (key === "issue"
            ? "Steps to reproduce\n\nExpected result\n\nActual result"
            : state.page === "Community" && !state.inspector
              ? "Title\nDescription"
              : esc(s.name + "\n" + s.desc)) +
          "</textarea><p>Draft only · Copy the text before closing.</p>",
      );
    case "add":
      show(
        '<h2>Add scripts</h2><p>Choose or drop .js files to preview the import. Files stay in memory and will never run.</p><input type="file" id="files" multiple accept=".js">' +
          btn("new", "Create new script", "primary"),
      );
      $("#files").onchange = (e) => stage(Array.from(e.target.files));
      return;
    case "saveOnly":
    case "saveInstall":
      for (const item of staged) {
        const id = scripts.length;
        scripts.push({
          ...item,
          id,
          author: "You",
          version: "1.0",
          cat: "Imported",
          desc: "Session import",
          saved: item.code,
          owned: true,
          installed: key === "saveInstall",
        });
        state.selected = id;
      }
      staged = [];
      dialog.close();
      notify("Imported to demo library");
      return navigate("My Scripts");
    case "reload":
      return show(
        "<h2>Reload draft?</h2><p>Discard edits since your last demo save.</p>" +
          extra("discard", "Reload"),
      );
    case "discard":
      s.code = s.saved ?? "";
      dialog.close();
      break;
    case "rename":
      return show(
        '<h2>Rename script</h2><input id="rename" maxlength="64" value="' +
          esc(s.name) +
          '">' +
          extra("applyName", "Rename"),
      );
    case "applyName":
      if (!$("#rename").value.trim()) return;
      s.name = $("#rename").value.trim();
      dialog.close();
      break;
    case "delete":
      return show(
        "<h2>Remove demo copy?</h2><p>" +
          esc(s.name) +
          " will leave the local list.</p>" +
          extra("remove", "Remove from library"),
      );
    case "remove":
      s.owned = false;
      s.remote = s.installed;
      s.fav = false;
      dialog.close();
      break;
    case "export":
      return show(
        "<h2>Export preview</h2><p>" +
          esc(s.name) +
          ".js · No file will be written.</p><pre>" +
          esc(s.code.slice(0, 600)) +
          "</pre>",
      );
    case "history":
      return show(
        "<h2>Version history</h2><p>Current · v" +
          esc(s.version) +
          "</p><p>Sample revision · v" +
          esc(s.previous || "0.9") +
          "</p>" +
          extra("revision", "Save revision as copy"),
      );
    case "revision":
      state.selected = scripts.length;
      scripts.push({
        ...s,
        id: state.selected,
        owned: true,
        installed: false,
        author: "You",
        version: s.previous || "0.9",
        catalog: false,
        name: s.name + " (revision)",
        update: null,
        remote: false,
        watched: false,
      });
      dialog.close();
      return navigate("My Scripts");
    case "copy":
      s.owned = true;
      notify("Added to My Scripts");
      return navigate("My Scripts");
  }
  render();
}
export { extraAction, bindImport };
