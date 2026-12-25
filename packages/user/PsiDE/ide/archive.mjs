// A release ZIP is only a container. Read exact names, never extract files
// to disk or collapse duplicate entries. Limit size *before* decompression.
import { safePath } from "./files.mjs";
const max = 64 * 1024 * 1024;
const nameDecoder = new TextDecoder("utf-8", { fatal: true, ignoreBOM: true });
const check = (v, msg = "Invalid or unsupported release ZIP.") => {
  if (!v) throw Error(msg);
};
const table = Uint32Array.from({ length: 256 }, (_, b) => {
  for (let i = 0; i < 8; i++) b = (b >>> 1) ^ (b & 1 ? 0xedb88320 : 0);
  return b;
});
function checksum(data) {
  let crc = -1;
  for (const b of data) crc = (crc >>> 8) ^ table[(crc ^ b) & 255];
  return (crc ^ -1) >>> 0;
}
async function inflate(data, size) {
  const stream = new Blob([data])
    .stream()
    .pipeThrough(new DecompressionStream("deflate-raw"));
  const reader = stream.getReader(),
    out = new Uint8Array(size);
  let next = 0;
  for (;;) {
    const { value, done } = await reader.read();
    if (done) break;
    if (next + value.length > size) {
      await reader.cancel();
      throw Error("Invalid uncompressed length.");
    }
    out.set(value, next);
    next += value.length;
  }
  check(next === size);
  return out;
}
export async function unpack(bytes) {
  check(
    bytes instanceof Uint8Array && bytes.length >= 22 && bytes.length <= max,
    "Choose a release ZIP up to 64 MiB.",
  );
  const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.length);
  const u = (p) => view.getUint32(p, true),
    s = (p) => view.getUint16(p, true);
  let end = bytes.length - 22;
  while (
    end >= Math.max(0, bytes.length - 65557) &&
    (u(end) !== 0x06054b50 || end + 22 + s(end + 20) !== bytes.length)
  )
    end--;
  check(
    end >= 0 &&
      u(end) === 0x06054b50 &&
      u(end + 4) === 0 &&
      s(end + 8) === s(end + 10),
  );
  const n = s(end + 10),
    start = u(end + 16);
  check(n > 0 && n <= 4096 && start + u(end + 12) === end);
  const entries = [],
    names = new Set();
  let pos = start,
    total = 0;
  function extras(from, count) {
    for (let i = from; i < from + count; ) {
      check(
        i + 4 <= from + count && s(i) !== 1 && s(i) !== 0x7075,
        "Unsupported ZIP name or ZIP64 record.",
      );
      i += 4 + s(i + 2);
      check(i <= from + count);
    }
  }
  for (let i = 0; i < n; i++) {
    check(pos + 46 <= end && u(pos) === 0x02014b50);
    const flag = s(pos + 8),
      method = s(pos + 10),
      crc = u(pos + 16),
      len = u(pos + 20),
      size = u(pos + 24);
    const count = s(pos + 28),
      extra = s(pos + 30),
      comment = s(pos + 32),
      at = u(pos + 42);
    check(
      (flag & ~0x806) === 0 &&
        (method === 0 || method === 8) &&
        s(pos + 34) === 0,
      "Use an unencrypted ZIP with stored or deflated files.",
    );
    check(
      pos + 46 + count + extra + comment <= end && count > 0 && count <= 2048,
    );
    const name = nameDecoder.decode(bytes.subarray(pos + 46, pos + 46 + count));
    const dir = name.endsWith("/");
    safePath(dir ? name.slice(0, -1) : name);
    check(!names.has(name), "Duplicate release path " + name);
    names.add(name);
    const mode = u(pos + 38) >>> 28;
    check(mode === 0 || mode === (dir ? 4 : 8), "Special file in archive.");
    check(
      at + 30 <= start &&
        u(at) === 0x04034b50 &&
        s(at + 6) === flag &&
        s(at + 8) === method &&
        u(at + 14) === crc &&
        u(at + 18) === len &&
        u(at + 22) === size,
    );
    const localCount = s(at + 26),
      localExtra = s(at + 28),
      begin = at + 30 + localCount + localExtra;
    check(
      begin + len <= start &&
        count === localCount &&
        nameDecoder.decode(bytes.subarray(at + 30, at + 30 + count)) === name,
    );
    extras(at + 30 + count, localExtra);
    extras(pos + 46 + count, extra);
    total += size;
    check(total <= max && (!dir || !size), "Too much data in release.");
    entries.push({ at, begin, len, method, crc, size, name, dir });
    pos += 46 + count + extra + comment;
  }
  check(pos === end);
  const files = new Map();
  let prev = 0;
  for (const { at, begin, len, method, crc, size, name, dir } of entries.sort(
    (a, b) => a.at - b.at,
  )) {
    check(at === prev, "Unlisted or overlapping ZIP data.");
    prev = begin + len;
    const raw = bytes.subarray(begin, prev);
    const data = method === 0 ? raw : await inflate(raw, size);
    check(
      data.length === size && checksum(data) === crc,
      "ZIP checksum mismatch at " + name,
    );
    if (!dir) files.set(name, data);
  }
  check(prev === start && files.size > 0);
  return files;
}
