import { prefs, pages, state, savePrefs } from "./state.js";
import { btn, $, setting, esc, icon, show } from "./elements.js";
import { defaults, fontSizes, tabWidths, shades } from "./preferences.js";
import { layoutButtons, tabLine, tabButton } from "./widgets.js";
const sections = ["General", "Script folders", "Code editor", "Community"];
function option(key, values, title, value = prefs[key]) {
  return `<select aria-label="${title}" data-pref="${key}">${values.map((v) => `<option ${v === value ? "selected" : ""}>${v}</option>`).join("")}</select>`;
}
function toggle(key, title) {
  return `<input type="checkbox" role="switch" aria-label="${title}" data-pref="${key}" ${prefs[key] ? "checked" : ""}>`;
}
function settingButton(key, label, cls = "secondary") {
  return btn("setting:" + key, label, cls);
}
function renderSettings(reset) {
  const main = $("main"),
    top = reset ? 0 : main.scrollTop;
  const q = $("#search input").value.trim().toLowerCase();
  const entries = (key) =>
    prefs[key]
      .map((v, i) =>
        setting(
          esc(v),
          key === "repos" ? "Custom repository" : "Watched folder",
          settingButton(key + "-" + i, "Remove", ""),
        ),
      )
      .join("");
  const groups = [
    [
      "General",
      "Workspace",
      [
        setting(
          "Workspace tone",
          "Choose the background and panel colors.",
          option(
            "shade",
            shades,
            "Workspace tone",
            prefs.shade || defaults.shade,
          ),
        ),
        setting(
          "Open on launch",
          "Choose your starting page.",
          option("start", Object.keys(pages), "Start page"),
        ),
        setting(
          "Language",
          "Preview preference only. The demo stays in English.",
          option(
            "language",
            [
              "English",
              "Čeština",
              "Deutsch",
              "Español",
              "Français",
              "日本語",
              "한국어",
              "简体中文",
            ],
            "Language",
          ),
        ),
        setting(
          "Show script details",
          "Open the inspector automatically in library lists.",
          toggle("details", "Script details"),
        ),
      ],
    ],
    [
      "General",
      "Library views",
      [
        ...Object.keys(pages).map((p) =>
          setting(p, "", layoutButtons(p, true)),
        ),
      ],
    ],
    [
      "Script folders",
      "Local library",
      [
        setting(
          "Main folder",
          esc(prefs.folder),
          settingButton("folder", "Change") +
            settingButton("default", "Use default", ""),
        ),
        setting(
          "Sync installed scripts",
          "Simulate syncing on save. No files are moved or monitored.",
          toggle("sync", "Sync installed scripts"),
        ),
      ],
    ],
    [
      "Script folders",
      "Watched folders",
      [
        entries("watched"),
        setting(
          "Watch another folder",
          "Add a sample location to Watched.",
          settingButton("watched", "Add folder"),
        ),
      ],
    ],
    [
      "Code editor",
      "Editing",
      [
        setting(
          "Font size",
          "In pixels",
          option("size", fontSizes, "Font size"),
        ),
        setting(
          "Wrap long lines",
          "Keep long lines in view.",
          toggle("wrap", "Wrap long lines"),
        ),
        setting(
          "Indent with Tab key",
          "When off, Tab moves focus to the next control.",
          toggle("indent", "Indent with Tab key"),
        ),
        setting(
          "Use tabs",
          "Turn off to insert spaces.",
          toggle("tabs", "Use tabs"),
        ),
        setting(
          "Tab width",
          "Number of spaces per indent.",
          option("width", tabWidths, "Tab width"),
        ),
        `<pre class="sample" style="font-size:${prefs.size}px;tab-size:${prefs.width}">function main() {\n\tconsole.log("Hello, Affinity");\n}</pre>`,
      ],
    ],
    [
      "Community",
      "Discovery",
      [
        setting(
          "Featured scripts",
          "Show a recommendation above the catalog.",
          toggle("featured", "Show featured scripts"),
        ),
      ],
    ],
    [
      "Community",
      "Repositories",
      [
        setting(
          "JiriKrblich / Affinity-Community-Scripts",
          "Default repository",
          "<span>Built-in</span>",
        ),
        entries("repos"),
        setting(
          "Custom repository",
          "Demo list only. No requests are sent.",
          settingButton("repos", "Add repository"),
        ),
      ],
    ],
  ];
  const content = groups.filter(([tab, title, rows]) =>
    q
      ? [tab, title, ...rows]
          .join(" ")
          .replace(/<[^>]*>/g, " ")
          .toLowerCase()
          .includes(q)
      : tab === state.category,
  );
  document.body.dataset.shade = prefs.shade || defaults.shade;
  main.className = "preferences";
  main.innerHTML = `<section class="sectionBar">${tabLine("Settings", sections.map((key, i) => tabButton("setting:tab-" + i, key, !q && state.category === key)).join(""))}
  <span class="saved">${icon("check")} Saved locally</span></section>
 <div class="prefbody">${content.map(([tab, title, rows]) => `<h5>${q ? tab + " / " : ""}${title}</h5><div class="group">${rows.join("")}</div>`).join("") || "<p>No matching settings.</p>"}<div class="prefFooter">${settingButton("restore", "Restore defaults", "")}</div></div>`;
  main.scrollTop = top;
  main.onchange = (e) => {
    const key = e.target.dataset.pref;
    if (!key) return;
    prefs[key] =
      typeof prefs[key] === "boolean"
        ? e.target.checked
        : typeof prefs[key] === "number"
          ? Number(e.target.value)
          : e.target.value;
    savePrefs();
    if (key === "shade") document.body.dataset.shade = prefs.shade;
    if (key === "width" || key === "size") renderSettings(false);
  };
}
function settingsAction(key) {
  const [type, id] = key.split("-");
  if (type === "tab") {
    state.category = sections[id];
    $("#search input").value = "";
    return renderSettings(true);
  }
  if (type === "restore")
    return show(
      "<h2>Restore default settings?</h2><p>Only preview preferences will change. Drafts are kept.</p>" +
        settingButton("restoreYes", "Restore defaults", "primary"),
    );
  if (type === "restoreYes") {
    Object.assign(prefs, structuredClone(defaults));
    $("dialog").close();
  }
  if (type === "default") prefs.folder = defaults.folder;
  if (["repos", "watched", "folder"].includes(type)) {
    if (id !== undefined) prefs[type].splice(Number(id), 1);
    else
      return show(
        `<h2>${type === "repos" ? "Add repository" : "Demo folder"}</h2><p>Simulation only. Use a sample ${type === "repos" ? "GitHub URL" : "path"}.</p><input autofocus id="entry" maxlength="160" placeholder="${type === "repos" ? "https://github.com/owner/repo" : "~/Documents/Design"}" value="${type === "folder" ? esc(prefs.folder) : ""}">${settingButton("apply-" + type, "Save", "primary")}`,
      );
  }
  if (type === "apply") {
    const field = $("#entry"),
      v = field.value.trim();
    if (
      !v ||
      (id === "repos" &&
        !/^https:\/\/github\.com\/[\w.-]+\/[\w.-]+\/?$/.test(v)) ||
      (id !== "folder" && prefs[id].includes(v))
    ) {
      field.setCustomValidity("Enter a valid, unique value.");
      field.reportValidity();
      field.oninput = () => field.setCustomValidity("");
      return;
    }
    if (id === "folder") prefs.folder = v;
    else prefs[id].push(v);
    $("dialog").close();
  }
  savePrefs();
  renderSettings(false);
}
export { settingsAction, renderSettings };
