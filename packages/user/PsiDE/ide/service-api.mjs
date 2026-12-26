// Shared by the network catalog builder and the in-browser project inspector.
// Schema and SDL are passive inputs. No service code is instantiated here.
const compare = (a, b) => (a < b ? -1 : a > b ? 1 : 0);
const byName = (a, b) => compare(a.name, b.name);
const title = (value) => value[0].toUpperCase() + value.slice(1);
// Psio schemas intern types. Inline only anonymous nodes and retain public
// names, so a recursive type is a reference, never an infinite expansion.
export function typesFor(schema) {
  const nodes = new Map(
    (schema?.types?.types || []).map((t) => [t.name, t.type.value]),
  );
  function resolve(type) {
    const value = type?.value;
    return value?.Type ? nodes.get(value.Type.type) : value;
  }
  function fields(object, depth = 0) {
    return object.members
      .map(({ name, type, attributes }) => {
        const initial = attributes?.find((a) => a.name === "default");
        return (
          name +
          ": " +
          format(type, depth + 1) +
          (initial ? " = " + initial.value : "")
        );
      })
      .join(", ");
  }
  function format(type, depth = 0) {
    if (depth > 12) return "…";
    const name = type?.value?.Type?.type;
    if (name && !name.startsWith("@")) return name;
    const node = resolve(type);
    if (!node) return name || "void";
    const [kind] = Object.keys(node),
      data = node[kind];
    const item = () => format(data.type, depth + 1);
    switch (kind) {
      case "Int":
        return (data.isSigned ? "i" : "u") + data.bits;
      case "Custom":
        return data.id === "utf8" ? "string" : data.id;
      case "Type":
        return format({ value: node }, depth + 1);
      case "Object":
        return "{ " + fields(data, depth) + " }";
      case "List":
        return "[" + item() + "]";
      case "Array":
        return "[" + item() + "; " + data.len + "]";
      case "BoundedList":
        return "[" + item() + "; ≤ " + data.maxCount + "]";
      case "Option":
        return item() + "?";
      case "Nested":
        return "Nested<" + item() + ">";
      case "Tuple":
        return (
          "(" + data.members.map((m) => format(m, depth + 1)).join(", ") + ")"
        );
      case "Enum":
        return data.members.map((v) => v.name + " = " + v.value).join(" | ");
      case "Variant":
        return data.members
          .map((v) => v.name + "(" + format(v.type, depth + 1) + ")")
          .join(" | ");
      default:
        return kind;
    }
  }
  function parameters(value) {
    const obj = resolve(value)?.Object;
    return obj ? fields(obj) : format(value);
  }
  function definitions() {
    const entries = [];
    for (const [name, node] of nodes) {
      if (name.startsWith("@")) continue;
      const expanded =
        node.Custom?.id === name ? node.Custom.type : { value: node };
      entries.push({ name, signature: name + " = " + format(expanded) });
    }
    return entries;
  }
  function indexes(table) {
    return (table.indexes || [])
      .map((columns, i) => {
        const keys = columns.map((column) => {
          let value = table.type;
          return column.path
            .map((n) => {
              const member = resolve(value)?.Object?.members?.[n];
              value = member?.type;
              return member?.name ?? n;
            })
            .join(".");
        });
        return (
          (i ? "Index " + i : "Primary key") + " (" + keys.join(", ") + ")"
        );
      })
      .join(" · ");
  }
  return { format, parameters, definitions, indexes };
}

