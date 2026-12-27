// WHICH FRAME A PAGE'S CLIENT PLUGIN IS REACHED THROUGH (src/client-plugin.ts, `clientPlugin()`; gofractally/psibase#2931).
//
// IN THE DOCK the dock carries a page's client plugin to the network's one supervisor, which knows the account the
// person acts as. A page that ALSO uses the older supervisor (Union Vote asks it what a motion does before it asks
// its client plugin whose union this is) shared the older frame for its client plugin as well, in the dock too: a
// client plugin's channel there knows of no role, and the page's plugin ran as the person. So A FRAMED PAGE ASKS
// THE DOCK FIRST, whatever else it uses, and takes the older frame only where the dock does not carry; a page at
// its own address is as it was, and waits for nothing.
//
// Runs on Node's built-in TypeScript support, against a page made of the few things the library touches. The dock
// is the library's own part for it (src/dock.ts), greeted as the dock greets a page; the older supervisor is
// whatever a test puts in its place (`globalThis.__older`), so that what the client plugin ASKS of it is seen.
import assert from "node:assert/strict";
import { register } from "node:module";
import { mock, test } from "node:test";

register(
    `data:text/javascript,${encodeURIComponent(`
        import { readFile } from "node:fs/promises";
        import { stripTypeScriptTypes } from "node:module";
        const standIn = (code) => "data:text/javascript," + encodeURIComponent(code);
        // THE OLDER SUPERVISOR (src/supervisor.ts) is a frame of the supervisor's and everything that loads it.
        const OLDER = standIn("export const supervisorInUse = () => globalThis.__older.inUse(); export const getSupervisor = () => globalThis.__older.asked();");
        // (Where another app of this network is: one function of a file that brings the key library with it.)
        const RPC = standIn("export const siblingUrl = (_base, app) => { const at = globalThis.window.location; return at.protocol + '//' + app + '.' + at.host.slice(at.host.indexOf('.') + 1); };");
        export async function resolve(specifier, context, next) {
            const from = context.parentURL ?? "";
            if (from.includes("/external/psio/js/src/") && specifier.endsWith(".js"))
                return next(specifier.slice(0, -3) + ".ts", context);
            if (specifier.includes("external/psio/js/src/") && !specifier.endsWith(".ts"))
                return next(specifier + ".ts", context);
            if (from.includes("/src/client-plugin.ts")) {
                if (specifier === "./supervisor") return { url: OLDER, shortCircuit: true };
                if (specifier === "./rpc") return { url: RPC, shortCircuit: true };
            }
            // (The library's files name each other as the bundler finds them: without the ending.)
            if (from.includes("/src/") && specifier.startsWith("./") && !specifier.endsWith(".ts")) return next(specifier + ".ts", context);
            return next(specifier, context);
        }
        // (client-plugin.ts declares an error's members in its constructor's parameters: more than Node takes out by
        // itself, so that one file is handed to Node's own transform.)
        export async function load(url, context, next) {
            if (!url.includes("/src/client-plugin.ts") && !url.includes("/external/psio/js/src/")) return next(url, context);
            return { format: "module", shortCircuit: true, source: stripTypeScriptTypes(await readFile(new URL(url), "utf8"), { mode: "transform" }) };
        }
    `)}`,
);

const { CLIENT_HOST_PROTOCOL, CLIENT_HOST_READY, CLIENT_PLUGIN_REQUEST } = await import("../src/messaging/client-plugin.ts");

const NETWORK = "psibase.example:8443";
const ORIGIN = `https://union-vote.${NETWORK}`;
const DOCK = `https://home.${NETWORK}`;
const SUPERVISOR = `https://supervisor.${NETWORK}`;
/** The two frames a page may have of the supervisor's, by the names the library knows them by. */
const OLDER_FRAME = "iframe-supervisor";
const HOST_FRAME = ["iframe-client-host", `${SUPERVISOR}/host.html`];
/** What a dock that carries says of itself. */
const CARRIES = { account: "alice", supervisor: true, carries: ["seal", "peer", "live", "signed"] };

