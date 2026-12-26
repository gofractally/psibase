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
      const used = new Set(required);
      const sizes = new Set();
      const restore = [];
      let result;
      try {
        for (const [path, file] of inputs) {
          const desc = Object.getOwnPropertyDescriptor(file, "data");
          if (!desc?.writable) return compile();
          Object.defineProperty(file, "data", {
            configurable: true,
            get() {
              if (file.statOnly) sizes.add(path);
              else used.add(path);
              return desc.value;
            },
            set(data) {
              desc.value = data;
            },
          });
          restore.push(() => Object.defineProperty(file, "data", desc));
        }
        result = await compile();
      } finally {
        for (const undo of restore) undo();
      }
      const paths = {
        reads: [...used].sort(),
        stats: [...sizes].filter((path) => !used.has(path)).sort(),
      };
      await put(await artifact(paths), result);
      await put(index, encode(paths));
      return result;
    },
  };
}
