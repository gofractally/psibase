import { feedback } from "./efficiency.mjs";
import { buildThreads } from "./build-jobs.mjs";
// One disposable ledger per agent run. The controller is outside the iframe.
// Tool requests and frame requests never share IDs or authority.
import { compileQuery, loadSchema, readAnswer } from "./sdk/pql/pql.js";
import { createPassBroker } from "./pass-broker.mjs";

const worker = () =>
  globalThis.startPsiWorker
    ? globalThis.startPsiWorker()
    : new Worker(new URL("./worker.mjs", import.meta.url), { type: "module" });
const decode = (b) => new TextDecoder().decode(b);
const pause = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

export function createAgentChain(progress = () => {}, spawn = worker) {
  let ledger,
    serial = 0;
  function dispose() {
    ledger?.close();
    ledger = undefined;
  }
  async function ensure(tree, signal) {
    signal?.throwIfAborted();
    if (ledger?.tree === tree) return ledger;
    dispose();
    const cargo =
      tree.has("pside.json") &&
      JSON.parse(decode(tree.get("pside.json"))).cargo;
    if (!cargo) return null;
    const node = spawn();
    let built,
      boot,
      problem,
      closed = false,
      session = 0,
      user = "",
      ack,
      pending,
      receipt,
      reply,
      chosen = false,
      passes;
    const routes = new Map();
    // Home approvals refer to the invoking application, not a UI request ID.
    // Serialize plugin calls while letting live subscriptions run concurrently.
    let invocation;
    function invoke(id, method, args, send, ledgerRead = false) {
      if (invocation || pending)
        throw Error("Finish the active plugin call before starting another.");
      const route = { method, send };
      routes.set(id, route);
      invocation = route;
      reply = undefined;
      try {
        if (ledgerRead) post({ type: "ledger-query", id, query: args.query });
        else post({ type: "call", id, method, args });
      } catch (e) {
        invocation = undefined;
        routes.delete(id);
        throw e;
      }
      return route;
    }
    function close() {
      closed = true;
      node.terminate();
      passes?.dispose();
      routes.clear();
    }
    async function until(test, signal, timeout = 20000) {
      const end = Date.now() + timeout;
      for (;;) {
        signal?.throwIfAborted();
        if (closed) throw Error("Test chain closed.");
        if (problem) throw Error(problem);
        if (test()) return;
        if (Date.now() > end)
          throw Error(
            "Test chain timed out. Check the client plugin and its live query.",
          );
        await pause(15);
      }
    }
    function post(m) {
      node.postMessage({ lab: { ...m, session } });
    }
    async function control(m, signal) {
      const seq = ++serial;
      post({ ...m, seq });
      await until(() => ack?.seq === seq, signal);
      if (!ack.ok) throw Error("This request is no longer pending.");
      return ack;
    }
    node.onerror = (e) => {
      problem = e.message || "Test worker failed.";
    };
    node.onmessageerror = () => {
      problem = "Cannot decode worker message.";
    };
    node.onmessage = ({ data }) => {
      if (closed) return;
      if (data.error) problem = data.error;
      if (data.line) progress(data.line);
      if (data.result) built = data.result;
      const m = data.lab;
      if (!m || (m.session != null && m.session !== session)) return;
      if (m.type === "fault") problem = m.message;
      if (m.type === "boot") boot = m;
      if (m.type === "ack") ack = m;
      if (m.type === "approval") pending = { id: m.id, app: m.app, row: m.row };
      if (m.type === "dismiss" && pending?.id === m.id && pending.app === m.app)
        pending = undefined;
      if (m.type === "receipt") {
        const { id, block, methods, balances, trace } = m;
        receipt = {
          id,
          block,
          methods,
          balances,
          trace: trace?.slice(0, 1200),
        };
      }
      if (["reply", "live", "live-end"].includes(m.type)) {
        const target = routes.get(m.id);
        if (!target) return;
        if (m.type !== "live") routes.delete(m.id);
        if (m.type === "reply") {
          if (invocation === target) invocation = undefined;
          target.reply = reply = {
            method: target.method,
            error: m.error,
            value:
              m.value instanceof Uint8Array
                ? { bytes: m.value.length }
                : m.value,
          };
        }
        target.send(m);
      }
    };
    async function enter(name, signal) {
      if (name !== "" && !boot.accounts.includes(name))
        throw Error("Select a test account or the empty string for guest.");
      session = ++serial;
      routes.clear();
      chosen = false;
      invocation = receipt = reply = pending = undefined;
      user = name;
      passes?.switchAccount(name);
      await control({ type: "start", user }, signal);
    }
    try {
      node.postMessage({ seq: ++serial, files: tree, nativePreview: true, buildThreads: buildThreads() });
      await until(() => built, signal, 480000);
      const { account, files } = built;
      const names = [account, account + "+1"];
      if (account === "tickets") {
        names.push("verify-tkt");
        passes = createPassBroker();
      }
      const services = Object.fromEntries(
        names.map((a) => [a, files.get("server/" + a + ".wasm")]),
      );
      post({
        type: "boot",
        account,
        plugin: files.get("client/client-plugin.wasm"),
        services,
        seed: account === "tickets",
      });
      await until(() => boot, signal, 90000);
      await enter("alice", signal);
    } catch (e) {
      close();
      throw e;
    }

    function view() {
      const at = session;
      const { files, account } = built;
      const app = built.nativeView ?? built.preview;
      if (!app) throw Error(built.previewError || "No compiled test view.");
      return {
        mode: "Browser test chain · compiled client plugin",
        app,
        css: files.get("site/app.css"),
        icon: files.get("appstore/img/icon.svg"),
        user,
        session,
        account,
        connect(deliver) {
          let active = true;
          const ids = new Map();
          const current = () => active && !closed && session === at;
          function stop(id) {
            const n = ids.get(id);
            if (n && routes.get(n)?.live) {
              routes.delete(n);
              ids.delete(id);
              post({ type: "stop", id: n });
            }
          }
          return {
            async send({ id, type, query, method, args, op, fields }) {
              if (!current()) throw Error("Stale test session.");
              if (type === "choose") {
                chosen = true;
                return;
              }
              if (!Number.isSafeInteger(id) || id < 1)
                throw Error("Invalid request.");
              if (type === "stop") return stop(id);
              if (type === "pass" && passes) {
                if (["show", "camera"].includes(op))
                  throw Error(
                    "Use interactive Test UI for ticket display and scanning.",
                  );
                const value = await passes.request(user, { ...fields, op });
                if (current()) deliver({ type: "reply", id, value });
                return;
              }
              const live = type === "live";
              if (
                !(
                  (live && query instanceof Uint8Array) ||
                  (type === "call" && typeof method === "string")
                ) ||
                ids.has(id) ||
                routes.size >= 128
              )
                throw Error("Invalid or duplicate app request.");
              const n = ++serial;
              const send = (m) => {
                if (m.type !== "live") ids.delete(id);
                if (current()) deliver({ ...m, id });
              };
              if (live) {
                routes.set(n, { live, send });
                post({ type, id: n, query });
              } else invoke(n, method, args, send);
              ids.set(id, n);
            },
            close() {
              if (current()) for (const id of ids.keys()) stop(id);
              active = false;
            },
          };
        },
      };
    }
    async function run(a, signal) {
      const { action, user: name, id } = a;
      let data, origin;
      if (
        action === "switch" ||
        (["start", "reset"].includes(action) && name !== undefined)
      )
        await enter(name, signal);
      else if (["approve", "decline"].includes(action)) {
        if (!pending || id !== pending.id)
          throw Error("Supply the exact current test approval id from status.");
        const request = pending;
        origin = invocation;
        pending = undefined;
        reply = undefined;
        await control(
          { type: "decision", id: request.id, allow: action === "approve" },
          signal,
        );
        if (origin) await until(() => origin.reply || pending, signal);
      } else if (["call", "query", "live"].includes(action)) {
        if (pending) throw Error("Decide the pending request first.");
        const n = ++serial;
        const live = action === "live";
        let received, query, schema;
        if (action !== "call") {
          schema = loadSchema(
            built.files.get(
              "client-plugin/api/" + (live ? "schema" : "node") + ".bin",
            ),
          );
          query = compileQuery(schema, a.query);
        } else if (!a.method || typeof a.method !== "string")
          throw Error("Missing plugin method.");
        const method = query ? "pql" : a.method;
        const args = query
          ? { query: query.request }
          : typeof a.args === "string"
            ? JSON.parse(a.args)
            : (a.args ?? {});
        reply = undefined;
        const send = (m) => (received = m);
        try {
          if (live) {
            routes.set(n, { live, send });
            post({ type: "live", id: n, query: query.request });
          } else origin = invoke(n, method, args, send, action === "query");
          await until(() => received || pending, signal);
          if (received?.type === "live-end") throw Error(received.message);
          if (query && received && !received.error)
            data = JSON.parse(
              readAnswer(
                schema,
                query,
                live ? received.answer : received.value,
              ),
            );
        } finally {
          if (live) {
            await pause(1050);
            post({ type: "stop", id: n });
            routes.delete(n);
          }
        }
      } else if (!["start", "reset", "status", "efficiency"].includes(action))
        throw Error("Unknown test chain action.");
      const {
        account,
        accounts,
        block,
        chain,
        balances,
        precision,
        token,
        symbol,
        services,
        pluginSha256, efficiency,
      } = await control({ type: "snapshot" }, signal);
      return {
        efficiency: action==="efficiency" ? efficiency : feedback(efficiency),
        account,
        user,
        accounts,
        block,
        token,
        symbol,
        precision,
        balances,
        pending: pending ?? null,
        chooseAccount: chosen || undefined,
        receipt,
        reply: origin ? origin.reply : reply,
        data,
        pluginSha256,
        chain,
        services: services.filter((s) => s.source === "project"),
      };
    }
    return (ledger = { tree, run, view, close });
  }
  async function use(tree, a, signal) {
    if (a?.action === "reset") dispose();
    const lab = await ensure(tree, signal);
    if (!a) return lab?.view() ?? null;
    if (!lab)
      throw Error(
        "The test chain requires a compiled app. Use native init in an empty project.",
      );
    try {
      return await lab.run(a, signal);
    } catch (e) {
      if (signal?.aborted || /timed out/.test(e.message)) dispose();
      throw e;
    }
  }
  return {
    run: use,
    preview: (tree, signal) => use(tree, null, signal),
    dispose,
  };
}