const store = (kept = {}) => ({
    getItem: (k) => (k in kept ? kept[k] : null),
    setItem: (k, v) => void (kept[k] = String(v)),
    removeItem: (k) => void delete kept[k],
});

const listeners = () => {
    const held = new Map();
    return {
        addEventListener: (type, fn) => held.set(fn, type),
        removeEventListener: (type, fn) => void (held.get(fn) === type && held.delete(fn)),
        fire: (type, event = {}) => {
            for (const [fn, t] of [...held]) if (t === type) fn(event);
        },
    };
};

let pages = 0;
/**
 * A page of Union Vote's, and the client plugin's part of the library loaded into it afresh.
 *
 * `above`: the origins the browser lists above the page (none: a page of its own); `null` for a page in a frame, in a
 * browser that lists none. `older`: the page asked for the older supervisor BEFORE its client plugin (it made a call
 * of the older kind), so its frame is in the document.
 */
const page = async ({ above = [], older = false } = {}) => {
    const framed = above === null || above.length > 0;
    const win = listeners();
    const doc = listeners();
    /** What the page's parent was posted, each with the origin it was addressed to. */
    const told = [];
    /** The frames the library made, in order. */
    const made = [];
    const frame = (more = {}) => {
        const element = { ...listeners(), tagName: "IFRAME", style: {}, dataset: {}, posted: [], ...more };
        element.contentWindow = { postMessage: (data, to) => element.posted.push([data, to]) };
        element.remove = () => void (element.removed = true);
        return element;
    };
    const olderFrame = () => frame({ id: OLDER_FRAME, src: `${SUPERVISOR}/` });
    const supervisor = {
        used: older,
        frame: older ? olderFrame() : undefined,
        /** How often the client plugin waited for the older frame: each time is a message to it (an empty preload). */
        preloads: 0,
    };
    globalThis.__older = {
        inUse: () => supervisor.used,
        asked: () => {
            supervisor.used = true;
            return {
                preLoadPlugins: async () => {
                    supervisor.preloads++;
                    supervisor.frame ??= olderFrame();
                },
            };
        },
    };
    Object.assign(win, {
        location: { origin: ORIGIN, protocol: "https:", host: `union-vote.${NETWORK}`, hostname: "union-vote.psibase.example", pathname: "/", search: "?motion=7", hash: "", ...(above === null ? {} : { ancestorOrigins: above }) },
        crypto: { randomUUID: () => "this-page" },
        history: { pushState: () => undefined, replaceState: () => undefined },
        sessionStorage: store(),
        localStorage: store(),
    });
    win.parent = framed ? { postMessage: (data, to) => told.push([data, to]) } : win;
    win.top = win.parent;
    Object.assign(doc, {
        visibilityState: "visible",
        readyState: "complete",
        title: "Union Vote",
        adoptedStyleSheets: [],
        documentElement: { dataset: {}, scrollHeight: 0 },
        querySelector: () => null,
        getElementById: (id) => (id === OLDER_FRAME ? (supervisor.frame ?? null) : null),
        createElement: () => frame(),
        body: { appendChild: (element) => (made.push(element), element) },
    });
    globalThis.window = win;
    globalThis.document = doc;
    const { clientPlugin } = await import(`../src/client-plugin.ts?page=${++pages}`);
    const fromDock = (data) => win.fire("message", { origin: DOCK, source: win.parent, data: { dock: 1, ...data } });
    /** The dock greets the page as it does: the word of this load, and its hello once the page has said its own. */
    const greet = (hello) => {
        fromDock({ type: "word", word: "w-0" });
        fromDock({ type: "hello", ...hello });
    };
    /** The host-only frame the library made says it is ready, as that frame does when its script starts. */
    const hostReady = () => win.fire("message", { origin: SUPERVISOR, source: made[0].contentWindow, data: { type: CLIENT_HOST_READY, protocol: CLIENT_HOST_PROTOCOL, answers: ["session", "accounts", "live"] } });
    return { clientPlugin, told, made, supervisor, greet, hostReady };
};

