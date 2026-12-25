import { localInput } from "./project.mjs";

export async function instrument(wasm, paths) {
  if (wasm.length > 96 * 1024 * 1024)
    throw Error("Debug module exceeds 96 MiB.");
  const {
    instance: { exports: e },
  } = await WebAssembly.instantiate(
    await localInput("sdk/debug-tools.wasm"),
    {},
  );
  const names = new TextEncoder().encode(JSON.stringify(paths));
  const n = names.length + wasm.length;
  const base = e.allocate(n);
  const input = new Uint8Array(e.memory.buffer, base, n);
  input.set(names);
  input.set(wasm, names.length);
  const pair = e.probe(base, n, names.length);
  const data = new Uint8Array(
    e.memory.buffer,
    Number(pair & 0xffffffffn),
    Number(pair >> 32n),
  );
  const start = new DataView(data.buffer, data.byteOffset).getUint32(0, true);
  const json = new TextDecoder().decode(data.subarray(4, start || data.length));
  if (!start) throw Error(json);
  return { index: JSON.parse(json), code: data.slice(start) };
}

function read(mem, ptr, size) {
  const p = Number(ptr);
  if (!Number.isSafeInteger(p) || p < 0 || p + size > mem.byteLength)
    throw Error("invalid address");
  switch (size) {
    case 1:
      return BigInt(mem.getUint8(p));
    case 2:
      return BigInt(mem.getUint16(p, true));
    case 4:
      return BigInt(mem.getUint32(p, true));
    case 8:
      return mem.getBigUint64(p, true);
    default:
      throw Error("unsupported width");
  }
}
function location(ops, regs, mem, base) {
  let bits,
    direct = false;
  for (const [op, arg] of ops) {
    switch (op) {
      case "local":
        bits = regs.get(arg);
        break;
      case "frame":
        bits = base + BigInt(arg);
        break;
      case "add":
        bits += BigInt(arg);
        break;
      case "value":
        bits = BigInt(arg);
        break;
      case "direct":
        direct = true;
        break;
      case "deref":
        bits = read(mem, bits, arg || 4);
        break;
      default:
        throw Error("unknown expression");
    }
  }
  if (bits == null) throw Error("missing location");
  return { bits, direct };
}
// Follow the compiler's actual layout, including offsets inside RawVec.
// Never assume the standard library kept String's data pointer in word zero.
function rustString(mem, ty, bits) {
  const field = (path) => {
    let ptr = bits,
      node = ty;
    for (const name of path.split(".")) {
      const found = node.members?.find(([key]) => name === key);
      if (!found) throw Error("unknown layout");
      ptr += BigInt(found[1]);
      node = found[2];
    }
    if (node.size !== 4) throw Error("invalid width");
    return Number(read(mem, ptr, node.size));
  };
  const owned = ty.name === "String";
  const size = field(owned ? "vec.len" : "length");
  const start = field(owned ? "vec.buf.inner.ptr.pointer.pointer" : "data_ptr");
  return quoted(mem, start, size);
}
// The pinned wasm32 libc++ uses the alternate 12-byte basic_string ABI.
// For a short string the final byte stores the size. For a long string its
// top bit is set and the first two words hold the data pointer and length.
function cppString(mem, ty, bits) {
  const [field, offset, rep] = ty.members[0];
  if (
    ty.size !== 12 ||
    field !== "__rep_" ||
    offset !== 0 ||
    rep.name !== "__rep" ||
    rep.size !== 12
  )
    throw Error("unknown libc++ layout");
  const tag = Number(read(mem, bits + 11n, 1));
  const long = !!(tag & 128);
  const size = long ? Number(read(mem, bits + 4n, 4)) : tag;
  const start = long ? Number(read(mem, bits, 4)) : Number(bits);
  if ((!long && size > 10) || read(mem, start + size, 1) !== 0n)
    throw Error("invalid libc++ string");
  return quoted(mem, start, size);
}
function quoted(mem, start, size) {
  if (start + size > mem.byteLength || !start) throw Error("invalid string");
  const prefix = new Uint8Array(
    mem.buffer,
    mem.byteOffset + start,
    Math.min(256, size),
  );
  const truncated = prefix.length < size;
  const text = new TextDecoder("utf-8", { fatal: true }).decode(prefix, {
    stream: truncated,
  });
  return JSON.stringify(text) + (truncated ? "… (" + size + " bytes)" : "");
}
function describe(mem, ty, { bits, direct }) {
  const { kind, size } = ty;
  if (kind === "struct" && !direct && ty.members?.length) {
    if (ty.name === "string" || ty.name.startsWith("basic_string<char,")) {
      try {
        return cppString(mem, ty, bits);
      } catch {}
    }
    if (ty.name === "String" || ty.name === "&str") {
      try {
        return rustString(mem, ty, bits);
      } catch {}
    }
    return (
      "{ " +
      ty.members
        .map(([name, pos, member]) => {
          try {
            return (
              name +
              ": " +
              describe(mem, member, { bits: bits + BigInt(pos), direct: false })
            );
          } catch {
            return name + ": ?";
          }
        })
        .join(", ") +
      " }"
    );
  }
  if (kind === "unknown" || kind === "struct" || ![1, 2, 4, 8].includes(size))
    throw Error("unavailable");
  const raw = direct ? BigInt.asUintN(size * 8, bits) : read(mem, bits, size);
  if (kind === "pointer") return "0x" + raw.toString(16).padStart(8, "0");
  if (kind === "bool")
    return raw === 0n ? "false" : raw === 1n ? "true" : "unavailable";
  if (kind === "float") {
    const v = new DataView(new ArrayBuffer(8));
    v.setBigUint64(0, raw, true);
    return String(size === 4 ? v.getFloat32(0, true) : v.getFloat64(0, true));
  }
  return String(kind === "int" ? BigInt.asIntN(size * 8, raw) : raw);
}
function values(fn, site, regs, mem) {
  let base;
  try {
    base = location(fn.base, regs, mem).bits;
  } catch {}
  const out = new Map();
  for (const v of fn.locals) {
    if (site.pc < v.start || site.pc >= v.end) continue;
    if (!v.param && v.decl && site.line < v.decl) continue;
    let value = "unavailable";
    try {
      value = describe(mem, v.ty, location(v.location, regs, mem, base));
    } catch {}
    out.set(v.name, {
      name: v.name,
      type: v.ty.name || v.ty.kind,
      value: value.slice(0, 420),
      parameter: v.param,
    });
    if (out.size >= 64) break;
  }
  return [...out.values()];
}
export function observe(index, onSite) {
  const stack = [];
  let count = 0,
    previous;
  return (id, reg, bits, mem) => {
    if (reg === -1) {
      if (stack.length >= 512) throw Error("Debug stack limit reached.");
      stack.push({ fn: id, regs: new Map(), lines: new Set() });
      return;
    }
    const frame = stack.at(-1);
    if (reg === -2) {
      stack.pop();
      previous = undefined;
      return;
    }
    if (!frame) return;
    if (reg >= 0) {
      frame.regs.set(reg, bits);
      return;
    }
    if (reg !== -3) return;
    const site = index.sites[id];
    if (!site || frame.fn !== site.function) throw Error("Invalid debug site.");
    const fn = index.functions[frame.fn];
    // Coalesce a run of statement fragments. A backwards branch to the
    // same line still counts as a new visit.
    if (
      previous?.frame === frame &&
      previous.pc < site.pc &&
      previous.line === site.line &&
      previous.path === site.path
    ) {
      previous.pc = site.pc;
      return;
    }
    if (++count > 250000)
      throw Error("Debug execution exceeded 250,000 source stops.");
    previous = { frame, ...site };
    // Clang may attribute two instructions to the start of a call,
    // with an argument on the next line between them. Preserve all
    // sites for stepping but only break on the first forward visit.
    // Each loop backedge and recursive invocation starts fresh.
    if (frame.point && site.pc <= frame.point.pc) frame.lines.clear();
    const key = site.path + ":" + site.line;
    const revisit = frame.lines.has(key);
    frame.lines.add(key);
    frame.point = {
      name: fn.name || "(anonymous)",
      path: site.path,
      line: site.line,
      column: site.column,
      pc: site.pc,
      locals: values(fn, site, frame.regs, mem),
    };
    return onSite({
      count,
      entersLine: !revisit,
      point: frame.point,
      depth: stack.length,
      frames: () =>
        stack
          .slice(-48)
          .reverse()
          .map((x) => x.point)
          .filter(Boolean),
    });
  };
}
