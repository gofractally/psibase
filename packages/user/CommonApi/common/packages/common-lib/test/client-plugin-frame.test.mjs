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
            if (!url.includes("/src/client-plugin.ts")) return next(url, context);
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

// ---------------------------------------------------------------------
// THE LOG OF WHAT WAS SENT: what a reading asks of the supervisor.

timed("one row of the log is asked for by its time and name; the bytes that were sent only where the page says `whole`", async () => {
    const p = await page({ above: [DOCK] });
    const plugin = p.clientPlugin();
    await settle();
    p.greet(CARRIES);
    await settle();
    const asked = () => p.told.filter(([m]) => m?.type === CLIENT_PLUGIN_REQUEST && m.action === "signed").map(([{ type: _type, channel: _channel, id: _id, ...said }]) => said);
    plugin.signedLog("alice", { at: 5, name: "ab" }).catch(() => undefined);
    plugin.signedLog("alice", { at: 5, name: "ab", whole: true }).catch(() => undefined);
    // (Anything but the word `true` is not the word.)
    plugin.signedLog("alice", { at: 5, name: "ab", whole: 1 }).catch(() => undefined);
    plugin.signedLog("alice", { limit: 50, whole: true }).catch(() => undefined);
    await settle();
    // FAULT: every reading of one row asks for the whole bytes (up to two megabytes of hex for a page that shows a
    // name). FAULT: `whole` is never passed on, and a page that asks for the bytes is handed none.
    assert.deepEqual(asked(), [
        { action: "signed", as: "alice", at: 5, name: "ab" },
        { action: "signed", as: "alice", at: 5, name: "ab", whole: true },
        { action: "signed", as: "alice", at: 5, name: "ab" },
        { action: "signed", as: "alice", limit: 50 },
    ]);
});

timed("what the records use is asked for with `space: true`; a change of the two settings with its two numbers, and nothing else of what the page handed over", async () => {
    const p = await page({ above: [DOCK] });
    const plugin = p.clientPlugin();
    await settle();
    p.greet(CARRIES);
    await settle();
    const asked = () => p.told.filter(([m]) => m?.type === CLIENT_PLUGIN_REQUEST && m.action === "signed").map(([{ type: _type, channel: _channel, id: _id, ...said }]) => said);
    plugin.signedSpace("alice").catch(() => undefined);
    plugin.signedKeep("alice", { keepDays: 30, quota: 0 }).catch(() => undefined);
    plugin.signedKeep("alice", { keepDays: 7, quota: 4096, account: "bob", space: true }, { onAsking: () => undefined }).catch(() => undefined);
    await settle();
    // FAULT: a change of the settings is posted as a reading of the space (the person's choice is dropped and the
    // screen shows it as taken). FAULT: the page's object goes as it is, with whatever else it holds.
    assert.deepEqual(asked(), [
        { action: "signed", as: "alice", space: true },
        { action: "signed", as: "alice", keep: { keepDays: 30, quota: 0 } },
        { action: "signed", as: "alice", keep: { keepDays: 7, quota: 4096 } },
    ]);
});