/** What a window was posted FOR THE CLIENT PLUGIN, in order: what was asked, and the origin it was addressed to. */
const requests = (posted) => posted.filter(([m]) => m?.type === CLIENT_PLUGIN_REQUEST).map(([m, to]) => [m.action, to]);
/** The frames the library made: by the name it gave each, and its address. */
const frames = (p) => p.made.map((f) => [f.id, f.src]);

/** Lets what was started run as far as it can without a timer. */
const settle = async () => {
    for (let i = 0; i < 40; i++) await Promise.resolve();
};

/** (No timer runs by itself in these: a test that needs time to pass says so, and one that does not shows nothing was waited for.) */
const timed = (name, run) =>
    test(name, async () => {
        mock.timers.enable({ apis: ["setTimeout"] });
        try {
            await run();
        } finally {
            mock.timers.reset();
        }
    });

// ---------------------------------------------------------------------
// A PAGE THAT ALSO USES THE OLDER SUPERVISOR

timed("in the dock, a page that also uses the older supervisor has its client plugin carried by the dock: the older frame is asked nothing for it", async () => {
    const p = await page({ above: [DOCK], older: true });
    const plugin = p.clientPlugin();
    await settle();
    p.greet(CARRIES);
    plugin.call("union", { account: "team" }).catch(() => undefined);
    await settle();
    // FAULT (the one this file was written for): a page that has the older frame shares it for its client plugin in
    // the dock too. A channel there knows of no role: Union Vote's motion page read the union as the PERSON while
    // they acted as their team, said "You are not a member", and drew no vote.
    assert.deepEqual(requests(p.told), [["open", DOCK], ["call", DOCK]], "the channel is opened to the page's parent, the dock, and the call goes on it");
    // FAULT: the channel is opened to both: the older frame starts the app's plugin a second time, as the person.
    assert.deepEqual(requests(p.supervisor.frame.posted), [], "the older frame's window is posted nothing of the client plugin's");
    // FAULT: the older frame is made ready for the client plugin all the same, in case the dock does not carry.
    assert.equal(p.supervisor.preloads, 0, "and it is not waited for");
});

/** The ways a framed page's dock does not carry, each as the library's own dock part comes to know it. */
const NOT_CARRIED = [
    { name: "a dock that says it holds no supervisor (nobody is signed in to it)", above: [DOCK], then: (p) => p.greet({ account: null, supervisor: false }) },
    { name: "a dock that never greets the page", above: [DOCK], then: () => mock.timers.tick(10_000) },
    { name: "no dock at all, in a browser that lists no ancestors (nobody answers)", above: null, then: () => mock.timers.tick(10_000) },
];
for (const { name, above, then } of NOT_CARRIED)
    timed(`framed, where the dock does not carry, such a page has the older frame as before, and no second one: ${name}`, async () => {
        const p = await page({ above, older: true });
        p.clientPlugin();
        await settle();
        then(p);
        await settle();
        // FAULT: any hello is taken for "the dock carries": the channel is opened to a dock that drops it.
        assert.deepEqual(requests(p.told), [], "the parent is posted nothing of the client plugin's");
        // FAULT: a page the dock does not carry is given the host-only frame: a second frame of the supervisor's for
        // a page that has one. FAULT (the browser that lists no ancestors): "no dock" is read as a dock's answer, and
        // the channel is never opened.
        assert.deepEqual([requests(p.supervisor.frame.posted), frames(p)], [[["open", SUPERVISOR]], []], "the channel is opened to the older frame, at the supervisor's origin, and no frame is made");
    });

