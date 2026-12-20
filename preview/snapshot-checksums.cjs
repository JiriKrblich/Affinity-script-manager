// Run from the app root after reviewing the adjacent community checkout.
const fs = require("node:fs");
const path = require("node:path");
const target = path.resolve("community-checksums.json");
process.chdir("../Affinity-Community-Scripts");
const { catalog } = require(path.resolve("tools/catalog.cjs"));
const entries = catalog().map(({id, version, path, sha256}) =>
  "  " + JSON.stringify(id) + ": " + JSON.stringify({version, path, sha256}));
fs.writeFileSync(target, "{\n" + entries.join(",\n") + "\n}\n");