// Published query schemas have one field per line, sometimes with a
// multi-line argument list. Keep the exact SDL as well as a searchable index.
function queriesFor(sdl) {
  if (!sdl) return { queries: [], queryTypes: [] };
  const docs = [];
  const text = sdl.replace(
    /"""([\s\S]*?)"""|"(?:[^"\\]|\\.)*"|#[^\n]*/g,
    (literal, block) => {
      if (literal.startsWith("#")) return "";
      const value = block === undefined ? JSON.parse(literal) : block;
      docs.push(value.trim().replace(/\s+/g, " "));
      return "\0" + (docs.length - 1) + "\0";
    },
  );
  const entries = [];
  const roots = new Set();
  const schema = text.match(/^schema\s*\{([^}]*)\}/m)?.[1] || "";
  for (const kind of ["Query", "Mutation", "Subscription"]) {
    const id =
      schema.match(new RegExp(kind.toLowerCase() + "\\s*:\\s*(\\w+)"))?.[1] ||
      kind;
    const fields = text.match(
      new RegExp("^type\\s+" + id + "\\s*\\{([^}]*)\\}", "m"),
    )?.[1];
    if (!fields) continue;
    roots.add(id);
    const field =
      /(?:\0(\d+)\0\s*)?(\w+)\s*(?:\(([^)]*)\))?\s*:\s*([\[\]!\w]+)/gm;
    for (const [, doc, name, parameters, result] of fields.matchAll(field)) {
      const params = parameters
        ?.replace(/\0(\d+)\0/g, "")
        .trim()
        .replace(/\s+/g, " ")
        .replace(/([\w!\]]) (?=\w+\s*:)/g, "$1, ");
      const signature =
        name + (params ? "(" + params + ")" : "") + ": " + result;
      entries.push({ name, kind, signature, description: docs[doc] });
    }
  }
  const queryTypes = new Map();
  const declarations =
    /^[ \t]*(?:\0(\d+)\0\s*)?(type|input|enum|scalar|interface|union)\s+(\w+)([^\n{]*)(?:\{([^}]*)\})?/gm;
  for (const [, doc, kind, name, implementsText, body] of text.matchAll(
    declarations,
  )) {
    if (roots.has(name) || queryTypes.has(name)) continue;
    const header = kind + " " + name + implementsText.trimEnd();
    const members = body
      ?.replace(/\0(\d+)\0/g, "")
      .trim()
      .replace(/\s+/g, " ");
    const signature =
      body === undefined ? header : header + " { " + members + " }";
    const documentation = body?.includes("\0")
      ? [
          header + " {",
          ...body
            .trimEnd()
            .split("\n")
            .map((line) =>
              line.replace(/\0(\d+)\0/g, (_, i) => "# " + docs[i]),
            ),
          "}",
        ]
          .join("\n")
          .trim()
      : undefined;
    queryTypes.set(name, {
      name,
      kind: title(kind),
      signature,
      description: docs[doc],
      documentation: documentation && "```graphql\n" + documentation + "\n```",
    });
  }
  return {
    queries: entries.sort(byName),
    queryTypes: [...queryTypes.values()].sort(byName),
  };
}

export function serviceAPI(schema, ui, sdl = "") {
  const { format, parameters, definitions, indexes } = typesFor(schema);
  const actions = Object.entries(schema?.actions || {})
    .map(([name, value]) => ({
      name,
      signature:
        name +
        "(" +
        parameters(value.params) +
        ")" +
        (value.result ? " → " + format(value.result) : ""),
    }))
    .sort(byName);
  const events = [];
  for (const group of ["history", "merkle"]) {
    for (const [name, value] of Object.entries(schema?.[group] || {})) {
      events.push({
        name,
        kind: title(group),
        signature: name + "(" + parameters(value.type) + ")",
        description: value.access && title(value.access),
      });
    }
  }
  const types = new Map(definitions().map((t) => [t.name, t]));
  if (ui) {
    const data = typesFor(ui);
    for (const { name, type } of ui.events || [])
      events.push({
        name,
        kind: "UI",
        signature: name + "(" + data.parameters(type) + ")",
      });
    for (const item of data.definitions())
      if (!types.has(item.name)) types.set(item.name, item);
  }
  const tables = [];
  for (const [scope, rows] of Object.entries(schema?.database || {})) {
    for (const row of rows || []) {
      tables.push({
        name: row.name,
        kind: title(scope),
        signature: row.name + ": " + format(row.type),
        description: indexes(row),
      });
    }
  }
  const { queries, queryTypes } = queriesFor(sdl);
  return {
    actions,
    events: events.sort(byName),
    tables: tables.sort(byName),
    types: [...types.values()].sort(byName),
    queries,
    queryTypes: queryTypes.filter((r) => !types.has(r.name)),
    sdl,
  };
}
