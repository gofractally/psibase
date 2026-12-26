// Shared browser/CLI capabilities. Every operation addresses an in-memory
// snapshot. No eval, process environment, shell, imports or host file access.
import { safePath } from "./files.mjs";
import { sensitiveInput } from "./ai-checkout.mjs";

const text = { type: "string" };
const scope = { type: "string", enum: ["project", "checkout", "artifacts"] };
const tool = (name, description, properties, required = []) => ({
  name,
  description,
  parameters: {
    type: "object",
    properties,
    required,
    additionalProperties: false,
  },
});
export const agentTools = [
  tool(
    "exec_command",
    "Inspect source in a virtual workspace. Supports pwd, ls, find, tree, wc, cat, nl, head, tail, sed -n, rg, grep and local Git reads. Single command or a pipeline. No shell or subprocesses.",
    {
      cmd: text,
      workdir: text,
      scope,
      max_output_tokens: { type: "integer", minimum: 1, maximum: 2500 },
    },
    ["cmd"],
  ),
  tool(
    "apply_patch",
    "Stage an exact multi-file *** Begin Patch / *** End Patch edit in the project draft. Use *** Add File, *** Update File, *** Move to or *** Delete File. Follow with test and finish.",
    {
      patch: text,
      account: text,
      checks: { type: "array", items: { type: "array", items: text } },
    },
    ["patch"],
  ),
  tool(
    "read_file",
    "Read numbered source lines. Line numbers start at 1.",
    {
      path: text,
      line: { type: "integer", minimum: 1 },
      lines: { type: "integer", minimum: 1, maximum: 240 },
      scope,
    },
    ["path"],
  ),
  tool(
    "dependencies",
    "List, check or inspect pinned bindings. Add, update and remove edit the draft only.",
    {
      action: {
        type: "string",
        enum: ["list", "check", "bindings", "add", "update", "remove"],
      },
      account: text,
      language: { type: "string", enum: ["rust", "cpp"] },
      path: text,
      methods: { type: "array", items: text },
      reason: text,
      events: { type: "array", items: text },
      tables: { type: "array", items: text },
      queries: { type: "array", items: text },
      offset: { type: "integer", minimum: 0 },
    },
    ["action"],
  ),
  tool(
    "api",
    "Look up pinned methods, calls, query shapes and types for an account.",
    { account: text, query: text, offset: { type: "integer", minimum: 0 } },
    ["account"],
  ),
  tool("apps", "Search the available application catalog.", {
    query: text,
    offset: { type: "integer", minimum: 0 },
  }),
  tool(
    "docs",
    "Read the SDK integration guide for a service or client.",
    { account: text, offset: { type: "integer", minimum: 0 } },
    ["account"],
  ),
  tool(
    "example",
    "Read a listed app's source. Omit path to list files, or pass query for text search.",
    {
      account: text,
      path: text,
      query: text,
      offset: { type: "integer", minimum: 0 },
    },
    ["account"],
  ),
  tool(
    "git",
    "Inspect local Git. Only on request, create a private branch, switch or commit authored draft changes. No remotes.",
    {
      action: {
        type: "string",
        enum: [
          "status",
          "diff",
          "log",
          "show",
          "branches",
          "branch",
          "switch",
          "commit",
        ],
      },
      path: text,
      paths: { type: "array", items: text },
      ref: text,
      from: text,
      to: text,
      name: text,
      message: text,
      offset: { type: "integer", minimum: 0 },
    },
    ["action"],
  ),
  tool(
    "build",
    "Build the current project with the pinned SDK. Successful builds expose generated files under the artifacts scope.",
    {},
  ),
  tool(
    "test",
    "Build and run supported sandbox checks. Read the report for coverage.",
    {},
  ),
  tool(
    "intellisense",
    "Inspect the current draft with the editor's TypeScript service. Use a UTF-16 offset (zero-based) or line and column (one-based). Rename returns proposed edits only. Use apply_patch to change files.",
    {
      kind: {
        type: "string",
        enum: ["diagnostics", "hover", "definition", "references", "completions", "rename"],
      },
      path: text,
      offset: { type: "integer", minimum: 0 },
      line: { type: "integer", minimum: 1 },
      column: { type: "integer", minimum: 1 },
      newName: text,
    },
    ["kind", "path"],
  ),
  tool(
    "typecheck",
    "Run the pinned TypeScript checker on the project, including prepared PQL types. No emit.",
    {},
  ),
  tool(
    "verify",
    "Compare the draft build against a clean, cache-free rebuild. Checks local reproducibility, not publication.",
    {},
  ),
  tool(
    "finish",
    "Build, check and offer the draft for review, or repair the diagnostic.",
    { message: text },
    ["message"],
  ),
];
export const agentMode = (prompt) =>
  prompt.startsWith("You are a developer in PsiDE.");
