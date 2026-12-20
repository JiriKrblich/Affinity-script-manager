// Optional, read-only snapshot from the adjacent community checkout.
const fs = require("node:fs/promises");
const path = require("node:path");
const { pathToFileURL } = require("node:url");
module.exports = async function catalog(root) {
  try {
    const records = JSON.parse(
      await fs.readFile(path.join(root, "registry.json"), "utf8"),
    ).scripts;
    const images = new Set(
      await fs.readdir(path.join(root, "previews")).catch(() => []),
    );
    return records.map((s) => {
      const preview = String(s.image || "")
        .split("/")
        .pop();
      const file = path.join(root, "previews", preview);
      return {
        key: String(s.id),
        name: String(s.name).trim(),
        cat: String(s.category || "Other").replace(/^color$/, "Color"),
        author: String(s.author || "Community"),
        desc: String(s.description || ""),
        version: String(s.version || "1.0"),
        image:
          /^[^/\\]+\.(gif|jpe?g|png|webp)$/i.test(preview) &&
          images.has(preview)
            ? pathToFileURL(file).href
            : null,
      };
    });
  } catch {
    return [];
  }
};
