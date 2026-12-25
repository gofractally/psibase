import { homeShell } from "./home-shell.mjs";
import { createPassBroker, virtualCamera } from "./pass-broker.mjs";

// This function is serialized into the opaque-origin app iframe. Its private
// port only reaches this test session. No vault, Files, deployment or IDE API.
function transport(camera) {
  let next = 0;
  const channel = new MessageChannel(),
    port = channel.port1,
    pending = new Map(),
    subs = new Map();
  const send = (m) => port.postMessage(m);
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
          [x.name, x.placeholder, x.getAttribute("aria-label")].includes(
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
      send({ type: "live", query, id });
      return () => {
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
  parent.postMessage({ psiTickets: true }, "*", [channel.port2]);
}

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
const summary = (app, row) => {
  if (app === "tokens")
    return [
      "Pay " + row.amount + " of token #" + row.token + "?",
      row.memo,
      "From @" + row.user + " to @" + row.to.trustee,
    ];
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
    status = $("lab-status-line");
  let scripted = null,
    proof = [],
    found = "",
    outcome = "";
  let worker,
    passes,
    port,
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
  const send = (m) => worker?.postMessage({ lab: m });
  const report = () => {
    status.textContent =
      "Local · #" +
      receipt +
      " · " +
      reads +
      " reads · " +
      lives +
      (lives === 1 ? " live answer" : " live answers");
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
    closeModal();
    frame?.remove();
    frame = null;
    active = false;
  }
  function end() {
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
    bar.hidden = expand.hidden = status.hidden = true;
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
    who.value = account;
    $("wallet").disabled = !account;
    passes.switchAccount(account);
    const next = (frame = el("iframe", "test-frame"));
    next.title = "Tickets · Local test chain";
    next.setAttribute("sandbox", "allow-scripts allow-forms");
    next.setAttribute("referrerpolicy", "no-referrer");
    const src =
      "(" + transport.toString() + ")(" + virtualCamera.toString() + ")";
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
      .decode(payload.preview)
      .replaceAll("/appstore/img/icon.svg", icon);
    const policy =
      "default-src 'none'; script-src data: 'wasm-unsafe-eval'; style-src data: 'unsafe-inline'; img-src data:; media-src blob:; base-uri 'none'; form-action 'none'";
    const page = new TextDecoder()
      .decode(site.get("site/index.html"))
      .replaceAll("/appstore/img/icon.svg", icon)
      .replace(
        "./app.css",
        url("text/css", site.get("site/app.css") || new Uint8Array()),
      )
      .replace(
        '<script type="module" src="./app.js"></script>',
        () =>
          script(new TextEncoder().encode(src)) +
          script(new TextEncoder().encode(js)),
      );
    send({ type: "start", user: account, session });
    next.srcdoc =
      '<meta http-equiv="Content-Security-Policy" content="' +
      policy +
      '">' +
      page;
    mount.replaceChildren(
      homeShell({
        frame: next,
        icon,
        account: "tickets",
        name: payload.name,
        user: account,
        choose,
        browse: () => passes.browse(),
      }),
    );
    timer = setTimeout(() => {
      if (at === session) fault("Tickets did not answer within 30 seconds.");
    }, 30000);
  }
  function change(user) {
    if (user === null || !worker) return;
    account = user;
    open();
  }
  function choose() {
    prompt(
      "Switch test account",
      ["Each account has its own tickets and test balance."],
      [...who.options].map((o) => [
        o.value,
        o.textContent,
        o.value === account,
      ]),
      change,
    );
  }
  const receive = ({ source, data, ports }) => {
    if (
      !active ||
      !frame ||
      source !== frame.contentWindow ||
      port ||
      !data?.psiTickets ||
      ports.length !== 1
    )
      return;
    const channel = (port = ports[0]),
      at = session;
    channel.onmessage = async ({ data: m }) => {
      if (at !== session || port !== channel || !m) return;
      if (m.type === "found" && scripted && m.nonce === scripted.nonce)
        found = m.nonce;
      if (["live", "call", "stop"].includes(m.type))
        send({ ...m, session: at });
      if (m.type === "choose") choose();
      if (m.type === "pass") {
        try {
          const value = await passes.request(account, {
            ...m.fields,
            op: m.op,
          });
          if (at === session)
            channel.postMessage({ type: "reply", id: m.id, value });
        } catch (err) {
          if (at === session)
            channel.postMessage({
              type: "reply",
              id: m.id,
              error: err.message,
            });
        }
      }
    };
  };
  addEventListener("message", receive);
  function boot(seed = true) {
    end();
    project = payload;
    bar.hidden = expand.hidden = status.hidden = false;
    stats.hidden = true;
    who.disabled = $("wallet").disabled = true;
    message(
      "Starting Tickets…",
      "Preparing local services and your test accounts.",
    );
    reads = lives = 0;
    status.textContent = "Starting test chain…";
    if (!payload.preview)
      return fault(payload.previewError || "No preview available.");
    passes = createPassBroker();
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
      if (m.type === "fault") return fault(m.message);
      if (m.type === "boot") {
        clearTimeout(timer);
        receipt = m.block;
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
            " test accounts · token #1 · 100.00 each",
        );
        if (seed) say("Winter market · @alice organizes · @door checks in");
        open();
      } else if (m.type === "log") {
        if (!m.line.includes("fuel is not kept up:")) say(m.line);
      } else if (m.type === "approval") {
        const [title, ...body] = summary(m.app, m.row);
        const forSession = session;
        prompt(
          title,
          body,
          [
            [false, "Decline"],
            [true, m.app === "tokens" ? "Pay once" : "Allow once", true],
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
      } else if (m.type === "rpc") {
        reads++;
        report();
      } else if (m.type === "receipt") {
        receipt = m.block;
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
        if (m.type === "live") {
          clearTimeout(timer);
          lives++;
          report();
        }
        if (m.type === "live-end" || m.error) {
          clearTimeout(timer);
          say("Tickets · " + (m.message || m.error || "Query ended"));
        }
        port?.postMessage(m);
      }
    };
    worker.onerror = (e) => {
      if (worker === current)
        fault(e.message || "Could not start browser worker.");
    };
    send({
      type: "boot",
      plugin: payload.files.get("client/client-plugin.wasm"),
      services: serviceFiles(payload.files),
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
        "This clears test transactions and saved passes. Your source files stay in the editor.",
      ],
      [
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
    account = "bob";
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
          (arg.name || arg);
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
          (op === "pass" && arg !== "capture" && arg !== "scan")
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
    show(result) {
      scripted = null;
      if (!result.preview) {
        $("ui-test").hidden = true;
        const info = result.previewError || "The local preview is unavailable.";
        message("Preview unavailable", info);
        say("Preview · " + info);
        return;
      }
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
const serviceNames = ["tickets", "tickets+1", "verify-tkt"];
const servicePath = (name) => "server/" + name + ".wasm";

function serviceFiles(files) {
  if (!serviceNames.some((name) => files.has(servicePath(name)))) return;
  // Forward even an incomplete build so the worker refuses to run stale code.
  return Object.fromEntries(
    serviceNames.map((name) => [name, files.get(servicePath(name))]),
  );
}

function sameRuntime(a, b) {
  // Preserve the ledger across UI-only edits. A changed client or service
  // requires a new session so no prior instance can handle its actions.
  for (const path of [
    "client/client-plugin.wasm",
    ...serviceNames.map(servicePath),
  ]) {
    const x = a.files.get(path),
      y = b.files.get(path);
    if (!x && !y && path.startsWith("server/")) continue;
    if (!x || !y || x.length !== y.length || !x.every((n, i) => n === y[i]))
      return false;
  }
  return true;
}