const native = tool(
  "native",
  "Set up an empty native project (build metadata only), or read SDK development notes.",
  {
    action: { type: "string", enum: ["init", "guide"] },
    account: text,
    title: text,
  },
  ["action"],
);
const chain = tool(
  "chain",
  "Run the compiled draft on a private disposable test ledger. Use status to inspect broker permissions and efficiency to inspect measured action, query, storage and live-update costs. Supply args as a JSON object encoded as text.",
  {
    action: {
      type: "string",
      enum: [
        "start",
        "reset",
        "status",
        "efficiency",
        "switch",
        "call",
        "query",
        "live",
        "approve",
        "decline",
      ],
    },
    user: text,
    id: text,
    method: text,
    args: text,
    query: text,
  },
  ["action"],
);
const debug = tool(
  "debug",
  "Debug local Rust/C++ source. Launch with path and method plus args encoded as JSON text, or service steps encoded as JSON text. Replace breakpoints on launch or stepping. Inspect a zero-based stack frame, optionally a variable by name.",
  {
    action: {
      type: "string",
      enum: [
        "launch",
        "continue",
        "stepInto",
        "stepOver",
        "stepOut",
        "stepBack",
        "breakpoints",
        "inspect",
        "stop",
      ],
    },
    path: text,
    method: text,
    args: text,
    user: text,
    steps: text,
    breakpoints: {
      type: "array",
      items: {
        type: "object",
        properties: { path: text, line: { type: "integer", minimum: 1 } },
        required: ["path", "line"],
        additionalProperties: false,
      },
    },
    frame: { type: "integer", minimum: 0 },
    name: text,
    offset: { type: "integer", minimum: 0 },
  },
  ["action"],
);
const preview = tool(
  "preview",
  "Use the isolated browser preview. Inspect visible text and controls after each action.",
  {
    action: {
      type: "string",
      enum: [
        "open",
        "inspect",
        "fill",
        "click",
        "select",
        "press",
        "viewport",
        "reload",
      ],
    },
    target: { anyOf: [text, { type: "integer", minimum: 1 }] },
    value: text,
  },
  ["action"],
);
const nativeTools = [...agentTools, native, chain];
export const chainTools = [...nativeTools, debug];
export const providerTools = (prompt) => {
  const list =
    prompt.startsWith("You are a developer in PsiDE.") &&
    prompt.includes("Test chain available.")
      ? prompt.includes("Source debugger available.")
        ? chainTools
        : nativeTools
      : agentTools;
  return prompt.startsWith(
    "You are a developer in PsiDE. Browser preview available.",
  )
    ? [...list, preview]
    : list;
};
function matches(value, schema) {
  if (schema.anyOf) return schema.anyOf.some((s) => matches(value, s));
  if (schema.enum) return schema.enum.includes(value);
  if (schema.type === "array")
    return (
      Array.isArray(value) && value.every((item) => matches(item, schema.items))
    );
  if (schema.type === "object")
    return (
      !!value &&
      typeof value === "object" &&
      !Array.isArray(value) &&
      schema.required.every((key) => Object.hasOwn(value, key)) &&
      Object.keys(value).every(
        (key) =>
          Object.hasOwn(schema.properties, key) &&
          matches(value[key], schema.properties[key]),
      )
    );
  if (schema.type === "integer")
    return (
      Number.isSafeInteger(value) &&
      value >= (schema.minimum ?? 0) &&
      value <= (schema.maximum ?? Number.MAX_SAFE_INTEGER)
    );
  return typeof value === schema.type;
}
// Translate one provider function call into the same JSON accepted by local
// completion-only models. Never honor provider-supplied names inside arguments.
export function functionReply(name, args, tools = agentTools) {
  const spec = tools.find((t) => t.name === name);
  if (!spec || typeof args !== "string" || args.length > 100000) return;
  let data;
  try {
    data = JSON.parse(args);
  } catch {
    return;
  }
  if (
    !data ||
    typeof data !== "object" ||
    Array.isArray(data) ||
    Object.keys(data).some(
      (k) =>
        !Object.hasOwn(spec.parameters.properties, k) ||
        !matches(data[k], spec.parameters.properties[k]),
    ) ||
    spec.parameters.required.some((k) => !Object.hasOwn(data, k))
  )
    return;
  return JSON.stringify({
    ...data,
    tool: name === "git" ? "git " + data.action : name,
  });
}

