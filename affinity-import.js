// Read-only decoder for Affinity 3 script exports. Imported JavaScript is data.
const { promisify } = require("node:util");
const { crc32, zstdDecompress } = require("node:zlib");
const decompress = promisify(zstdDecompress);
const MAX_ARCHIVE = 16 * 1024 * 1024;
const MAX_PAYLOAD = 32 * 1024 * 1024;
const utf8 = new TextDecoder("utf-8", { fatal: true });

function check(ok) {
  if (!ok) throw new Error("Invalid or unsupported Affinity script archive");
}

// Affinity stores a single Zstandard frame indexed by the trailing #FT4 table.
async function unpack(input, collection) {
  check(input instanceof Uint8Array && input.byteLength <= MAX_ARCHIVE);
  const bytes = Buffer.from(input.buffer, input.byteOffset, input.byteLength);
  check(bytes.length >= 76 && bytes.readUInt32LE(0) === 0x414bff00);
  check(bytes.readUInt32LE(4) === 12);
  check(
    bytes.toString("latin1", 8, 16) === (collection ? "rArB#Inf" : "prcS#Inf"),
  );
  const offset = Number(bytes.readBigUInt64LE(16));
  check(offset >= 80 && offset + 103 <= bytes.length);
  const table = bytes.subarray(offset);
  check(table.toString("latin1", 0, 4) === "#FT4");
  const file = collection ? "Scripts.dat" : "Script.dat";
  check(
    table.readUInt16LE(101) === file.length &&
      table.toString("latin1", 103) === file,
  );
  const start = Number(table.readBigUInt64LE(64));
  const size = Number(table.readBigUInt64LE(72));
  const packed = Number(table.readBigUInt64LE(80));
  check(
    start >= 72 &&
      start + 8 + packed === offset &&
      bytes.readUInt32LE(offset - 4) === 0xffffffff,
  );
  check(bytes.toString("latin1", start, start + 4) === "#Fil");
  check(size > 0 && size <= MAX_PAYLOAD);
  const data = await decompress(bytes.subarray(start + 4, offset - 4), {
    maxOutputLength: size,
  });
  check(data.length === size && crc32(data) === table.readUInt32LE(88));
  return data;
}

async function parseAffinity(input, collection) {
  const data = await unpack(input, collection);
  let pos = 0;
  function take(length) {
    check(length <= data.length - pos);
    const value = data.subarray(pos, pos + length);
    pos += length;
    return value;
  }
  function expect(tag) {
    check(take(tag.length).toString("latin1") === tag);
  }
  function number() {
    return take(4).readUInt32LE();
  }
  function field(tag) {
    expect("+" + tag);
    return utf8.decode(take(number()));
  }

  expect("\x00\xffKS\x02\x00");
  expect(collection ? "VurB" : "prcS");
  take(6);
  const category = collection ? field("NCPB") : "";
  expect(collection ? "\xb1VurB" : "1prcS");
  const count = number();
  check(count > 0 && count <= 1000 && (collection || count === 1));
  const scripts = [];
  for (let i = 0; i < count; i++) {
    // The first object defines the script type. Later records reference it.
    if (collection) {
      expect("\x01");
      check(number() === i);
    } else {
      expect("\x00");
    }
    expect(i ? "\x01" : "\x00");
    expect("tpcS");
    if (!i) expect("\x03\x00\x00\x02");
    const config = JSON.parse(field("gfnC"));
    check(
      config?.asModule === false &&
        typeof config.code === "string" &&
        config.code.trim(),
    );
    check(field("ngnE") === "com.canva.affinity.scriptengine.playground");
    const description = field("cseD");
    const name = field("ltit").trim();
    check(name && !name.includes("\0"));
    expect("\x04mreP");
    take(8); // Native permissions and trust are never granted by this importer.
    expect(")rTnU");
    take(1);
    expect("\x17diuU");
    take(16);
    expect("\x00");
    scripts.push({ name, description, code: config.code });
  }
  if (collection) {
    expect("\xabNurB");
    const size = number();
    check(number() === count);
    take(size); // Serialized category index.
  }
  expect("\x00");
  check(pos === data.length);
  return { category, scripts };
}

module.exports = { parseAffinity, MAX_ARCHIVE };
