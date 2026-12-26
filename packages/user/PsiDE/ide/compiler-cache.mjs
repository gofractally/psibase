// Local acceleration only. The caller supplies the *checked* SDK fingerprint.
// Verify never opens this module. A checksum detects damage, not a malicious
// writer with access to the developer's profile.
import { openCompilerStore } from "./compiler-store.mjs";

const encode = (x) => new TextEncoder().encode(JSON.stringify(x));
const digest = async (bytes) =>
  new Uint8Array(await crypto.subtle.digest("SHA-256", bytes));
const hex = async (bytes) =>
  Array.from(await digest(bytes), (b) => b.toString(16).padStart(2, "0")).join(
    "",
  );
const address = (id) =>
  Uint8Array.from(id.match(/../g), (s) => parseInt(s, 16));

// The parent and compiler worker must record the same observations. Sending
// a copy of a file to a worker is not itself a read by rustc.
function observeFiles(inputs, required = []) {
  const descriptors = new Map();
  for (const [path, file] of inputs) {
    if (file?.kind !== "file") return;
    const desc = Object.getOwnPropertyDescriptor(file, "data");
    if (!desc?.writable || !desc.configurable) return;
    descriptors.set(path, desc);
  }
  const reads = new Set(required), stats = new Set();
  for (const [path, desc] of descriptors) {
    const file = inputs.get(path);
    Object.defineProperty(file, "data", {
      configurable: true,
      get() {
        (file.statOnly ? stats : reads).add(path);
        return desc.value;
      },
      set(data) {
        desc.value = data;
      },
    });
  }
  return {
    snapshot(path) {
      return descriptors.get(path)?.value;
    },
    report(workerReads, workerStats) {
      for (const [paths, target] of [[workerReads, reads], [workerStats, stats]]) {
        if (!Array.isArray(paths) || paths.some(p => !descriptors.has(p)))
          throw Error("Invalid compiler worker dependency report");
        for (const path of paths) target.add(path);
      }
    },
    finish() {
      for (const [path, desc] of descriptors)
        Object.defineProperty(inputs.get(path), "data", desc);
      return {
        reads: [...reads].sort(),
        stats: [...stats].filter(path => !reads.has(path)).sort(),
      };
    },
  };
}

export function observeWorkerFiles(fs, paths) {
  const inputs = new Map();
  for (const path of paths) inputs.set(path, fs.entries.get(path));
  const observation = observeFiles(inputs);
  if (!observation) throw Error("Invalid compiler worker input");
  return observation.finish;
}

export async function compilerCache(
  { sdk, clearCache, clean },
  log,
  open = openCompilerStore,
) {
  const pinned = typeof sdk === "string" && /^[a-f0-9]{64}$/.test(sdk);
  if (!clearCache && (!pinned || clean)) return;
  let store;
  const disable = () => {
    if (store)
      log("Cache  Storage unavailable · continuing without persistence");
    store = undefined;
  };
  try {
    store = await open();
    if (clearCache) {
      await store.clear();
      log("Cache  Cleared local compiler entries");
    }
  } catch {
    log(
      clearCache
        ? "Cache  Could not clear storage · rebuilding cleanly"
        : "Cache  Storage unavailable · building locally",
    );
    return;
  }
  if (!pinned || clean) return;

  const key = (parts) => hex(encode(["compiler-v1", sdk, ...parts]));
  // Store a tag over both address and payload to reject swapped/truncated entries.
  async function get(id) {
    if (!store) return;
    try {
      const stored = await store.get(id);
      if (!stored || stored.length <= 32) return;
      const bytes = new Uint8Array(stored);
      bytes.set(address(id));
      if ((await digest(bytes)).every((v, i) => v === stored[i]))
        return bytes.subarray(32);
    } catch {
      disable();
    }
  }
  async function put(id, data) {
    if (!store || !data.length) return;
    try {
      const bytes = new Uint8Array(32 + data.length);
      bytes.set(address(id));
      bytes.set(data, 32);
      bytes.set(await digest(bytes));
      await store.put(id, bytes);
    } catch {
      disable();
    }
  }
  const hit = (label) => log("Cache  Hit " + label);
  const miss = (label) => log("Cache  Miss " + label);
  return {
    async run(label, args, input, compile) {
      if (!store) return compile();
      const id = await key(["action", args, await hex(input)]);
      const data = await get(id);
      if (data) {
        hit(label);
        return data;
      }
      miss(label);
      const result = await compile();
      await put(id, result);
      return result;
    },

    // Index a command's observed dependencies, then re-hash them on every
    // lookup. Include the path set for negative lookups and directory reads.
    // An index by itself is never enough to locate an output.
    async rustc({ fs, root, args, env, entry, output, name }, compile) {
      if (!store) return compile();
      const inputs = new Map();
      for (const [path, file] of fs.entries)
        if (
          file.kind === "file" &&
          (path.startsWith(root + "/") || path.startsWith("/out/"))
        )
          inputs.set(path, file);
      const index = await key(["rustc", args, env, [...inputs.keys()].sort()]);
      const required = new Set([entry]);
      for (const arg of args) {
        const path = arg.split("=").at(-1);
        if (path.startsWith("/out/") && path !== output && inputs.has(path))
          required.add(path);
      }
      if (!inputs.has(entry)) return compile();
      // WASI stat can expose a size without reading the file. Keep that
      // observation separate from full content reads, including in /out.
      const artifact = async ({ reads, stats }) =>
        key([
          "output",
          index,
          await Promise.all(
            reads.map(async (path) => [path, await hex(inputs.get(path).data)]),
          ),
          stats.map((path) => [path, inputs.get(path).data.byteLength]),
        ]);
      const prior = await get(index);
      if (prior && prior.length < 1024 * 1024) {
        let paths;
        try {
          paths = JSON.parse(new TextDecoder().decode(prior));
        } catch {}
        const valid = (list) =>
          Array.isArray(list) &&
          list.length <= inputs.size &&
          list.every((p) => inputs.has(p)) &&
          new Set(list).size === list.length;
        if (
          valid(paths?.reads) &&
          valid(paths?.stats) &&
          [...required].every((p) => paths.reads.includes(p))
        ) {
          const data = await get(await artifact(paths));
          if (data) {
            hit(name);
            fs.writeFile(output, data);
            return data;
          }
        }
      }
      miss(name);
      // Includes reads inside procedural macros and include_bytes!(). SDK
      // files have a separate immutable lock and may be lazily mounted.
      const observation = observeFiles(inputs, required);
      if (!observation) return compile();
      let result, paths;
      try {
        result = await compile(observation);
      } finally {
        paths = observation.finish();
      }
      await put(await artifact(paths), result);
      await put(index, encode(paths));
      return result;
    },
  };
}
