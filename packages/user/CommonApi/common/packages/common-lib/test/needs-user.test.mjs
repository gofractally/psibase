// WHAT A PAGE GETS WHEN THE PERSON IS NEEDED FIRST (src/client-plugin.ts): the call fails ONCE, with the refusal's
// words, and `needsUser` gives the sentence to say. That is all of it: the page is sent nowhere. Nothing a
// supervisor's frame says moves the tab (a `go`, the word an earlier supervisor sent a page at the top of its own
// host, is not heard), and the page asks the frame for nothing but its call.
//
// THE LIBRARY ITSELF RUNS HERE, as a page's script runs it: `clientPlugin()` on a played window, which makes its
// frame of the supervisor's host; the frame is played by the test (what it is posted is kept, what it says is
// dispatched to the window as a message from that frame at the supervisor's origin).
import assert from "node:assert/strict";
import { register } from "node:module";
import { test } from "node:test";

// The library's sources name each other as a bundler finds them (no `.ts`), and `ClientPluginError` declares its
// fields in its constructor's parameters, which Node's own reading of TypeScript does not take: each source is
// found and made JavaScript here, by Node's own transform, with nothing of it changed.
// TWO MODULES ARE STOOD IN FOR, for src/client-plugin.ts only: `./rpc`, of which it takes the address of another
// app of this network (the real one brings the signing code and its packages, which a plain Node does not find),
// and `./supervisor`, the legacy supervisor, which a page that never asked for it does not use.
register(
    `data:text/javascript,${encodeURIComponent(`
        import { existsSync, readFileSync } from "node:fs";
        import { stripTypeScriptTypes } from "node:module";
        import { fileURLToPath } from "node:url";
        const own = (url) => typeof url === "string" && url.startsWith("file:") && url.includes("/common-lib/src/");
        const stand = (code) => ({ url: "data:text/javascript," + encodeURIComponent(code), shortCircuit: true });
        export async function resolve(specifier, context, next) {
            if (own(context.parentURL) && new URL(context.parentURL).pathname.endsWith("/src/client-plugin.ts")) {
                if (specifier === "./rpc") return stand("export const siblingUrl = (_base, app) => 'https://' + app + '.' + globalThis.window.location.host.slice(globalThis.window.location.host.indexOf('.') + 1);");
                if (specifier === "./supervisor") return stand("export const supervisorInUse = () => false; export const getSupervisor = () => { throw new Error('the legacy supervisor is not in this test'); };");
            }
            if (own(context.parentURL) && /^\\.{1,2}\\//.test(specifier) && !/\\.(ts|js|mjs|json)(\\?.*)?$/.test(specifier)) {
                const at = new URL(specifier + ".ts", context.parentURL);
                return next(existsSync(fileURLToPath(at)) ? at.href : new URL(specifier + "/index.ts", context.parentURL).href, context);
            }
            return next(specifier, context);
        }
        export async function load(url, context, next) {
            if (!own(url) || !new URL(url).pathname.endsWith(".ts")) return next(url, context);
            return { format: "module", shortCircuit: true, source: stripTypeScriptTypes(readFileSync(fileURLToPath(url), "utf8"), { mode: "transform" }) };
        }
    `)}`,
);

const ROOT = "net.example:8443";
const PAGE = `https://shop.${ROOT}`;
const SUPERVISOR = `https://supervisor.${ROOT}`;

const hears = () => {
    const held = new Set();
    return {
        addEventListener: (type, fn) => void held.add([type, fn]),
        removeEventListener: (type, fn) => {
            for (const each of held) if (each[0] === type && each[1] === fn) held.delete(each);
        },
        say: (type, event) => {
            for (const [of, fn] of [...held]) if (of === type) fn(event);
        },
    };
};

let pages = 0;
/**
 * A page at the top of its own tab, at an app's address, and the library on it. `went`: every address the tab was
 * sent to, by any of the ways a script has. `posted`: what the page posted to the supervisor's frame. `says`: the
 * frame says something to the page.
 */
