import test from "node:test";
import assert from "node:assert/strict";
import path from "node:path";
import { createScripts } from "./renderer/demo.js";
import { readPreferences, defaults } from "./renderer/preferences.js";
import { queryLibrary } from "./renderer/library.js";
import health from "./health.js";
import catalog from "./catalog.js";

const view = {
  page: "My Scripts",
  source: "Local",
  ownership: "All scripts",
  filter: "All",
  sort: "Default",
};
test("Preview settings recover from missing, malformed and partial values", () => {
  for (const raw of [null, "{", "null"])
    assert.deepEqual(readPreferences(raw), defaults);
  const prefs = readPreferences(
    JSON.stringify({
      views: { Favorites: "Grid" },
      start: "Absent",
      width: -1,
      watched: [null],
    }),
  );
  assert.equal(prefs.views.Favorites, "Grid");
  assert.equal(prefs.views.Community, defaults.views.Community);
  assert.equal(prefs.start, defaults.start);
  assert.equal(prefs.width, defaults.width);
  assert.deepEqual(prefs.watched, defaults.watched);
  assert.equal(defaults.views.Favorites, "List");
});
test("A missing checkout uses independent sample scripts", async () => {
  const records = await catalog(path.join(import.meta.dirname, "absent"));
  const scripts = createScripts(records);
  assert.ok(scripts.length > 0 && scripts.every((s) => s.catalog));
  scripts[0].name = "Edited";
  assert.notEqual(createScripts(records)[0].name, "Edited");
});
test("Source tabs respect watched folders and remote ownership", () => {
  const scripts = createScripts([]);
  const names = (source, enabled) =>
    queryLibrary(scripts, { ...view, source }, "", enabled).list.map(
      (s) => s.id,
    );
  assert.deepEqual(names("Watched", false), []);
  assert.deepEqual(names("Watched", true), [12, 13]);
  assert.deepEqual(names("Just in Affinity", true), [14]);
  assert.equal(names("Local", true).length, 12);
});
test("Community counts use the search and ownership filters before the category", () => {
  const scripts = createScripts([
    {
      name: "Bento Box Generator",
      version: "2.0",
      cat: "Layout",
      author: "Demo",
    },
    { name: "Demo script", version: "1", cat: "Text", author: "Demo" },
  ]);
  const { list, counts } = queryLibrary(
    scripts,
    {
      ...view,
      page: "Community",
      ownership: "In library",
      filter: "Favorites",
    },
    "demo",
    false,
  );
  assert.deepEqual(
    list.map((s) => s.name),
    ["Bento Box Generator"],
  );
  assert.equal(list[0].version, "1.1");
  assert.equal(list[0].update, "2.0");
  assert.deepEqual(Object.fromEntries(counts), {
    All: 1,
    Favorites: 1,
    Layout: 1,
    Text: 0,
  });
});
test("Sorting the library preserves script IDs and editor order", () => {
  const scripts = createScripts([]);
  const { list } = queryLibrary(scripts, { ...view, sort: "A–Z" }, "", false);
  assert.deepEqual(
    list.map((s) => s.name),
    scripts
      .filter((s) => s.owned)
      .map((s) => s.name)
      .sort((a, b) => a.localeCompare(b)),
  );
  assert.ok(scripts.every((s, i) => s.id === i));
});
test("Desktop permission requires file access and a matching path boundary", () => {
  const home = path.resolve("sample-user"),
    desktopPath = path.join(home, "Desktop");
  function allowed(root, fileSystem) {
    const text = JSON.stringify({
      permissions: { fileSystem },
      desktopPath,
      roots: [root],
    });
    return health.parseHealth({ content: [{ type: "text", text }] }).desktop;
  }
  assert.equal(allowed(home, true), true);
  assert.equal(allowed(desktopPath, true), true);
  assert.equal(allowed(home.slice(0, -1), true), false);
  assert.equal(allowed(home, false), false);
  assert.equal(allowed(home, undefined), null);
  assert.throws(
    () => health.parseHealth({ content: [{ type: "text", text: "{}" }] }),
    /incomplete/i,
  );
});
