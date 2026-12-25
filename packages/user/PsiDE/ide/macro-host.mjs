// Psiserve's wasm32-wasip1 compiler interprets procedural macros inside rustc.
// This module implements the separate psiserve_process v1 import used by their
// std::process::Command. Only read-only workspace discovery and isolated nested
// instances of the selected compiler exist. There is no OS subprocess fallback.
import { ExitError } from "./sdk/rust/wasi.mjs";
import { normalize, dirname } from "./sdk/rust/fs.mjs";

const PIPE = 0xffffffff,
  NULL = PIPE - 1;
const ACCESS = 2,
  BADF = 8,
  FAULT = 21,
  INVALID = 28,
  NOENT = 44,
  NOSYS = 52;
const LIMIT = 4 * 1024 * 1024;
const decode = new TextDecoder("utf8", { fatal: true });
const encode = new TextEncoder();

function parse(bytes) {
  const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
  let at = 0;
  function word() {
    const n = view.getUint32(at, true);
    at += 4;
    return n;
  }
  function string() {
    const n = word();
    if (at + n > bytes.length) throw Error("Truncated process request");
    const val = decode.decode(bytes.subarray(at, at + n));
    at += n;
    if (val.includes("\0")) throw Error("Invalid process string");
    return val;
  }
  function list() {
    const length = word();
    if (length > 65536) throw Error("Too many process strings");
    return Array.from({ length }, string);
  }
  if (word() !== 1) throw Error("Unknown process request");
  const args = list(),
    env = list(),
    cwd = string();
  const streams = [word(), word(), word()];
  if (
    !args.length ||
    env.some((s) => s.indexOf("=") < 1) ||
    at !== bytes.length
  )
    throw Error("Malformed process request");
  return { args, env, cwd, streams };
}

const join = (base, path) =>
  normalize(path.startsWith("/") ? path : base + "/" + path);
function locate(fs, manifest, workspace) {
  if (!manifest.endsWith("/Cargo.toml") || !fs.readFile(manifest)) return;
  if (workspace && fs.readFile(workspace)) return workspace;
  for (let d = dirname(manifest); ; d = dirname(d)) {
    const candidate = join(d, "Cargo.toml");
    const bytes = fs.readFile(candidate);
    if (bytes && /^\s*\[workspace\]/m.test(decode.decode(bytes)))
      return candidate;
    if (d === "/") return manifest;
  }
}

function rustc(ctx, task) {
  const { compiler, fs, preopens } = ctx;
  const { args, cwd, input } = task;
  const env = task.env.filter(
    (s) => !/^(PSISERVE_WASM_CWD|PWD|RUST_SYSROOT|TMPDIR)=/.test(s),
  );
  env.push(
    "PWD=" + cwd,
    "PSISERVE_WASM_CWD=" + cwd,
    "RUST_SYSROOT=/sysroot",
    "TMPDIR=/tmp",
  );
  const child = new ctx.Wasi({
    fs,
    env,
    preopens,
    args: [
      "rustc",
      "--sysroot",
      "/sysroot",
      "-Zwasm-proc-macros",
      "-Clink-arg=--import-undefined",
      ...args.slice(1),
    ],
    stdout: (s) => task.emit(1, s),
    stderr: (s) => task.emit(2, s),
  });
  const imports = child.imports();
  // Child stdin is an already buffered pipe. Preserve partial reads.
  const api = imports.wasi_snapshot_preview1;
  // Probe code may itself consult compiler time or seed a Rust hash table.
  // Keep this deterministic stream local to this compiler invocation.
  let ticks = 0n,
    seed = 0x3a81b932;
  api.clock_time_get = (_id, _precision, ptr) => {
    child._writeU64(ptr, 946684800000000000n + ++ticks * 1000000n);
    return 0;
  };
  api.random_get = (ptr, length) => {
    const data = new Uint8Array(child.memory.buffer, ptr, length);
    for (let i = 0; i < data.length; i++) {
      seed = (Math.imul(1664525, seed) + 1013904223) >>> 0;
      data[i] = seed >>> 24;
    }
    return 0;
  };
  const read = api.fd_read;
  let position = 0;
  api.fd_read = (fd, iovs, n, count) => {
    if (fd !== 0) return read(fd, iovs, n, count);
    const result = child._readIntoIovs(input, position, iovs, n, count);
    if (!result) position += child._dv().getUint32(count, true);
    return result;
  };
  attachMacroHost(imports, child, { ...ctx, env, depth: ctx.depth + 1 });
  ctx.configure?.(imports, child);
  const instance = new WebAssembly.Instance(compiler, imports);
  child.bind(instance);
  try {
    instance.exports._start();
    return 0;
  } catch (e) {
    if (e instanceof ExitError) return e.code;
    // The compiler aborts after emitting a fatal diagnostic on WASIp1.
    if (!task.output[2]) task.emit(2, e.message + "\n");
    return 1;
  } finally {
    child._flush();
  }
}

