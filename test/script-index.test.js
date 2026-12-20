const test = require("node:test");
const assert = require("node:assert/strict");
const fs = require("node:fs/promises");
const os = require("node:os");
const path = require("node:path");
const { createScriptIndex } = require("../script-index");

test("reuse unchanged metadata, refresh edits and preserve input order across batches", async (t) => {
  const dir = await fs.mkdtemp(path.join(os.tmpdir(), "asm-index-"));
  t.after(() => fs.rm(dir, { recursive: true, force: true }));
  const files = Array.from({ length: 25 }, (_, i) => i + ".js");
  await Promise.all(
    files.map((file) => fs.writeFile(path.join(dir, file), file)),
  );
  let reads = 0;
  const scan = createScriptIndex((code, name) => {
    reads++;
    return { name, description: code };
  });
  const first = await scan(dir, files);
  assert.deepEqual(
    first.map((item) => item.file),
    files,
  );
  assert.deepEqual(await scan(dir, files), first);
  assert.equal(reads, files.length);
  await fs.writeFile(path.join(dir, files[7]), "updated");
  assert.equal((await scan(dir, files))[7].description, "updated");
  assert.equal(reads, files.length + 1);
  assert.equal((await scan(dir, [files[7]], true))[0].folder, dir);
  await fs.unlink(path.join(dir, files[7]));
  await assert.rejects(scan(dir, [files[7]]), { code: "ENOENT" });
});
