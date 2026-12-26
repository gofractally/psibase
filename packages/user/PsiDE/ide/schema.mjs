#!/usr/bin/env node
// PsiDE prototype. Finalize the core Wasm module AFTER linking and optimization.
// The section "psibase.schemas" contains version:u8, count:u8, followed by
// ascending (kind:u8, byteLength:canonical varuint32, bytes) records. The
// kind's ID is its 1-based index below. Never renumber it. Preserve the
// generator's exact bytes, including the service schema digest input.
export const schemaSection = "psibase.schemas";
export const schemaNames = Object.freeze([
  "service.schema.json",
  "ui-events.json",
  "node.bin",
  "node.graphql",
  "rpc.bin",
  "schema.bin", // LiveQuery
  "schema.graphql",
]);
const VERSION = 1;
const MAX = 16 * 1024 * 1024; // combined schema payload
const utf8 = new TextDecoder("utf-8", { fatal: true, ignoreBOM: true });
const sectionName = new TextEncoder().encode(schemaSection);
const header = Uint8Array.of(0, 97, 115, 109, 1, 0, 0, 0);
const sectionOrder = [1, 2, 3, 4, 5, 13, 6, 7, 8, 9, 12, 10, 11];

function check(ok, reason) {
  if (!ok) throw new Error(reason);
}

function equal(a, b) {
  return a.length === b.length && a.every((v, i) => v === b[i]);
}

function concat(parts) {
  const bytes = new Uint8Array(parts.reduce((n, p) => n + p.length, 0));
  let at = 0;
  for (const p of parts) {
    bytes.set(p, at);
    at += p.length;
  }
  return bytes;
}

function varuint(n) {
  const b = [];
  do {
    const low = n & 127;
    n >>>= 7;
    b.push(n ? low | 128 : low);
  } while (n);
  return Uint8Array.from(b);
}

function reader(bytes) {
  let at = 0;
  const take = (n) => {
    check(n <= bytes.length - at, "Truncated Wasm section or schema record");
    const start = at;
    at += n;
    return bytes.subarray(start, at);
  };
  const byte = () => take(1)[0];
  function uint(canonical = false) {
    let result = 0;
    for (let shift = 0; shift <= 28; shift += 7) {
      const b = byte();
      check(shift !== 28 || b < 16, "Invalid Wasm varuint32");
      result += (b & 127) * 2 ** shift;
      if (b < 128) {
        check(!canonical || !shift || b !== 0, "Noncanonical schema length");
        return result;
      }
    }
  }
  return { take, byte, uint, left: () => bytes.length - at };
}

// Inspect section envelopes without executing the guest, resolving imports,
// or requiring the local JS engine to support the target's opcode set. The
// target VM still validates all instructions and the service ABI separately.
function scan(wasm) {
  check(
    wasm instanceof Uint8Array && equal(wasm.subarray(0, 8), header),
    "Expected a core Wasm v1 module",
  );
  const input = reader(wasm.subarray(8));
  let order = -1,
    payload;
  while (input.left()) {
    const id = input.byte();
    const sizeAt = input.left();
    const length = input.uint();
    const section = input.take(length);
    if (id !== 0) {
      const next = sectionOrder.indexOf(id);
      check(next > order, "Invalid or repeated core section");
      order = next;
      continue;
    }
    const custom = reader(section);
    const name = custom.take(custom.uint());
    if (!equal(name, sectionName)) continue;
    check(!payload, "Duplicate psibase.schemas section");
    check(
      sizeAt - input.left() - length === varuint(length).length &&
        section.length - custom.left() - name.length === 1,
      "Noncanonical schema envelope",
    );
    check(custom.left() <= MAX, "Schema section too large");
    payload = custom.take(custom.left());
  }
  return payload;
}

function validate(name, bytes) {
  check(
    bytes instanceof Uint8Array && bytes.length > 0,
    "Empty or invalid " + name,
  );
  if (name.endsWith(".json")) {
    const object = JSON.parse(utf8.decode(bytes));
    check(
      object && typeof object === "object" && !Array.isArray(object),
      "Expected a JSON object in " + name,
    );
  } else if (name.endsWith(".graphql")) {
    check(utf8.decode(bytes).trim(), "Empty schema text in " + name);
  }
}

