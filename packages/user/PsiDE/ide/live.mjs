import { DataMeter } from "./efficiency.mjs";
// The entire local authority is one worker. No connection, persistent tables,
// vault or signed network transaction is shared with the surrounding IDE.
import {
  carrier,
  observePlugin,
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
import { isAccountName } from "./sdk/account-codec.mjs";
import { createRuntime } from "./chain-runtime.mjs";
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
const pinned = ["supervisor", "tokens", "nft"];

export async function createLab(
  post,
  plugin,
  seed = true,
  services,
  account = "tickets",
  observer,
) {
  // Only the application channel can use a project plugin. The runtime checks
  // the account again against the services and accounts in its own ledger.
  if (
    !isAccountName(account) ||
    !/^[a-z]/.test(account) ||
    [...pinned, ...supported, "home", "cli"].includes(account)
  )
    throw Error("Invalid or reserved test app account.");
  if (!(plugin instanceof Uint8Array) || !plugin.length)
    throw Error("Missing client/client-plugin.wasm");
  const tickets = account === "tickets";
  const names = [account, account + "+1"];
  if (tickets) names.push("verify-tkt");
  if (
    (!tickets || services !== undefined) &&
    (!services ||
      Object.keys(services).length !== names.length ||
      names.some((name) => !Object.hasOwn(services, name)))
  )
    throw Error(
      tickets
        ? "Rebuild all three Tickets services to use the preview."
        : "Rebuild both " +
            account +
            " and " +
            account +
            "+1 to use the preview.",
    );
  const [run, lock] = await Promise.all([
    createRuntime(bytes, observer?.service),
    bytes("live.lock").then((b) => JSON.parse(decode(b))),
  ]);
  const mods = new Map();
  const load = async (name) => {
    const wasm = await bytes(name + ".wasm");
    if ((await digest(wasm)) !== lock[name].sha256)
      throw Error("Local module mismatch: " + name);
    mods.set(name, await WebAssembly.compile(wasm));
  };
  const code = new Uint8Array(plugin);
  const [pluginSha256, client] = await Promise.all([
    digest(code),
    WebAssembly.compile(code),
    ...pinned.map(load),
  ]);
  if (observer?.plugin) observePlugin(client,observer.plugin);
  mods.set(account, client);
  post({
    type: "log",
    line:
      "Project " + account + " client plugin · " + pluginSha256.slice(0, 12),
  });
  const meter = new DataMeter();
  const efficiency = () => meter.report("Interactive preview");
  let queued = false;
  const publishCounts = () => {
    if (queued) return;
    queued = true;
    queueMicrotask(() => {
      queued = false;
      post({ type: "efficiency", report: efficiency() });
    });
  };
  const rpc = (data) => {
    const reply = run(
      "chain_live",
      JSON.stringify({ ...data, now: Math.floor(Date.now() / 1000) }),
    );
    if (reply.efficiency && (data.op==="query" || data.op==="submit")) {
      meter.record(reply.efficiency,!reply.ok);
      publishCounts();
    }
    if (!reply.ok) throw Error(reply.error);
    return reply;
  };
  let hashes;
  if (services !== undefined) {
    const modules = names.map((name) => services[name]);
    run.stageServices(modules, account);
    [hashes] = await Promise.all([Promise.all(modules.map(digest)),meter.measureCode(modules)]);
  }
  const info = rpc({
    op: "boot",
    app: tickets ? undefined : account,
    seed: tickets && seed,
    services: hashes,
  });
  if (!tickets && info.app !== account)
    throw Error("Unexpected app identity in the preview.");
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
    active = null,
    lastSession = -1;
  // Read actual Wallet balances from a read-only fork of this worker's ledger.
  // The test controller gets this information. No app page receives it.
  function funds() {
    const { token, precision, symbol, balances } = rpc({ op: "balances" });
    return { token, precision, symbol, balances };
  }
  function snapshot() {
    return {
      account,
      accounts: [...accounts],
      efficiency: efficiency(),
      block,
      chain: info.chainId,
      services: info.services.map((s) => ({ ...s })),
      pluginSha256,
      ...funds(),
    };
  }
  post({ type: "boot", ...snapshot() });
  function start(user, session) {
    if (user !== "" && !accounts.includes(user))
      throw Error("Unknown test account.");
    // Even a message delayed past a switch back to the same user must refer
    // to a retired channel. Never reuse a session number on this ledger.
    if (!Number.isSafeInteger(session) || session <= lastSession)
      throw Error("Expected a fresh test session number.");
    active?.close();
    lastSession = session;
    meter.forgetAnswers();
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
      channel,
      confirm,
      background,
    }) {
      assertOpen();
      if (
        origin !== account ||
        channel !== page ||
        !user ||
        background ||
        confirm
      )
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
        // A diagnostic read failing after commit cannot undo the transaction.
        let balance;
        try {
          balance = funds();
        } catch (e) {
          log("Balance read failed · " + human(e));
        }
        send({
          type: "receipt",
          id: r.id,
          block,
          methods,
          count: events.length,
          trace: r.trace,
          ...balance,
        });
        for (const [id, sub] of [...subscriptions]) {
          if (block <= sub.from) continue;
          const bodies = events
            .filter((e) => e.service === sub.service)
            .map((e) => fromHex(e.bytes));
          if (bodies.length) {
            for (const body of bodies) meter.delivery(body);
            sink.events(id, block, bodies);
          }
        }
        sink?.head(block);
        publishCounts();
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
        tickets &&
        app === account &&
        lock.tickets.services.includes("verify-tkt")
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
    async function present(asked) {
      const { app, request: id, askerApp } = asked;
      if (pending?.app === app && pending.request === id) return;
      // A second prompt must never replace the one being reviewed. Return
      // its call to the broker just as if its approval window was closed.
      if (
        pending ||
        !user ||
        askerApp !== account ||
        (app !== "nft" && app !== "tokens")
      )
        return dock.undecided(asked);
      pending = asked;
      try {
        const row = await pluginCall(app, "request", { id });
        if (ended || pending !== asked) return;
        const valid =
          app === "tokens"
            ? row.user === user &&
              row.asker === account &&
              row.state === "pending" &&
              ["payment", "permission", "balances", "accept"].includes(
                row.what,
              ) &&
              (row.what !== "permission" || row.standing)
            : row.account === user && row.app === account;
        if (!valid || row.id !== id)
          throw Error("Invalid " + app + " approval for this session.");
        asked.ready = true;
        send({ type: "approval", app, id, row });
      } catch (error) {
        if (ended || pending !== asked) return;
        pending = null;
        dock.undecided(asked);
        log("Approval unavailable · " + human(error));
      }
    }
    // This is Home's real carrier. It creates the page's own channel,
    // filters byte payloads, routes approvals and keeps live items ordered.
    let key;
    const page = {
      app: account,
      shell: "home",
      page: true,
      send(payload) {
        dock.back({ type: "CLIENT_PLUGIN_MESSAGE", channel: key, payload });
      },
    };
    const dock = carrier({
      who: () => user || null,
      parted: () => false,
      serves: (name) => name === account,
      asks: () => false,
      unpublished() {},
      device() {},
      dismiss(app, id) {
        if (pending?.app === app && pending.request === id) {
          pending = null;
          send({ type: "dismiss", app, id });
        }
      },
      present,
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
        } else if (p.kind === "live" || p.kind === "live-end") {
          if (!ended && p.kind === "live" && p.answer instanceof Uint8Array) {
            meter.live(p.id,p.answer);
            publishCounts();
          } else if (!ended) meter.stop(p.id);
          send({ type: p.kind, ...p });
        }
      },
      post(m) {
        if (m.action === "open" && m.view === account) {
          key = m.channel;
          host.attach(page);
          return;
        }
        if (m.channel !== key) return;
        if (m.action === "call")
          host.call(page, m.id, m.method, m.args, m.beside);
        if (m.action === "live") host.live(page, m.id, m.query);
        if (m.action === "live-stop") { meter.stop(m.id); host.liveStop(page, m.id); }
        if (m.action === "undecided") host.undecided(page, m.app, m.request);
        if (m.action === "close") host.detach(page);
      },
    });
    const route = (action, fields = {}) =>
      dock.from(1, account, {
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
        meter.forgetAnswers();
        pending = null;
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
          if (!pending?.ready || m.id !== pending.request) return false;
          const asked = pending;
          const { app, request: id } = asked;
          asked.ready = false;
          try {
            await pluginCall(app, app === "nft" ? "answer_request" : "decide", {
              id,
              allow: m.allow === true,
            });
            return !ended;
          } catch (e) {
            if (ended) return false;
            dock.undecided(asked);
            throw e;
          } finally {
            if (pending === asked) pending = null;
          }
        }
        if (!Number.isSafeInteger(m.id) || m.id < 1) return;
        // The controller can inspect the query service independently of the
        // client plugin's own pql method. UI transports never forward this type.
        if (m.type === "ledger-query" && m.query instanceof Uint8Array) {
          try {
            const { body: value } = raw(account, "/pql", m.query);
            send({ type: "reply", id: m.id, value });
          } catch (e) {
            send({ type: "reply", id: m.id, error: human(e) });
          }
        } else if (m.type === "live" && m.query instanceof Uint8Array)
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
    snapshot,
    handle: (m) => active?.handle(m),
    close: () => active?.close(),
  };
}
