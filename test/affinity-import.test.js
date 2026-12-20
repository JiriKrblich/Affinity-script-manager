const test = require("node:test");
const assert = require("node:assert/strict");
const { zstdCompressSync, crc32 } = require("node:zlib");
const { parseAffinity } = require("../affinity-import");

const raw = (text) => Buffer.from(text, "latin1");
const uint = (n) => {
  const b = Buffer.alloc(4);
  b.writeUInt32LE(n);
  return b;
};
const field = (tag, value) =>
  Buffer.concat([
    raw("+" + tag),
    uint(Buffer.byteLength(value)),
    Buffer.from(value),
  ]);

// Synthetic records, with no user files or bundled example code.
function archive(entries, collection, module = false) {
  const parts = [
    raw("\0\xffKS\x02\0" + (collection ? "VurB" : "prcS")),
    Buffer.alloc(6),
  ];
  if (collection) parts.push(field("NCPB", "Ukázky"));
  parts.push(raw(collection ? "\xb1VurB" : "1prcS"), uint(entries.length));
  entries.forEach(({ name, description, code }, i) => {
    if (collection) parts.push(raw("\x01"), uint(i));
    else parts.push(raw("\0"));
    parts.push(
      raw(i ? "\x01tpcS" : "\0tpcS\x03\0\0\x02"),
      field("gfnC", JSON.stringify({ asModule: module, code })),
      field("ngnE", "com.canva.affinity.scriptengine.playground"),
      field("cseD", description),
      field("ltit", name),
      raw("\x04mreP"),
      Buffer.alloc(8),
      raw(")rTnU\0\x17diuU"),
      Buffer.alloc(17),
    );
  });
  if (collection) {
    const index = Buffer.concat(
      entries.flatMap(({ name }) => [
        uint(Buffer.byteLength(name)),
        Buffer.from(name),
      ]),
    );
    parts.push(
      raw("\xabNurB"),
      uint(index.length),
      uint(entries.length),
      index,
    );
  }
  const data = Buffer.concat([...parts, raw("\0")]);
  const frame = zstdCompressSync(data);
  const header = Buffer.alloc(76);
  header.writeUInt32LE(0x414bff00);
  header.writeUInt32LE(12, 4);
  header.write(collection ? "rArB#Inf" : "prcS#Inf", 8);
  header.writeUInt32LE(80 + frame.length, 16);
  header.write("#Fil", 72);
  const filename = collection ? "Scripts.dat" : "Script.dat";
  const table = Buffer.alloc(103 + filename.length);
  table.write("#FT4");
  table.writeUInt32LE(72, 64);
  table.writeUInt32LE(data.length, 72);
  table.writeUInt32LE(frame.length, 80);
  table.writeUInt32LE(crc32(data), 88);
  table.writeUInt16LE(filename.length, 101);
  table.write(filename, 103);
  return Buffer.concat([header, frame, uint(0xffffffff), table]);
}

const single = {
  name: "Příliš žlutý",
  description: "文字",
  code: 'throw Error("+ltit +gfnC");',
};
const other = { name: "Hello", description: "", code: "// 🍎\ntrue;" };
test("read UTF-8 fields as data, never evaluate the source", async () => {
  assert.deepEqual(await parseAffinity(archive([single], false), false), {
    category: "",
    scripts: [single],
  });
});
test("preserve category, titles and ordering of multiple script records", async () => {
  const scripts = [single, other];
  assert.deepEqual(await parseAffinity(archive(scripts, true), true), {
    category: "Ukázky",
    scripts,
  });
});
test("reject truncated, wrong-type, corrupt, excessive and module archives", async () => {
  const good = archive([single], false);
  await assert.rejects(parseAffinity(good.subarray(0, -1), false));
  await assert.rejects(parseAffinity(good, true));
  await assert.rejects(parseAffinity(archive([single], false, true), false));
  for (const byte of [
    0,
    16,
    76,
    good.readUInt32LE(16) + 88,
    good.readUInt32LE(16) + 75,
  ]) {
    const damaged = Buffer.from(good);
    damaged[byte] ^= 0xff;
    await assert.rejects(parseAffinity(damaged, false));
  }
});
