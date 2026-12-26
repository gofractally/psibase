// One ABI symbol per /** ... */, /*! ... */, contiguous /// or //! group.
// Tags begin a documentation line outside a Markdown code fence. Only
// @action NAME or @type NAME opts in. Names are exact and case-sensitive.
// Introductory text supplies the summary unless @brief TEXT is present.
// @param NAME TEXT (actions), @field NAME TEXT (types), @label NAME TYPE,
// @value NAME DECIMAL SYMBOL TEXT, @auth TEXT, @emits TEXT, @return TEXT,
// @example TEXT. Indented or plain continuation lines belong to the current
// tag. Multiple @emits lines are allowed. Decimal values remain strings.
// This reader never follows imports or tries to infer a declaration name.

const identifier = (s) => /^[A-Za-z_][A-Za-z0-9_]*$/.test(s);
const qualified = (s) => s.split("::").every(identifier);

function* comments(source, rust) {
  let i = 0,
    line = 1;
  const n = source.length;
  function advance(to) {
    while (i < to) if (source[i++] === "\n") ++line;
  }
  function after(token, from) {
    const at = source.indexOf(token, from);
    return at < 0 ? n : at + token.length;
  }
  function docLine() {
    return (
      source.startsWith("//!", i) ||
      (source.startsWith("///", i) && source[i + 3] !== "/")
    );
  }
  while (i < n) {
    const c = source[i];
    if (source.startsWith("//", i)) {
      if (!docLine()) {
        do advance(after("\n", i + 2));
        while (!rust && i < n && source[i - 2] === "\\");
        continue;
      }
      const start = line,
        lines = [];
      do {
        const end = after("\n", i + 3);
        lines.push(
          source
            .slice(i + 3, end)
            .replace(/^ /, "")
            .replace(/\n$/, ""),
        );
        advance(end);
        while (i < n && (source[i] === " " || source[i] === "\t")) i++;
      } while (docLine());
      yield { start, lines };
      continue;
    }
    if (source.startsWith("/*", i)) {
      const start = line;
      const doc =
        source[i + 2] === "!" ||
        (source[i + 2] === "*" && source[i + 3] !== "*");
      let depth = 1,
        at = i + 3;
      const chunks = [];
      i += 2;
      while (i < n && depth) {
        if (rust && source.startsWith("/*", i)) {
          if (doc && depth === 1) chunks.push(source.slice(at, i));
          depth++;
          i += 2;
        } else if (source.startsWith("*/", i)) {
          if (doc && depth === 1) chunks.push(source.slice(at, i));
          i += 2;
          if (--depth === 1) at = i;
        } else {
          if (doc && depth > 1 && source[i] === "\n") chunks.push("\n");
          advance(i + 1);
        }
      }
      if (doc) {
        if (depth === 1) chunks.push(source.slice(at));
        const lines = chunks
          .join("")
          .split("\n")
          .map((l) => l.replace(/^\s*\* ?/, ""));
        yield { start, lines, unclosed: depth !== 0 };
      }
      continue;
    }
    // Rust r#"..."#, br, cr and C++ R"delim(...)delim", including
    // prefixed byte/wide strings. No host compiler or character decoding.
    if (rust && c === "r") {
      let k = i + 1;
      while (source[k] === "#" && k - i <= 255) k++;
      if (source[k] === '"') {
        advance(after('"' + source.slice(i + 1, k), k + 1));
        continue;
      }
    }
    if (!rust && c === "R" && source[i + 1] === '"') {
      let k = i + 2;
      while (k < n && k - i <= 18 && !/[()\\\s]/.test(source[k])) k++;
      if (source[k] === "(") {
        advance(after(")" + source.slice(i + 2, k) + '"', k + 1));
        continue;
      }
    }
    if (c === "'") {
      // Rust lifetimes and C++ digit separators are not character literals.
      if (
        rust &&
        source[i + 1] !== "\\" &&
        source[i + (source.codePointAt(i + 1) > 0xffff ? 3 : 2)] !== "'"
      ) {
        i++;
        continue;
      }
      if (
        !rust &&
        i > 0 &&
        /[0-9a-fA-F]/.test(source[i - 1]) &&
        /[0-9a-fA-F]/.test(source[i + 1]) &&
        !source.startsWith("u8", i - 2)
      ) {
        i++;
        continue;
      }
    }
    if (c === '"' || c === "'") {
      i++;
      while (i < n) {
        if (source[i] === "\\") advance(Math.min(i + 2, n));
        else if (source[i] === c) {
          i++;
          break;
        } else advance(i + 1);
      }
      continue;
    }
    advance(i + 1);
  }
}

// Preserve examples verbatim after common indentation is removed. Prose
// reflows within a paragraph and retains blank lines between paragraphs.
function prose(lines) {
  const paragraphs = [];
  let words = [];
  for (const line of lines) {
    if (line.trim()) words.push(line.trim());
    else if (words.length) {
      paragraphs.push(words.join(" "));
      words = [];
    }
  }
  if (words.length) paragraphs.push(words.join(" "));
  return paragraphs.join("\n\n");
}