timed("framed by a page that is not the dock, such a page has the older frame with nothing waited for: the browser said who is above", async () => {
    const p = await page({ above: [`https://supervisor.${NETWORK}`], older: true });
    p.clientPlugin();
    await settle();
    // (No timer has run.) FAULT: every framed page waits a while for a dock before it falls back: seconds, on each load.
    assert.deepEqual(requests(p.supervisor.frame.posted), [["open", SUPERVISOR]], "opened to the older frame at once");
});

timed("at its own address, a page that also uses the older supervisor shares the older frame at once", async () => {
    const p = await page({ older: true });
    p.clientPlugin();
    // FAULT: a page of its own asks for a dock first too, and the older frame is asked a turn later (or after a wait).
    assert.equal(p.supervisor.preloads, 1, "the older frame is asked in the same turn: nothing is waited for first");
    await settle();
    // FAULT: a page of its own that has the older frame is given the host-only frame as well.
    assert.deepEqual([requests(p.supervisor.frame.posted), frames(p)], [[["open", SUPERVISOR]], []], "the channel is opened to the older frame, and no frame is made");
});

// ---------------------------------------------------------------------
// A PAGE THAT USES ONLY ITS CLIENT PLUGIN: as it was.

timed("in the dock, a page that uses only its client plugin is carried by the dock and makes no frame", async () => {
    const p = await page({ above: [DOCK] });
    p.clientPlugin();
    await settle();
    p.greet(CARRIES);
    await settle();
    // FAULT: the dock is not asked: every page makes its own frame of the supervisor's host.
    assert.deepEqual(requests(p.told), [["open", DOCK]], "the channel is opened to the dock");
    // FAULT: the page's own frame is made alongside, before the dock has answered.
    assert.deepEqual([frames(p), p.supervisor.preloads], [[], 0], "no frame is made, and the older supervisor is not asked for");
});

timed("framed, where the dock does not carry, a page that uses only its client plugin makes the host-only frame", async () => {
    const p = await page({ above: [DOCK] });
    p.clientPlugin();
    await settle();
    p.greet({ account: null, supervisor: false });
    await settle();
    // FAULT: such a page is given the older supervisor, with all that it loads.
    assert.deepEqual([frames(p), p.supervisor.preloads], [[HOST_FRAME], 0], "the host-only frame, and the older supervisor is not asked for");
    p.hostReady();
    await settle();
    // FAULT: the frame that said it is ready is not the one used.
    assert.deepEqual(requests(p.made[0].posted), [["open", SUPERVISOR]], "the channel is opened to it once it said it is ready");
});

timed("at its own address, a page that uses only its client plugin makes the host-only frame at once", async () => {
    const p = await page();
    p.clientPlugin();
    // FAULT: a page of its own asks for a dock first, and its frame is made a turn later (or after a wait).
    assert.deepEqual(frames(p), [HOST_FRAME], "made in the same turn: nothing is waited for first");
    p.hostReady();
    await settle();
    assert.deepEqual([requests(p.made[0].posted), p.supervisor.preloads], [[["open", SUPERVISOR]], 0], "the channel is opened to it once it said it is ready, and the older supervisor is not asked for");
});

