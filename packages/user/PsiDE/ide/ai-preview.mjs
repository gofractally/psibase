import { buildThreads } from "./build-jobs.mjs";
// One private GUI per agent task. Snapshots are untrusted observations, never
// proof of a successful build, transaction, permission or test.
import { transport } from "./playground.mjs";
import { virtualCamera } from "./pass-broker.mjs";

const clean = (x, n = 500) =>
  String(x ?? "")
    .replace(/[\x00-\x1f\x7f-\x9f\u202a-\u202e\u2066-\u2069]/g, " ")
    .slice(0, n);
function stepsOf(request) {
  const input = request.steps ?? [request];
  if (!Array.isArray(input) || input.length < 1 || input.length > 10)
    throw Error("Use 1–10 preview steps.");
  return input.map((step) => {
    const { action = "inspect", target, value } = step || {};
    if (["open", "reload", "inspect"].includes(action)) return { action };
    if (action === "viewport") {
      if (!["phone", "desktop"].includes(value))
        throw Error("Set viewport value to phone or desktop.");
      return { action, value };
    }
    if (!["click", "fill", "press", "select"].includes(action))
      throw Error(
        "Use preview open, inspect, click, fill, select, press, viewport or reload.",
      );
    if (
      !(Number.isSafeInteger(target) && target > 0 && target <= 80) &&
      !(typeof target === "string" && /^#[A-Za-z_][\w.:-]{0,99}$/.test(target))
    )
      throw Error("Use a numbered control or #id from the last preview.");
    if (action === "click") return { action, target };
    if (
      typeof value !== "string" ||
      value.length > 4096 ||
      value.includes("\0")
    )
      throw Error("Use a short text value in the preview.");
    if (
      action === "press" &&
      ![
        "Enter",
        "Escape",
        "ArrowUp",
        "ArrowDown",
        "ArrowLeft",
        "ArrowRight",
        "Space",
      ].includes(value)
    )
      throw Error("Press accepts Enter, Escape, Space or arrow keys.");
    return { action, target, value };
  });
}

function build(tree, signal) {
  return new Promise((resolve, reject) => {
    signal.throwIfAborted();
    const worker = globalThis.startPsiWorker
      ? globalThis.startPsiWorker()
      : new Worker(new URL("./worker.mjs", import.meta.url), {
          type: "module",
        });
    const seq = crypto.randomUUID();
    const timer = setTimeout(
      () => finish(Error("Preview build timed out after six minutes.")),
      360000,
    );
    const stop = () => finish(signal.reason);
    function finish(error, result) {
      clearTimeout(timer);
      signal.removeEventListener("abort", stop);
      worker.terminate();
      if (error) reject(error);
      else resolve(result);
    }
    signal.addEventListener("abort", stop, { once: true });
    worker.onerror = (e) => {
      e.preventDefault();
      finish(
        Error(clean(e.message) || "Could not start the preview compiler."),
      );
    };
    worker.onmessageerror = () =>
      finish(Error("Could not read the build output."));
    worker.onmessage = ({ data }) => {
      if (data?.seq !== seq || data.line != null) return;
      if (data.error)
        return finish(Error("Build failed. " + clean(data.error)));
      const result = data.result;
      if (!(result?.files instanceof Map) || !result.files.has("site/app.js"))
        return finish(Error("Missing compiled application."));
      if (result.account === "tickets")
        return finish(
          Error(
            "Tickets needs its Home broker. Run the Test UI scenario in the test chain.",
          ),
        );
      finish(null, {
        mode: result.preview ? "offline test adapter" : "isolated web UI",
        app: result.preview ?? result.files.get("site/app.js"),
        css: result.files.get("site/app.css") ?? new Uint8Array(),
      });
    };
    try {
      worker.postMessage({ seq, files: tree, buildThreads: buildThreads() });
    } catch (e) {
      finish(e);
    }
  });
}

// Serialized by itself. A private channel is created before running any
// project code, and the setup key is removed from the document immediately.
function drive(transport, camera) {
  const script = document.currentScript;
  const key = script.dataset.key;
  script.remove();
  const { port1, port2 } = new MessageChannel();
  const reply = port1.postMessage.bind(port1);
  const opening = new Set();
  const pluginPort = transport?.(camera, opening);
  const stringify = JSON.stringify;
  const errors = [];
  const messages = [];
  const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
  const short = (x, n = 120) =>
    String(x ?? "")
      .replace(/[\s\x00-\x1f\x7f-\x9f\u202a-\u202e\u2066-\u2069]+/g, " ")
      .trim()
      .slice(0, n);
  const error = (message) => {
    const line = short(message, 240);
    if (line && !errors.includes(line) && errors.length < 5) errors.push(line);
  };
  // Keep a small tail of the project's console. Avoid invoking object getters
  // or walking entire graphs (including React trees and binary buffers).
  const summarize = (value) => {
    if (value === null || typeof value !== "object")
      return short(String(value), 180);
    if (value instanceof Error) return short(value.message, 180);
    if (ArrayBuffer.isView(value)) return "[" + value.byteLength + " bytes]";
    const fields = [];
    for (const key in value) {
      const own = Object.getOwnPropertyDescriptor(value, key);
      if (!own) continue;
      const v = own.value;
      fields.push(
        short(key, 32) +
          "=" +
          (own.get
            ? "[getter]"
            : v && typeof v === "object"
              ? "…"
              : short(String(v), 80)),
      );
      if (fields.length === 4) break;
    }
    return "{" + fields.join(", ") + "}";
  };
  for (const level of ["log", "info", "warn", "error"]) {
    const original = console[level].bind(console);
    console[level] = (...args) => {
      try {
        const text = short(args.slice(0, 6).map(summarize).join(" "), 180);
        messages.push({ level, text });
        if (messages.length > 8) messages.shift();
      } catch {
        // Logging unusual values must not interrupt project code.
      }
      original(...args);
    };
  }
  addEventListener(
    "error",
    (e) => error(e.message || "A preview resource failed to load."),
    true,
  );
  addEventListener("unhandledrejection", (e) =>
    error(e.reason?.message || e.reason || "Unhandled rejection."),
  );
  addEventListener("securitypolicyviolation", (e) =>
    error("Preview policy blocked " + e.violatedDirective + "."),
  );
  for (const name of ["click", "auxclick"])
    addEventListener(
      name,
      (e) => {
        const link = e.target?.closest?.("a[href],area[href]");
        if (!link) return;
        e.preventDefault();
        if (pluginPort && name === "click" && link.matches('a[href^="#"]'))
          location.hash = link.getAttribute("href");
      },
      true,
    );
  addEventListener("submit", (e) => e.preventDefault());
  function visible(el) {
    if (
      !el.isConnected ||
      el.closest("[hidden],[inert],[aria-hidden=true]") ||
      !el.getClientRects().length
    )
      return false;
    for (let p = el; p; p = p.parentElement) {
      const css = getComputedStyle(p);
      if (
        css.display === "none" ||
        css.visibility !== "visible" ||
        css.opacity === "0"
      )
        return false;
    }
    return true;
  }
  function allowed(el) {
    if (!visible(el)) return false;
    if (
      el instanceof HTMLInputElement &&
      ![
        "text",
        "search",
        "email",
        "number",
        "url",
        "tel",
        "checkbox",
        "radio",
        "button",
        "submit",
        "reset",
        "date",
        "time",
        "datetime-local",
        "range",
        "month",
        "week",
      ].includes(el.type)
    )
      return false;
    if (/password|one-time-code|cc-|webauthn/i.test(el.autocomplete || ""))
      return false;
    return true;
  }
  const disabled = (el) =>
    el.matches(":disabled") || !!el.closest("[aria-disabled=true]");
  function list() {
    return Array.from(
      document.querySelectorAll(
        'button,input,textarea,select,[role="button"],[role="tab"],[role="switch"],summary,a[href]',
      ),
    )
      .slice(0, 1000)
      .filter(allowed);
  }
  function describe(el, i) {
    const item = {
      target: i + 1,
      kind: el.getAttribute("role") || el.type || el.localName,
    };
    if (el.id) item.id = short(el.id, 100);
    item.label = short(
      el.getAttribute("aria-label") ||
        el.labels?.[0]?.innerText ||
        el.placeholder ||
        el.innerText ||
        el.title ||
        el.name,
    );
    const rect = el.getBoundingClientRect();
    item.rect = [rect.x, rect.y, rect.width, rect.height].map(Math.round);
    if (rect.left < 0 || rect.right > innerWidth)
      item.horizontalOverflow = true;
    if (disabled(el)) item.disabled = true;
    if (el.readOnly) item.readOnly = true;
    if (["checkbox", "radio"].includes(el.type)) item.checked = !!el.checked;
    else if (el.matches("input,textarea,select"))
      item.value = short(el.value, 140);
    if (el instanceof HTMLSelectElement)
      item.options = Array.from(el.options)
        .slice(0, 12)
        .map((o) => ({
          value: short(o.value, 64),
          label: short(o.label, 60),
          disabled: o.matches(":disabled"),
        }));
    return item;
  }
  function perform({ action, target, value }) {
    if (action === "inspect" || action === "open") return;
    const items = list();
    const el =
      typeof target === "number"
        ? items[target - 1]
        : items.find((el) => el.id === target.slice(1));
    if (!el)
      throw Error(
        "Missing or excluded control " +
          target +
          ". Inspect visible controls again.",
      );
    if (disabled(el)) throw Error("Control " + target + " is disabled.");
    if (action === "click") {
      if (el.matches("a[href]") && !(pluginPort && el.matches('a[href^="#"]')))
        throw Error("Preview navigation is blocked.");
      el.click();
    } else if (action === "press") {
      const key = value === "Space" ? " " : value;
      const event = (t) =>
        el.dispatchEvent(
          new KeyboardEvent(t, {
            key,
            code: value,
            bubbles: true,
            cancelable: true,
          }),
        );
      if (
        event("keydown") &&
        el.matches("button,input[type=submit],input[type=button]") &&
        ["Enter", " "].includes(key)
      )
        el.click();
      event("keyup");
    } else {
      if (el.readOnly) throw Error("This control is read-only.");
      if (action === "select") {
        if (!(el instanceof HTMLSelectElement))
          throw Error("Use select on a dropdown.");
        const option = Array.from(el.options).find(
          (o) => o.value === value && !o.matches(":disabled"),
        );
        if (!option) throw Error("No enabled option has that value.");
      } else if (
        !el.matches("input,textarea") ||
        ["checkbox", "radio", "button", "submit", "reset"].includes(el.type)
      ) {
        throw Error("Use fill on a visible text or numeric field.");
      }
      // The prototype setter allows React to observe the value change.
      const proto =
        el instanceof HTMLSelectElement
          ? HTMLSelectElement.prototype
          : el instanceof HTMLTextAreaElement
            ? HTMLTextAreaElement.prototype
            : HTMLInputElement.prototype;
      Object.getOwnPropertyDescriptor(proto, "value").set.call(el, value);
      el.dispatchEvent(new Event("input", { bubbles: true }));
      el.dispatchEvent(new Event("change", { bubbles: true }));
    }
  }
  const loaded = new Promise((r) =>
    document.addEventListener("DOMContentLoaded", r, { once: true }),
  );
  let first = true;
  port1.onmessage = async ({ data }) => {
    try {
      await loaded;
      if (first) {
        for (
          let i = 0;
          i < 80 &&
          !errors.length &&
          !document.getElementById("root")?.childNodes.length;
          i++
        )
          await sleep(20);
        // React can render its loading state before mounting subscriptions.
        // Bound this wait so a broken query still yields a useful snapshot.
        if (pluginPort) {
          await sleep(30);
          for (let i = 0; i < 75 && opening.size && !errors.length; i++)
            await sleep(20);
        }
        first = false;
      }
      perform(data);
      await sleep(60);
      const items = list();
      const controls = [];
      let space = 6400;
      for (const el of items.slice(0, 80)) {
        const row = describe(el, controls.length);
        space -= stringify(row).length;
        if (space < 0) break;
        controls.push(row);
      }
      const snapshot = {
        title: short(document.title || document.querySelector("h1")?.innerText),
        text: short(document.body.innerText, 2300),
        controls,
        errors,
        console: messages,
        omitted: items.length - controls.length,
        viewport: {
          width: innerWidth,
          height: innerHeight,
          scrollWidth: document.documentElement.scrollWidth,
          scrollHeight: document.documentElement.scrollHeight,
        },
      };
      reply(stringify(snapshot));
    } catch (e) {
      reply(stringify({ failure: short(e.message, 260) }));
    }
  };
  addEventListener(
    "pagehide",
    () =>
      reply(
        stringify({
          failure: "Preview navigation was blocked. Use reload to reset.",
        }),
      ),
    { once: true },
  );
  parent.parent.postMessage(
    key,
    "*",
    pluginPort ? [port2, pluginPort] : [port2],
  );
}

function b64(bytes) {
  let s = "";
  for (let i = 0; i < bytes.length; i += 8192)
    s += String.fromCharCode(...bytes.subarray(i, i + 8192));
  return btoa(s);
}

function markup({ app, css = new Uint8Array(), icon, connect }, key) {
  const plugin = connect
    ? `${transport.toString()},${virtualCamera.toString()}`
    : "";
  const test = b64(
    new TextEncoder().encode(`(${drive.toString()})(${plugin})`),
  );
  if (icon)
    app = new TextEncoder().encode(
      new TextDecoder()
        .decode(app)
        .replaceAll(
          "/appstore/img/icon.svg",
          "data:image/svg+xml;base64," + b64(icon),
        ),
    );
  const policy = `<!doctype html><meta charset="utf-8"><meta http-equiv="Content-Security-Policy" content="default-src 'none'; script-src data: 'wasm-unsafe-eval'; style-src data: 'unsafe-inline'; img-src data:; worker-src 'none'; connect-src 'none'; frame-src 'none'; base-uri 'none'; form-action 'none'"><meta name="referrer" content="no-referrer">`;
  // The surrounding opaque document's frame-src policy also restricts
  // navigation of its child. Only generated markup and data URLs enter it.
  const inner =
    policy +
    `<link rel="stylesheet" href="data:text/css;base64,${b64(css)}"><div id="root"></div><script data-key="${key}" src="data:text/javascript;base64,${test}"></script><script type="module" src="data:text/javascript;base64,${b64(app)}"></script>`;
  return (
    policy +
    '<style>body{margin:0}iframe{width:100vw;height:100vh;border:0}</style><iframe sandbox="allow-scripts allow-forms" srcdoc="' +
    inner.replaceAll('"', "&quot;") +
    '"></iframe>'
  );
}

// Chromium may invoke Window message listeners in registration order even
// during capture. Install the filter before the editor attaches its handlers.
// Every other broker must still authenticate the source of its own requests.
const frames = new Map();
const retired = new WeakSet();
if (typeof window !== "undefined")
  window.addEventListener(
    "message",
    (event) => {
      if (event.origin !== "null" || !event.source) return;
      let source = event.source;
      try {
        for (let i = 0; source && source !== window && i < 32; i++) {
          if (retired.has(source)) {
            event.stopImmediatePropagation();
            return;
          }
          const receive = frames.get(source);
          if (receive) {
            event.stopImmediatePropagation();
            // Only the direct child of the outer sandbox may transfer the channel.
            if (i === 1) receive(event);
            return;
          }
          source = source.parent;
        }
      } catch {
        /* Detached browsing context. Never accept a handshake from it. */
      }
    },
    true,
  );

// Never forward arbitrary frame messages. The controller owns the user,
// session and request IDs on the worker, including all approval decisions.
function connectApp(port, output) {
  const connection = output.connect((m) => {
    if (["reply", "live", "live-end"].includes(m.type)) port.postMessage(m);
  });
  port.onmessage = async ({ data: m }) => {
    if (!m) return;
    const { type, id } = m;
    let request;
    if (type === "choose") request = { type };
    else if (!Number.isSafeInteger(id) || id < 1) return;
    else if (type === "live" && m.query instanceof Uint8Array)
      request = { type, id, query: m.query };
    else if (type === "stop") request = { type, id };
    else if (type === "call" && typeof m.method === "string")
      request = { type, id, method: m.method, args: m.args };
    else if (
      type === "pass" &&
      output.account === "tickets" &&
      [
        "key",
        "status",
        "reconcile",
        "sync",
        "suspend",
        "remove",
        "show",
        "camera",
      ].includes(m.op)
    )
      request = { type, id, op: m.op, fields: m.fields };
    try {
      if (!request) throw Error("Unsupported test app request.");
      await connection.send(request);
    } catch (err) {
      const message = clean(err.message);
      if (type === "live") port.postMessage({ type: "live-end", id, message });
      else if (type === "call" || type === "pass")
        port.postMessage({ type: "reply", id, error: message });
    }
  };
  return () => {
    port.onmessage = null;
    port.close();
    connection.close();
  };
}

function mount(output, signal) {
  const key = crypto.randomUUID();
  const frame = document.createElement("iframe");
  frame.title = "Isolated agent preview";
  frame.setAttribute("sandbox", "allow-scripts allow-forms");
  frame.referrerPolicy = "no-referrer";
  frame.tabIndex = -1;
  frame.setAttribute("aria-hidden", "true");
  frame.style.cssText =
    "position:fixed;top:0;left:-12000px;width:1080px;height:820px;pointer-events:none;border:0";
  frame.srcdoc = markup(output, key);
  let port, ready, failed, disconnect, inner;
  const linked = new Promise((resolve, reject) => {
    ready = resolve;
    failed = reject;
  });
  const listener = (event) => {
    if (
      port ||
      event.data !== key ||
      event.ports.length !== (output.connect ? 2 : 1)
    )
      return;
    inner = event.source;
    port = event.ports[0];
    try {
      if (output.connect) disconnect = connectApp(event.ports[1], output);
      ready();
    } catch (err) {
      event.ports[1]?.close();
      failed(err);
    }
  };
  const timer = setTimeout(
    () => failed(Error("Preview startup timed out.")),
    10000,
  );
  const stop = () => failed(signal.reason);
  signal.addEventListener("abort", stop, { once: true });
  document.body.append(frame);
  const outer = frame.contentWindow;
  frames.set(outer, listener);
  const dispose = () => {
    clearTimeout(timer);
    frames.delete(outer);
    retired.add(outer);
    if (inner) retired.add(inner);
    signal.removeEventListener("abort", stop);
    port?.close();
    frame.remove();
    disconnect?.();
  };
  const act = async (step, abortSignal) => {
    await linked;
    clearTimeout(timer);
    signal.removeEventListener("abort", stop);
    abortSignal.throwIfAborted();
    if (step.action === "viewport") {
      frame.style.width = step.value === "phone" ? "390px" : "1080px";
      frame.style.height = step.value === "phone" ? "844px" : "820px";
      step = { action: "inspect" };
    }
    const raw = await new Promise((resolve, reject) => {
      const finish = (err, data) => {
        abortSignal.removeEventListener("abort", abort);
        clearTimeout(timeout);
        port.onmessage = null;
        port.onmessageerror = null;
        if (err) reject(err);
        else resolve(data);
      };
      const timeout = setTimeout(
        () => finish(Error("Preview stopped responding.")),
        8000,
      );
      const abort = () => finish(abortSignal.reason);
      abortSignal.addEventListener("abort", abort, { once: true });
      port.onmessage = (event) => finish(null, event.data);
      port.onmessageerror = () => finish(Error("Unreadable preview reply."));
      port.postMessage(step);
    });
    if (typeof raw !== "string" || raw.length > 20000)
      throw Error("Invalid preview reply.");
    return JSON.parse(raw);
  };
  return { act, dispose };
}

export function createPreview(chain) {
  let source, output, frame, active;
  function unmount() {
    frame?.dispose();
    frame = output = source = undefined;
  }
  function dispose() {
    active?.abort();
    unmount();
  }
  async function run(tree, request = {}, signal) {
    if (active) throw Error("A preview step is already running.");
    const steps = stepsOf(request);
    const controller = (active = new AbortController());
    const abort = () => controller.abort(signal.reason);
    const stop = controller.signal;
    signal?.addEventListener("abort", abort, { once: true });
    let snapshot,
      completed = 0;
    try {
      signal?.throwIfAborted();
      if (source !== tree) unmount();
      const view = await chain?.preview(tree, stop);
      stop.throwIfAborted();
      if (
        view?.session !== output?.session ||
        view?.user !== output?.user ||
        view?.account !== output?.account
      )
        unmount();
      if (!output) {
        output = view ?? (await build(tree, stop));
        stop.throwIfAborted();
        source = tree;
      }
      for (const step of steps) {
        stop.throwIfAborted();
        if (step.action === "reload") {
          frame?.dispose();
          frame = undefined;
        }
        frame ??= mount(output, stop);
        snapshot = await frame.act(
          step.action === "reload" ? { action: "inspect" } : step,
          stop,
        );
        if (snapshot.failure) break;
        completed++;
      }
      stop.throwIfAborted();
      if (!snapshot.failure) {
        // Only observations cross back from the project. In particular the
        // project cannot introduce its own receipt, mode, user or approval.
        const { title, text, controls, errors, console, omitted, viewport } =
          snapshot;
        return {
          mode: output.mode,
          ...(view ? { account: view.account, user: view.user } : {}),
          steps: completed,
          untrusted: true,
          title,
          text,
          errors,
          console,
          viewport,
          omitted,
          controls,
        };
      }
    } catch (e) {
      dispose();
      throw e;
    } finally {
      active = undefined;
      signal?.removeEventListener("abort", abort);
    }
    // An invalid target does not destroy other data already entered.
    throw Error(
      "Preview step " + (completed + 1) + " failed. " + clean(snapshot.failure),
    );
  }
  return { run, dispose };
}