const page = async () => {
    const went = [];
    const posted = [];
    const frame = { postMessage: (data) => void posted.push(data) };
    const windowHears = hears();
    const address = new URL(`${PAGE}/buy?item=7`);
    const location = {
        assign: (to) => void went.push(String(to)),
        replace: (to) => void went.push(String(to)),
        reload: () => void went.push("(reload)"),
    };
    for (const part of ["href", "origin", "protocol", "host", "hostname", "port", "pathname", "search", "hash"])
        Object.defineProperty(location, part, { get: () => address[part], set: (to) => void went.push(`${part}=${to}`) });
    const elements = [];
    const document = {
        ...hears(),
        readyState: "complete",
        getElementById: (id) => elements.find((e) => e.id === id) ?? null,
        createElement: (tag) => ({ tagName: tag.toUpperCase(), id: "", src: "", style: {}, dataset: {}, contentWindow: tag === "iframe" ? frame : null, ...hears(), remove() { elements.splice(elements.indexOf(this), 1); } }),
        body: { appendChild: (element) => void elements.push(element) },
        documentElement: { dataset: {}, style: {} },
    };
    const window = { ...windowHears, location, document, crypto: globalThis.crypto, navigator: { userAgent: "test" }, setTimeout, clearTimeout };
    window.window = window.self = window.top = window.parent = window;
    Object.defineProperty(window, "open", { value: (to) => void went.push(`open ${to}`) });
    globalThis.window = window;
    globalThis.document = document;
    const { clientPlugin, needsUser } = await import(`../src/client-plugin.ts?page=${++pages}`);
    const plugin = clientPlugin();
    const says = (data) => windowHears.say("message", { source: frame, origin: SUPERVISOR, data });
    // The frame says it is there, as the supervisor's host page does when its script starts; the page opens its channel.
    const made = elements.find((e) => e.tagName === "IFRAME");
    assert.equal(made?.src, `${SUPERVISOR}/host.html`, "the page made its frame of the supervisor's host");
    const { CLIENT_HOST_PROTOCOL, CLIENT_HOST_READY, CLIENT_PLUGIN_MESSAGE } = await import("../src/messaging/client-plugin.ts");
    says({ type: CLIENT_HOST_READY, protocol: CLIENT_HOST_PROTOCOL, answers: [] });
    await new Promise((done) => setImmediate(done));
    assert.deepEqual(posted.map((p) => p.action), ["open"]);
    const channel = posted[0].channel;
    const tells = (payload) => says({ type: CLIENT_PLUGIN_MESSAGE, channel, payload });
    tells({ kind: "state", state: { status: "live", reason: "", user: "alice", service: "shop", session: 1 } });
    return { plugin, needsUser, went, posted, tells, actions: () => posted.map((p) => p.action) };
};

/** The outcome of a call, when it has one. */
const outcome = (calling) => {
    const of = { settled: 0 };
    calling.then(
        (value) => Object.assign(of, { settled: of.settled + 1, value }),
        (error) => Object.assign(of, { settled: of.settled + 1, error }),
    );
    return of;
};
const turn = () => new Promise((done) => setImmediate(done));

const SENTENCE = "shop asks to move 0.2500 PSI out of your balance";
const REFUSAL = `needs-user: tokens 9f3a01: ${SENTENCE}`;
const GO = { kind: "go", to: `https://tokens.${ROOT}/approve.html?request=9f3a01&user=alice` };

// THE FAULTS THIS HOLDS OFF: a refusal that hands the page something to follow (an app, a hop, a method that asks
// the supervisor where to go); the page asking its frame for more than its call; the tab leaving.
for (const [which, more] of [
    ["as this supervisor says it", {}],
    ["as an earlier supervisor said it, with a hop", { needsUser: { app: "tokens", hop: "0123456789abcdef0123456789abcdef" } }],
])
    test(`the person is needed first (${which}): the call fails once, in the refusal's words, and the page has the sentence and nothing else`, async () => {
        const p = await page();
        const buying = outcome(p.plugin.call("shop_buy", { item: 7 }));
        await turn();
        assert.deepEqual(p.actions(), ["open", "call"]);
        assert.equal(buying.settled, 0);
        p.tells({ kind: "reply", id: p.posted[1].id, ok: false, source: "plugin", message: REFUSAL, ...more });
        await turn();
        assert.equal(buying.settled, 1);
        const { error } = buying;
        assert.deepEqual([error.name, error.source, error.code, error.message], ["ClientPluginError", "plugin", undefined, REFUSAL]);
        assert.deepEqual(p.needsUser(error), { sentence: SENTENCE });
        // Nothing of the reply but its words is the page's: no app and no hop are on the failure.
        assert.deepEqual(Object.values(error).filter((value) => value !== null && typeof value === "object"), []);
        // The page asked its frame for nothing after its call, and the tab is where it was.
        assert.deepEqual(p.actions(), ["open", "call"]);
        assert.deepEqual(p.went, []);
    });

