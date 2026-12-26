// All state belongs to this editor. No project, test frame or console receives
// a reference to the debugger or can direct a source jump.
import { projectInfo } from "./app-view.mjs";

const $ = (id) => document.getElementById("debug-" + id);
const decode = (data) => new TextDecoder().decode(data);
const native = (path) =>
  typeof path === "string" &&
  /\.(?:rs|cpp|cc|cxx|hpp|h)$/.test(path) &&
  !/^(?:deps|target|generated)\//.test(path);
function el(tag, text, cls) {
  const node = document.createElement(tag);
  if (cls) node.className = cls;
  node.textContent = text;
  return node;
}
function button(text, click, title) {
  const node = el("button", text, "plain");
  node.onclick = click;
  node.title = title;
  return node;
}
function valueOf(value) {
  if (typeof value === "string") return value;
  return (
    JSON.stringify(
      value,
      (_, v) => (typeof v === "bigint" ? v.toString() : v),
      2,
    ) ?? "Unavailable"
  );
}
function inputValue(type, name) {
  if (/^Vec/.test(type)) return [];
  if (/^Option/.test(type)) return null;
  if (/^bool$/.test(type)) return false;
  if (/^String/.test(type)) return "";
  if (/^[ui]64$/.test(type)) return "1";
  return { guests: 13, seats: 6, now: 100, issued: 50 }[name] ?? 1;
}

// Suggestions only. Never execute a parsed function or source expression here.
// Users can always enter another symbol and explicit JSON.
function exampleCalls(files) {
  const bytes = files.get("tests/chain.json");
  if (!bytes || bytes.length > 1024 * 1024) return [];
  try {
    const { service } = projectInfo(files);
    return JSON.parse(decode(bytes))
      .steps.slice(0, 128)
      .filter((s) => s?.expect === "ok" && Array.isArray(s.actions))
      .flatMap((s) => s.actions)
      .filter(
        (a) =>
          a?.service === service.account &&
          a.args &&
          typeof a.args === "object",
      );
  } catch {
    return [];
  }
}
function suggestions(files, source, chain) {
  const path = chain
    ? [...files.keys()].find((p) => /^shared\/.*_api\.rs$/.test(p))
    : source;
  if (!path || !files.has(path)) return [];
  const src = decode(files.get(path));
  const pattern = chain
    ? /\bfn\s+(\w+)\s*\(([^()]*)\)/g
    : path.endsWith(".rs")
      ? /\bextern\s+"C"\s+(?:unsafe\s+)?fn\s+(\w+)\s*\(([^()]*)\)/g
      : /\bextern\s+"C"\s+(?:[\w:*&]+\s+)+(\w+)\s*\(([^()]*)\)/g;
  const methods = [];
  const examples = chain ? exampleCalls(files) : [];
  for (const [, name, params] of src.matchAll(pattern)) {
    if (chain && ["login", "live", "pql"].includes(name)) continue;
    const args = chain ? Object.create(null) : [];
    for (const arg of params
      .split(",")
      .map((x) => x.trim())
      .filter((x) => x && x !== "void")) {
      const [key, type = ""] = arg.split(/\s*:\s*/);
      const param = type ? key : key.split(/\s+/).at(-1);
      const v = inputValue(type, param);
      if (chain) args[param] = v;
      else args.push(v);
    }
    // Examples are hints only. A service method and a plugin method can
    // have the same name but different argument lists.
    const sample = examples.find(
      (a) =>
        a.method === name &&
        Object.keys(a.args).length === Object.keys(args).length &&
        Object.keys(args).every((k) => Object.hasOwn(a.args, k)),
    );
    // Tickets' fixture uses fixed chain time and numeric amounts. The
    // interactive ledger uses wall time and the plugin takes decimal text.
    if (sample?.service === "tickets" && name === "create") {
      const { starts, ends, prices } = sample.args;
      if (
        Number.isInteger(starts) &&
        Number.isInteger(ends) &&
        Array.isArray(prices)
      ) {
        const now = Math.floor(Date.now() / 1000);
        sample.args.sale = now - 60;
        sample.args.starts = now + 86400;
        sample.args.ends = sample.args.starts + (ends - starts);
        for (const price of prices)
          if (Number.isSafeInteger(price?.amount))
            price.amount = String(price.amount);
      }
    }
    methods.push({
      name,
      params: params.replace(/\s+/g, " "),
      args: sample?.args ?? args,
      sample: !!sample,
    });
    if (methods.length >= 128) break;
  }
  return methods;
}

