// Sidecar version 1 only describes what the embedded Psio schema exposes.
// Binding uses the exact byte stream, including whitespace and field ordering.
import { annotations } from "./annotations.mjs";
import { typesFor } from "./service-api.mjs";
const utf8 = new TextDecoder("utf-8", { fatal: true });
const compare = ([a], [b]) => (a < b ? -1 : a > b ? 1 : 0);
const ordered = (m) => Object.fromEntries([...m].sort(compare));
const sha = async (bytes) =>
  Array.from(
    new Uint8Array(await crypto.subtle.digest("SHA-256", bytes)),
    (n) => n.toString(16).padStart(2, "0"),
  ).join("");
const check = (ok, message) => {
  if (!ok) throw Error(message);
};

function members(schema) {
  const types = new Map(schema.types.types.map((t) => [t.name, t.type.value]));
  const { format } = typesFor(schema);
  function fields(node) {
    const seen = new Set();
    while (node?.Type) {
      const name = node.Type.type;
      check(!seen.has(name), "Circular schema alias " + name);
      seen.add(name);
      node = types.get(name);
    }
    return new Map(
      (node?.Object?.members || []).map((m) => [m.name, format(m.type)]),
    );
  }
  const actions = new Map(
    Object.entries(schema.actions || {}).map(([name, r]) => [
      name,
      fields(r.params?.value),
    ]),
  );
  const namedTypes = new Map(
    [...types]
      .filter(([k]) => !k.startsWith("@"))
      .map(([k, v]) => [k, fields(v)]),
  );
  return { actions, types: namedTypes };
}
function validateValues(wire, values, location) {
  const match = /^([iu])(8|16|32|64|128)$/.exec(wire);
  check(match, location + " · @value requires an integer parameter.");
  const sign = match[1] === "i";
  const end = 1n << (BigInt(match[2]) - (sign ? 1n : 0n));
  const used = new Set(),
    names = new Set();
  for (const item of values) {
    const n = String(item.value);
    check(
      /^(?:0|-?[1-9][0-9]{0,38})$/.test(n) &&
        BigInt(n) >= (sign ? -end : 0n) &&
        BigInt(n) < end,
      location + " · " + n + " outside " + wire,
    );
    check(
      !used.has(n) && !names.has(item.name),
      location + " · duplicate enum member " + n,
    );
    used.add(n);
    names.add(item.name);
  }
  return values
    .map((v) => ({ ...v, value: String(v.value) }))
    .sort((a, b) => (BigInt(a.value) < BigInt(b.value) ? -1 : 1));
}
export async function generateDocs(schemaBytes, sources, notes = new Map()) {
  const payload = JSON.parse(utf8.decode(schemaBytes));
  const schema = payload.schema ?? payload;
  const service = schema.service;
  const abi = members(schema);
  const entries = { actions: new Map(), types: new Map() };
  const enums = new Map();
  for (const { path, language, data } of sources) {
    for (const doc of annotations(utf8.decode(data), language, path)) {
      const { kind, name, params, ...record } = doc;
      const area = kind === "action" ? "actions" : "types";
      const fields = abi[area].get(name);
      const at = doc.origin + " · " + service + "." + name;
      check(fields, at + " is absent from the compiled schema");
      check(!entries[area].has(name), at + " was documented twice");
      const found = new Map();
      for (const param of params || []) {
        const key = param.name;
        const type = fields.get(key);
        check(type, at + " has no field named " + key);
        check(!found.has(key), at + " repeats " + key);
        const { values, ...data } = param;
        const paramDoc = { ...data, type };
        if (values?.length) {
          const id = param.label;
          check(id, at + " · provide @label " + key + " EnumName for @value");
          const shape = {
            type,
            values: validateValues(type, values, at + "." + key),
          };
          check(
            !abi.types.has(id),
            at + " · enum conflicts with ABI type " + id,
          );
          check(
            !enums.has(id) ||
              JSON.stringify(enums.get(id)) === JSON.stringify(shape),
            at + " · conflicting definitions of enum " + id,
          );
          enums.set(id, shape);
          paramDoc.enum = id;
        }
        found.set(key, paramDoc);
      }
      if (kind === "action")
        for (const key of fields.keys())
          check(found.has(key), at + " needs @param " + key);
      record.params = [...fields.keys()]
        .filter((k) => found.has(k))
        .map((k) => found.get(k));
      entries[area].set(name, record);
    }
  }
  // Only source files documenting the project’s own schema can be published
  // as its docs. Notes about some other account remain in source/ only.
  const root = "docs/api/" + service + "/";
  for (const [path, bytes] of notes) {
    if (!path.startsWith(root)) continue;
    const key = path.slice(root.length);
    const match =
      /^(actions|types)\/(?:Service\/)?([A-Za-z_][A-Za-z_0-9]*)\.md$/.exec(key);
    if (!match) continue;
    const [, area, name] = match;
    check(abi[area].has(name), path + " is absent from this schema");
    const row = entries[area].get(name) ?? {};
    check(!row.documentation, "Duplicate documentation for " + name);
    row.documentation = utf8.decode(bytes);
    row.document = path;
    entries[area].set(name, row);
  }
  if (!entries.actions.size && !entries.types.size) return;
  const out = {
    format: "psibase.api-docs",
    version: 1,
    service,
    schemaSha256: await sha(schemaBytes),
    enums: ordered(enums),
    actions: ordered(entries.actions),
    types: ordered(entries.types),
  };
  const result = new TextEncoder().encode(JSON.stringify(out, null, 2) + "\n");
  check(
    result.length <= 1024 * 1024,
    "Service documentation must fit in 1 MiB.",
  );
  return result;
}
export async function readDocs(bytes, schemaBytes) {
  const doc = JSON.parse(utf8.decode(bytes));
  const payload = JSON.parse(utf8.decode(schemaBytes));
  check(
    doc.format === "psibase.api-docs" && doc.version === 1,
    "Unsupported API documentation",
  );
  check(
    doc.service === (payload.schema ?? payload).service &&
      doc.schemaSha256 === (await sha(schemaBytes)),
    "Documentation does not match this service schema",
  );
  return doc;
}
