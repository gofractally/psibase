// SDK maintenance only. Run from the trusted SDK checkout, with a local
// Psibase source + package build. The browser never invokes a plugin to
// discover its interface. Updating a plugin requires reviewing its digest
// in prepare-client-api.lock.json first, independently of the package index.
import {
  readFileSync as read,
  writeFileSync,
  existsSync,
  readdirSync,
} from "node:fs";
import { execFileSync } from "node:child_process";
import { brotliDecompressSync } from "node:zlib";
import { createHash } from "node:crypto";
import { resolve, join, dirname } from "node:path";
import { fileURLToPath } from "node:url";
import {
  PsszSchema,
  loadSchema,
  describeSchema,
  parseGraphqlSchema,
  toSdl,
} from "./sdk/pql/index.js";

const root = fileURLToPath(new URL(".", import.meta.url));
const repo = resolve(process.argv[2] || "../psibase");
const packages = join(repo, "build/share/psibase/packages");
const gitRelease = process.env.PSIDE_GIT_CLIENTS;
const index = gitRelease ? [] : JSON.parse(read(join(packages, "index.json")));
const trusted = JSON.parse(read(join(root, "prepare-client-api.lock.json")));
const hash = (bytes) => createHash("sha256").update(bytes).digest("hex");
const compare = (a, b) => (a < b ? -1 : a > b ? 1 : 0);
const match = (ok, what) => {
  if (!ok) throw Error(what);
};
const entries = {};

// Optional Git release overlay. Require an independently reviewed baseline
// catalog and all three compiled plugins before interpreting any new schema.
// No writes to the historical SDK lock or automatic binary re-pinning.
const overlays = new Map();
if (gitRelease) {
  const inputs = JSON.parse(read(gitRelease, "utf8"));
  const checked = (key) => {
    const {file, sha256} = inputs[key] || {};
    match(typeof file === "string" && /^[a-f0-9]{64}$/.test(sha256), "Missing reviewed input for " + key);
    const bytes = read(resolve(dirname(gitRelease),file));
    match(hash(bytes) === sha256, "Unreviewed Git release input for " + key);
    return bytes;
  };
  const base = JSON.parse(checked("base"));
  match(base.format === 1 && Object.keys(base.accounts).length === Object.keys(trusted).length, "Invalid baseline catalog");
  for (const [account, [pkg, digest]] of Object.entries(trusted)) {
    const entry = base.accounts[account];
    match(entry?.account === account && entry.package === pkg && entry.sha256 === digest, "Unreviewed baseline plugin for @" + account);
    entries[account] = entry;
  }
  for (const [account, name] of [["git","Git"],["github","Github"],["pside","PsiDE"], ...(inputs.appstore ? [["appstore","AppStore"]] : [])]) {
    const wasm = checked(account);
    const {version, sha256} = inputs[account];
    match(typeof version === "string" && /^\d+\.\d+\.\d+([-+][A-Za-z0-9.-]+)?$/.test(version), "Missing release version for @" + account);
    overlays.set(account,{wasm,version});
    trusted[account]=[name,sha256];
  }
}

function installed(account, name) {
  if (overlays.has(account)) return overlays.get(account);
  // AI and PsiDE are locally built clients. Their digests are reviewed and
  // checked below just like the plugins from the package mirror.
  if (account === "ai") {
    const manifest = read(join(repo, "packages/user/Cargo.toml"), "utf8");
    const workspace = manifest.split("[workspace.package]")[1]?.split("\n[")[0];
    const version = workspace?.match(/^version\s*=\s*"([^"]+)"/m)?.[1];
    match(version, "Missing AI workspace version");
    const file = process.env.PSIDE_AI_PLUGIN || join(
      repo, "build/target-plugin/wasm32-wasip1/release/ai_client_plugin.wasm",
    );
    return { version, wasm: read(file) };
  }
  if (account === "pside")
    return {
      version: JSON.parse(read(join(root, "package.json"))).version,
      wasm: read(join(root, "client/client-plugin.wasm")),
    };
  const record = index.find((x) => x.name === name);
  match(record?.file === name + ".psi", "Expected " + name + ".psi");
  const file = join(packages, record.file);
  match(hash(read(file)) === record.sha256, "Package mismatch for " + name);
  const unzip = (...args) =>
    execFileSync("/usr/bin/unzip", args, { maxBuffer: 24 << 20 });
  const suffix =
    account === "transact" ? "plugin.wasm" : "client/client-plugin.wasm";
  const path = unzip("-Z1", file)
    .toString()
    .split("\n")
    .find((path) =>
      ["site", "data"].some((dir) =>
        [
          dir + "/" + account + "/" + suffix,
          dir + "/" + account + "/" + suffix + ".br",
        ].includes(path),
      ),
    );
  match(path, "Missing client in " + name);
  const bytes = unzip("-p", file, path);
  const wasm = path.endsWith(".br")
    ? brotliDecompressSync(bytes, { maxOutputLength: 24 << 20 })
    : bytes;
  return { version: record.version, wasm };
}