// Provider function calls, raw model JSON and the CLI use one validation
// path. Only the current snapshot can supply text for position conversion.
export function languageQuery(files, request) {
  const json = functionReply("intellisense", JSON.stringify(request));
  if (!json) throw Error("Invalid intellisense request. Supply kind and project path.");
  const { kind, path, offset, line, column, newName } = JSON.parse(json);
  if (!/\.(?:tsx?|[cm]ts)$/.test(safePath(path)) || sensitiveInput(path))
    throw Error("Choose a TypeScript project file.");
  if (kind === "rename" ? !newName || newName.length > 256 : newName !== undefined)
    throw Error("Supply newName only for a rename preview.");
  let position = offset;
  if (line !== undefined || column !== undefined) {
    if (offset !== undefined || !line || !column)
      throw Error("Choose either offset or a line and column.");
    const bytes = files.get(path);
    if (!bytes) throw Error("Use an offset for a generated file.");
    const text = new TextDecoder("utf-8", { fatal: true }).decode(bytes);
    let start = 0;
    for (let row = 1; row < line; row++) {
      start = text.indexOf("\n", start) + 1;
      if (!start) throw Error("Line outside the project file.");
    }
    const end = text.indexOf("\n", start);
    let limit = end < 0 ? text.length : end;
    if (text[limit - 1] === "\r") limit--;
    position = start + column - 1;
    if (position > limit) throw Error("Column outside the project file.");
  }
  if (position === undefined && kind !== "diagnostics")
    throw Error("Supply a UTF-16 offset or a line and column.");
  return { kind, path, offset: position ?? 0, newName };
}

