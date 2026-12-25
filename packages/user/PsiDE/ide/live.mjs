// The entire local authority is one worker. No connection, persistent tables,
// vault or signed network transaction is shared with the surrounding IDE.
import {
  carrier,
  ClientHost,
  createPql,
  createTableStore,
  memoryBackend,
  memoryOutside,
  memorySubscribed,
  toHex,
  fromHex,
  packBeside,
  unpackBeside,
  failure,
} from "./sdk/live-host.mjs";
import { createRuntime } from "./sdk/test-chain.mjs";
import { bytes } from "./sdk/input.mjs";

const decode = (b) => new TextDecoder().decode(b);
const encode = (t) => new TextEncoder().encode(t);
const digest = async (b) =>
  toHex(new Uint8Array(await crypto.subtle.digest("SHA-256", b)));
const door = (type) =>
  type === "application/x-pql"
    ? "/pql"
    : type === "application/x-pql-schema"
      ? "/pql-schema"
      : "/graphql";
const human = (e) => String(e?.message || e);
const supported = ["alice", "bob", "carol", "door", "other"];
export async function createLab(post, plugin, seed = true, services) {
  const [run, lock] = await Promise.all([
    createRuntime(),
    bytes("live.lock").then((b) => JSON.parse(decode(b))),
  ]);
  const mods = new Map();
  const load = async (name, code) => {
    const wasm = code ?? (await bytes(name + ".wasm"));
    const sha = await digest(wasm);
    if (sha !== lock[name].sha256 && name !== "tickets")
      throw Error("Local module mismatch: " + name);
    if (sha !== lock[name].sha256)
      post({
        type: "log",
        line: "Project Tickets client plugin · " + sha.slice(0, 12),
      });
    mods.set(name, await WebAssembly.compile(wasm));
  };
  if (!(plugin instanceof Uint8Array))
    throw Error("Missing client/client-plugin.wasm");
  await Promise.all(
    Object.keys(lock).map((name) =>
      load(name, name === "tickets" ? plugin : undefined),
    ),
  );
  const rpc = (data) => {
    const reply = run(
      "chain_live",
      JSON.stringify({ ...data, now: Math.floor(Date.now() / 1000) }),
    );
    if (!reply.ok) throw Error(reply.error);
    return reply;
  };
  const names = ["tickets", "tickets+1", "verify-tkt"];
  let hashes;
  if (services !== undefined) {
    if (!services || Object.keys(services).length !== names.length)
      throw Error("Rebuild all three Tickets services to use the preview.");
    const modules = names.map((name) => services[name]);
    run.stageServices(modules);
    hashes = await Promise.all(modules.map(digest));
  }
  const info = rpc({ op: "boot", seed, services: hashes });
  if (hashes) {
    const active = names.map((name, i) => {
      const row = info.services.find((s) => s.account === name);
      if (row?.source !== "project" || row.sha256 !== hashes[i])
        throw Error("Unexpected service identity in the preview: " + name);
      return name + " " + row.sha256.slice(0, 12);
    });
    post({ type: "log", line: "Project services · " + active.join(" · ") });
  }
  const accounts = supported.filter((a) => Object.hasOwn(info.accounts, a));
  let block = info.block,
    active = null;
  post({ type: "boot", accounts, block, chain: info.chainId });
  function start(user, session) {
    active?.close();
    if (user !== "" && !accounts.includes(user))
      throw Error("Unknown test account.");
    let ended = false;
    const send = (data) => {
      if (!ended) post({ ...data, session });
    };
    const log = (line) => send({ type: "log", line });
    const assertOpen = () => {
      if (ended) throw Error("The test session ended.");
    };
    const raw = (service, path, body = new Uint8Array()) => {
      assertOpen();
      const r = rpc({ op: "query", user, service, path, body: toHex(body) });
      if (r.status !== 200)
        throw Error(
          failure("refused", service + " " + path + " (" + r.status + ")"),
        );
      send({ type: "rpc", service, path, block: r.block });
      return { body: fromHex(r.body), block: r.block };
    };
    const pql = createPql({
      schema: async (app) => raw(app, "/pql-schema").body,
      post: async (app, type, body) => raw(app, door(type), body),
    });
    const read = (app, type, body, min) =>
      pql.post(app, type, body, false, min);
    const subscriptions = new Map();
    let sink;
    // Keep initial answer, service events and the following head ordered
    // in the worker. Never send raw ledger events to the page.
    function localEvents(_deps, on) {
      sink = on;
      let started = false;
      const start = () => {
        if (started) return;
        started = true;
        queueMicrotask(() => {
          if (!ended) {
            on.state({ status: "live", reason: "" });
            on.head(block);
          }
        });
      };
      return {
        start,
        prepare: start,
        moment() {},
        register() {},
        stop() {
          subscriptions.clear();
        },
        subscribe(id, service, query, target) {
          start();
          try {
            const path = target?.target ?? "/graphql";
            const ans = raw(
              service,
              path,
              typeof query === "string" ? encode(query) : query,
            );
            subscriptions.set(id, { service, from: ans.block });
            on.answer(id, ans.block, 200, ans.body);
          } catch (e) {
            log(service + " · " + human(e));
            on.ended(id, failure("refused", human(e)));
          }
        },
        unsubscribe(id) {
          subscriptions.delete(id);
        },
      };
    }
    async function submit({
      actions,
      evidence = [],
      origin,
      confirm,
      background,
    }) {
      assertOpen();
      if (origin !== "tickets" || !user || background || confirm)
        throw Error("Only direct test app transactions are enabled.");
      try {
        const r = rpc({
          op: "submit",
          user,
          actions: actions.map((a) => ({
            service: a.service,
            method: a.method,
            bytes: toHex(a.data),
          })),
          evidence: evidence.map((e) => ({
            service: e.verifyService,
            claim: toHex(e.claim),
            proof: toHex(e.proof),
          })),
        });
        block = r.block;
        const events = r.events.filter(
          (e) =>
            e.kind === 0 && (e.readers == null || e.readers.includes(user)),
        );
        const methods = actions.map((a) => a.service + "." + a.method);
        send({
          type: "receipt",
          block,
          methods,
          count: events.length,
          trace: r.trace,
        });
        for (const [id, sub] of [...subscriptions]) {
          if (block <= sub.from) continue;
          const bodies = events
            .filter((e) => e.service === sub.service)
            .map((e) => fromHex(e.bytes));
          if (bodies.length) sink.events(id, block, bodies);
        }
        sink?.head(block);
        return { id: r.id, block, floor: block };
      } catch (e) {
        log("Refused · " + human(e));
        throw Error(failure("chain", human(e)));
      }
    }
    const host = new ClientHost({
      user,
      session,
      chain: info.chainId,
      now: Date.now,
      setTimeout: (fn, ms) => setTimeout(fn, ms),
      clearTimeout: (t) => clearTimeout(t),
      log,
      token: () => undefined,
      broker: async () => mods.get("supervisor"),
      loadPlugin: async (name) =>
        name === "supervisor" ? undefined : mods.get(name),
      pluginAgain: async () => ({ file: "same", block }),
      tables: createTableStore(user, memoryBackend()),
      subscribed: memorySubscribed(),
      outsideStore: memoryOutside(),
      outside: async () => {
        throw Error("Local only");
      },
      query: async (...args) => (await read(...args)).body,
      read,
      stamped: read,
      pql,
      submit,
      headStamp: async () => block,
      localEvents,
      // Only the verifier installed alongside Tickets in this pinned kit.
      localVerifiers: async (app) =>
        app === "tickets" && lock.tickets.services.includes("verify-tkt")
          ? ["verify-tkt"]
          : [],
    });
    let ask = 0;
    const requests = new Map(),
      channels = new Map();
    // Approval channels can only be opened by a presentation from the broker.
    // A page cannot name a target plugin or answer a payment request.
    function pluginCall(app, method, args) {
      return new Promise((resolve, reject) => {
        if (!channels.has(app)) {
          const ch = {
            app,
            shell: "home",
            page: true,
            send(p) {
              if (p.kind !== "reply") return;
              const req = requests.get(p.id);
              if (!req) return;
              requests.delete(p.id);
              if (!p.ok) req.reject(Error(p.message));
              else req.resolve(JSON.parse(p.json));
            },
          };
          channels.set(app, ch);
          host.attach(ch);
        }
        const id = ++ask;
        requests.set(id, { resolve, reject });
        host.call(channels.get(app), id, method, JSON.stringify(args));
      });
    }
    let pending = null;
    async function present(app, id) {
      if (app !== "nft" && app !== "tokens")
        throw Error("Unexpected request from " + app);
      const row = await pluginCall(app, "request", { id });
      assertOpen();
      pending = { app, id };
      send({ type: "approval", app, id, row });
    }
    const fatal = (e) => send({ type: "fault", message: human(e) });
    // This is Home's real carrier. It creates the page's own channel,
    // filters byte payloads, routes approvals and keeps live items ordered.
    let key;
    const page = {
      app: "tickets",
      shell: "home",
      page: true,
      send(payload) {
        dock.back({ type: "CLIENT_PLUGIN_MESSAGE", channel: key, payload });
      },
    };
    const dock = carrier({
      who: () => user || null,
      parted: () => false,
      serves: (name) => name === "tickets",
      asks: () => false,
      unpublished() {},
      device() {},
      dismiss() {},
      present: ({ app, request }) => present(app, request).catch(fatal),
      tell(_page, { payload: p }) {
        if (p.kind === "state") send({ type: "state", state: p.state });
        else if (p.kind === "reply") {
          if (p.ok)
            send({
              type: "reply",
              id: p.id,
              value: p.beside
                ? unpackBeside(p.json, p.beside)
                : JSON.parse(p.json),
            });
          else send({ type: "reply", id: p.id, error: p.message });
        } else if (p.kind === "live" || p.kind === "live-end")
          send({ type: p.kind, ...p });
      },
      post(m) {
        if (m.action === "open" && m.view === "tickets") {
          key = m.channel;
          host.attach(page);
          return;
        }
        if (m.channel !== key) return;
        if (m.action === "call")
          host.call(page, m.id, m.method, m.args, m.beside);
        if (m.action === "live") host.live(page, m.id, m.query);
        if (m.action === "live-stop") host.liveStop(page, m.id);
        if (m.action === "close") host.detach(page);
      },
    });
    const route = (action, fields = {}) =>
      dock.from(1, "tickets", {
        type: "CLIENT_PLUGIN_REQUEST",
        channel: "preview",
        action,
        ...fields,
      });
    route("open");
    active = {
      close() {
        if (ended) return;
        ended = true;
        route("close");
        host.end();
        for (const r of requests.values()) r.reject(Error("Session ended"));
        requests.clear();
      },
      async handle(m) {
        if (m.session !== session || ended) return;
        if (m.type === "suspend") {
          active.close();
          return;
        }
        if (m.type === "decision") {
          if (!pending || m.id !== pending.id) return;
          const { app, id } = pending;
          pending = null;
          await pluginCall(app, app === "nft" ? "answer_request" : "decide", {
            id,
            allow: m.allow === true,
          });
          return;
        }
        if (!Number.isSafeInteger(m.id) || m.id < 1) return;
        if (m.type === "live" && m.query instanceof Uint8Array)
          route("live", { id: m.id, query: m.query });
        else if (m.type === "stop") route("live-stop", { id: m.id });
        else if (m.type === "call" && typeof m.method === "string") {
          try {
            const packed = packBeside(m.args ?? {});
            route("call", {
              id: m.id,
              method: m.method,
              args: packed.json,
              beside: packed.beside.bytes.length ? packed.beside : undefined,
            });
          } catch (e) {
            send({ type: "reply", id: m.id, error: human(e) });
          }
        }
      },
    };
  }
  return {
    start,
    handle: (m) => active?.handle(m),
    close: () => active?.close(),
  };
}
