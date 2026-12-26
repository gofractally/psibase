import { renderReport } from "./efficiency.mjs";
import { buildThreads } from "./build-jobs.mjs";
import { homeShell } from "./home-shell.mjs";
import { createPassBroker, virtualCamera } from "./pass-broker.mjs";

// This function is serialized into the opaque-origin app iframe. Its private
// port only reaches this test session. No vault, Files, deployment or IDE API.
export function transport(camera, opening) {
  let next = 0;
  const channel = new MessageChannel(),
    port = channel.port1,
    pending = new Map(),
    subs = new Map();
  const send = port.postMessage.bind(port);
  const request = (fields) =>
    new Promise((resolve, reject) => {
      const id = ++next;
      pending.set(id, { resolve, reject });
      send({ ...fields, id });
    });
  port.onmessage = ({ data: m }) => {
    if (m.type === "inspect") {
      const { step, nonce } = m;
      const visible = (x) =>
        x.getClientRects().length &&
        !x.closest("[inert],[hidden]") &&
        !x.disabled;
      const clean = (x) => (x.innerText || "").trim().replace(/\s+/g, " ");
      if (step.see && document.body.innerText.includes(step.see))
        send({ type: "found", nonce });
      if (step.click) {
        const options = [...document.querySelectorAll("a,button")].filter(
          visible,
        );
        const target =
          options.find((x) => clean(x) === step.click) ||
          options.find((x) => clean(x).includes(step.click));
        if (target) {
          target.click();
          send({ type: "found", nonce });
        }
      }
      if (step.fill && typeof step.fill.value === "string") {
        const inputs = [...document.querySelectorAll("input,textarea")].filter(
          visible,
        );
        const target = inputs.find((x) =>
          [x.name, x.id, x.placeholder, x.getAttribute("aria-label")].includes(
            step.fill.name,
          ),
        );
        if (target) {
          const set = Object.getOwnPropertyDescriptor(
            Object.getPrototypeOf(target),
            "value",
          ).set;
          set.call(target, step.fill.value);
          target.dispatchEvent(new Event("input", { bubbles: true }));
          send({ type: "found", nonce });
        }
      }
      return;
    }
    if (m.type === "live" || m.type === "live-end") opening?.delete(m.id);
    if (m.type === "live") subs.get(m.id)?.item(m);
    if (m.type === "live-end") {
      const sub = subs.get(m.id);
      subs.delete(m.id);
      sub?.end(m.message);
    }
    if (m.type === "reply") {
      const task = pending.get(m.id);
      pending.delete(m.id);
      if (m.error) task?.reject(new Error(m.error));
      else task?.resolve(m.value);
    }
  };
  const plugin = {
    call: (method, args = {}) => request({ type: "call", method, args }),
    live(query, item, end = () => {}) {
      const id = ++next;
      subs.set(id, { item, end });
      opening?.add(id);
      send({ type: "live", query, id });
      return () => {
        opening?.delete(id);
        subs.delete(id);
        send({ type: "stop", id });
      };
    },
    // Account switches end this entire document and all its subscriptions.
    onSession: () => () => {},
  };
  globalThis.psiPreview = {
    clientPlugin: () => plugin,
    dock: {
      visible: () => !document.hidden,
      onVisibility(fn) {
        document.addEventListener("visibilitychange", fn);
        return () => document.removeEventListener("visibilitychange", fn);
      },
    },
    account: { switchTo: () => send({ type: "choose" }) },
    async home(op, fields) {
      const reply = await request({ type: "pass", op, fields });
      if (op === "camera") camera(reply);
      return reply;
    },
  };
  addEventListener("click", (e) => {
    const a = e.target.closest?.("a[href^='#']");
    if (!a || e.defaultPrevented) return;
    e.preventDefault();
    location.hash = a.getAttribute("href");
  });
  return channel.port2;
}