// One transport through the real CommonApi page module and the same psio
// implementation the page bundles. The fixture is a binary plugin schema.
const { PsszSchema } = await import("../../../../../../../external/psio/js/src/pssz.ts");
const { buildClientPluginMessage, isClientPluginRequest } = await import("../src/messaging/client-plugin.ts");
const fixture = () => {
    const U8 = {Int: {bits: 8, isSigned: false}};
    const bytes = {Custom: {id: "hex", type: {List: U8}}};
    const number = {Int: {bits: 64, isSigned: false}};
    const text = {Custom: {id: "utf8", type: {List: U8}}};
    const {ir} = new PsszSchema({
        File: {Object: {data: bytes, id: number}},
        RequestWaiting: {Object: {route: text, request: text, asker: text, origin: text}},
    });
    const type = {value: {type: "Type", value: {type: "File"}}};
    const fx = {name: "put", params: [{name: "file", type, attributes: []}], result: type, attributes: []};
    const schema = new PsszSchema({...ir, interfaces: [
        {name: "files", type_names: [], funcs: [fx, {...fx, name: "get", params: []}, {name: "stop", params: [], result: null, attributes: []}], attributes: []},
        {name: "files.events", type_names: [], funcs: [{...fx, result: null}], attributes: []},
    ]});
    return {schema, method: schema.interface("files").method("put")};
};
async function typedPage(options = {}) {
    const p = await page({ above: [DOCK] });
    const plugin = p.clientPlugin({transport: "pssz", ...options});
    await settle();
    p.greet({...CARRIES, carries: [...CARRIES.carries, "packed"]});
    await settle();
    const messages = () => p.told.map(([message]) => message).filter(m => m.type === CLIENT_PLUGIN_REQUEST);
    const channel = messages()[0].channel;
    const send = payload => window.fire("message", {origin: DOCK, source: window.parent, data: buildClientPluginMessage(channel, payload)});
    const reply = (id, packed) => send({kind: "reply", id, ok: true, json: "", packed});
    const state = (session, user) => send({kind: "state", state: {status: "live", reason: "", user, session, service: "files"}});
    return {plugin, messages, send, reply, state};
}

timed("packed calls share one schema, snapshot arguments, carry exact PSSZ and never parse or stringify JSON", async () => {
    const {schema, method} = fixture();
    const {plugin, messages, send, reply, state} = await typedPage();
    state(4, "alice");
    const seen = [];
    plugin.on("put", (args, of) => seen.push([args, of]));
    const bytes = Uint8Array.of(255, 2), id = "18446744073709551615";
    const original = {data: bytes.slice(), id: BigInt(id)};
    const result = method.resultToPsszChecked(original);
    const saved = {parse: JSON.parse, stringify: JSON.stringify};
    let writes, replies;
    try {
        JSON.parse = JSON.stringify = () => { throw Error("Unexpected text conversion"); };
        const first = plugin.call("put", {file: {data: bytes, id}});
        bytes.fill(0);
        const second = plugin.callAs("alice", "put", {file: {data: "ff02", id}});
        await settle();
        const [, request] = messages();
        reply(request.id, schema.encode());
        await settle();
        writes = messages();
        reply(writes[3].id, result);
        reply(writes[2].id, result);
        replies = await Promise.all([first, second]);
        const packed = schema.interface("files.events").method("put").args.encodeChecked({file: original});
        send({kind: "event", name: "put", session: 3, block: 9, json: "", packed});
        send({kind: "event", name: "put", session: 4, block: 10, json: "", packed});
    } finally {
        Object.assign(JSON, saved);
    }
    assert.deepEqual(writes.map(m => m.action), ["open", "schema", "call", "call"]);
    assert.equal(writes[0].packed, true);
    assert.equal(writes[3].as, "alice");
    for (const request of writes.slice(2)) {
        assert.ok(isClientPluginRequest(request));
        assert.ok(!("beside" in request));
        assert.deepEqual(request.args, method.args.encodeChecked({file: original}));
        assert.equal(isClientPluginRequest({...request, beside: {marker: "0".repeat(32), bytes: []}}), false);
    }
    assert.deepEqual(replies, [{data: original.data, id}, {data: "ff02", id}]);
    assert.deepEqual(seen, [[{file: {data: "ff02", id}}, {block: 10}]]);
});

