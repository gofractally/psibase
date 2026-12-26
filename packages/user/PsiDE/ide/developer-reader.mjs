// Read only passive release files. A publisher's documentation may describe
// a schema member, but it never adds, removes or changes its wire arguments.
import { serviceAPI, typesFor } from "./service-api.mjs";
import { annotations } from "./annotations.mjs";

const decoder = new TextDecoder("utf-8", {fatal: true});
const text = (s, max = 4096) => typeof s === "string" ? s.slice(0, max) : "";
const array = (rows) => Array.isArray(rows) ? rows : [];
const read = (data) => data?.length <= 1024 * 1024 ? decoder.decode(data) : "";
const cached = new WeakMap();

// serviceAPI expands anonymous Psio types inline. Bound the expanded input
// too, so a compact recursive or highly shared schema stays a raw file.
function checkExpansion(schema) {
  const nodes = new Map(array(schema.types?.types).map(row => [row.name, row.type]));
  let size = 2 ** 20;
  function visit(v, depth) {
    size -= typeof v === "string" ? v.length + 8 : 8;
    if (depth > 96 || size < 0) throw Error("Schema expansion limit");
    if (!v || typeof v !== "object") return;
    for (const child of Object.values(v)) visit(child, depth + 1);
    if (v.Type?.type?.startsWith("@")) visit(nodes.get(v.Type.type), depth + 1);
  }
  visit(schema, 0);
}