const properties = new Map([
  ["@brief", "description"],
  ["@return", "returns"],
  ["@example", "example"],
  ["@auth", "auth"],
  ["@emits", "emits"],
]);

function parse(doc, path) {
  const tags = [],
    intro = [];
  let body = intro,
    fence = "";
  for (let i = 0; i < doc.lines.length; i++) {
    const raw = doc.lines[i],
      trimmed = raw.trim();
    const marker = trimmed.match(/^`{3,}|^~{3,}/)?.[0];
    if (marker) {
      if (!fence) fence = marker;
      else if (trimmed === marker && marker.startsWith(fence)) fence = "";
    }
    if (!fence && trimmed.startsWith("@")) {
      const key = trimmed.split(/\s/, 1)[0];
      body = [trimmed.slice(key.length).trim()];
      tags.push({ key, body, line: doc.start + i });
    } else body.push(raw);
  }
  const symbols = tags.filter((t) => t.key === "@action" || t.key === "@type");
  if (!symbols.length) return;
  const location = (t) => path + "#L" + t.line;
  const fail = (tag, why) => {
    throw Error(location(tag) + " " + tag.key + " " + why);
  };
  if (symbols.length > 1) fail(symbols[1], "use one symbol per comment");
  const symbol = symbols[0];
  if (doc.unclosed) fail(symbol, "unterminated block comment");
  const name = symbol.body[0],
    kind = symbol.key.slice(1);
  if (!(kind === "action" ? identifier(name) : qualified(name)))
    fail(symbol, "expected one exact ABI name");
  const result = {
    kind,
    name,
    description: prose([...intro, ...symbol.body.slice(1)]),
    params: [],
    origin: location(symbol),
  };
  const params = new Map(),
    values = new Map();
  let brief = false;
  for (const tag of tags) {
    if (tag === symbol) continue;
    const { key, body } = tag;
    const words = prose(body);
    if (key === "@param" || key === "@field") {
      if ((kind === "action") !== (key === "@param"))
        fail(tag, "does not match @" + kind);
      const field = words.split(/\s/, 1)[0];
      const description = words.slice(field.length).trim();
      if (!identifier(field) || !description)
        fail(tag, "expected a name and description");
      if (params.has(field)) fail(tag, "duplicate " + field);
      const param = { name: field, description };
      params.set(field, param);
      result.params.push(param);
      continue;
    }
    if (key === "@value" || key === "@label") continue;
    const property = properties.get(key);
    if (!property) fail(tag, "unknown annotation");
    if (!words) fail(tag, "expected text");
    if (key === "@brief") {
      if (brief) fail(tag, "duplicate summary");
      brief = true;
    } else if (Object.hasOwn(result, property) && key !== "@emits")
      fail(tag, "duplicate annotation");
    if (key === "@example") {
      const example = body.filter((s, i) => i || s.trim());
      let margin = Infinity;
      for (const s of example)
        if (s.trim())
          margin = Math.min(margin, s.length - s.trimStart().length);
      result.example = example
        .map((s) => s.slice(margin))
        .join("\n")
        .trim();
    } else if (key === "@emits" && result.emits) result.emits += "\n" + words;
    else result[property] = words;
  }
  // Resolve against the exact parameter list, independent of tag order.
  for (const tag of tags) {
    if (tag.key !== "@label" && tag.key !== "@value") continue;
    const tokens = prose(tag.body).split(/\s+/);
    const [field, value, title, ...rest] = tokens;
    const param = params.get(field);
    if (!param) fail(tag, "undeclared " + (field || "parameter"));
    if (tag.key === "@label") {
      if (tokens.length !== 2 || !qualified(value))
        fail(tag, "expected a field and label");
      if (param.label) fail(tag, "duplicate label for " + field);
      param.label = value;
      continue;
    }
    if (
      !/^(?:0|-?[1-9][0-9]*)$/.test(value) ||
      !identifier(title || "") ||
      !rest.length
    )
      fail(tag, "expected a field, decimal, symbolic name and description");
    if (!values.has(field)) values.set(field, new Set());
    const seen = values.get(field);
    if (seen.has(value) || seen.has(title))
      fail(tag, "duplicate value for " + field);
    seen.add(value);
    seen.add(title);
    (param.values ??= []).push({
      value,
      name: title,
      description: rest.join(" "),
    });
  }
  return result;
}

export function annotations(source, language, path) {
  if (
    typeof source !== "string" ||
    typeof path !== "string" ||
    !["rust", "cpp"].includes(language)
  )
    throw TypeError("Expected text source, rust or cpp, and a source path.");
  const entries = [],
    seen = new Set();
  for (const doc of comments(
    source.replace(/\r\n?/g, "\n"),
    language === "rust",
  )) {
    const entry = parse(doc, path);
    if (!entry) continue;
    const key = entry.kind + " " + entry.name;
    if (seen.has(key)) throw Error(entry.origin + " duplicate " + key);
    seen.add(key);
    entries.push(entry);
  }
  return entries;
}
