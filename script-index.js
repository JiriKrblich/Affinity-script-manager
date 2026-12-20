const fs = require("node:fs/promises");
const path = require("node:path");

// Only metadata is retained. Reads for editing, running and installing always use disk.
function createScriptIndex(parse) {
  const cache = new Map();
  async function describe(folder, file, watched) {
    const full = path.join(folder, file);
    const stat = await fs.stat(full);
    const stamp = [
      watched,
      stat.ino,
      stat.size,
      stat.mtimeMs,
      stat.ctimeMs,
    ].join(":");
    const previous = cache.get(full);
    if (previous?.stamp === stamp) return previous.data;
    const base = { file, size: stat.size, modified: stat.mtimeMs };
    const name = path.parse(file).name;
    let data;
    try {
      if (watched) {
        data = {
          ...base,
          folder,
          ...parse(await fs.readFile(full, "utf8"), name),
        };
      } else {
        const handle = await fs.open(full, "r");
        try {
          const buffer = Buffer.alloc(16384);
          const { bytesRead } = await handle.read(buffer, 0, buffer.length, 0);
          const meta = parse(
            buffer.toString("utf8", 0, bytesRead).slice(0, 4096),
            name,
          );
          data = {
            ...base,
            name: meta.name,
            description: meta.description,
            version: meta.version,
          };
        } finally {
          await handle.close();
        }
      }
    } catch (error) {
      if (watched) throw error;
      return { ...base, name, description: "", version: "" };
    }
    if (cache.size >= 4096) cache.delete(cache.keys().next().value);
    cache.set(full, { stamp, data });
    return data;
  }
  return async function scan(folder, files, watched = false) {
    const results = [];
    for (let i = 0; i < files.length; i += 12) {
      const batch = files.slice(i, i + 12);
      results.push(
        ...(await Promise.all(
          batch.map((file) => describe(folder, file, watched)),
        )),
      );
    }
    return results;
  };
}

module.exports = { createScriptIndex };