// Run before the app in its opaque sandbox. Give the IDE a distinct port for
// text output. A console record never becomes a plugin or worker request.
function connect(transport, camera) {
  const script = document.currentScript;
  const key = script.dataset.key;
  script.remove();
  const app = transport(camera);
  if (camera) return parent.postMessage(key, "*", [app]);
  const { port1, port2 } = new MessageChannel();
  const send = port1.postMessage.bind(port1);
  let sent = 0;
  const now = Date.now;
  let since = now();
  function text(value) {
    if (value instanceof Error) return value.message;
    if (ArrayBuffer.isView(value)) return "[" + value.byteLength + " bytes]";
    if (value == null || typeof value !== "object") return String(value);
    const fields = [];
    for (const key in value) {
      const own = Object.getOwnPropertyDescriptor(value, key);
      if (!own) continue;
      const v = own.value;
      fields.push(
        key.slice(0, 32) +
          "=" +
          (own.get
            ? "[getter]"
            : v && typeof v === "object"
              ? "…"
              : String(v).slice(0, 80)),
      );
      if (fields.length === 4) break;
    }
    return "{" + fields.join(", ") + "}";
  }
  const output = (level, args) => {
    try {
      if (now() - since >= 1000) {
        sent = 0;
        since = now();
      }
      if (++sent > 40) return;
      send({ level, text: args.slice(0, 6).map(text).join(" ").slice(0, 512) });
    } catch {
      // A proxy or an unusual console value must not interrupt the app.
    }
  };
  for (const level of ["log", "info", "warn", "error", "debug"]) {
    const original = console[level].bind(console);
    console[level] = (...args) => {
      output(level, args);
      original(...args);
    };
  }
  addEventListener(
    "error",
    (e) => output("error", [e.message || "Resource failed to load."]),
    true,
  );
  addEventListener("unhandledrejection", (e) => output("error", [e.reason]));
  addEventListener("securitypolicyviolation", (e) =>
    output("warn", ["Preview blocked", e.violatedDirective]),
  );
  for (const name of ["click", "auxclick"])
    addEventListener(
      name,
      (e) => {
        const link = e.target.closest?.("a[href],area[href]");
        if (link && !link.matches('a[href^="#"]')) e.preventDefault();
      },
      true,
    );
  parent.parent.postMessage(key, "*", [app, port2]);
}

const plain = (s) =>
  s
    .slice(0, 512)
    .replace(/[\x00-\x1f\x7f-\x9f\u2028-\u202e\u2066-\u2069]/g, " ");
const tickets = (build) => build.account === "tickets";
const view = (build) => (tickets(build) ? build.preview : build.nativeView);
const title = (build) => (tickets(build) ? "Tickets" : "@" + build.account);