// Neither a zero-argument call nor an unsolicited event can infer the
// page's byte convention from its inputs. Exercise both on a real channel.
for (const binary of [true, false]) {
    timed(`packed no-argument results and events deliver ${binary ? "binary byte views" : "legacy hex by default"}`, async () => {
        const {schema} = fixture();
        const {plugin, messages, state, send, reply} = await typedPage(binary ? {bytes: "binary"} : {});
        state(1, "alice");
        const file = {data: Uint8Array.of(0, 255, 128), id: 18446744073709551615n};
        const expected = {data: binary ? file.data : "00ff80", id: file.id.toString()};
        const seen = [];
        plugin.on("put", args => seen.push(args));
        const pending = plugin.call("get");
        await settle();
        reply(messages().at(-1).id, schema.encode());
        await settle();
        const request = messages().at(-1);
        assert.equal(request.method, "get");
        const get = schema.interface("files").method("get");
        assert.deepEqual(request.args, get.args.encodeChecked({}));
        reply(request.id, get.resultToPsszChecked(file));
        assert.deepEqual(await pending, expected);

        const packed = schema.interface("files.events").method("put").args.encodeChecked({file});
        send({kind: "event", name: "put", session: 1, block: 7, json: "", packed});
        assert.deepEqual(seen, [{file: expected}]);
    });
}

timed("a packed host event arriving before the first call waits for the channel schema", async () => {
    const {schema} = fixture();
    const {plugin, messages, state, send, reply} = await typedPage();
    const seen = [];
    const name = "host:request-waiting";
    plugin.on(name, (args, of) => seen.push([args, of]));
    state(1, "alice");
    const event = {route: "inbox", request: "first", asker: "bob", origin: DOCK};
    const packed = schema.type("RequestWaiting").encodeChecked(event);
    send({kind: "event", name, session: 1, block: 7, packed, json: ""});
    await settle();
    assert.deepEqual(messages().map(m => m.action), ["open", "schema"]);
    assert.deepEqual(seen, []);
    reply(messages().at(-1).id, schema.encode());
    await settle();
    assert.deepEqual(seen, [[event, {block: 7}]]);
});

timed("packed calls accept no JSON reply and refuse bad inputs locally", async () => {
    const {schema} = fixture();
    const {plugin, messages, reply, send} = await typedPage();
    const first = plugin.call("stop");
    await settle();
    reply(messages().at(-1).id, schema.encode());
    await settle();
    send({kind: "reply", id: messages().at(-1).id, ok: true, json: "null"});
    await assert.rejects(first, {code: "unavailable"});
    const count = messages().length;
    for (const args of [{}, {file: {data: "0", id: 12}}, {file: {data: "cc", id: -1}}, {file: {data: "01", id: 1, extra: true}}]) {
        await assert.rejects(plugin.call("put", args), {code: "bad-arguments"});
    }
    await assert.rejects(plugin.call("absent"), {code: "bad-arguments"});
    assert.equal(messages().length, count);
    const second = plugin.call("stop");
    reply(messages().at(-1).id, new Uint8Array());
    assert.equal(await second, null);
    const third = plugin.attempt("stop");
    reply(messages().at(-1).id, Uint8Array.of(0));
    assert.equal((await third).error.code, "unavailable");
});

timed("packed requests cannot cross accounts during schema fetch or reuse a previous session's schema", async () => {
    const {schema} = fixture();
    const {plugin, messages, reply, state} = await typedPage();
    state(4, "alice");
    const old = plugin.call("stop");
    await settle();
    const stale = messages().at(-1);
    state(5, "bob");
    reply(stale.id, schema.encode());
    await assert.rejects(old, {code: "session-ended"});
    const current = plugin.call("stop");
    await settle();
    reply(messages().at(-1).id, schema.encode());
    await settle();
    assert.deepEqual(messages().map(m => m.action), ["open", "schema", "schema", "call"]);
    state(6, "bob");
    await assert.rejects(current, {code: "session-ended"});
    const next = plugin.call("stop");
    await settle();
    assert.equal(messages().at(-1).action, "schema");
    reply(messages().at(-1).id, Uint8Array.of(1, 2, 3));
    await assert.rejects(next, {code: "unavailable"});
});

timed("packed mode does not fall back to text when the dock lacks the capability", async () => {
    const p = await page({above: [DOCK]});
    const plugin = p.clientPlugin({transport: "pssz"});
    const call = plugin.call("stop");
    await settle();
    p.greet(CARRIES);
    await assert.rejects(call, {code: "unavailable"});
    assert.deepEqual(requests(p.told), []);
});
