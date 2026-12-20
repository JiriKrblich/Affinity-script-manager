const fs = require("node:fs/promises");
const { createHash, randomUUID } = require("node:crypto");
const baseline = require("./community-checksums.json");
const repo = "JiriKrblich/Affinity-Community-Scripts";
const raw = "https://raw.githubusercontent.com/" + repo;
const indexUrl = raw + "/distribution/distribution.json";
const validPart = (value) =>
  typeof value === "string" && /^[\w][\w.-]*$/.test(value);

function parseIndex(data) {
  if (data?.schema !== 1 || !Array.isArray(data.entries))
    throw Error("Invalid distribution index");
  const entries = new Map();
  for (const entry of data.entries) {
    const { id, version, tag, sha256, url, downloads, week, month } = entry;
    if (
      !validPart(id) ||
      !validPart(version) ||
      entries.has(id) ||
      !/^scripts-[a-f0-9]{40}$/.test(tag) ||
      !/^[a-f0-9]{64}$/.test(sha256) ||
      !url.startsWith(raw + "/main/scripts/") ||
      ![downloads, week, month].every(
        (n) => Number.isSafeInteger(n) && n >= 0,
      ) ||
      week > month ||
      month > downloads
    )
      throw Error("Invalid distribution entry");
    const release =
      "https://github.com/" +
      repo +
      "/releases/download/" +
      tag +
      "/" +
      id +
      "-v" +
      version +
      ".js";
    entries.set(id, {
      id,
      version,
      url,
      sha256,
      release,
      downloads,
      week,
      month,
    });
  }
  return entries;
}

function createDistribution(source, fetchRaw, request = fetch) {
  let index,
    pending,
    expires = 0;
  async function refresh() {
    if (Date.now() < expires) return index;
    pending ??= request(indexUrl, { signal: AbortSignal.timeout(6000) })
      .then(async (response) => {
        if (!response.ok) throw Error("Index unavailable");
        index = parseIndex(await response.json());
        expires = Date.now() + 15 * 60000;
      })
      .catch(() => {
        expires = Date.now() + 30000;
      })
      .finally(() => {
        pending = null;
      });
    await pending;
    return index;
  }

  async function statistics() {
    const entries = await refresh();
    return Array.from(
      entries?.values() || [],
      ({ id, version, url, downloads, week, month }) => ({
        id,
        version,
        url,
        downloads,
        week,
        month,
        source,
      }),
    );
  }

  async function lookup(id, version, url) {
    const current = await refresh();
    const asset = current?.get(id);
    if (asset)
      return asset.version === version && asset.url === url ? asset : null;
    // The bundled snapshot is only a fallback during an index outage.
    // A published removal must always take precedence.
    if (current || !Object.hasOwn(baseline, id)) return null;
    const pinned = baseline[id];
    return pinned.version === version && url === raw + "/main/" + pinned.path
      ? pinned
      : null;
  }

  async function available(url, entry, probe) {
    if (entry._source !== source) return probe(url);
    return !!(await lookup(entry.id, entry.version, url));
  }

  async function read(url, metadata) {
    if (metadata.source !== source) {
      const response = await fetchRaw(url);
      if (!response.ok) throw Error("Error downloading file from server.");
      return response.text();
    }
    const asset = await lookup(metadata.id, metadata.version, url);
    if (!asset)
      throw Error(
        "No verified release for this version. Refresh the catalog and try again later.",
      );
    let bytes;
    if (asset.release)
      try {
        const response = await request(asset.release, {
          signal: AbortSignal.timeout(20000),
        });
        if (!response.ok) throw Error("Release unavailable");
        bytes = Buffer.from(await response.arrayBuffer());
      } catch {
        /* Retry through RAW with the very same checksum. */
      }
    if (!bytes) {
      const response = await fetchRaw(url);
      if (!response.ok) throw Error("Script unavailable");
      bytes = Buffer.from(await response.arrayBuffer());
    }
    if (createHash("sha256").update(bytes).digest("hex") !== asset.sha256)
      throw Error("Script checksum mismatch. Download stopped.");
    return bytes.toString("utf8");
  }
  return { refresh, statistics, read, available };
}

// Use same-directory renames so neither a partial download nor a failed backup
// can replace the original script. Never follow an existing backup symlink.
async function writeCommunityScript(target, code) {
  const temp = target + "." + randomUUID() + ".tmp";
  const backup = temp + ".bak";
  try {
    await fs.writeFile(temp, code, { flag: "wx" });
    const existing = await fs.lstat(target).catch((error) => {
      if (error.code !== "ENOENT") throw error;
    });
    if (existing) {
      if (!existing.isFile()) throw Error("Expected a regular script file");
      await fs.copyFile(target, backup, fs.constants.COPYFILE_EXCL);
      await fs.rename(backup, target + ".bak");
    }
    await fs.rename(temp, target);
  } finally {
    await Promise.all(
      [temp, backup].map((file) => fs.rm(file, { force: true })),
    );
  }
}

module.exports = { createDistribution, parseIndex, writeCommunityScript };
