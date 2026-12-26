// Reflect a freshly compiled plugin inside the build worker, or a reviewed
// client from the maintainer's digest list. Never load the submitted binary.
import { PsszSchema } from "./sdk/pql/pssz.js";
const match = (ok, what) => { if (!ok) throw Error(what); };
const compare = (a,b) => a < b ? -1 : a > b ? 1 : 0;
// All imports fail closed except deterministic entropy for Rust's map seed.
export async function reflectPlugin(bytes) {
  const mod = await WebAssembly.compile(bytes),
    imports = Object.create(null);
  let plugin;
  for (const { module, name, kind } of WebAssembly.Module.imports(mod)) {
    match(kind === "function", "Unexpected " + kind + " import");
    (imports[module] ??= Object.create(null))[name] =
      module === "wasi_snapshot_preview1" && name === "random_get"
        ? (p, n) => {
            new Uint8Array(plugin.memory.buffer, p, n).fill(0);
            return 0;
          }
        : () => {
            throw Error("Unexpected schema host call " + name);
          };
  }
  plugin = (await WebAssembly.instantiate(mod, imports)).exports;
  return plugin;
}
export async function pluginSchema(bytes) {
  const plugin=await reflectPlugin(bytes);
  const n = plugin.schema(0);
  match(n > 0 && n <= 8 << 20, "Invalid client schema size");
  const ptr = plugin.alloc(n);
  match(ptr > 0 && plugin.schema(ptr) === n &&
    ptr + n <= plugin.memory.buffer.byteLength, "Invalid client schema range");
  return JSON.parse(
    PsszSchema.decode(new Uint8Array(plugin.memory.buffer, ptr, n)).toJson(),
  );
}

// Rust docs supplement the compiled signatures. They never introduce a
// method or change its arguments. Unavailable comments are simply omitted.
export function comments(files, wit = false) {
  const docs = new Map();
  for (const file of files) {
    let iface = "",
      lines = [];
    for (const line of file.split(/\r?\n/)) {
      const scope = wit
        ? line.match(/^interface ([\w-]+)/)
        : line.match(/\btrait \w+\s*=\s*"([^"]+)"/);
      if (scope) iface = scope[1];
      const comment = line.match(/^\s*\/\/\/ ?(.*)$/);
      if (comment) {
        lines.push(comment[1]);
        continue;
      }
      const method = wit
        ? line.match(/^\s*([\w-]+): func\(/)
        : line.match(/^\s*fn (\w+)\s*\(/);
      if (method && iface && lines.length)
        docs.set(iface + "/" + method[1], lines.join(" ").trim());
      if (!/^\s*#\[/.test(line)) lines = [];
    }
  }
  return docs;
}
const compact = (name) => name.replace(/\b(?:\w+::)+/g, "");
export function pssz(schema, docs) {
  const methods = [],
    combined = new Map(schema.types.map((t) => [t.name, t.type]));
  const types = new Map();
  function format(t) {
    if (!t) return "()";
    const [[kind, node]] = Object.entries(t.value);
    const fields = (sep) =>
      node.members.map((f) => f.name + ": " + format(f.type)).join(sep);
    switch (kind) {
      case "Type": {
        const key = node.type;
        if (key.startsWith("@")) return format(combined.get(key));
        const name = compact(key);
        // Only types reachable through a method are part of the API.
        if (!types.has(name)) {
          types.set(name, "");
          types.set(name, format(combined.get(key)));
        }
        return name;
      }
      case "Int":
        return (node.isSigned ? "i" : "u") + node.bits;
      case "List":
        return "Vec<" + format(node.type) + ">";
      case "Option":
        return "Option<" + format(node.type) + ">";
      case "Object":
        return "{ " + fields(", ") + " }";
      case "Variant":
        return fields(" | ");
      case "Tuple":
        return "(" + node.members.map(format).join(", ") + ")";
      case "Custom":
        return (
          { bool: "bool", utf8: "String", string: "String", hex: "Vec<u8>" }[
            node.id
          ] || node.id
        );
      default:
        throw Error("Unknown client schema type " + kind);
    }
  }
  for (const { name: iface, funcs } of schema.interfaces)
    for (const f of funcs) {
      if (f.name === "login") continue;
      methods.push({
        interface: iface,
        name: f.name,
        args: f.params.map((p) => ({ name: p.name, type: format(p.type) })),
        result: format(f.result),
        description: docs.get(iface + "/" + f.name) || "",
      });
    }
  return { methods, types: typeEntries(types) };
}
export function typeEntries(types) {
  return [...types]
    .sort(([a], [b]) => compare(a, b))
    .map(([name, signature]) => ({ name, signature }));
}