// Child work runs synchronously on wait, poll or the first read. The WASI
// driver writes compiler probe source to stdin before reading the response.
export function attachMacroHost(imports, wasi, options = {}) {
  const api = imports.wasi_snapshot_preview1;
  api.fd_fdstat_set_rights ??= () => NOSYS;
  const ctx = {
    Wasi: wasi.constructor,
    fs: wasi.fs,
    env: wasi.env,
    preopens: ["/"],
    depth: 0,
    ...options,
  };
  const { fs, workspace } = ctx;
  const value = (key) =>
    ctx.env.find((s) => s.startsWith(key + "="))?.slice(key.length + 1);
  const base = value("PSISERVE_WASM_CWD") || value("PWD") || "/";
  const children = new Map(),
    pipes = new Map();
  let serial = 0;
  const valid = (ptr, n) =>
    n >= 0 && (ptr >>> 0) + n <= wasi.memory.buffer.byteLength;
  function finish(task) {
    if (task.code != null) return;
    if (task.manifest) {
      task.emit(1, task.manifest + "\n");
      task.code = 0;
    } else {
      try {
        task.code = rustc(ctx, task);
      } catch (e) {
        task.emit(2, e.message + "\n");
        task.code = 1;
      }
    }
    task.input = null;
  }
  function spawn(ptr, size, result) {
    if (size >>> 0 > LIMIT || serial >= 128) return INVALID;
    if (!valid(ptr, size) || !valid(result, 16)) return FAULT;
    let task;
    try {
      task = parse(new Uint8Array(wasi.memory.buffer, ptr >>> 0, size));
    } catch {
      return INVALID;
    }
    const { args, streams } = task;
    task.cwd = join(base, task.cwd || ".");
    if (fs.get(task.cwd)?.kind !== "dir") return NOENT;
    if (args[0] === "cargo" || args[0] === value("CARGO")) {
      if (
        args.length !== 5 ||
        args[1] !== "locate-project" ||
        args[2] !== "--workspace" ||
        args[3] !== "--message-format=plain" ||
        !args[4].startsWith("--manifest-path=")
      )
        return ACCESS;
      task.manifest = locate(fs, join(task.cwd, args[4].slice(16)), workspace);
      if (!task.manifest) return NOENT;
    } else {
      if (args[0] !== "rustc" && args[0] !== value("RUSTC")) return NOENT;
      if (!ctx.compiler || ctx.depth >= 1) return ACCESS;
      if (
        args.includes("--run-wasm") ||
        args.includes("--cargo-locate-project")
      )
        return ACCESS;
    }
    if (
      streams.some(
        (fd, i) => fd < NULL && (i === 0 ? fd !== 0 : fd !== 1 && fd !== 2),
      )
    )
      return BADF;
    task.input = new Uint8Array();
    task.output = ["", "", ""];
    task.emit = (i, s) => {
      const fd = streams[i];
      if (fd === PIPE) {
        if (task.output[i].length + s.length > LIMIT)
          throw Error("Compiler probe output limit");
        task.output[i] += s;
      } else if (fd === 1) wasi._stdoutCb(s);
      else if (fd === 2) wasi._stderrCb(s);
    };
    const id = ++serial;
    children.set(id, task);
    wasi._writeU32(result, id);
    streams.forEach((stream, index) => {
      let fd = PIPE;
      if (stream === PIPE) {
        fd = wasi._allocFd();
        wasi.fds.set(fd, { kind: "pipe" });
        if (index === 0) task.stdin = fd;
        pipes.set(fd, { task, index, position: 0 });
      }
      wasi._writeU32(result + 4 + index * 4, fd);
    });
    return 0;
  }
  const { fd_close, fd_read, fd_write } = api;
  api.fd_close = (fd) => {
    pipes.delete(fd);
    return fd_close(fd);
  };
  api.fd_write = (fd, vec, count, out) => {
    const p = pipes.get(fd);
    if (!p) return fd_write(fd, vec, count, out);
    if (p.index || p.task.code != null) return BADF;
    if (!valid(vec, count * 8) || !valid(out, 4) || count < 0 || count > 65536)
      return FAULT;
    const spans = wasi._readIovs(vec, count);
    const size = spans.reduce((n, s) => n + s.len, 0);
    if (size + p.task.input.length > LIMIT) return INVALID;
    const bytes = new Uint8Array(p.task.input.length + size);
    bytes.set(p.task.input);
    let at = p.task.input.length;
    for (const { buf, len } of spans) {
      if (!valid(buf, len)) return FAULT;
      bytes.set(wasi._bytes().subarray(buf, buf + len), at);
      at += len;
    }
    p.task.input = bytes;
    wasi._writeU32(out, size);
    return 0;
  };
  api.fd_read = (fd, vec, count, out) => {
    const p = pipes.get(fd);
    if (!p) return fd_read(fd, vec, count, out);
    if (!p.index) return BADF;
    if (!valid(vec, count * 8) || !valid(out, 4) || count < 0 || count > 65536)
      return FAULT;
    if (wasi._readIovs(vec, count).some(({ buf, len }) => !valid(buf, len)))
      return FAULT;
    finish(p.task);
    p.bytes ??= encode.encode(p.task.output[p.index]);
    const rc = wasi._readIntoIovs(p.bytes, p.position, vec, count, out);
    if (!rc) p.position += wasi._dv().getUint32(out, true);
    return rc;
  };
  imports.psiserve_process = {
    spawn,
    wait(id, nohang, out) {
      const task = children.get(id);
      if (!task) return INVALID;
      if (!valid(out, 8)) return FAULT;
      if (!nohang || !pipes.has(task.stdin)) finish(task);
      wasi._writeU32(out, Number(task.code != null));
      wasi._writeU32(out + 4, task.code ?? 0);
      if (task.code != null) children.delete(id);
      return 0;
    },
    kill(id) {
      const task = children.get(id);
      if (!task) return INVALID;
      task.code ??= 137;
      return 0;
    },
    poll(stdout, stderr, out) {
      if (!valid(out, 4)) return FAULT;
      let mask = 0;
      for (const [i, fd] of [stdout, stderr].entries()) {
        if (fd >>> 0 === PIPE) continue;
        const p = pipes.get(fd);
        if (!p?.index) return BADF;
        finish(p.task);
        mask |= 1 << i;
      }
      if (!mask) return INVALID;
      wasi._writeU32(out, mask);
      return 0;
    },
  };
}