function encode(files) {
  check(
    files instanceof Map && files.size,
    "Supply at least one generated schema",
  );
  for (const key of files.keys())
    check(schemaNames.includes(key), "Unknown schema file " + String(key));
  const parts = [Uint8Array.of(VERSION, files.size)];
  let size = 2;
  for (const [index, name] of schemaNames.entries()) {
    if (!files.has(name)) continue;
    const bytes = files.get(name);
    check(bytes instanceof Uint8Array, "Expected bytes for " + name);
    const length = varuint(bytes.length);
    size += 1 + length.length + bytes.length;
    check(size <= MAX, "Schema section too large");
    validate(name, bytes);
    parts.push(Uint8Array.of(index + 1), length, bytes);
  }
  return concat(parts);
}

function decode(payload) {
  check(payload, "No embedded psibase.schemas section");
  const input = reader(payload);
  check(input.byte() === VERSION, "Unknown schema section version");
  const count = input.byte();
  check(count > 0 && count <= schemaNames.length, "Invalid schema count");
  const files = new Map();
  let previous = 0;
  for (let i = 0; i < count; i++) {
    const kind = input.byte();
    check(
      kind > previous && kind <= schemaNames.length,
      "Unknown, duplicate or unordered schema kind",
    );
    previous = kind;
    const name = schemaNames[kind - 1];
    const bytes = input.take(input.uint(true));
    validate(name, bytes);
    files.set(name, new Uint8Array(bytes));
  }
  check(!input.left(), "Trailing schema data");
  return files;
}

export function embedSchemas(wasm, files) {
  const existing = scan(wasm);
  const payload = encode(files);
  if (existing) {
    check(
      equal(existing, payload),
      "Conflicting embedded schemas. Rebuild from the original module.",
    );
    return new Uint8Array(wasm);
  }
  const body = concat([varuint(sectionName.length), sectionName, payload]);
  return concat([wasm, Uint8Array.of(0), varuint(body.length), body]);
}

export function extractSchemas(wasm) {
  return decode(scan(wasm));
}

export function verifySchemas(wasm, files) {
  const embedded = extractSchemas(wasm);
  check(
    equal(encode(embedded), encode(files)),
    "Schema files differ from the embedded schemas",
  );
  return true;
}

const usage = `Usage:
  node schema.mjs embed INPUT.wasm SCHEMA_DIR OUTPUT.wasm
  node schema.mjs extract INPUT.wasm NEW_DIR
  node schema.mjs verify INPUT.wasm SCHEMA_DIR
Accepted schema files: ${schemaNames.join(", ")}.
Embed after optimizing the Wasm. Outputs must be new paths.`;

export async function schemaCli(argv) {
  if (argv.length === 1 && argv[0] === "--help") return console.log(usage);
  const [op, file, dir, out] = argv;
  check(
    ["extract", "verify", "embed"].includes(op) &&
      argv.length === (op === "embed" ? 4 : 3),
    usage,
  );
  const { readFile, writeFile, readdir, mkdir, lstat } =
    await import("node:fs/promises");
  const { join } = await import("node:path");
  const wasm = await readFile(file);
  const create = (p, b) => writeFile(p, b, { flag: "wx" });
  let files = new Map();
  if (op === "extract") {
    files = extractSchemas(wasm);
    await mkdir(dir);
    for (const [name, bytes] of files) await create(join(dir, name), bytes);
  } else {
    let total = 0;
    for (const name of (await readdir(dir)).sort()) {
      check(schemaNames.includes(name), "Unknown schema file " + name);
      const path = join(dir, name);
      const stat = await lstat(path);
      check(stat.isFile(), "Expected a regular schema file " + name);
      total += stat.size;
      check(total <= MAX, "Schema section too large");
      files.set(name, await readFile(path));
    }
    if (op === "embed") await create(out, embedSchemas(wasm, files));
    else verifySchemas(wasm, files);
  }
  console.log(op + "  " + [...files.keys()].sort().join(", "));
}

if (
  typeof process !== "undefined" &&
  process.versions?.node &&
  process.argv?.[1]
) {
  const { pathToFileURL } = await import("node:url");
  if (import.meta.url === pathToFileURL(process.argv[1]).href) {
    schemaCli(process.argv.slice(2)).catch((e) => {
      console.error(e.message);
      process.exitCode = 1;
    });
  }
}