// THE FAULT THIS HOLDS OFF: a page that goes where a frame's message says. (An earlier library followed a `go`
// while a call of the page's own was open, and for ten seconds after one was answered: both are played here.)
test("a frame that says `go` moves nothing: before anything was asked, while the page's call is open, and just after it was answered", async () => {
    const p = await page();
    p.tells(GO);
    const buying = outcome(p.plugin.call("shop_buy", { item: 7 }));
    await turn();
    p.tells(GO);
    await turn();
    assert.equal(buying.settled, 0);
    p.tells({ kind: "reply", id: p.posted[1].id, ok: false, source: "plugin", message: REFUSAL });
    p.tells(GO);
    await turn();
    p.tells(GO);
    await turn();
    assert.deepEqual(p.went, []);
    assert.deepEqual(p.needsUser(buying.error), { sentence: SENTENCE });
    // The page still hears its frame: the same call, asked again, is answered.
    const again = outcome(p.plugin.call("shop_buy", { item: 7 }));
    await turn();
    assert.deepEqual(p.actions(), ["open", "call", "call"]);
    p.tells({ kind: "reply", id: p.posted[2].id, ok: true, json: JSON.stringify("paid") });
    await turn();
    assert.deepEqual([again.settled, again.value], [1, "paid"]);
    assert.deepEqual(p.went, []);
});

test("`needsUser` is the sentence of a failure that begins `needs-user: `, with the app and the request another app's plugin put before it taken off; null for every other failure", async () => {
    const { ClientPluginError, needsUser } = await import("../src/client-plugin.ts?page=words");
    const said = (message, source = "plugin", code) => needsUser(new ClientPluginError(source, message, code));
    assert.deepEqual(said(REFUSAL), { sentence: SENTENCE });
    assert.deepEqual(said("needs-user: x-admin a_B-9: Unlock the node first"), { sentence: "Unlock the node first" });
    // The supervisor's own (its signing step): a sentence and nothing before it.
    const locked = "alice's vault is locked. Use your passkey to unlock it, then try again.";
    const noKey = "no key for alice is kept in this browser. Use your passkey to sign in to alice again, then try again.";
    assert.deepEqual(said(`needs-user: ${locked}`), { sentence: locked });
    assert.deepEqual(said(`needs-user: ${noKey}`, "host"), { sentence: noKey });
    // A colon in a sentence is not an app and a request; only what stands FIRST is taken off, once.
    assert.deepEqual(said("needs-user: Use your passkey first: then try again."), { sentence: "Use your passkey first: then try again." });
    assert.deepEqual(said("needs-user: Your Vault: unlock it"), { sentence: "Your Vault: unlock it" });
    assert.deepEqual(said("needs-user: tokens r9: tokens r9: pay bob 5?"), { sentence: "tokens r9: pay bob 5?" });
    // Every other failure.
    for (const message of ["declined: you answered Not now", "needs-user", "needs-user:", "chain: needs-user: tokens r9: pay", "timeout", ""]) assert.equal(said(message), null, message);
    assert.equal(said("timeout", "host", "timeout"), null);
    // (Only the library's own failure is read: another error with the same words is not one.)
    assert.equal(needsUser(new Error(REFUSAL)), null);
    for (const other of [null, undefined, REFUSAL, { message: REFUSAL }]) assert.equal(needsUser(other), null);
});

// (The supervisor's frame takes only what this says is a request: Supervisor/ui/src/host/frame.ts.)
test("an earlier library's `proceed` is no request of a page: the frame's door does not take it", async () => {
    const { CLIENT_PLUGIN_REQUEST, isClientPluginRequest } = await import("../src/messaging/client-plugin.ts");
    const ask = (more) => isClientPluginRequest({ type: CLIENT_PLUGIN_REQUEST, channel: "c", ...more });
    assert.equal(ask({ action: "call", id: 1, method: "shop_buy", args: "{}" }), true);
    assert.equal(ask({ action: "proceed", hop: "0123456789abcdef0123456789abcdef" }), false);
});