// Only a digest-pinned, locally reviewed client reaches this function.
// All imports fail closed except deterministic entropy for Rust's map seed.
function pluginSchema(bytes) {
  const mod = new WebAssembly.Module(bytes),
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
  plugin = new WebAssembly.Instance(mod, imports).exports;
  const n = plugin.schema(0);
  match(n > 0 && n <= 8 << 20, "Invalid client schema size");
  const ptr = plugin.alloc(n);
  plugin.schema(ptr);
  return JSON.parse(
    PsszSchema.decode(new Uint8Array(plugin.memory.buffer, ptr, n)).toJson(),
  );
}

// Rust docs supplement the compiled signatures. They never introduce a
// method or change its arguments. Unavailable comments are simply omitted.
function comments(files, wit = false) {
  const docs = new Map();
  for (const file of files) {
    let iface = "",
      lines = [];
    for (const line of read(file, "utf8").split(/\r?\n/)) {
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
function sources(name, account) {
  const base = ["user", "system"]
    .map((dir) => join(repo, "packages", dir, name))
    .find(existsSync);
  if (!base) return { docs: new Map() };
  if (account === "transact")
    return {
      docs: comments([join(base, "plugin/transact/wit/world.wit")], true),
    };
  const client = join(base, "client-plugin");
  const api = existsSync(join(client, "api")) ? join(client, "api") : client;
  const src = join(api, "src");
  const files = existsSync(src)
    ? readdirSync(src, { recursive: true })
        .filter((x) => x.endsWith(".rs"))
        .sort()
        .map((x) => join(src, x))
    : [];
  if (account === "tickets") files.push(join(base, "shared/tickets_api.rs"));
  if (name === "KeyNotes") files.push(join(base, "plugin-core/src/lib.rs"));
  return { api, docs: comments(files) };
}

const compact = (name) => name.replace(/\b(?:\w+::)+/g, "");
function pssz(schema, docs) {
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
function typeEntries(types) {
  return [...types]
    .sort(([a], [b]) => compare(a, b))
    .map(([name, signature]) => ({ name, signature }));
}

// Transact still exports a WIT component. Decode its exports statically.
// Imported host APIs are not methods of the Transact plugin.
function wit(bytes, docs) {
  const { worlds, interfaces, types } = JSON.parse(
    execFileSync("wasm-tools", ["component", "wit", "--json"], {
      input: bytes,
    }),
  );
  const methods = [],
    records = new Map();
  function render(id) {
    if (id == null) return "()";
    if (typeof id === "string") return id;
    const { name, kind } = types[id];
    if (kind.type !== undefined) return render(kind.type);
    if (kind.list !== undefined) return "list<" + render(kind.list) + ">";
    if (kind.option !== undefined) return "option<" + render(kind.option) + ">";
    if (kind.result)
      return (
        "result<" +
        render(kind.result.ok) +
        ", " +
        render(kind.result.err) +
        ">"
      );
    if (kind.record) {
      if (!records.has(name)) {
        records.set(name, "");
        records.set(
          name,
          "{ " +
            kind.record.fields
              .map((f) => f.name + ": " + render(f.type))
              .join(", ") +
            " }",
        );
      }
      return name;
    }
    throw Error("Unsupported WIT type " + JSON.stringify(kind));
  }
  for (const { interface: ref } of Object.values(worlds[0].exports)) {
    const api = interfaces[ref.id];
    for (const id of Object.values(api.types)) render(id);
    for (const f of Object.values(api.functions))
      methods.push({
        interface: "transact:plugin/" + api.name,
        name: f.name,
        args: f.params.map((p) => ({ name: p.name, type: render(p.type) })),
        result: render(f.result),
        description: docs.get(api.name + "/" + f.name) || "",
      });
  }
  return { methods, types: typeEntries(records) };
}

function gql(t) {
  if (t.kind === "Named") return t.name;
  if (t.kind === "List") return "[" + gql(t.type) + "]";
  if (t.kind === "NonNull") return gql(t.type) + "!";
  throw Error("Unknown field type " + t.kind);
}
function liveQuery(dir, methods) {
  if (!methods.some((f) => f.name === "live")) return { live: [], sdl: "" };
  // Each SDK client publishes a schema.bin paired with the text gated by
  // its Rust schema test. Render the compiled fields, adding descriptions.
  const binary = read(join(dir, "schema.bin"));
  const schema = loadSchema(binary);
  const source = read(join(dir, "schema.graphql"), "utf8");
  describeSchema(schema, source);
  const sdl = toSdl(schema);
  match(sdl.trim() === source.trim(), "Stale live schema: " + dir);
  const query = parseGraphqlSchema(sdl).definitions.find(
    (d) => d.kind === "type" && d.name === "Query",
  );
  match(query, "Missing live root: " + dir);
  const live = query.fields.map((f) => ({
    name: f.name,
    args: f.arguments.map((p) => ({ name: p.name, type: gql(p.type) })),
    result: gql(f.type),
    description: f.description || "",
  }));
  return { live, sdl, liveSha256: hash(binary) };
}

// Explain JSON contracts that the binary's String signatures cannot express.
// These notes only annotate existing methods on reviewed, pinned clients.
function describeGit(account, methods) {
  if (!["github", "git", "pside"].includes(account)) return;
  const notes = {
    status:"Check a single repository without prompting. Only authorized apps receive a ready grant and write scope.",
    authorize:"Request fetch-only or push access. On a user click open @github at /?request=<returned id> in Home. Never supply credentials.",
    poll:"Poll an authorization request by opaque id. A completed reply contains a ready grant or a denial.",
    execute:'Supply owner/repository, grant, random 32-digit lowercase hex job and a JSON operation such as {"op":"branches","page":1}. Supports Git objects and fast-forward pushes only. Returns HTTP status, body and pagination headers.',
    cancel:"Cancel your own unfinished GitHub operation by repository and job id.",
    release:"Remove this app’s access to the repository. Other apps retain access.",
  };
  for (const method of methods) {
    if(account === "git" || account === "pside" && method.name.startsWith("git_")) {
      const name=method.name;
      if(["public_key","git_key"].includes(name)) method.description="Read the current Git public signing key.";
      if(["sign_commit","git_sign"].includes(name)) method.description="Sign the exact Git commit payload for a repository and expected public key with the user’s permission.";
      if(["repository","git_repo"].includes(name)) method.description="Request read, write or create permission. Create within your own app namespace or work with explicitly shared local repositories. Only Git can issue grants.";
      continue;
    }
    if(account === "pside" && !method.name.startsWith("github_")) continue;
    const name = account === "pside" ? method.name.slice(7) : method.name;
    if (Object.hasOwn(notes, name)) method.description = (account==="github"?"Call from your app’s client plugin. ":"PsiDE view only. ") + notes[name];
    else if(account==="github")method.description="GitHub view only. Other apps cannot call this method.";
  }
}

function describeInference(account, methods) {
  if (account !== "ai" && account !== "pside") return;
  const notes = {
    status: "Read the models shared with this app without prompting. Each entry has provider, model, connection, formats, remaining calls, capabilities, contextWindow, maxInputTokens, maxOutputTokens and pricing in USD per million text tokens. Null indicates unknown.",
    models: "On user request, ask to share models if none are shared. Returns the same JSON as status. Inference needs its own approval.",
    find_models: 'Silently filter shared models. Pass requirements as JSON such as {"chat":true,"tools":true,"minContextWindow":32000,"maxInputPrice":2,"maxOutputPrice":10}. Also accepts vision, structuredOutput, reasoning, minInputTokens and minOutputTokens. Unknown fields never satisfy requirements. Returns ready and models.',
    infer: "Return one raw provider response. Use submit and poll for longer tasks.",
    submit: 'Send a JSON string such as {"provider":"local","connection":"<shared connection>","format":"chat","purpose":"Suggest a move","input":{"model":"default","messages":[{"role":"user","content":"Pick one move."}]}}. Pass the selected entry’s provider, model and connection from status. AI requests app consent and returns a job ID. Calls may be limited by tokens and time. Never include a credential.',
    poll: "Start the approved provider request on first poll and read JSON for your job. The state is queued, running, done (reply contains a JSON string) or failed (error). Reading a terminal result consumes it.",
    cancel: "Stop your unfinished job by ID. A call already sent to the model may still be billed.",
  };
  for (const method of methods) {
    if (account === "pside" && method.name === "github_http") {
      method.description = "PsiDE view only. Manage or use a repository-scoped Vault connection for GitHub. Never supply a token.";
      continue;
    }
    if (account === "pside" && !/^ai(?:_|$)/.test(method.name)) continue;
    const name = account === "ai" ? method.name :
      method.name === "ai" ? "infer" : method.name.slice(3);
    const detail = Object.hasOwn(notes, name) ? notes[name] : undefined;
    method.description = detail
      ? (account === "ai" ? "Call from your app’s client plugin. " : "PsiDE view only. ") + detail
      : "AI view only. Other apps cannot call this method.";
  }
}

for (const [account, [name, sha256]] of Object.entries(trusted)) {
  if (gitRelease && !overlays.has(account)) continue;
  const { wasm, version } = installed(account, name);
  match(hash(wasm) === sha256, "Unreviewed client for @" + account);
  const { api, docs } = sources(name, account);
  const kind = account === "transact" ? "wit" : "pssz";
  const exported =
    kind === "wit" ? wit(wasm, docs) : pssz(pluginSchema(wasm), docs);
  describeInference(account, exported.methods);
  describeGit(account,exported.methods);
  entries[account] = {
    account,
    package: name,
    version,
    kind,
    sha256,
    ...exported,
    ...liveQuery(api, exported.methods),
  };
}
writeFileSync(
  join(root, "sdk/client-api.json"),
  JSON.stringify({ format: 1, accounts: entries }) + "\n",
);
console.log("Catalogued", Object.keys(entries).length, "client plugins.");
