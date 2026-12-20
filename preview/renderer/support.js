import { icon, esc, $, extra, setting } from "./elements.js";
import { linkCards, state } from "./state.js";
const docs = [
  ["Document", "Read the active document and inspect its selection."],
  ["Artboard", "Work with artboard bounds, sizes and positions."],
  ["Layer", "Explore layer names, hierarchy and visibility."],
  ["Color", "Inspect fill and stroke colors."],
];
function resourceCard(resource) {
  const { theme, url, title, description, image } = resource;
  const domain = new URL(url).hostname;
  const art = image
    ? `<img alt="" src="../assets/${image}">`
    : `<span>${icon("book", 31)}</span><b>SDK</b>`;
  return `<a class="resourceCard" href="${url}" target="_blank" rel="noopener noreferrer">
 <div aria-hidden="true" class="resourceArt ${theme}">${art}</div>
 <div class="resourceText"><strong>${esc(title)}</strong><p>${esc(description)}</p>
 <div class="line"><span>${domain}</span><div class="spacer"></div>Open link ${icon("external", 13)}</div></div></a>`;
}
function renderLinkCards(main, q) {
  main.className = "linksPage";
  const found = linkCards.filter((r) =>
    [r.title, r.description, r.url, r.group]
      .join(" ")
      .toLowerCase()
      .includes(q),
  );
  const groups = [...new Set(found.map((r) => r.group))];
  main.innerHTML =
    "<p>Documentation and tools for Affinity scripts. Links open in your browser.</p>" +
    (groups
      .map(
        (group) =>
          `<h2>${esc(group)}</h2><div class="resourceGrid">${found
            .filter((r) => r.group === group)
            .map(resourceCard)
            .join("")}</div>`,
      )
      .join("") || "<p>No matching resources.</p>");
}
function renderSupport() {
  const main = $("main"),
    q = $("#search input").value.trim().toLowerCase();
  main.className = "support";
  $("#search input").placeholder = "Search this page…";
  $("#search input").setAttribute("aria-label", "Search this page");
  if (state.page === "Useful links") return renderLinkCards(main, q);
  if (state.page === "Affinity Status") return renderHealth(main, q);
  const groups = {
    Documentation: [
      [
        "SDK snapshots",
        "Sample topics · offline",
        extra("sdk", "Export Markdown"),
      ],
      [
        "API changes",
        "Compare two sample snapshots.",
        extra("scan", "Scan scripts"),
      ],
      ...docs.map(([title, text], i) => [
        title,
        text,
        extra("doc" + i, "Read"),
      ]),
    ],
    Issues: [
      [
        "Report an issue",
        "Prepare a local draft. Nothing will be sent.",
        extra("issue", "New issue"),
      ],
      [
        "Issue tracker",
        linkCards.find((r) => r.theme === "manager").url + "/issues",
        extra(
          "link" + linkCards.find((r) => r.theme === "manager").url + "/issues",
          "View URL",
        ),
      ],
    ],
  };
  const rows = groups[state.page].filter(([a, b]) =>
    (a + b).toLowerCase().includes(q),
  );
  main.innerHTML =
    "<h1>" +
    state.page +
    '</h1><p>Preview · Sample data, no network connection</p><div class="group">' +
    (rows.map((r) => setting(...r)).join("") || "<p>No results</p>") +
    "</div>";
}
let health,
  checking = false;
const healthLog = [];
function healthLabel() {
  if (checking) return "Checking…";
  if (!health) return "Not checked";
  return health.connected ? "Connected" : "Disconnected";
}
async function refreshHealth() {
  if (checking) return;
  checking = true;
  renderSupport();
  try {
    health = await window.preview.checkAffinity();
  } catch (error) {
    health = {
      error: error.message,
    };
  }
  checking = false;
  health.time = new Date().toLocaleTimeString();
  healthLog.unshift(
    [
      health.time,
      healthLabel(),
      health.ms == null ? "" : health.ms + " ms",
      health.error,
    ]
      .filter(Boolean)
      .join(" · "),
  );
  healthLog.splice(20);
  if (state.page === "Affinity Status") renderSupport();
  $("#healthSummary").textContent =
    "Affinity · " + healthLabel() + " · " + health.time;
}
function renderHealth(main, query) {
  const details = [];
  if (health && !checking) {
    if (health.connected) {
      details.push(
        ["Server version", health.version || "Unknown"],
        ["Round trip", health.ms == null ? "Unavailable" : health.ms + " ms"],
      );
      if (health.permissions) {
        const { fileSystem, network, genAI } = health.permissions;
        for (const [label, value] of [
          ["File system", fileSystem],
          ["Desktop", health.desktop],
          ["Network", network],
          ["Generative AI", genAI],
        ]) {
          details.push([
            label,
            value === true ? "Allowed" : value === false ? "Denied" : "Unknown",
          ]);
        }
        details.push(["Allowed folders", health.roots.join("\n") || "None"]);
      } else details.push(["Permissions unavailable", health.error]);
    } else
      details.push([
        "Open Affinity and enable its MCP server, then try again.",
        health.error,
      ]);
  }
  const visible = details.filter((row) =>
    row.join(" ").toLowerCase().includes(query),
  );
  const open = main.querySelector("details")?.open;
  main.innerHTML = `<div class="group" aria-live="polite">
    ${setting("Affinity MCP · " + healthLabel(), "localhost:6767" + (health && !checking ? " · Last checked " + esc(health.time) : ""), checking ? "" : extra("check", health ? "Check again" : "Check connection", "primary"))}
    ${visible.map(([key, value]) => setting(esc(key), esc(value), "")).join("")}
    ${details.length && !visible.length ? "<p>No matching details.</p>" : ""}
    </div><p>This check reads permissions from the local Affinity MCP server. Saved scripts may have different permissions.</p>
    <details ${open ? "open" : ""}><summary>Connection log (${healthLog.length})</summary>
    <pre>${esc(healthLog.join("\n") || "No checks yet.")}</pre></details>`;
}
export { docs, refreshHealth, renderSupport };
