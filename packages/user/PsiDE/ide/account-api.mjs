import { attachDocs } from "./doc-reference.mjs";
// API data belongs to the network SDK. Never fetch or instantiate a plugin
// named by an imported project, and never put reference files in a release.
import {
  documentPath,
  noteAt,
  renderDoc,
  addDocumentation,
} from "./api-docs.mjs";
import { serviceAPI } from "./service-api.mjs";
import { localInput } from "./project.mjs";
const decoder = new TextDecoder();
const text = (bytes) => decoder.decode(bytes);
const decode = (bytes) => {
  try {
    return JSON.parse(text(bytes));
  } catch {
    return null;
  }
};
const record = (map, key) =>
  map && Object.hasOwn(map, key) ? map[key] : undefined;
const accountPattern = /^[a-z][a-z0-9-]{0,23}(?:\+[1-9]\d{0,2})?$/;
const packages = { httpserver: "http", verifyr1: "verify-r1" };
export function linkedAccounts(files, parts = [], index = {}) {
  const manifest = files.has("psibase.json")
    ? "psibase.json"
    : "release/psibase.json";
  const app = decode(files.get(manifest));
  const owned = new Set([
    app?.account,
    ...parts
      .filter((p) => ["service", "query", "verify"].includes(p.role))
      .map((p) => p.account),
  ]);
  const linked = new Map();
  function use(id, path, hint = {}) {
    if (typeof id !== "string") return;
    const name = id.replace(/^@/, "");
    if (!accountPattern.test(name) || owned.has(name)) return;
    const row = linked.get(name) ?? {
      name,
      sources: [],
      reason: "",
      methods: [],
      version: "",
    };
    if (!row.sources.includes(path)) row.sources.push(path);
    if (typeof hint?.reason === "string") row.reason = hint.reason;
    if (typeof hint?.version === "string") row.version = hint.version;
    if (typeof hint?.method === "string" && !row.methods.includes(hint.method))
      row.methods.push(hint.method);
    linked.set(name, row);
  }
  for (const p of parts)
    if (Array.isArray(p.dependencies))
      for (const dep of p.dependencies) use(dep, p.source);
  const pins = decode(files.get("dependencies.lock"))?.interfaces;
  for (const [name, pin] of Object.entries(pins ?? {})) {
    use(name, "dependencies.lock");
    if (Array.isArray(pin?.methods))
      for (const method of pin.methods)
        use(name, "dependencies.lock", { method });
  }
  const deps = app?.dependencies;
  if (Array.isArray(deps)) for (const name of deps) use(name, manifest);
  else if (deps && typeof deps === "object")
    for (const [name, meta] of Object.entries(deps)) use(name, manifest, meta);
  // Cargo package names aren't necessarily account names. Only resolve
  // explicit Psibase package edges, never infer services from crate names.
  for (const [path, data] of files) {
    if (!/(^|\/)Cargo\.toml$/.test(path)) continue;
    let section = "";
    for (const line of text(data).split(/\r?\n/)) {
      if (/^\s*#/.test(line)) continue;
      const header = line.match(/^\s*\[([^\]]+)\]/);
      if (header) {
        section = header[1].trim();
        continue;
      }
      if (section === "package.metadata.psibase.dependencies") {
        const dependency = line.match(
          /^\s*["']?([A-Za-z0-9_-]+)["']?\s*=\s*(?:\{[^#]*?version\s*=\s*)?["']([^"']+)["']/,
        );
        if (!dependency) continue;
        const key = dependency[1].toLowerCase();
        const account =
          record(index.aliases, key) ?? record(packages, key) ?? key;
        use(account, path, { version: dependency[2] });
      }
      if (section === "package.metadata.psibase") {
        const action = line.match(
          /\bservice\s*=\s*["']([a-z0-9+-]+)["'].*?\bmethod\s*=\s*["']([\w-]+)["']/,
        );
        if (action) use(action[1], path, { method: action[2] });
      }
    }
  }
  // Direct links and package actions appear above package-only requirements.
  return [...linked.values()].sort(
    (a, b) =>
      b.sources.length - a.sources.length ||
      b.methods.length - a.methods.length ||
      (a.name < b.name ? -1 : 1),
  );
}

function methodEntry(m) {
  const args = Array.isArray(m.args)
    ? m.args.map((a) => a.name + ": " + a.type).join(", ")
    : "";
  const result = m.result && m.result !== "()" ? " → " + m.result : "";
  return {
    ...m,
    signature: m.signature || m.name + "(" + args + ")" + result,
    kind: m.interface || m.kind,
  };
}
export function apiSections(service = {}, client = {}) {
  const enums = new Map();
  for (const row of [...(service.actions || []), ...(service.types || [])]) {
    for (const p of row.params || []) {
      if (p.label && p.values?.length && !enums.has(p.label)) {
        enums.set(p.label, {
          name: p.label,
          kind: "Enum",
          signature: "enum " + p.label + " · " + p.type,
          values: p.values,
          description: p.description,
        });
      }
    }
  }
  const groups = [
    ["Actions", service.actions],
    ["Client", client.methods?.map(methodEntry)],
    ["Queries", service.queries],
    ["Live queries", client.live?.map(methodEntry)],
    ["Events", service.events],
    ["Tables", service.tables],
    [
      "Types",
      [
        ...enums.values(),
        ...(service.types || []).map((r) => ({ ...r, kind: "Service" })),
        ...(service.queryTypes || []).map((r) => ({ ...r, kind: "Query" })),
        ...(client.types || []).map((r) => ({ ...r, kind: "Client" })),
      ],
    ],
  ];
  return groups.filter(([, rows]) => rows?.length);
}

const el = (tag, cls = "", value = "") => {
  const node = document.createElement(tag);
  node.className = cls;
  node.textContent = value;
  return node;
};
const button = (cls, label, fn) => {
  const b = el("button", cls, label);
  b.type = "button";
  b.onclick = fn;
  return b;
};
export async function apiCatalog() {
  const load = async (file) =>
    decode(await localInput("sdk/" + file + ".json")) || {};
  const [index, clients] = await Promise.all(
    ["accounts", "client-api"].map((file) => load(file).catch(() => ({}))),
  );
  return { index, clients };
}
// Read the current build, never an installed lookalike from the SDK.
export function builtAccounts(outputs) {
  const result = new Map();
  for (const [path, data] of outputs ?? []) {
    if (path.startsWith("source/")) continue;
    if (
      !/^schema\/[^/]+\.json$/.test(path) &&
      !path.endsWith("/service.schema.json")
    )
      continue;
    const schema = decode(data)?.schema;
    const name = schema?.service;
    if (typeof name !== "string" || !accountPattern.test(name)) continue;
    // Service exports duplicate the linked schema for downstream consumers.
    // Prefer the project's local schema and its checked documentation.
    const exported = path.startsWith("interfaces/");
    if (
      result.has(name) &&
      (exported || !result.get(name).path.startsWith("interfaces/"))
    )
      continue;
    const ui = decode(outputs.get("schema/" + name + ".ui-events.json"));
    const sdl =
      name === decode(outputs.get("psibase.json"))?.account
        ? text(outputs.get("schema/node.graphql"))
        : "";
    result.set(name, {
      name,
      path,
      schema,
      ui,
      sdl,
      bytes: data,
      docs: outputs.get(
        exported
          ? path.replace(/\.schema\.json$/, ".docs.json")
          : path.replace(/\.json$/, ".docs.json"),
      ),
    });
  }
  return [...result.values()];
}
export async function projectService({ schema, ui, sdl, docs, bytes }) {
  const service = serviceAPI(schema, ui, sdl);
  return docs ? attachDocs(service, docs, bytes) : service;
}
function primitive(token) {
  const match = /^([ui])(8|16|32|64|128)$/.exec(token);
  if (match) {
    const bits = BigInt(match[2]),
      sign = match[1] === "i";
    const count = 1n << (sign ? bits - 1n : bits);
    return (
      (sign ? "Signed" : "Unsigned") +
      " " +
      bits +
      "-bit integer · " +
      (sign ? -count : 0n) +
      " to " +
      (count - 1n)
    );
  }
  return record(
    {
      bool: "A boolean value, true or false.",
      string: "UTF-8 text.",
      hex: "A sequence of bytes shown as hexadecimal digits.",
      String: "Text.",
      Boolean: "A boolean value, true or false.",
      Int: "Signed 32-bit integer.",
      Float: "Double-precision floating-point number.",
    },
    token,
  );
}
function choices(values) {
  const list = el("div", "api-choices");
  for (const choice of values) {
    const item = el("div", "api-choice");
    item.append(
      el("code", "", choice.name + " = " + choice.value),
      el("span", "", choice.description),
    );
    list.append(item);
  }
  return list;
}
function describe(parent, row, context) {
  if (row.description) renderDoc(parent, row.description);
  if (row.values) parent.append(choices(row.values));
  if (row.params?.length) {
    const params = el("div", "api-args");
    for (const p of row.params) {
      const arg = el("div", "api-arg");
      const title = el("div", "api-arg-title");
      title.append(el("code", "", p.name));
      if (p.label) title.append(el("strong", "", p.label));
      title.append(el("small", "", p.type));
      arg.append(title);
      if (p.description) renderDoc(arg, p.description);
      if (p.values) arg.append(choices(p.values));
      params.append(arg);
    }
    parent.append(params);
  }
  for (const [label, value] of [
    ["Caller", row.auth],
    ["Returns", row.returns],
    ["Emits", row.emits],
    ["Example", row.example],
  ]) {
    if (!value) continue;
    const line = el("div", "api-detail");
    line.append(el("strong", "", label));
    if (label === "Example") line.append(el("code", "", value));
    else renderDoc(line, value);
    parent.append(line);
  }
  if (
    row.documentation &&
    row.documentation !== row.description &&
    !(context.own && row.document)
  ) {
    const more = el("details", "api-more");
    more.append(el("summary", "", "Read full documentation"));
    renderDoc(more, row.documentation);
    parent.append(more);
  }
  if (row.origin) {
    const path = row.origin.split("#")[0];
    if (context.own && context.files.has(path))
      parent.append(
        button("plain api-doc-origin", "Go to " + row.origin, () =>
          context.open(path, Number(row.origin.split("#L")[1])),
        ),
      );
    else parent.append(el("div", "api-doc-origin", row.origin));
  }
}
function member(row, types, section, context) {
  const entry = el("details", "api-member");
  const summary = el("summary");
  const label = el("code", "", row.name);
  const extra = row.kind && row.kind !== row.name ? row.kind : "";
  summary.append(label, el("span", "api-kind", extra));
  entry.append(summary);
  let ready = false;
  function expand() {
    if (ready || !entry.open) return;
    ready = true;
    const definition = el("div", "api-definition");
    definition.hidden = true;
    const trail = [];
    function inspect(token, back = false) {
      if (trail.at(-1) === token && !back) {
        definition.hidden = true;
        trail.length = 0;
        return;
      }
      if (!back) trail.push(token);
      definition.replaceChildren();
      const header = el("div", "api-doc-tools");
      if (trail.length > 1)
        header.append(
          button("plain", "← " + trail.at(-2), () => {
            trail.pop();
            inspect(trail.at(-1), true);
          }),
        );
      header.append(
        el("strong", "", token),
        el("span", "spacer"),
        button("plain", "Close type", () => {
          definition.hidden = true;
          trail.length = 0;
        }),
      );
      definition.append(header);
      const docs = types.get(token);
      if (docs)
        for (const type of docs) {
          definition.append(
            el("small", "", type.kind + " · " + token),
            signature(type),
          );
          describe(definition, type, context);
          addDocumentation(definition, type, "Types", context);
        }
      else definition.append(el("p", "", primitive(token)));
      definition.hidden = false;
    }
    function signature(item) {
      const sig = el("pre", "api-signature");
      let display = item.signature || item.name;
      for (const p of item.params || []) {
        if (p.label && p.values?.length) {
          const name = p.name + ": " + p.type;
          display = display.replace(name, p.name + ": " + p.label);
        }
      }
      sig.title = item.signature || "";
      for (const token of display.split(/([A-Za-z_][A-Za-z_0-9]*)/)) {
        if (
          !token ||
          token === item.name ||
          (!types.has(token) && !primitive(token))
        )
          sig.append(token);
        else {
          const link = button("api-type", token, () => inspect(token));
          link.title = "Inspect " + token;
          sig.append(link);
        }
      }
      return sig;
    }
    entry.append(signature(row), definition);
    describe(entry, row, context);
    addDocumentation(entry, row, section, context);
  }
  entry.addEventListener("toggle", expand);
  return entry;
}
function schema(container, title, source) {
  if (!source) return;
  const detail = el("details", "api-schema");
  detail.append(el("summary", "", title), el("pre", "api-signature", source));
  container.append(detail);
}

export function showApi({
  panel,
  row,
  index,
  clients,
  open,
  back,
  filename,
  files,
  changed,
  own = false,
}) {
  const service = record(index.accounts, row.name) ?? {};
  const client = record(clients.accounts, row.name) ?? {};
  const sections = apiSections(service, client);
  const context = { files, changed, own, name: row.name, open };
  const types = new Map();
  for (const item of new Map(sections).get("Types") || []) {
    const entries = types.get(item.name) || [];
    entries.push(item);
    types.set(item.name, entries);
  }
  const key = row.name;
  const bar = el("div", "bar api-bar");
  bar.append(
    el("span", "api-key", "API"),
    el("b", "", "@" + key),
    el("span", "spacer"),
  );
  const close = button(
    "plain",
    "← " + (filename?.split("/").pop() || "Editor"),
    back,
  );
  close.title = "Back to source";
  bar.append(close);
  const body = el("div", "api-body");
  const title = el("div", "api-title");
  title.append(el("h2", "", "@" + key));
  const pkg = service.package || client.package || "",
    version = service.version || client.version;
  if (own) title.append(el("span", "api-version", "Project · Built schema"));
  if (version) title.append(el("span", "api-version", pkg + " " + version));
  body.append(title);
  if (row.reason || service.description)
    body.append(el("p", "api-description", row.reason || service.description));
  if (row.methods.length)
    body.append(
      el("p", "api-use", "Package actions · " + row.methods.join(", ")),
    );
  const refs = el("details", "api-refs");
  const links = el("div", "api-links");
  for (const file of row.sources)
    links.append(button("plain", file, () => open(file)));
  refs.append(
    el(
      "summary",
      "",
      "Used by " +
        row.sources.length +
        " " +
        (row.sources.length === 1 ? "file" : "files"),
    ),
    links,
  );
  if (row.sources.length) body.append(refs);
  if (sections.length) {
    const input = el("input", "api-search");
    input.type = "search";
    input.autocomplete = "off";
    input.placeholder = "Search all of @" + key + "’s API";
    input.setAttribute("aria-label", "Search API");
    const tabs = el("div", "api-tabs");
    const list = el("div", "api-list");
    let current = sections[0][0];
    function render() {
      const term = input.value.trim().toLowerCase();
      list.replaceChildren();
      tabs.replaceChildren();
      let first, exact;
      for (const [name, rows] of sections) {
        const tab = button("", name + " " + rows.length, () => {
          current = name;
          input.value = "";
          render();
        });
        tab.setAttribute("aria-pressed", String(!term && current === name));
        tabs.append(tab);
        if (!term && name !== current) continue;
        const matches = term
          ? rows.filter((r) =>
              [
                r.name,
                r.kind,
                r.signature,
                r.description,
                r.documentation,
                r.auth,
                r.emits,
                r.example,
                r.returns,
                JSON.stringify(r.params || r.values),
                noteAt(files, documentPath(key, name, r)),
              ].some((v) => v?.toLowerCase().includes(term)),
            )
          : rows;
        if (!matches.length) continue;
        if (term) list.append(el("h3", "", name + " · " + matches.length));
        if (term) matches.sort((a, b) => rank(a) - rank(b));
        function rank(r) {
          const id = r.name.toLowerCase();
          return id === term
            ? 0
            : id.startsWith(term)
              ? 1
              : id.includes(term)
                ? 2
                : 3;
        }
        for (const match of matches) {
          const item = member(match, types, name, context);
          if (!first) first = item;
          if (!exact && term === match.name.toLowerCase()) exact = item;
          list.append(item);
        }
      }
      if (first) (exact || first).open = true;
      if (!list.childElementCount)
        list.append(el("p", "", "No matching API entries."));
    }
    input.addEventListener("input", render);
    body.append(input, tabs, list);
    render();
  } else
    body.append(
      el(
        "p",
        "api-empty",
        pkg
          ? "This package exposes no browsable interface in this SDK."
          : "This account is declared in your project. Its API is unavailable in this SDK.",
      ),
    );
  schema(body, "Service query schema", service.sdl);
  schema(body, "Client LiveQuery schema", client.sdl);
  if (pkg) {
    const meta = el("details", "api-origin");
    meta.append(el("summary", "", "SDK package"));
    if (service.description && row.reason)
      meta.append(el("p", "", service.description));
    if (row.version)
      meta.append(el("p", "", "Requested version · " + row.version));
    if (service.sha256)
      meta.append(
        el("p", "", "Package SHA-256"),
        el("code", "", service.sha256),
      );
    if (client.sha256)
      meta.append(el("p", "", "Client SHA-256"), el("code", "", client.sha256));
    body.append(meta);
  }
  panel.replaceChildren(bar, body);
}