const el = (tag, name, text) => {
  const node = document.createElement(tag);
  node.className = name;
  if (text) node.textContent = text;
  return node;
};
const $ = (id) => document.getElementById(id);
const explain = {
  alice: "Organizer",
  bob: "Buyer",
  carol: "Buyer",
  door: "Usher",
  other: "Visitor",
};
function walletAddress({ trustee, beneficiary, kind, tag }) {
  const address = "@" + trustee;
  if (trustee === beneficiary && !kind) return address;
  return (
    address + " for @" + beneficiary + " (kind " + kind + ", tag " + tag + ")"
  );
}
const summary = (app, row, funds) => {
  if (app === "tokens") {
    const by =
      "Requested by @" +
      row.asker +
      (row.sender === row.asker ? "" : " through @" + row.sender);
    if (row.what === "balances")
      return [
        "Share @" + row.user + "’s test balances?",
        by,
        "This shares balances, pending transfers, and accepted and rejected tokens for this session.",
      ];
    if (row.what === "accept")
      return ["Accept token #" + row.token + " for @" + row.user + "?", by];
    if (row.what === "permission")
      return [
        "Allow repeated payments of token #" + row.token + "?",
        by,
        "From @" + row.user + " to @" + row.sender + " for this session.",
        "Up to " +
          row.standing.each +
          " per payment and " +
          row.standing.total +
          " total in any " +
          row.standing.days +
          " days.",
      ];
    return [
      funds?.token === row.token && funds.symbol
        ? "Pay " +
          row.amount +
          " " +
          funds.symbol.toUpperCase() +
          " (token #" +
          row.token +
          ")?"
        : "Pay " + row.amount + " of token #" + row.token + "?",
      by,
      "From " + walletAddress(row.from) + " to " + walletAddress(row.to),
      row.memo,
    ];
  }
  const what = {
    accept: "Accept",
    offer: "Offer",
    withdraw: "Withdraw the offer for",
  };
  return [
    (what[row.operation] || row.operation) +
      " NFT #" +
      row.nft +
      (row.to ? " to @" + row.to : "") +
      "?",
    row.memo,
    "@" + row.account + " · Requested by @" + row.app,
  ];
};
const b64 = (b) => {
  let s = "";
  for (let i = 0; i < b.length; i += 8192)
    s += String.fromCharCode(...b.subarray(i, i + 8192));
  return btoa(s);
};
export function playground({ say }) {
  const mount = $("frame"),
    bar = $("sandbox-tools"),
    who = $("test-user"),
    stats = $("stats"),
    expand = $("widen"),
    consolePanel = $("app-console"),
    consoleOutput = $("console-output"),
    status = $("lab-status-line");
  let scripted = null,
    proof = [],
    found = "",
    outcome = "";
  let worker,
    passes,
    port,
    consolePort,
    key,
    serial = 0,
    funds,
    frame,
    session = 0,
    account = "bob",
    receipt = 0,
    reads = 0,
    lives = 0,
    payload,
    project,
    active = false,
    timer,
    modal;
  const send = (m) => worker?.postMessage(
    m.type === "boot" ? { lab: m, buildThreads: buildThreads() } : { lab: m },
  );
  const ids = new Map(),
    routes = new Map();
  function balance(name) {
    if (!name || !funds?.balances || tickets(payload)) return "";
    return (
      " · " +
      (funds.balances[name] / 10 ** funds.precision).toFixed(funds.precision) +
      " " +
      funds.symbol.toUpperCase()
    );
  }
  const report = () => {
    status.textContent =
      "Local · #" +
      receipt +
      " · " +
      reads +
      (reads === 1 ? " read · " : " reads · ") +
      lives +
      (lives === 1 ? " live answer" : " live answers") +
      balance(account);
  };
  const closeModal = () => {
    modal?.remove();
    modal = null;
  };
  function prompt(title, words, options, action) {
    closeModal();
    const d = (modal = el("dialog", "sim-modal"));
    const buttons = el("div", "sim-options");
    const click = (v) => {
      if (modal !== d) return;
      closeModal();
      action(v);
    };
    for (const [key, name, primary] of options) {
      const button = el("button", primary ? "primary" : "", name);
      button.onclick = () => click(key);
      buttons.append(button);
    }
    d.oncancel = (e) => {
      e.preventDefault();
      click(null);
    };
    const h = el("h2", "", title);
    h.id = "sim-question";
    d.setAttribute("aria-labelledby", h.id);
    d.append(
      el("small", "", "PSIDE   /   LOCAL TEST CHAIN"),
      h,
      ...words.filter(Boolean).map((w) => el("p", "", w)),
      buttons,
    );
    document.body.append(d);
    d.showModal();
  }
  function closePage() {
    outcome = "";
    ++session;
    clearTimeout(timer);
    port?.close();
    port = null;
    key = null;
    ids.clear();
    routes.clear();
    consolePort?.close();
    consolePort = null;
    consoleOutput.textContent = "";
    $("console-count").textContent = "";
    closeModal();
    frame?.remove();
    frame = null;
    active = false;
  }
  function end() {
    renderReport("data-efficiency");
    scripted = null;
    closePage();
    worker?.terminate();
    worker = null;
    passes?.dispose();
    passes = null;
    project = null;
    hide();
  }
  function hide() {
    bar.hidden = expand.hidden = status.hidden = consolePanel.hidden = true;
    $("preview").classList.remove("wide");
    expand.textContent = "Expand";
    stats.hidden = false;
  }
  const message = (title, text) => {
    const block = el("div", "message");
    block.append(el("strong", "", title), el("div", "", text));
    mount.replaceChildren(block);
  };
  function fault(text) {
    closePage();
    worker?.terminate();
    worker = null;
    passes?.dispose();
    passes = null;
    say("Test chain · " + text);
    message(
      "Test session stopped",
      text + " Use Reset to start a fresh chain.",
    );
    who.disabled = $("wallet").disabled = true;
    status.textContent = "Stopped";
  }
  function open() {
    closePage();
    active = true;
    const at = session;
    const legacy = tickets(payload);
    key = crypto.randomUUID();
    who.value = account;
    $("wallet").hidden = !legacy;
    $("wallet").disabled = !account;
    consolePanel.hidden = legacy;
    passes?.switchAccount(account);
    const next = (frame = el("iframe", "test-frame"));
    next.title = title(payload) + " · Local test chain";
    next.setAttribute("sandbox", "allow-scripts allow-forms");
    next.setAttribute("referrerpolicy", "no-referrer");
    const src = `(${connect.toString()})(${transport.toString()},${legacy ? virtualCamera.toString() : "null"})`;
    const url = (type, data) => "data:" + type + ";base64," + b64(data);
    const script = (data) =>
      '<script type="module" src="' +
      url("text/javascript", data) +
      '"></script>';
    const site = payload.files;
    const icon = url(
      "image/svg+xml",
      site.get("appstore/img/icon.svg") || new Uint8Array(),
    );
    const js = new TextDecoder()
      .decode(view(payload))
      .replaceAll("/appstore/img/icon.svg", icon);
    const policy =
      "default-src 'none'; script-src data: 'wasm-unsafe-eval'; style-src data: 'unsafe-inline'; img-src data:; media-src blob:; worker-src 'none'; connect-src 'none'; frame-src 'none'; base-uri 'none'; form-action 'none'";
    const head =
      '<!doctype html><meta charset="utf-8"><meta http-equiv="Content-Security-Policy" content="' +
      policy +
      '"><meta name="referrer" content="no-referrer">';
    const boot =
      '<script data-key="' +
      key +
      '" src="' +
      url("text/javascript", new TextEncoder().encode(src)) +
      '"></script>';
    const page = new TextDecoder()
      .decode(site.get("site/index.html"))
      .replaceAll("/appstore/img/icon.svg", icon)
      .replace(
        "./app.css",
        url("text/css", site.get("site/app.css") || new Uint8Array()),
      )
      .replace('<script type="module" src="./app.js"></script>', () =>
        script(new TextEncoder().encode(js)),
      );
    send({ type: "start", user: account, session });
    const inner = head + boot + page;
    // The outer frame's policy prevents a service-v1 app from navigating
    // itself to a network URL. The inner page still runs at an opaque origin.
    next.srcdoc = legacy
      ? inner
      : head +
        "<style>body{margin:0}iframe{display:block;width:100vw;height:100vh;border:0}</style>" +
        '<iframe title="App preview" sandbox="allow-scripts allow-forms" srcdoc="' +
        inner.replaceAll("&", "&amp;").replaceAll('"', "&quot;") +
        '"></iframe>';
    mount.replaceChildren(
      homeShell({
        frame: next,
        icon,
        account: payload.account,
        name: payload.name,
        user: account,
        choose,
        browse: passes ? () => passes.browse() : undefined,
      }),
    );
    report();
    timer = setTimeout(() => {
      if (at === session)
        fault(title(payload) + " did not answer within 30 seconds.");
    }, 30000);
  }
  function change(user) {
    if (user === null || !worker) return;
    account = user;
    open();
  }
  function choose() {
    if (modal || !active) return;
    prompt(
      "Switch test account",
      [
        tickets(payload)
          ? "Each account has its own tickets and test balance."
          : "Switching accounts keeps the test ledger and clears local permissions.",
      ],
      [...who.options].map((o) => [
        o.value,
        o.textContent + balance(o.value),
        o.value === account,
      ]),
      change,
    );
  }
  function receive(event) {
    const { source, data, ports } = event;
    if (!active || !frame || event.origin !== "null" || !source) return;
    const outer = frame.contentWindow;
    const legacy = tickets(payload);
    if (!outer || source !== (legacy ? outer : outer[0])) return;
    // This app gets only the ports established before its code started.
    event.stopImmediatePropagation();
    if (port || data !== key || ports.length !== (legacy ? 1 : 2)) return;
    key = null;
    const channel = (port = ports[0]),
      at = session;
    if (!legacy) {
      clearTimeout(timer); // Apps with no initial live query are valid too.
      consolePort = ports[1];
      const lines = [];
      consolePort.onmessage = ({ data }) => {
        if (
          at !== session ||
          port !== channel ||
          !data ||
          !["log", "info", "warn", "error", "debug"].includes(data.level) ||
          typeof data.text !== "string"
        )
          return;
        lines.push(data.level + "  " + plain(data.text));
        if (lines.length > 60) lines.shift();
        $("console-count").textContent = String(lines.length);
        consoleOutput.textContent = lines.join("\n");
        consoleOutput.scrollTop = consoleOutput.scrollHeight;
      };
    }
    channel.onmessage = async ({ data: m }) => {
      if (at !== session || port !== channel || !m) return;
      if (m.type === "found" && scripted && m.nonce === scripted.nonce)
        found = m.nonce;
      if (m.type === "choose") return choose();
      const { type, id } = m;
      if (!Number.isSafeInteger(id) || id < 1) return;
      if (type === "stop") {
        const n = ids.get(id);
        if (routes.get(n)?.live) {
          ids.delete(id);
          routes.delete(n);
          send({ type, id: n, session: at });
        }
        return;
      }
      if (ids.has(id)) return;
      const live = type === "live";
      if (!live && type !== "call" && type !== "pass") return;
      if (
        ids.size >= 128 ||
        (live && !(m.query instanceof Uint8Array)) ||
        (type === "call" && typeof m.method !== "string")
      ) {
        const reason = "Invalid test request or too many requests in progress.";
        return channel.postMessage(
          live
            ? { type: "live-end", id, message: reason }
            : { type: "reply", id, error: reason },
        );
      }
      // Never pass along a frame's account, session, sequence, decision, or
      // request ID. Only this controller maps replies to the current frame.
      const n = ++serial;
      ids.set(id, n);
      if (type === "pass") {
        try {
          if (
            !passes ||
            ![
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
            throw Error("Passes are available only in Tickets.");
          const value = await passes.request(account, {
            ...m.fields,
            op: m.op,
          });
          if (at === session) channel.postMessage({ type: "reply", id, value });
        } catch (err) {
          if (at === session)
            channel.postMessage({ type: "reply", id, error: err.message });
        } finally {
          if (at === session) ids.delete(id);
        }
        return;
      }
      routes.set(n, { id, live });
      send(
        live
          ? { type, id: n, session: at, query: m.query }
          : { type, id: n, session: at, method: m.method, args: m.args },
      );
    };
  }
  addEventListener("message", receive, true);
  function boot(seed = true) {
    const legacy = tickets(payload);
    seed = legacy && seed;
    end();
    project = payload;
    funds = null;
    $("wallet").hidden = !legacy;
    bar.hidden = expand.hidden = status.hidden = false;
    stats.hidden = true;
    who.disabled = $("wallet").disabled = true;
    message(
      "Starting " + title(payload) + "…",
      "Preparing local services and your test accounts.",
    );
    reads = lives = 0;
    status.textContent = "Starting test chain…";
    if (!view(payload))
      return fault(payload.previewError || "No preview available.");
    passes = legacy ? createPassBroker() : null;
    worker =
      globalThis.startPsiWorker?.() ??
      new Worker(new URL("./worker.mjs", import.meta.url), { type: "module" });
    const current = worker;
    timer = setTimeout(() => {
      if (current === worker) fault("Local chain startup timed out.");
    }, 30000);
    worker.onmessage = ({ data: { lab: m } }) => {
      if (
        worker !== current ||
        !m ||
        (m.session != null && m.session !== session)
      )
        return;
      if (m.type === "efficiency") return renderReport("data-efficiency",m.report);
      if (m.type === "fault") return fault(m.message);
      if (m.type === "boot") {
        clearTimeout(timer);
        receipt = m.block;
        funds = m;
        report();
        who.replaceChildren(
          ...m.accounts.map(
            (a) => new Option("@" + a + (seed ? " · " + explain[a] : ""), a),
          ),
        );
        who.add(new Option("Signed out", ""));
        who.disabled = $("wallet").disabled = false;
        say(
          "Home · " +
            m.accounts.length +
            (legacy
              ? " test accounts · token #1 · 100.00 each"
              : " test accounts each start with " +
                (m.balances.alice / 10 ** m.precision).toFixed(m.precision) +
                " test PSI"),
        );
        if (seed) say("Winter market · @alice organizes · @door checks in");
        open();
      } else if (m.type === "log") {
        if (!m.line.includes("fuel is not kept up:"))
          say(
            (m.session != null && !legacy ? "Plugin · " : "") + plain(m.line),
          );
      } else if (m.type === "approval") {
        const [title, ...body] = summary(m.app, m.row, legacy ? null : funds);
        const confirm =
          m.app === "nft"
            ? "Allow once"
            : {
                payment: "Pay once",
                accept: "Accept token",
                balances: "Share for this session",
                permission: "Allow repeated payments",
              }[m.row.what];
        const forSession = session;
        prompt(
          title,
          body,
          [
            [false, "Decline"],
            [true, confirm, true],
          ],
          (allow) =>
            send({
              type: "decision",
              id: m.id,
              allow: !!allow,
              session: forSession,
            }),
        );
        modal.dataset.app = m.app;
        modal.dataset.request = m.id;
      } else if (m.type === "dismiss") {
        if (modal?.dataset.app === m.app && modal.dataset.request === m.id)
          closeModal();
      } else if (m.type === "rpc") {
        reads++;
        report();
      } else if (m.type === "receipt") {
        receipt = m.block;
        funds = m;
        if (scripted) proof.push(...m.methods);
        say(
          "#" +
            m.block +
            " @" +
            account +
            " · " +
            m.methods.join(" → ") +
            " · " +
            m.count +
            (m.count === 1 ? " event" : " events"),
        );
        report();
      } else if (
        m.type === "live" ||
        m.type === "live-end" ||
        m.type === "reply"
      ) {
        const route = routes.get(m.id);
        if (!route || route.live !== (m.type !== "reply")) return;
        if (m.type !== "live") {
          ids.delete(route.id);
          routes.delete(m.id);
        }
        if (m.type === "live") {
          clearTimeout(timer);
          lives++;
          report();
        }
        if (m.type === "live-end" || m.error) {
          clearTimeout(timer);
          say(
            title(payload) +
              " · " +
              plain(m.message || m.error || "Query ended"),
          );
        }
        port?.postMessage({ ...m, id: route.id });
      }
    };
    worker.onerror = (e) => {
      if (worker === current)
        fault(e.message || "Could not start browser worker.");
    };
    send({
      type: "boot",
      plugin: payload.files.get("client/client-plugin.wasm"),
      services: serviceFiles(payload),
      account: payload.account,
      seed,
    });
  }
  who.onchange = () => {
    scripted = null;
    change(who.value);
  };
  $("wallet").onclick = () => {
    if (account) passes?.browse();
    else who.focus();
  };
  $("reset-lab").onclick = () =>
    prompt(
      "Reset local chain?",
      [
        tickets(payload)
          ? "This clears test transactions and saved passes. Your source files stay in the editor."
          : "This clears test transactions and permissions and restores the starting balances. Your source files stay in the editor.",
      ],
      !tickets(payload)
        ? [
            [null, "Cancel"],
            ["empty", "Reset chain", true],
          ]
        : [
            [null, "Cancel"],
            ["empty", "Empty events"],
            ["sample", "With sample", true],
          ],
      (key) => {
        if (key) boot(key === "sample");
      },
    );
  expand.onclick = () => {
    const on = $("preview").classList.toggle("wide");
    expand.textContent = on ? "Restore" : "Expand";
  };
  // Declarative script, limited to THIS test view. Only verified broker
  // presentations and the simulated camera are actionable outside the iframe.
  async function exercise(steps) {
    account = tickets(payload) ? "bob" : "alice";
    boot(true);
    const token = (scripted = { progress: "Starting UI test…" });
    proof = [];
    const wait = () => new Promise((r) => setTimeout(r, 90));
    try {
      for (const [index, step] of steps.entries()) {
        const [op, arg] = Object.entries(step)[0];
        const limit = Date.now() + 15000;
        token.progress =
          "UI test " +
          (index + 1) +
          "/" +
          steps.length +
          " · " +
          op +
          " " +
          plain(String(arg.name || arg));
        status.textContent = token.progress;
        const nonce = (token.nonce = crypto.randomUUID());
        for (;;) {
          if (scripted !== token || !worker) return;
          if (Date.now() > limit) throw Error("Timed out at " + token.progress);
          if (active && port) {
            if (op === "as") {
              if (!Array.from(who.options).some((o) => o.value === arg))
                throw Error("Unknown test account.");
              if (arg !== account) change(arg);
              break;
            }
            if (op === "receipt") {
              const next = proof.indexOf(arg);
              if (next >= 0) {
                proof = proof.slice(next + 1);
                break;
              }
            } else if (op === "approve" || op === "decline") {
              if (modal?.dataset.app === arg) {
                modal
                  .querySelector(
                    op === "approve" ? ".primary" : "button:not(.primary)",
                  )
                  .click();
                break;
              }
            } else if (op === "pass") {
              const button = document.querySelector(
                arg === "capture"
                  ? "dialog.psi-pass:has(svg) .psi-pass-top button"
                  : "dialog.psi-pass .psi-pass-scan",
              );
              if (button && !button.disabled) {
                button.click();
                break;
              }
            } else {
              if (found === nonce) break;
              port.postMessage({ type: "inspect", nonce, step });
            }
          }
          await wait();
        }
        say(token.progress + " ✓");
        await wait();
      }
      outcome = "UI test passed · " + steps.length + " steps · #" + receipt;
    } catch (err) {
      outcome = err.message;
    } finally {
      if (scripted === token) {
        scripted = null;
        say(outcome);
        status.textContent = outcome;
        if (modal?.dataset.app) modal.querySelector("button")?.click();
      }
    }
  }
  return {
    test(raw) {
      const steps = JSON.parse(new TextDecoder().decode(raw));
      if (!Array.isArray(steps) || !steps.length || steps.length > 128)
        throw Error("Use 1–128 Home UI steps.");
      for (const step of steps) {
        const [op, arg] = Object.entries(step)[0] || [];
        if (
          Object.keys(step).length !== 1 ||
          ![
            "as",
            "click",
            "see",
            "approve",
            "decline",
            "receipt",
            "pass",
            "fill",
          ].includes(op) ||
          (op === "fill"
            ? typeof arg?.name !== "string" || typeof arg.value !== "string"
            : typeof arg !== "string") ||
          (op === "pass" &&
            (!tickets(payload) || (arg !== "capture" && arg !== "scan")))
        )
          throw Error("Invalid Home UI step.");
      }
      prompt(
        "Run " + steps.length + " UI steps?",
        [
          "This resets the local chain and automatically answers scripted test approvals. No live accounts or funds are used.",
        ],
        [
          [false, "Cancel"],
          [true, "Run UI test", true],
        ],
        (go) => {
          if (go) exercise(steps);
        },
      );
    },
    expand() {
      if (!$("preview").classList.contains("wide")) expand.click();
    },
    show(result) {
      scripted = null;
      if (!view(result)) {
        $("ui-test").hidden = true;
        const info = result.previewError || "The local preview is unavailable.";
        message("Preview unavailable", info);
        say("Preview · " + info);
        return;
      }
      if (payload?.account !== result.account)
        account = tickets(result) ? "bob" : "alice";
      payload = result;
      if (project && worker && sameRuntime(project, result)) {
        project = result;
        bar.hidden = expand.hidden = status.hidden = false;
        stats.hidden = true;
        open();
        report();
      } else boot();
    },
    pause() {
      scripted = null;
      if (active) {
        send({ type: "suspend", session });
        closePage();
        passes?.switchAccount("");
        hide();
      } else if (!bar.hidden) end();
    },
    end,
  };
}
const servicesOf = (build) =>
  tickets(build)
    ? ["tickets", "tickets+1", "verify-tkt"]
    : [build.account, build.account + "+1"];
const servicePath = (name) => "server/" + name + ".wasm";

function serviceFiles(build) {
  const { files } = build;
  const serviceNames = servicesOf(build);
  if (!serviceNames.some((name) => files.has(servicePath(name)))) return;
  // Forward even an incomplete build so the worker refuses to run stale code.
  return Object.fromEntries(
    serviceNames.map((name) => [name, files.get(servicePath(name))]),
  );
}

function sameRuntime(a, b) {
  if (a.account !== b.account) return false;
  // Preserve the ledger across UI-only edits. A changed client or service
  // requires a new session so no prior instance can handle its actions.
  for (const path of [
    "client/client-plugin.wasm",
    ...servicesOf(b).map(servicePath),
  ]) {
    const x = a.files.get(path),
      y = b.files.get(path);
    if (!x && !y && path.startsWith("server/")) continue;
    if (!x || !y || x.length !== y.length || !x.every((n, i) => n === y[i]))
      return false;
  }
  return true;
}