const fail = (message) => {
  throw Error(message);
};
const relative = (name) => {
  if (
    typeof name !== "string" ||
    !name ||
    name.startsWith("/") ||
    name.includes("\\")
  )
    fail("Use a relative path within the selected snapshot.");
  const p = name.replace(/^(\.\/)+/, "").replace(/\/$/, "");
  return !p || p === "." ? "" : safePath(p);
};
const allowed = (name) => !sensitiveInput(name);
const limit = 10000;
function words(command) {
  if (
    typeof command !== "string" ||
    !command.trim() ||
    command.length > 2048 ||
    /[\x00-\x1f]/.test(command)
  )
    fail("Use one command line of up to 2048 characters.");
  const pipeline = [[]];
  let token = "",
    quote = "",
    started = false;
  const flush = () => {
    if (started) pipeline.at(-1).push(token);
    token = "";
    started = false;
  };
  for (let i = 0; i < command.length; i++) {
    const ch = command[i];
    if (quote) {
      if (ch === quote) quote = "";
      else if (quote === '"' && ch === "\\" && /["\\]/.test(command[i + 1]))
        token += command[++i];
      else token += ch;
    } else if (ch === " ") flush();
    else if (ch === "|") {
      flush();
      pipeline.push([]);
    } else if (ch === '"' || ch === "'") {
      quote = ch;
      started = true;
    } else if (ch === "\\" && i + 1 < command.length) {
      token += command[++i];
      started = true;
    } else if (";&><()$".includes(ch) || ch.charCodeAt(0) === 96)
      fail(
        "Only snapshot commands are available. Use batch for independent reads.",
      );
    else {
      token += ch;
      started = true;
    }
  }
  flush();
  if (
    quote ||
    pipeline.length > 4 ||
    pipeline.some((p) => !p.length || p.length > 40)
  )
    fail("Check quotes and use up to four pipeline stages.");
  return pipeline;
}
function integer(str, max = 1000000) {
  if (!/^[0-9]+$/.test(str) || Number(str) > max)
    fail("Unsupported numeric range.");
  return Number(str);
}
// Bounded glob matching. Never evaluate a model-supplied regular expression.
function glob(pattern) {
  if (!pattern || pattern.length > 100 || /[\[\]{}]/.test(pattern))
    fail("Use a file glob with * and ?.");
  const full = pattern.includes("/");
  pattern = pattern.replace(/^\*\*\//, "");
  return (path) => {
    const name = full ? path : path.split("/").at(-1);
    let i = 0,
      j = 0,
      last = -1,
      back = 0;
    while (i < name.length) {
      if (pattern[j] === "*") {
        last = j++;
        back = i;
      } else if (pattern[j] === "?" || pattern[j] === name[i]) {
        j++;
        i++;
      } else if (last >= 0) {
        j = last + 1;
        i = ++back;
      } else return false;
    }
    while (pattern[j] === "*") j++;
    return j === pattern.length;
  };
}
function searchArgs(args, name) {
  const flags = new Set(),
    paths = [],
    globs = [],
    queries = [];
  let end = false,
    context = 0;
  while (args.length) {
    const arg = args.shift();
    if (!end && arg === "--") end = true;
    else if (
      !end &&
      (arg === "-g" || arg === "--glob" || arg === "--include")
    ) {
      let spec = args.shift() || "";
      const exclude = spec.startsWith("!");
      const test = glob(exclude ? spec.slice(1) : spec);
      globs.push({ test, exclude });
    } else if (!end && (arg === "-C" || arg === "--context"))
      context = integer(args.shift(), 8);
    else if (!end && arg === "-e") queries.push(args.shift());
    else if (!end && arg === "--files") flags.add("files");
    else if (!end && arg === "--fixed-strings") flags.add("F");
    else if (!end && arg === "--ignore-case") flags.add("i");
    else if (!end && arg === "--line-number") flags.add("n");
    else if (!end && arg === "--files-with-matches") flags.add("l");
    else if (!end && /^-[inrlwFREH]+$/.test(arg))
      for (const f of arg.slice(1)) flags.add(f);
    else if (!end && arg.startsWith("-"))
      fail("Unsupported search option " + arg);
    else if (!queries.length && !flags.has("files")) queries.push(arg);
    else paths.push(arg);
  }
  const isFile = (path) =>
    !globs.some((g) => g.exclude && g.test(path)) &&
    (!globs.some((g) => !g.exclude) ||
      globs.some((g) => !g.exclude && g.test(path)));
  if (flags.has("files")) return { paths, isFile };
  if (!queries.length || queries.some((q) => !q || q.length > 200))
    fail("Search needs a short pattern.");
  const fold = (s) => (flags.has("i") ? s.toLowerCase() : s);
  const terms = queries.flatMap((q) => (flags.has("F") ? [q] : q.split("|")));
  if (terms.length > 12 || terms.some((t) => !t))
    fail("Use up to twelve search terms.");
  const tests = terms.map((term) => {
    const fixed = flags.has("F");
    let q = fold(term);
    const first = !fixed && q.startsWith("^"),
      last = !fixed && q.endsWith("$") && !q.endsWith("\\$");
    if (first) q = q.slice(1);
    if (last) q = q.slice(0, -1);
    const left = !fixed && q.startsWith("\\b"),
      right = !fixed && q.endsWith("\\b");
    if (left) q = q.slice(2);
    if (right) q = q.slice(0, -2);
    if (!fixed && /(^|[^\\])[\[\]*+?{}()]|\\[dsw]/.test(q))
      fail(
        "Search supports literal alternatives, ^, $, \\b and -w. Use -F for exact text.",
      );
    if (!fixed) q = q.replace(/\\([\\.*+?()[\]{}^$])/g, "$1");
    if (!q) fail("Use non-empty terms.");
    return (line) => {
      let pos = 0;
      while ((pos = line.indexOf(q, pos)) >= 0) {
        const end = pos + q.length;
        if (first && pos !== 0) return false;
        if (
          (!last || end === line.length) &&
          (!(left || flags.has("w")) || !/\w/.test(line[pos - 1] || "")) &&
          (!(right || flags.has("w")) || !/\w/.test(line[end] || ""))
        )
          return true;
        pos++;
      }
      return false;
    };
  });
  return {
    paths,
    isFile,
    context,
    match: (s) => {
      const line = fold(s);
      return tests.some((t) => t(line));
    },
    namesOnly: flags.has("l"),
    numbers: name === "rg" || flags.has("n"),
  };
}

async function gitCommand(args, git, tree, path) {
  if (!git) fail("Git reads use the editable project only.");
  const action = args.shift();
  const request = { tool: "git " + action };
  if (
    action === "status" &&
    args.every((arg) => ["-s", "--short", "-sb"].includes(arg))
  )
    args = [];
  if (action === "branch" && !args.length) request.tool = "git branches";
  if (action === "log" || action === "show") {
    const ref = args.filter((arg) => arg !== "--oneline");
    if (ref.length > 1) fail("Use git log [ref] or git show [ref][:path].");
    if (ref.length) {
      const [id, file, ...extra] = ref[0].split(":");
      if (extra.length || (file && action !== "show"))
        fail("Use git show HEAD:path.");
      request.ref = id;
      if (file) request.path = path(file);
    }
    args = [];
  }
  if (action === "diff") {
    if (args[0] === "--") args.shift();
    if (args.length === 1 && !args[0].startsWith("-"))
      request.path = path(args.shift());
  }
  if (
    args.length ||
    !["diff", "status", "log", "show", "branch"].includes(action)
  )
    fail(
      "Use git status, diff [-- path], log, show or branch. Git writes require a draft tool.",
    );
  const result = await git.read(tree, request);
  if (action === "log")
    return result.map((c) => c.oid.slice(0, 10) + " " + c.message).join("\n");
  if (action === "show") return result.text ?? JSON.stringify(result);
  if (action === "branch")
    return result.branches
      .map((b) => (b.name === result.branch ? "* " : "  ") + b.name)
      .join("\n");
  if (request.path) return result.patch ?? "[withheld]";
  if (action === "status")
    return result.changes
      .map((c) => c.status[0].toUpperCase() + " " + c.path)
      .join("\n");
  const patches = [];
  for (const change of result.changes) {
    const { patch } = await git.read(tree, {
      tool: "git diff",
      path: change.path,
    });
    patches.push(patch ?? "[withheld]");
    if (patches.join("\n").length >= limit || patches.length >= 12) break;
  }
  if (patches.length < result.total)
    patches.push("More changes. Use git status and git diff -- path.");
  return patches.join("\n");
}

function* lines(source) {
  let start = 0;
  while (start < source.length) {
    const end = source.indexOf("\n", start);
    yield source.slice(start, end < 0 ? source.length : end).replace(/\r$/, "");
    if (end < 0) break;
    start = end + 1;
  }
}
function* slice(input, start, end, number = false) {
  let i = 0;
  for (const line of input) {
    if (++i >= start) yield (number ? i + "\t" : "") + line;
    if (i >= end) break;
  }
}
function* tail(input, count) {
  const buffer = [];
  let index = 0;
  for (const line of input) buffer[index++ % count] = line;
  for (let i = Math.max(0, index - count); i < index; ++i)
    yield buffer[i % count];
}
function* matching(input, search, name = "") {
  let before = [],
    after = 0,
    index = 0;
  for (const line of input) {
    ++index;
    const prefix = name + (search.numbers ? index + ":" : "");
    if (search.match(line)) {
      if (search.namesOnly) {
        yield name.slice(0, -1);
        return;
      }
      yield* before;
      before = [];
      yield prefix + line;
      after = search.context;
    } else if (after > 0) {
      --after;
      yield prefix + line;
    } else if (search.context) {
      before.push(prefix + line);
      if (before.length > search.context) before.shift();
    }
  }
}
function countLines(rows) {
  let n = 0;
  for (const _ of rows) n++;
  return n;
}
function* inspect(op, args, stream, read, path) {
  let from = 1,
    to = Infinity,
    count = 10,
    number = false;
  if (op === "head" || op === "tail") {
    if (args[0] === "-n") {
      args.shift();
      count = integer(args.shift(), 500);
    } else if (/^-\d+$/.test(args[0]))
      count = integer(args.shift().slice(1), 500);
    if (!count) fail("Choose a positive line count.");
    if (op === "head") to = count;
  }
  if (op === "sed") {
    if (args.shift() !== "-n") fail("Use sed -n '1,20p' file.");
    const m = /^(\d+)(?:,(\d+|\$))?p$/.exec(args.shift());
    if (!m) fail("Use sed -n '1,20p' file.");
    from = integer(m[1]);
    to = m[2] === "$" ? Infinity : integer(m[2] ?? m[1]);
    if (!from || to < from) fail("Use an ascending range starting at 1.");
  }
  if (op === "wc" && args.shift() !== "-l") fail("Use wc -l for line counts.");
  if (op === "nl") {
    number = true;
    if (args[0] === "-ba") args.shift();
  }
  if (op === "cat" && args[0] === "-n") {
    args.shift();
    number = true;
  }
  if (
    args.some((s) => s.startsWith("-")) ||
    (stream ? args.length : !args.length)
  )
    fail("Supply source paths or a single pipeline input.");
  let total = 0;
  for (const arg of stream ? [null] : args) {
    const input = stream || lines(read(path(arg)));
    if (op === "tail") yield* tail(input, count);
    else if (op === "wc") {
      const n = countLines(input);
      yield String(n) + (arg ? " " + arg : "");
      total += n;
    } else yield* slice(input, from, to, number);
  }
  if (op === "wc" && args.length > 1) yield total + " total";
}
// This is an interpreter for read operations, not a terminal. Tokens that look
// like shell options or scripts are never passed to any executable.
export async function snapshotCommand(tree, request, fileText, git) {
  const pipeline = words(request.cmd ?? request.command);
  const base = relative(request.workdir || ".");
  const path = (name) => {
    const file = relative(name);
    return base && file ? safePath(base + "/" + file) : file || base;
  };
  const names = [...tree.keys()].filter(allowed).sort();
  const read = (name) => {
    if (!allowed(name)) fail("Protected file.");
    const text = fileText(tree, name);
    if (text === null || sensitiveInput(name, text))
      fail("Protected or binary file.");
    return text;
  };
  const select = (roots) => {
    const paths = (roots.length ? roots : ["."]).map(path);
    for (const dir of paths)
      if (
        dir &&
        !names.some((name) => name === dir || name.startsWith(dir + "/"))
      )
        fail("No path in this snapshot: " + dir);
    return names.filter((name) =>
      paths.some((dir) => !dir || dir === name || name.startsWith(dir + "/")),
    );
  };
  let input,
    searched = false;
  for (const [op, ...args] of pipeline) {
    request.signal?.throwIfAborted();
    if (["cat", "nl", "sed", "head", "tail", "wc"].includes(op))
      input = inspect(op, args, input, read, path);
    else if (op === "rg" || op === "grep") {
      searched = true;
      const search = searchArgs(args, op);
      if (input) {
        if (search.paths.length || !search.match || search.namesOnly)
          fail("Pipe text into rg PATTERN.");
        input = matching(input, search);
      } else {
        const files = select(search.paths).filter(search.isFile);
        input = search.match
          ? (function* () {
              for (const name of files) {
                const text = fileText(tree, name);
                if (text !== null && !sensitiveInput(name, text))
                  yield* matching(lines(text), search, name + ":");
              }
            })()
          : files;
      }
    } else if (input) fail("Use head, tail, sed, wc or grep after a pipe.");
    else if (op === "pwd" && !args.length)
      input = ["/" + (request.scope || "project") + (base ? "/" + base : "")];
    else if (op === "git")
      input = lines(await gitCommand(args, git, tree, path));
    else if (["ls", "tree", "find"].includes(op)) {
      let filter = () => true,
        long = false;
      const roots = [];
      while (args.length) {
        const arg = args.shift();
        if (op === "ls" && /^-[lahR]+$/.test(arg)) long ||= arg.includes("l");
        else if (op === "find" && arg === "-type" && args[0] === "f")
          args.shift();
        else if (op === "find" && arg === "-name") filter = glob(args.shift());
        else if (arg.startsWith("-"))
          fail("Unsupported listing option: " + arg);
        else roots.push(arg);
      }
      input = select(roots)
        .filter(filter)
        .map((s) => (long ? tree.get(s).length + " " : "") + s);
    } else
      fail(
        "Unknown command. Use pwd, ls, tree, find, wc -l, rg, grep, cat, nl, sed -n, head, tail, git reads, or the build and test tools.",
      );
  }
  let output = "",
    truncated = false;
  const max = Math.min(
    10000,
    Math.max(256, Number(request.max_output_tokens || 2500) * 4 || 10000),
  );
  for (const line of input) {
    const row = line + "\n";
    output += row.slice(0, max - output.length);
    if (output.length >= max) {
      truncated = true;
      break;
    }
  }
  return {
    exit_code: searched && !output ? 1 : 0,
    output,
    ...(truncated && { truncated }),
  };
}

// A patch is parsed against one immutable snapshot. The caller enforces its
// usual edit policy on every source and destination before staging anything.
export function patchFiles(tree, patch, fileText) {
  if (
    typeof patch !== "string" ||
    patch.length > 100000 ||
    patch.includes("\0")
  )
    fail("Use a text patch up to 100,000 characters.");
  const src = patch.trimEnd().replaceAll("\r\n", "\n").split("\n");
  if (src.shift() !== "*** Begin Patch" || src.pop() !== "*** End Patch")
    fail("Use *** Begin Patch and *** End Patch.");
  const changes = new Map();
  const change = (path, value) => {
    if (changes.has(path)) fail("Use a single patch section for " + path);
    if (changes.size >= 60) fail("Use up to 60 changes in one patch.");
    changes.set(path, value);
  };
  let i = 0;
  while (i < src.length) {
    const header = /^\*\*\* (Add|Update|Delete) File: (.+)$/.exec(src[i++]);
    if (!header)
      fail("Expected *** Add File, *** Delete File or *** Update File.");
    const [, kind, name] = header;
    const path = safePath(name);
    if (kind === "Add") {
      if (tree.has(path)) fail("File already exists: " + path);
      const start = i;
      while (src[i]?.startsWith("+")) ++i;
      if (i === start) fail("Prefix new file lines with +.");
      change(
        path,
        src
          .slice(start, i)
          .map((s) => s.slice(1) + "\n")
          .join(""),
      );
      continue;
    }
    const original = fileText(tree, path);
    if (original === null) fail("Protected or binary file.");
    if (kind === "Delete") {
      change(path, null);
      continue;
    }
    let target = path;
    if (src[i]?.startsWith("*** Move to: ")) {
      target = safePath(src[i++].slice(13));
      if (tree.has(target)) fail("File already exists: " + target);
      change(path, null);
    }
    const newline = original.includes("\r\n") ? "\r\n" : "\n";
    const rows = original.replaceAll("\r\n", "\n").split("\n");
    const trailing = rows.at(-1) === "";
    if (trailing) rows.pop();
    let pos = 0,
      hunks = 0;
    const out = [];
    while (i < src.length && !src[i].startsWith("*** ")) {
      if (++hunks > 100) fail("Split large patches into smaller edits.");
      let seek = pos;
      if (/^@@(?: |$)/.test(src[i])) {
        const anchor = src[i++].slice(2).trim();
        if (anchor && !/^-\d+(,\d+)? \+\d+(,\d+)? @@/.test(anchor)) {
          seek = rows.indexOf(anchor, pos);
          if (seek < 0) fail("Missing @@ anchor in " + path);
        }
      }
      const before = [],
        after = [];
      let modified = false;
      while (i < src.length && /^[ +-]/.test(src[i])) {
        const row = src[i++];
        if (row[0] !== "+") before.push(row.slice(1));
        if (row[0] !== "-") after.push(row.slice(1));
        if (row[0] !== " ") modified = true;
      }
      const eof = src[i] === "*** End of File";
      if (eof) i++;
      if (!modified || (!before.length && rows.length && !eof))
        fail("Supply changed lines and exact unchanged context in " + path);
      let found = -1;
      if (!before.length) found = rows.length;
      else {
        let budget = 2000000;
        for (let j = seek; j <= rows.length - before.length; j++) {
          if (eof && j + before.length !== rows.length) continue;
          if (
            before.every((row, n) => {
              if (--budget < 0) fail("Use a smaller, more specific patch.");
              return rows[j + n] === row;
            })
          ) {
            if (found >= 0)
              fail("Ambiguous patch in " + path + ". Include more context.");
            found = j;
          }
        }
      }
      if (found < pos)
        fail("Patch context not found in " + path + ". Read it again.");
      for (; pos < found; pos++) out.push(rows[pos]);
      out.push(...after);
      pos += before.length;
    }
    if (!hunks && target === path) fail("Empty patch for " + path);
    change(
      target,
      out.concat(rows.slice(pos)).join(newline) +
        (trailing && (out.length || rows.length > pos) ? newline : ""),
    );
  }
  if (!changes.size) fail("Empty patch.");
  return changes;
}