export function attachDebugger({ current, reveal, showCode, say, vim }) {
  const main = document.querySelector("main");
  const editor = document.querySelector("article .editor");
  const source = document.getElementById("source");
  const numbers = document.getElementById("numbers");
  let owner,
    paths = [],
    targets = [],
    chain = false,
    methods = [],
    points = [],
    resolved = [],
    snapshot,
    frameIndex = 0;
  let engine,
    operation,
    paused = false,
    lastDefault,
    cursorLine = 1;
  const visible = () => !$("panel").hidden;
  const storageKey = () => "pside.breakpoints/" + owner;
  const frame = () => snapshot?.frames?.[frameIndex];
  const position = () => paused && frame();
  const match = (a, b) => a.path === b.path && a.line === b.line;
  const active = () => {
    const { path } = current();
    return native(path) && paths.includes(path) ? path : null;
  };
  function savePoints() {
    try {
      localStorage.setItem(storageKey(), JSON.stringify(points));
    } catch {}
  }
  function restorePoints() {
    try {
      const data = JSON.parse(localStorage.getItem(storageKey()));
      return data
        .filter(
          (p) => native(p?.path) && Number.isSafeInteger(p.line) && p.line >= 1,
        )
        .slice(0, 256)
        .map(({ path, line }) => ({ path, line }));
    } catch {
      return [];
    }
  }
  function options() {
    const steps = chain && $("kind").value === "steps";
    $("method-field").hidden = steps;
    $("method-field").firstElementChild.textContent = chain
      ? "Plugin method"
      : "Exported function";
    $("args-title").textContent = steps
      ? "Scenario · JSON steps"
      : chain
        ? "Arguments · JSON object"
        : "Arguments · JSON array";
    const name = $("method").value.trim();
    const method = methods.find((m) => m.name === name);
    const args = method?.args ?? (chain ? {} : []);
    const initial = JSON.stringify(
      steps ? [{ action: "call", method: name, args }] : args,
      null,
      chain ? 2 : 0,
    );
    if (lastDefault == null || $("args").value === lastDefault)
      $("args").value = initial;
    lastDefault = initial;
    $("args").rows = steps ? 7 : chain ? 4 : 2;
    $("signature").textContent = steps
      ? "Run calls as test accounts on a fresh local ledger."
      : method
        ? method.name +
          "(" +
          method.params +
          ")" +
          (method.sample ? " · Sample from tests/chain.json" : "")
        : chain
          ? "Enter a method from the app’s client interface."
          : "Enter a public Wasm export.";
  }
  function target(path, keep = false) {
    if (!targets.includes(path)) return;
    $("source").value = path;
    methods = suggestions(current().files, path, chain);
    $("methods").replaceChildren(
      ...methods.map((m) => new Option(m.params, m.name)),
    );
    if (!keep || !chain) {
      $("method").value = methods[0]?.name ?? "";
      lastDefault = null;
    }
    $("mode").textContent = chain
      ? "Test chain · execution trace"
      : "Local Wasm";
    options();
  }
  function configure() {
    $("source").replaceChildren(...targets.map((p) => new Option(p, p)));
    $("chain-fields").hidden = !chain;
    $("kind").value = "call";
    $("user").value = "alice";
    const path = active();
    const plugin = path?.startsWith("client/")
      ? targets.find((p) => p.startsWith("client/"))
      : null;
    const chosen = targets.includes(path) ? path : (plugin ?? targets[0]);
    target(chosen);
    if (chosen && !path) reveal(chosen, 1);
  }
  function refresh() {
    const { files, key } = current();
    if (owner !== key) {
      close();
      owner = key;
      points = restorePoints();
    }
    const { entry, service, parts } = projectInfo(files);
    chain = Boolean(service);
    const inactive = parts
      .filter((p) => p.role === "service" && p !== service)
      .map((p) => p.source);
    paths = [...files.keys()]
      .filter(
        (path) =>
          native(path) && !inactive.includes(path) && !path.startsWith("cli/"),
      )
      .sort();
    const units = parts
      .filter((p) => ["plugin", "query", "verify"].includes(p.role))
      .map((p) => p.source);
    targets = [entry, ...units].filter((p) => paths.includes(p));
    if (!targets.length) targets = paths;
    const before = points.length;
    points = points.filter((p) => files.has(p.path));
    if (before !== points.length) savePoints();
    $("open").hidden = !paths.length;
    if (!paths.length) close();
    else if (
      visible() &&
      (!targets.includes($("source").value) ||
        $("source").options.length !== targets.length ||
        $("chain-fields").hidden === chain)
    )
      configure();
    marks();
  }
  function where(p) {
    if (
      !p ||
      !p.path ||
      !paths.includes(p.path) ||
      !Number.isSafeInteger(p.line) ||
      p.line < 1
    )
      return;
    showCode();
    reveal(p.path, p.line, p.column);
  }
  function cursor(line) {
    cursorLine = line;
    if (document.activeElement !== $("line")) $("line").value = line;
  }
  function gutter() {
    const path = active();
    editor.classList.toggle("debug-source", !!path);
    const markers = points.filter((p) => p.path === path).map((p) => p.line);
    const selected = position();
    const line = selected?.path === path ? selected.line : null;
    if (vim()) {
      queueMicrotask(() => vim()?.marks(markers, line));
      return;
    }
    const layer = $("lines");
    layer.replaceChildren();
    if (!path || (!markers.length && !line)) return;
    const style = getComputedStyle(numbers);
    const y = (n) =>
      parseFloat(style.paddingTop) +
      (n - 1) * parseFloat(style.lineHeight) +
      "px";
    if (line) {
      const band = el("span", "", "debug-location");
      band.style.top = y(line);
      band.style.height = style.lineHeight;
      layer.append(band);
    }
    for (const n of markers) {
      const dot = el("span", "", "debug-dot");
      dot.dataset.line = n;
      dot.style.top = y(n);
      dot.style.height = style.lineHeight;
      layer.append(dot);
    }
    scroll();
  }
  function scroll() {
    if ($("lines").firstChild)
      $("lines").style.transform = "translateY(" + -source.scrollTop + "px)";
  }
  // Instrument one compilation unit per launch. Keep other units' points
  // for later, without skipping entry because of an unrelated breakpoint.
  const enabled = ({ path }) =>
    paths.includes(path) &&
    (!targets.includes(path) || path === $("source").value);
  function marks() {
    gutter();
    if (!visible()) return;
    const list = $("breakpoints");
    list.replaceChildren();
    $("count").textContent = points.length;
    for (const p of points) {
      const hit = resolved.find((b) => match(b, p));
      const stopped = hit?.resolvedLine;
      const label =
        p.path +
        ":" +
        p.line +
        (!enabled(p)
          ? " · inactive"
          : stopped && stopped !== p.line
            ? " → " + stopped
            : hit && stopped === null
              ? " · unresolved"
              : "");
      const row = el("div", "", "debug-point");
      const go = button(label, () => where(p), "Open " + label);
      go.disabled = !paths.includes(p.path);
      const remove = button(
        "×",
        () => toggle(p.path, p.line),
        "Remove breakpoint at " + label,
      );
      remove.setAttribute("aria-label", remove.title);
      row.append(go, remove);
      list.append(row);
    }
  }
  function toggle(path, line) {
    if (!paths.includes(path) || !Number.isSafeInteger(line) || line <= 0)
      return;
    const i = points.findIndex((p) => match(p, { path, line }));
    if (i >= 0) points.splice(i, 1);
    else if (points.length < 256) points.push({ path, line });
    else {
      $("note").textContent = "Remove a breakpoint before adding another.";
      return;
    }
    savePoints();
    if (!visible()) open();
    else {
      if (
        i < 0 &&
        !paused &&
        !operation &&
        targets.includes(path) &&
        path !== $("source").value
      ) {
        target(path, true);
        resolved = [];
      }
      marks();
    }
  }
  function sourceClick(n) {
    const path = active();
    if (path) toggle(path, n);
  }
  numbers.onclick = (e) => {
    if (!active()) return;
    const style = getComputedStyle(numbers);
    const y =
      e.clientY -
      numbers.getBoundingClientRect().top +
      source.scrollTop -
      parseFloat(style.paddingTop);
    const line = 1 + Math.floor(y / parseFloat(style.lineHeight));
    if (line > 0 && line <= source.value.split("\n").length) sourceClick(line);
  };
  numbers.title = "Toggle breakpoint";
  new ResizeObserver(gutter).observe(editor);
  function vars() {
    const list = $("variables");
    list.replaceChildren();
    const currentFrame = frame();
    $("frame-name").textContent = currentFrame?.name ?? "";
    const locals = currentFrame?.locals ?? [];
    const entries = Array.isArray(locals)
      ? locals
      : Object.entries(locals).map(([name, value]) => ({ name, value }));
    if (!entries.length)
      list.append(el("p", "No variables in scope.", "debug-hint"));
    for (const { name, type, value } of entries) {
      const row = document.createElement("details");
      const header = document.createElement("summary");
      const text = valueOf(value);
      header.append(
        el("code", name),
        el("small", type ?? ""),
        el("code", text),
      );
      row.append(header, el("pre", text));
      list.append(row);
    }
  }
  function focusFrame(index) {
    frameIndex = index;
    [...$("frames").children].forEach((node, i) =>
      node.setAttribute("aria-pressed", String(i === index)),
    );
    vars();
    where(frame());
    gutter();
  }
  function stack() {
    const frames = snapshot?.frames ?? [];
    $("stack").hidden = $("scope").hidden = !frames.length;
    $("depth").textContent = frames.length;
    $("frames").replaceChildren();
    $("variables").replaceChildren();
    frames.forEach((f, i) => {
      const location = f.path ? f.path + ":" + f.line : "";
      const row = button(
        "",
        () => focusFrame(i),
        [f.name, location].filter(Boolean).join(" · "),
      );
      row.append(
        el("small", "#" + i),
        el("code", f.name ?? "Unknown"),
        el("span", location),
      );
      $("frames").append(row);
    });
    if (frames.length) focusFrame(0);
  }
  function controls() {
    $("run").disabled = !!operation;
    $("run").querySelector("span").textContent = paused ? "Continue" : "Start";
    const name = paused ? "Continue" : "Start debugging";
    $("run").title = name + " (F5)";
    $("run").setAttribute("aria-label", name);
    $("stop").disabled = !operation && !paused;
    $("options").disabled = !!operation || paused;
    $("back").hidden = !chain;
    $("back").disabled = !paused || !!operation || !(snapshot?.position > 1);
    for (const field of ["over", "into", "out"])
      $(field).disabled = !paused || !!operation;
  }
  function status(text, note = "", state = "idle") {
    $("status").textContent = text;
    $("note").textContent = note;
    $("feedback").dataset.state = state;
  }
  function clear() {
    paused = false;
    snapshot = null;
    resolved = [];
    $("result").hidden = true;
    $("result").textContent = "";
    stack();
    controls();
    marks();
  }
  function stop(message = "Stopped") {
    operation?.abort();
    operation = null;
    engine?.dispose();
    engine = null;
    clear();
    status(message);
    $("config").open = true;
  }
  function invalidate() {
    if (engine || operation || snapshot) stop("Source changed. Start again.");
    if (visible()) requestAnimationFrame(marks);
  }
  function close() {
    if (!visible()) return;
    stop();
    main.classList.remove("debugging");
    $("panel").hidden = true;
    $("open").setAttribute("aria-pressed", "false");
  }
  function open() {
    if (!$("open").hidden && !visible()) {
      showCode();
      $("panel").hidden = false;
      main.classList.add("debugging");
      $("open").setAttribute("aria-pressed", "true");
      configure();
      status("Ready");
      controls();
      marks();
    }
  }
  function launch() {
    const args = JSON.parse($("args").value.trim() || (chain ? "{}" : "[]"));
    const request = { path: $("source").value };
    if (chain) request.user = $("user").value;
    if (chain && $("kind").value === "steps") {
      if (!Array.isArray(args) || !args.length)
        throw Error("Supply a JSON array of scenario steps.");
      return { ...request, steps: args };
    }
    const method = $("method").value.trim();
    if (!method)
      throw Error(
        chain ? "Provide a plugin method." : "Provide an exported function.",
      );
    if (
      chain
        ? !args || typeof args !== "object" || Array.isArray(args)
        : !Array.isArray(args)
    )
      throw Error(
        chain
          ? "Use a JSON object for the plugin arguments."
          : "Use a JSON array for the function arguments.",
      );
    return { ...request, method, args };
  }
  async function run(action) {
    if (operation) return;
    const ctrl = (operation = new AbortController());
    const { files } = current();
    try {
      if (action === "launch") clear();
      const input = action === "launch" ? launch() : {};
      $("config").open = false;
      controls();
      status(
        action === "launch" ? "Preparing debug build…" : "Running…",
        "",
        "busy",
      );
      if (!engine) {
        const { createDebugger } = await import("./debug.mjs");
        ctrl.signal.throwIfAborted();
        engine = createDebugger((progress) => {
          if (!ctrl.signal.aborted)
            status("Preparing debug build…", String(progress), "busy");
        });
      }
      const result = await engine.run(
        files,
        {
          action,
          ...input,
          breakpoints: points.filter(enabled).map((p) => ({ ...p })),
        },
        ctrl.signal,
      );
      ctrl.signal.throwIfAborted();
      snapshot = result;
      paused = snapshot.state === "paused";
      resolved = snapshot.breakpoints ?? resolved;
      const summary = snapshot.reason ? " · " + snapshot.reason : "";
      $("mode").textContent =
        (snapshot.mode ||
          (chain ? "Test chain · execution trace" : "Local Wasm")) +
        (paused && snapshot.total
          ? " · " + snapshot.position + "/" + snapshot.total
          : "");
      status(
        (paused ? "Paused" : "Finished") + summary,
        snapshot.note ?? "",
        paused ? "paused" : "finished",
      );
      if (!paused) {
        $("config").open = true;
        $("result").hidden = snapshot.result === undefined;
        $("result").textContent = valueOf(snapshot.result);
        engine.dispose();
        engine = null;
      }
      stack();
      marks();
      $("body").scrollTop = 0;
    } catch (e) {
      if (ctrl.signal.aborted) return;
      stop();
      status("Debugger stopped", e.message, "error");
      say("Debugger · " + e.message);
    } finally {
      if (operation === ctrl) operation = null;
      controls();
    }
  }
  $("open").onclick = () => (visible() ? close() : open());
  $("close").onclick = close;
  $("stop").onclick = () => stop();
  $("run").onclick = () => run(paused ? "continue" : "launch");
  $("over").onclick = () => run("stepOver");
  $("into").onclick = () => run("stepInto");
  $("out").onclick = () => run("stepOut");
  $("back").onclick = () => run("stepBack");
  $("source").onchange = () => {
    const path = $("source").value;
    target(path, true);
    resolved = [];
    marks();
    where({ path, line: 1 });
  };
  $("method").oninput = options;
  $("kind").onchange = () => {
    lastDefault = null;
    options();
  };
  $("jump").onsubmit = (e) => {
    e.preventDefault();
    const path = active() ?? $("source").value;
    const line = $("line").valueAsNumber;
    const max = decode(current().files.get(path)).split("\n").length;
    if (line > max) {
      $("line").setCustomValidity("This source file ends at line " + max + ".");
      $("line").reportValidity();
      $("line").setCustomValidity("");
      return;
    }
    if (e.submitter?.value === "toggle") toggle(path, line);
    where({ path, line });
  };
  document.addEventListener(
    "keydown",
    (e) => {
      if (
        e.metaKey ||
        e.altKey ||
        e.ctrlKey ||
        document.querySelector("dialog[open]") ||
        $("open").hidden
      )
        return;
      if (e.key === "F9" && active()) {
        e.preventDefault();
        sourceClick(cursorLine);
        return;
      }
      const command = {
        F5: e.shiftKey ? "stop" : "run",
        F10: e.shiftKey ? "back" : "over",
        F11: e.shiftKey ? "out" : "into",
      }[e.key];
      if (!command || (!visible() && (command !== "run" || !active()))) return;
      e.preventDefault();
      open();
      $(command).click();
    },
    true,
  );
  window.addEventListener("pagehide", close);
  return { refresh, invalidate, cursor, scroll, gutter, sourceClick, close };
}