function sourceNotes(source) {
  const notes = new Map();
  let remaining = 2 ** 20;
  for (const [file, bytes] of source || []) {
    if (!/^(?:services?\/|.*\/service\/).*\.(?:cpp|hpp|rs)$/.test(file) ||
        bytes.length > remaining) continue;
    remaining -= bytes.length;
    try {
      const value = read(bytes);
      const rust = file.endsWith(".rs");
      for (const doc of annotations(value, rust ? "rust" : "cpp", file))
        notes.set(doc.kind + "/" + doc.name, doc);
      // Ordinary Rust documentation can also describe an exact action.
      if (rust) {
        let lines = [], action = false;
        for (const line of value.split("\n")) {
          const comment = line.match(/^\s*\/\/\/ ?(.*)$/);
          if (comment) { lines.push(comment[1]); continue; }
          if (/^\s*#\[/.test(line)) {
            if (/^\s*#\[action\b/.test(line)) action = true;
            continue;
          }
          const name = action && line.match(/^\s*(?:pub\s+)?fn\s+(\w+)\s*\(/)?.[1];
          if (name && lines.length && !notes.has("action/" + name))
            notes.set("action/" + name, {description: lines.join("\n")});
          lines = [];
          action = false;
        }
      }
    } catch { /* Unrecognized comments do not hide the API. */ }
  }
  return notes;
}

function inspect(release) {
  if (cached.has(release)) return cached.get(release);
  const { files, account } = release;
  const notes = sourceNotes(release.source);
  const methods = [], types = [], seen = new Set();
  function add(section, row, origin, args, result = "", doc = {}, scope = "") {
    const name = text(row?.name, 160);
    const id = [section,scope,name].join("/");
    if (!name || seen.has(id) || seen.size >= 1500) return;
    seen.add(id);
    const pair = release.documentation?.get(origin);
    const entry = pair?.entries && Object.hasOwn(pair.entries,id) ? pair.entries[id] : null;
    const native = section === "Actions" ? pair?.native?.actions?.[name] :
      section === "Types" ? pair?.native?.types?.[name] : null;
    const description = text(entry?.description) || text(native?.description) ||
      text(doc.description || row.description || row.documentation);
    const parameters = array(args).slice(0, 64).map(arg => {
      const note = array(native?.params ?? doc.params).find(p => p?.name === arg?.name);
      const options = array(note?.values).map(v => text(v?.name) + " = " + text(v?.value)).join(", ");
      return {
        name: text(arg?.name, 160), type: text(arg?.type, 1024),
        description: [text(entry?.params?.[arg?.name]) || text(note?.description || arg?.description), options].filter(Boolean).join(" · "),
      };
    });
    const returns = text(entry?.returns) || text(native?.returns) || text(doc.returns || row.returns);
    const signature = text(row.signature) || name + "(" +
      parameters.map(p => p.name + ": " + p.type).join(", ") + ")" +
      (!result || result === "()" ? "" : " → " + result);
    const record = {section, name, signature, description, origin, scope,
      example:text(entry?.example), auth:text(native?.auth || doc.auth), emits:text(native?.emits || doc.emits)};
    if (args === undefined) types.push(record);
    else methods.push({...record, parameters, result, returns});
  }
  // Each schema can fail independently. Full originals remain available
  // under Schemas even if the supplied format is unknown or malformed.
  const schemas = (release.schemas || []).filter(path => !path.startsWith("source/"));
  const paths = schemas.filter(path => /^schema\/[^/]+\.json$/.test(path) || /^server\/[^/]+\.schema\.json$/.test(path));
  // Prefer the primary service to its +1 query helper and duplicate exports.
  const primary = "schema/" + account + ".json";
  paths.sort((a,b) => Number(b === primary) - Number(a === primary));
  for (const origin of paths.slice(0, 64)) {
    try {
      const raw = JSON.parse(read(files.get(origin)));
      const schema = raw?.schema || raw;
      const role = text(schema?.service, 32);
      const auxiliary = /^[a-z][a-z0-9-]{0,23}$/.test(role) && origin === "schema/" + role + ".json" &&
        files.has("interfaces/" + role + "/service.schema.json");
      if (!auxiliary && role !== account && !role.startsWith(account + "+")) continue;
      checkExpansion(schema);
      const api = serviceAPI(schema);
      const fmt = typesFor(schema);
      const nodes = new Map(array(schema.types?.types).map(row => [row.name, row.type.value]));
      function fields(type) {
        const value = type?.value;
        const record = value?.Type ? nodes.get(value.Type.type) : value;
        return array(record?.Object?.members).map(p => ({name:p.name, type:fmt.format(p.type)}));
      }
      if (origin.endsWith(".ui-events.json")) {
        for (const event of array(schema.events)) {
          add("UI events",event,origin,fields(event.type),"",{},role);
        }
        continue;
      }
      for (const item of api.actions) {
        const action = schema.actions[item.name];
        add("Actions",item,origin,fields(action.params),action.result ? fmt.format(action.result) : "",
          notes.get("action/" + item.name),role);
      }
      for (const item of api.events) {
        const event = schema[item.kind.toLowerCase()][item.name];
        add("Events",item,origin,fields(event.type),"",{},role);
      }
      for (const item of api.tables) add("Tables",item,origin,undefined,"",{},role);
      for (const item of api.types) add("Types",item,origin,undefined,"",notes.get("type/" + item.name),role);
    } catch { /* Preserve the raw schema. */ }
  }
  const client = "schema/client-api.json";
  try {
    const api = JSON.parse(read(files.get(client)));
    for (const [key, section] of [["methods","Client"],["live","Live queries"]]) {
      for (const item of array(api[key]))
        add(section,item,client,array(item?.args),text(item?.result),{},text(item?.interface, 64));
    }
    for (const item of array(api.types)) add("Client types",item,client);
  } catch { /* This release may only have an embedded client schema. */ }
  if (!methods.some(row => row.section === "Client") && files.has("schema/client.json")) {
    const origin = "schema/client.json";
    try {
      const data = JSON.parse(read(files.get(origin)));
      const schema = {types:data};
      checkExpansion(schema);
      const fmt = typesFor(schema);
      for (const iface of array(data.interfaces)) {
        for (const item of array(iface.funcs)) {
          if (item.name === "login") continue;
          const args = array(item.params).map(p => ({name:p.name, type:fmt.format(p.type)}));
          add("Client",item,origin,args,item.result ? fmt.format(item.result) : "",{},text(iface.name, 64));
        }
      }
      for (const item of fmt.definitions()) add("Client types",item,origin);
    } catch { /* Preserve the raw schema. */ }
  }
  for (const origin of schemas.filter(path => /^schema\/[^/]+\.(graphql|gql)$/.test(path)).slice(0, 8)) {
    try {
      const api = serviceAPI({}, undefined, read(files.get(origin)));
      for (const item of api.queries) {
        const args = item.signature.match(/\((.*?)\)/)?.[1] || "";
        const params = [...args.matchAll(/(\w+):\s*([\w!\[\]]+)/g)].map(([,name,type])=>({name,type}));
        add("Queries",item,origin,params,item.signature.split(": ").at(-1),{},item.kind);
      }
      for (const item of api.queryTypes) add("GraphQL types",item,origin);
    } catch { /* Preserve the raw schema. */ }
  }
  const result = {methods, types};
  cached.set(release, result);
  return result;
}
export const releaseMethods = release => inspect(release).methods;
export const releaseTypes = release => inspect(release).types;
