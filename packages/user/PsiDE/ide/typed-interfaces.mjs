// Type-only modules. A contract gives code a description of what can be
// requested, never the authority to call another plugin or sign for it.
const dec = new TextDecoder("utf-8", {fatal:true});
const identifier = /^[A-Za-z_][A-Za-z_0-9]*$/;
const primitive = new Map(Object.entries({
  String:"string", string:"string", bool:"boolean", boolean:"boolean",
  u8:"number", i8:"number", u16:"number", i16:"number", u32:"number", i32:"number",
  u64:"string", i64:"string", f32:"number", f64:"number", "()":"void",
}));
function symbol(value) {
  if (!identifier.test(value) || typeof value !== "string") throw Error("Invalid plugin identifier");
  return value;
}
function typeName(value) {
  if (typeof value !== "string" || value.length > 240 || !/^\w+(?:<\w+>*|<\w+(?:<\w+>)+>)?$/.test(value))
    throw Error("Invalid plugin type");
  return symbol(value.replaceAll("<","_").replaceAll(">",""));
}
export function clientTypes(schema) {
  const types = new Map(), lines = [], methods = [], clients = [], names = new Set();
  if (!Array.isArray(schema?.methods) || schema.methods.length>2048 || (schema.types?.length || 0)>2048)
    throw Error("Invalid plugin API");
  for (const row of schema.types || []) {
    const name = typeName(row.name);
    if (types.has(row.name) || names.has(name)) throw Error("Duplicate plugin type " + name);
    names.add(name);
    types.set(row.name,name);
  }
  function wire(raw,depth=0) {
    if (typeof raw!=="string" || raw.length>240 || depth>20) throw Error("Malformed plugin wire type");
    const type = raw.trim();
    if (primitive.has(type)) return primitive.get(type);
    if (types.has(type)) return types.get(type);
    const container = /^(Option|Vec)<(.+)>$/.exec(type);
    if (container) {
      const inner=wire(container[2],depth+1);
      if (container[1]==="Option") return inner+" | null";
      return "Array<"+inner+">";
    }
    throw Error("Unknown plugin wire type " + type);
  }
  for (const {name,signature} of schema.types || []) {
    if (typeof signature!=="string" || !/^\{[^{}]*\}$/.test(signature)) throw Error("Unsupported record " + name);
    const fields = signature.slice(1,-1).split(",").map(s=>s.trim()).filter(Boolean).map(field=>{
      const match=/^(\w+)\s*:\s*(.+)$/.exec(field);
      if (!match) throw Error("Malformed plugin record " + name);
      return symbol(match[1])+": "+wire(match[2]);
    });
    lines.push("export interface "+types.get(name)+" { "+fields.join("; ")+" }");
  }
  const seen = new Set();
  for (const row of schema.methods) {
    const method=symbol(row.name);
    if (seen.has(method)) throw Error("Ambiguous plugin method " + method);
    seen.add(method);
    const args=row.args.map(a=>symbol(a.name)+": "+(a.type==="Vec<u8>"?"Uint8Array | number[]":wire(a.type)));
    const result=wire(row.result);
    const description=typeof row.description==="string"?row.description.replaceAll("*/","* /").replace(/\s+/g," ").slice(0,1024):"";
    const docs=description?"  /** "+description+" */\n":"";
    methods.push(docs+"  "+method+": { args: { "+args.join("; ")+" }; result: "+result+" };");
    clients.push(docs+"  "+method+"("+args.join(", ")+"): Promise<"+result+">;");
  }
  lines.push("export type Methods = {",...methods,"};","export interface Client {",...clients,"}");
  return lines.join("\n")+"\n";
}

// Keep these compiler-generated virtual files outside the editable source.
// Both the checker and language service receive exactly the same paths.
export async function interfaceModules(project, artifacts, app) {
  const modules = new Map();
  if (project.has("dependencies.lock")) {
    const {resolveInterfaces}=await import("./interface-project.mjs");
    for(const [path,data] of (await resolveInterfaces(project,{partial:true})).generated) {
      const match=/^deps\/([a-z0-9+-]+)\/typescript\/index\.d\.ts$/.exec(path);
      if(match) modules.set(match[1],dec.decode(data));
    }
  }
  const plugins=new Map();
  for(const [path,bytes] of project) {
    const match=/^deps\/([a-z][a-z0-9-]{0,17}(?:\+[0-9]+)?)\/client-api\.json$/.exec(path);
    if(!match)continue;
    if(bytes.length>1024*1024 || plugins.size>=128)throw Error("Client contract limit exceeded");
    plugins.set(match[1],clientTypes(JSON.parse(dec.decode(bytes))));
  }
  if(app && artifacts?.has("schema/client-api.json")){
    const built=clientTypes(JSON.parse(dec.decode(artifacts.get("schema/client-api.json"))));
    if(plugins.has(app)&&plugins.get(app)!==built) throw Error("The pinned client interface differs from the compiled @"+app+" plugin.");
    plugins.set(app,built);
  }
  for(const [name,text] of plugins) modules.set(name,(modules.get(name)??"")+"\n"+text);
  return modules;
}
