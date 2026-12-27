// The account module of an app's page (src/account.ts): who is signed in
// is only what the node says, listeners are told of each change, a round
// leaves with the vault's request or without it, and the quiet entry is
// tried once per tab. Runs on Node's built-in TypeScript support, against
// a page made of the few things the module touches.
import assert from "node:assert/strict";
import { register } from "node:module";
import { mock, test } from "node:test";

// The library's path to the app's client plugin (src/client-plugin.ts) is a
// frame of the supervisor's: here it is whatever a test puts in its place
// (`globalThis.__plugin`), so that what the module ASKS of it is seen.
register(
    `data:text/javascript,${encodeURIComponent(`
        const stand = "data:text/javascript," + encodeURIComponent("export const clientPlugin = () => globalThis.__plugin;");
        export async function resolve(specifier, context, next) {
            if (specifier === "./client-plugin" && context.parentURL?.includes("/src/account.ts")) return { url: stand, shortCircuit: true };
            // (What a page does differently in the dock, src/dock.ts: the one file the module carries, named as the bundler finds it.)
            if (specifier === "./dock" && context.parentURL?.includes("/src/account.ts")) return next("./dock.ts", context);
            return next(specifier, context);
        }
    `)}`,
);

const ORIGIN = "https://tokens.psibase.example:8443";
const SUPERVISOR = "https://supervisor.psibase.example:8443";
const VAULT = "https://vault.psibase.example:8443";
const SIGN_IN = `${SUPERVISOR}/sign-in.html`;

const store = (kept = {}) => ({
    kept,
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

/** What the node answers at /common/whoami, as a response that says where it came from. */
const nodeSays = (body, status = 200) => {
    const reply = new Response(JSON.stringify(body), { status });
    Object.defineProperty(reply, "url", { value: `${ORIGIN}/common/whoami` });
    return reply;
};

let pages = 0;
/**
 * A page of the wallet, and the module loaded into it afresh. `whoami`: what
 * the node answers, in turn (the last one again after that).
 */
const page = async ({ whoami = [{ account: null }], session = store(), path = "/issuer?a=1#top", framed = false, inDock = undefined } = {}) => {
    const win = listeners();
    const doc = listeners();
    const frames = [];
    const went = [];
    const fetched = [];
    const answers = [...whoami];
    Object.assign(win, {
        location: {
            origin: ORIGIN,
            protocol: "https:",
            host: "tokens.psibase.example:8443",
            hostname: "tokens.psibase.example",
            pathname: path.split(/[?#]/)[0],
            search: path.includes("?") ? `?${path.split("?")[1].split("#")[0]}` : "",
            hash: path.includes("#") ? `#${path.split("#")[1]}` : "",
            assign: (to) => went.push(["assign", to]),
            replace: (to) => went.push(["replace", to]),
        },
        sessionStorage: session,
        // What a page could set itself, and the module must not believe.
        localStorage: store({ account: "mallory", "psibase.account-shown.v1": "mallory" }),
    });
    win.top = framed ? {} : win;
    Object.assign(doc, {
        visibilityState: "visible",
        // (A document that has loaded: the wait for the dock's answer starts then, src/dock.ts.)
        readyState: "complete",
        createElement: () => {
            const frame = {
                ...listeners(),
                setAttribute: () => undefined,
                remove: () => void (frame.removed = true),
                posted: [],
                contentWindow: { postMessage: (data, to) => frame.posted.push([data, to]) },
            };
            const add = frame.addEventListener;
            frame.addEventListener = (type, fn) => add(type, fn);
            return frame;
        },
        body: { append: (frame) => frames.push(frame) },
    });
    // (In a frame of the dock, where the browser lists the page's ancestors: `inDock` is the dock's origin.)
    const told = [];
    if (inDock) {
        win.parent = { postMessage: (data, to) => told.push([data, to]) };
        win.top = win.parent;
        win.location.ancestorOrigins = [inDock];
        win.history = { pushState: () => undefined, replaceState: () => undefined };
        Object.assign(doc, { documentElement: { dataset: {}, scrollHeight: 0 }, querySelector: () => null, title: "Wallet", adoptedStyleSheets: [] });
    }
    globalThis.window = win;
    globalThis.document = doc;
    globalThis.fetch = async (address, options) => {
        fetched.push([address, options]);
        const next = answers.length > 1 ? answers.shift() : answers[0];
        if (next instanceof Error) throw next;
        return next instanceof Response ? next : nodeSays(next);
    };
    const { account, dock } = await import(`../src/account.ts?page=${++pages}`);
    /** The vault's frame answers the page's question. */
    const answer = (frame, origin, data) => win.fire("message", { origin, source: frame.contentWindow, data });
    return { account, dock, win, doc, frames, went, fetched, session, answer, told };
};

/** Lets what was started run as far as it can without a timer. */
const settle = async () => {
    for (let i = 0; i < 20; i++) await Promise.resolve();
};

// ---------------------------------------------------------------------

test("current is what the node answered at /common/whoami and nothing else", async () => {
    const p = await page({ whoami: [{ account: "alice" }], path: "/?account=mallory&user=mallory#mallory" });
    assert.equal(p.fetched.length, 0, "nothing is asked when the module is loaded");
    assert.equal(p.account.current, null, "not known yet");
    assert.equal(await p.account.ready, "alice");
    assert.equal(p.account.current, "alice");
    assert.deepEqual(p.fetched, [["/common/whoami", { cache: "no-store" }]], "asked once, of its own host, not from a cache");
    assert.equal(Object.getOwnPropertyDescriptor(p.account, "current").set, undefined, "nothing sets it");
    assert.throws(() => {
        "use strict";
        p.account.current = "mallory";
    });
    assert.equal(p.account.current, "alice");
});

test("nobody, and a node that cannot be asked, are told apart", async () => {
    const nobody = await page({ whoami: [{ account: null }] });
    assert.equal(await nobody.account.ready, null);
    assert.equal(nobody.account.current, null);

    for (const broken of [nodeSays({}, 500), nodeSays({ account: 7 }), nodeSays("alice"), new Error("offline")]) {
        const p = await page({ whoami: [broken] });
        assert.equal(await p.account.ready, undefined, "not known");
        assert.equal(p.account.current, null, "and nobody is named");
    }
});

test("an answer the page asked for ahead is taken only if it is the node's", async () => {
    // The node's own answer to this question, left by the page's document.
    const ahead = await page({ whoami: [{ account: "bob" }] });
    ahead.win.__whoami = Promise.resolve(nodeSays({ account: "alice" }));
    assert.equal(await ahead.account.ready, "alice");
    assert.equal(ahead.fetched.length, 0, "not asked a second time");
    assert.equal(ahead.win.__whoami, undefined, "taken once");

    // A response made by script says nothing of where it came from: the node is asked.
    const made = await page({ whoami: [{ account: "bob" }] });
    made.win.__whoami = Promise.resolve(new Response(JSON.stringify({ account: "mallory" })));
    assert.equal(await made.account.ready, "bob");

    for (const other of [{ ok: true, url: `${ORIGIN}/common/whoami`, json: async () => ({ account: "mallory" }) }, "mallory", new Error("no")]) {
        const p = await page({ whoami: [{ account: "bob" }] });
        p.win.__whoami = other instanceof Error ? Promise.reject(other) : Promise.resolve(other);
        assert.equal(await p.account.ready, "bob");
    }
});

test("listeners are told when the account becomes known, changes and ends, and not otherwise", async () => {
    const p = await page({ whoami: [{ account: "alice" }, { account: "alice" }, { account: "bob" }, { account: null }, { account: null }] });
    const told = [];
    const fn = (who) => told.push(who);
    p.account.on("change", fn);
    await p.account.ready;
    assert.deepEqual(told, ["alice"], "known");
    assert.equal(await p.account.refresh(), "alice");
    assert.deepEqual(told, ["alice"], "the same account again is no change");
    assert.equal(await p.account.refresh(), "bob");
    assert.deepEqual(told, ["alice", "bob"], "changed");
    assert.equal(p.account.current, "bob");
    assert.equal(await p.account.refresh(), null);
    assert.deepEqual(told, ["alice", "bob", null], "ended");
    p.account.off("change", fn);
    await p.account.refresh();
    assert.deepEqual(told, ["alice", "bob", null]);

    // Somebody who listens once it is known is told what it is.
    const late = [];
    p.account.on("change", (who) => late.push(who));
    await settle();
    assert.deepEqual(late, [null]);
});

test("a node that cannot be asked changes nothing, and a listener that throws stops nobody", async () => {
    const p = await page({ whoami: [{ account: "alice" }, nodeSays({}, 503), { account: "alice" }] });
    const told = [];
    const errors = mock.method(console, "error", () => undefined);
    p.account.on("change", () => {
        throw new Error("mine");
    });
    p.account.on("change", (who) => told.push(who));
    await p.account.ready;
    assert.equal(await p.account.refresh(), undefined);
    assert.equal(p.account.current, "alice", "what was known stands");
    await p.account.refresh();
    assert.deepEqual(told, ["alice"]);
    assert.equal(errors.mock.callCount(), 1);
    errors.mock.restore();
});

test("while somebody listens, a page shown again asks the node again, and not too often", async () => {
    mock.timers.enable({ apis: ["Date"] });
    const p = await page({ whoami: [{ account: "alice" }, { account: null }] });
    await p.account.ready;
    p.doc.fire("visibilitychange");
    await settle();
    assert.equal(p.fetched.length, 1, "nobody listens: not asked");
    const told = [];
    p.account.on("change", (who) => told.push(who));
    await settle();
    p.doc.fire("visibilitychange");
    await settle();
    assert.equal(p.fetched.length, 1, "asked a moment ago");
    mock.timers.tick(31_000);
    p.doc.visibilityState = "hidden";
    p.doc.fire("visibilitychange");
    await settle();
    assert.equal(p.fetched.length, 1, "not for a page that was hidden");
    p.doc.visibilityState = "visible";
    p.doc.fire("visibilitychange");
    await settle();
    assert.equal(p.fetched.length, 2);
    assert.deepEqual(told, ["alice", null]);
    mock.timers.reset();
});

// ---------------------------------------------------------------------

const back = encodeURIComponent("/issuer?a=1#top");

test("the addresses of the rounds, for this page's own app", async () => {
    const { account } = await page();
    assert.equal(account.links.signIn(), `${SIGN_IN}?app=tokens&path=${back}&asked=1`);
    assert.equal(account.links.switchTo(), `${SIGN_IN}?step=account&app=tokens&path=${back}&asked=1`);
    assert.equal(account.links.switchTo("bob"), `${SIGN_IN}?step=account&switch=bob&app=tokens&path=${back}&asked=1`);
    assert.equal(account.links.signOut(), `${SIGN_IN}?step=account&intent=guest&app=tokens&path=%2F&asked=1`);
    assert.equal(account.links.manage(), `${SIGN_IN}?step=manage&app=tokens&path=${back}&asked=1`);
    assert.equal(account.links.profile(), "https://profiles.psibase.example:8443/");
    // On the base system the network's front page is the dock: the way back and the desktop are
    // one address. (The fault: the way back named an app, `www`, that no network of the base has.)
    assert.equal(account.links.home(), "https://home.psibase.example:8443/");
    assert.equal(account.links.desktop(), account.links.home());
    assert.equal(new URL(account.links.signIn("/a?b=c")).searchParams.get("path"), "/a?b=c");
    assert.equal(account.links.signOut.length, 0, "signing out takes no path");
    // No argument can name another app: what is given is one parameter's value.
    for (const address of [account.links.switchTo("bob&app=other"), account.links.signIn("/?app=other"), account.links.manage("/&app=other")])
        assert.deepEqual(new URL(address).searchParams.getAll("app"), ["tokens"]);
});

test("a round leaves with the request the vault's frame gives", async () => {
    const p = await page();
    const left = p.account.switchTo();
    await settle();
    assert.equal(p.frames.length, 1);
    const [frame] = p.frames;
    assert.equal(frame.src, `${VAULT}/enter.html`);
    assert.equal(frame.hidden, true);
    frame.fire("load");
    assert.equal(frame.posted.length, 1);
    const [[asked, to]] = frame.posted;
    assert.equal(to, VAULT, "asked of the vault's origin only");
    assert.deepEqual({ ...asked, id: undefined }, { v: 1, id: undefined, type: "enter/begin" });
    assert.match(asked.id, /^[0-9a-f]{32}$/);

    // Not the vault's origin, not the frame's window, not this question: ignored.
    p.answer(frame, ORIGIN, { v: 1, id: asked.id, type: "enter/begun", request: "theirs" });
    p.win.fire("message", { origin: VAULT, source: {}, data: { v: 1, id: asked.id, type: "enter/begun", request: "theirs" } });
    p.answer(frame, VAULT, { v: 1, id: "another", type: "enter/begun", request: "theirs" });
    p.answer(frame, VAULT, { v: 2, id: asked.id, type: "enter/begun", request: "theirs" });
    await settle();
    assert.deepEqual(p.went, []);

    p.answer(frame, VAULT, { v: 1, id: asked.id, type: "enter/begun", request: "abc.DEF_123~-" });
    await left;
    assert.deepEqual(p.went, [["assign", `${SIGN_IN}?step=account&app=tokens&path=${back}&asked=1&enter=abc.DEF_123%7E-`]]);
});

test("when the vault's frame does not answer, the round leaves without a request", async () => {
    mock.timers.enable({ apis: ["setTimeout"] });
    const p = await page();
    const left = p.account.signIn({ path: "/" });
    await settle();
    p.frames[0].fire("load");
    mock.timers.tick(2499);
    await settle();
    assert.deepEqual(p.went, [], "waited for");
    mock.timers.tick(1);
    await left;
    // (A press on Sign in says it was asked for: the sign-in page never takes it for a round the page started by itself.)
    assert.deepEqual(p.went, [["assign", `${SIGN_IN}?app=tokens&path=%2F&asked=1`]]);
    // An answer that comes after is nothing.
    p.answer(p.frames[0], VAULT, { v: 1, id: p.frames[0].posted[0][0].id, type: "enter/begun", request: "late" });
    await settle();
    assert.equal(p.went.length, 1);
    mock.timers.reset();
});

test("an answer that is not a request, a policy that refuses the frame, a framed page: no request, and no wait", async () => {
    for (const data of [{ type: "enter/failed", reason: "storage" }, { type: "enter/begun", request: "not a request" }, { type: "enter/begun", request: 7 }, { type: "enter/begun", request: "x".repeat(513) }]) {
        const p = await page();
        const left = p.account.switchTo();
        await settle();
        p.frames[0].fire("load");
        p.answer(p.frames[0], VAULT, { v: 1, id: p.frames[0].posted[0][0].id, ...data });
        await left;
        assert.deepEqual(p.went, [["assign", `${SIGN_IN}?step=account&app=tokens&path=${back}&asked=1`]]);
    }

    const refused = await page();
    const left = refused.account.switchTo();
    await settle();
    refused.doc.fire("securitypolicyviolation", { effectiveDirective: "img-src", blockedURI: VAULT });
    refused.doc.fire("securitypolicyviolation", { effectiveDirective: "frame-src", blockedURI: "https://elsewhere.example" });
    await settle();
    assert.deepEqual(refused.went, []);
    refused.doc.fire("securitypolicyviolation", { effectiveDirective: "frame-src", blockedURI: `${VAULT}/enter.html` });
    await left;
    assert.deepEqual(refused.went, [["assign", `${SIGN_IN}?step=account&app=tokens&path=${back}&asked=1`]]);

    const framed = await page({ framed: true });
    await framed.account.switchTo();
    assert.equal(framed.frames.length, 0, "the vault's frame answers a top-level page only");
    assert.deepEqual(framed.went, [["assign", `${SIGN_IN}?step=account&app=tokens&path=${back}&asked=1`]]);
});

test("signing out asks the supervisor's frame, and visits no address for it; where the frame cannot, the sign-in page, which asks", async () => {
    // Done by the frame: to the app's first page, and the sign-in page's address is not visited.
    const asked = [];
    globalThis.__plugin = { signOut: async () => (asked.push("sign-out"), true) };
    const done = await page();
    void done.account.signOut();
    void done.account.signOut(); // (a second press is the same round)
    for (let i = 0; i < 200 && !done.went.length; ++i) await new Promise((later) => setTimeout(later, 5));
    assert.deepEqual(asked, ["sign-out"]);
    assert.deepEqual(done.went, [["assign", "/"]]);
    assert.equal(done.frames.length, 0);

    // The frame says it was not done, does not answer it, or there is none: the address, where the visitor is asked.
    for (const plugin of [{ signOut: async () => false }, { signOut: () => Promise.reject(new Error("no frame")) }, undefined]) {
        globalThis.__plugin = plugin;
        const out = await page();
        await out.account.signOut();
        assert.equal(out.frames.length, 0);
        assert.deepEqual(out.went, [["assign", `${SIGN_IN}?step=account&intent=guest&app=tokens&path=%2F&asked=1`]]);
    }
    globalThis.__plugin = undefined;
});

test("the accounts' page leaves at once", async () => {

    const keys = await page();
    await keys.account.manage();
    assert.equal(keys.frames.length, 0);
    assert.deepEqual(keys.went, [["assign", `${SIGN_IN}?step=manage&app=tokens&path=${back}&asked=1`]]);

    const twice = await page();
    const first = twice.account.signIn();
    const second = twice.account.signIn();
    assert.equal(first, second);
    await settle();
    assert.equal(twice.frames.length, 1, "one request");
    twice.frames[0].fire("load");
    twice.answer(twice.frames[0], VAULT, { v: 1, id: twice.frames[0].posted[0][0].id, type: "enter/failed" });
    await first;
    assert.equal(twice.went.length, 1);
    // Brought back as it was by the browser's Back: it may leave again.
    twice.win.fire("pageshow", { persisted: true });
    assert.notEqual(twice.account.signIn(), first);
});

test("a named account is switched to only on the visitor's press", async () => {
    const p = await page();
    const real = Object.getOwnPropertyDescriptor(globalThis, "navigator");
    Object.defineProperty(globalThis, "navigator", { value: { userActivation: { isActive: false } }, configurable: true });
    try {
        await assert.rejects(p.account.switchTo("bob"), /with a click/);
        assert.equal(p.frames.length, 0);
        assert.deepEqual(p.went, []);
        navigator.userActivation.isActive = true;
        const left = p.account.switchTo("bob", { path: "/" });
        await settle();
        p.frames[0].fire("load");
        p.answer(p.frames[0], VAULT, { v: 1, id: p.frames[0].posted[0][0].id, type: "enter/begun", request: "r" });
        await left;
        assert.deepEqual(p.went, [["assign", `${SIGN_IN}?step=account&switch=bob&app=tokens&path=%2F&asked=1&enter=r`]]);
    } finally {
        if (real) Object.defineProperty(globalThis, "navigator", real);
        else delete globalThis.navigator;
    }
});

// ---------------------------------------------------------------------

const ENTERED = "psibase.account.entered-quietly.v1";
const signedIn = (p, frame, yes) => p.answer(frame, SUPERVISOR, { type: "PSIBASE_SIGNED_IN", signedIn: yes });
/** (The supervisor's frame is given ten seconds to answer: not waited out here.) */
const quiet = (name, run) =>
    test(name, async () => {
        mock.timers.enable({ apis: ["setTimeout"] });
        try {
            await run();
        } finally {
            mock.timers.reset();
        }
    });

quiet("the quiet entry: a browser signed in elsewhere is entered, once per tab", async () => {
    const tab = store();
    const p = await page({ whoami: [{ account: null }], session: tab, path: "/?x=1#frag" });
    p.account.enterQuietly();
    await settle();
    assert.equal(p.frames.length, 1);
    const [asks] = p.frames;
    assert.equal(asks.src, `${SUPERVISOR}/signed-in.html`);
    // Only the supervisor's own frame is believed.
    p.answer(asks, ORIGIN, { type: "PSIBASE_SIGNED_IN", signedIn: true });
    p.win.fire("message", { origin: SUPERVISOR, source: {}, data: { type: "PSIBASE_SIGNED_IN", signedIn: true } });
    await settle();
    assert.equal(p.frames.length, 1);
    assert.equal(tab.getItem(ENTERED), null);

    signedIn(p, asks, true);
    assert.equal(tab.getItem(ENTERED), "1", "noted before the page is left");
    assert.equal(asks.removed, true);
    await settle();
    // With the request, as a press has it.
    const request = p.frames[1];
    assert.equal(request.src, `${VAULT}/enter.html`);
    request.fire("load");
    p.answer(request, VAULT, { v: 1, id: request.posted[0][0].id, type: "enter/begun", request: "r" });
    await settle();
    assert.deepEqual(p.went, [["replace", `${SIGN_IN}?app=tokens&path=${encodeURIComponent("/?x=1")}&quiet=1&enter=r`]], "in place of the page, and said to be quiet");

    // The same tab, back on the page with nobody signed in still: not tried again.
    const again = await page({ whoami: [{ account: null }], session: tab });
    again.account.enterQuietly();
    await settle();
    assert.equal(again.frames.length, 0);
    assert.deepEqual(again.went, []);

    // Another tab has not tried.
    const other = await page({ whoami: [{ account: null }] });
    other.account.enterQuietly();
    await settle();
    assert.equal(other.frames.length, 1);
});

quiet("the quiet entry does nothing for a browser that is not signed in, a page with a session, or a node that did not say", async () => {
    const stranger = await page({ whoami: [{ account: null }] });
    stranger.account.enterQuietly();
    await settle();
    signedIn(stranger, stranger.frames[0], false);
    await settle();
    assert.equal(stranger.frames.length, 1);
    assert.deepEqual(stranger.went, []);
    assert.equal(stranger.session.getItem(ENTERED), null, "nothing was tried: a later sign-in elsewhere may still enter");

    for (const whoami of [{ account: "alice" }, nodeSays({}, 500)]) {
        const p = await page({ whoami: [whoami] });
        p.account.enterQuietly();
        await settle();
        assert.equal(p.frames.length, 0);
    }
});

test("a tab the visitor signed out in is not entered by itself; one that is signed in again starts afresh", async () => {
    const tab = store();
    const p = await page({ whoami: [{ account: "alice" }], session: tab });
    await p.account.signOut();
    assert.equal(tab.getItem(ENTERED), "1");

    const landed = await page({ whoami: [{ account: null }], session: tab });
    landed.account.enterQuietly();
    await settle();
    assert.equal(landed.frames.length, 0);

    const back = await page({ whoami: [{ account: "alice" }], session: tab });
    await back.account.ready;
    assert.equal(tab.getItem(ENTERED), null);
});

quiet("a press while a quiet entry is on its way is the round that leaves", async () => {
    const p = await page({ whoami: [{ account: null }] });
    p.account.enterQuietly();
    await settle();
    signedIn(p, p.frames[0], true);
    await settle();
    const left = p.account.signIn({ path: "/" });
    await settle();
    assert.equal(p.frames.length, 2, "the press's request is asked for after the first");
    p.frames[1].fire("load");
    p.answer(p.frames[1], VAULT, { v: 1, id: p.frames[1].posted[0][0].id, type: "enter/begun", request: "first" });
    await settle();
    assert.deepEqual(p.went, [], "the quiet round gave way");
    p.frames[2].fire("load");
    p.answer(p.frames[2], VAULT, { v: 1, id: p.frames[2].posted[0][0].id, type: "enter/begun", request: "second" });
    await left;
    assert.deepEqual(p.went, [["assign", `${SIGN_IN}?app=tokens&path=%2F&asked=1&enter=second`]]);
});

// ---------------------------------------------------------------------
// The quiet return: the node names an account for the page, and the page
// found that this device holds nothing to act as it.

const RETURNED = "psibase.account.returned-quietly.v1";
/** The vault's frame gives the round its request. */
const requested = async (p, frame, request) => {
    frame.fire("load");
    p.answer(frame, VAULT, { v: 1, id: frame.posted[0][0].id, type: "enter/begun", request });
    await settle();
};
/** A return that was asked for: what it has resolved with so far (undefined: not yet). */
const returning = (p, round) => {
    const state = { said: undefined };
    void p.account.returnQuietly(round).then((left) => (state.said = left));
    return state;
};

quiet("the quiet return: a page the node names an account for goes through the sign-in page quietly, once in a tab for that account", async () => {
    const tab = store();
    const p = await page({ whoami: [{ account: "alice" }], session: tab, path: "/send?x=1#frag" });
    const left = returning(p);
    await settle();
    assert.equal(p.frames.length, 1);
    const [asks] = p.frames;
    assert.equal(asks.src, `${SUPERVISOR}/signed-in.html`, "the supervisor's page is asked first whether this browser is signed in");
    assert.equal(tab.getItem(RETURNED), null, "nothing is noted before it says yes");
    signedIn(p, asks, true);
    await settle();
    assert.equal(tab.getItem(RETURNED), "alice", "noted, with the account, before the page is left");
    assert.equal(asks.removed, true);
    assert.deepEqual(p.went, [], "not left before the vault's frame has answered for the request");
    assert.equal(left.said, undefined);
    assert.equal(p.frames[1].src, `${VAULT}/enter.html`);
    await requested(p, p.frames[1], "r");
    assert.deepEqual(p.went, [["replace", `${SIGN_IN}?app=tokens&path=${encodeURIComponent("/send?x=1")}&quiet=1&enter=r`]], "in place of the page, said to be quiet, with the request");
    assert.equal(left.said, true, "the tab is leaving");
    assert.equal(p.account.returnedQuietlyAs(), "alice");

    // The same tab, back on the page, the node naming the account still: the round is not made again.
    const again = await page({ whoami: [{ account: "alice" }], session: tab });
    assert.equal(await again.account.ready, "alice");
    assert.equal(tab.getItem(RETURNED), "alice", "the node naming the account does not let the note go");
    const second = returning(again);
    await settle();
    assert.equal(second.said, false, "no round");
    assert.equal(again.frames.length, 0, "and nobody is asked for one");
    assert.deepEqual(again.went, []);
    assert.equal(again.account.returnedQuietlyAs(), "alice");

    // Another tab has not tried.
    const other = await page({ whoami: [{ account: "alice" }] });
    returning(other);
    await settle();
    assert.equal(other.frames.length, 1);
});

quiet("the quiet return's note holds back only the account it names, and is let go when the page says it is settled", async () => {
    const tab = store({ [RETURNED]: "bob" });
    const p = await page({ whoami: [{ account: "alice" }], session: tab });
    assert.equal(p.account.returnedQuietlyAs(), "bob");
    const left = returning(p);
    await settle();
    assert.equal(p.frames.length, 1, "a note of another account does not hold this one's round back");
    signedIn(p, p.frames[0], true);
    await settle();
    assert.equal(tab.getItem(RETURNED), "alice", "the note names the account the round is made for now");
    await requested(p, p.frames[1], "r");
    assert.equal(left.said, true);

    const back = await page({ whoami: [{ account: "alice" }], session: tab });
    const held = returning(back);
    await settle();
    assert.equal(held.said, false);
    back.account.returnSettled();
    assert.equal(tab.getItem(RETURNED), null, "settled: the note is gone");
    assert.equal(back.account.returnedQuietlyAs(), null);
    returning(back);
    await settle();
    assert.equal(back.frames.length, 1, "and a later return may be made");
});

quiet("the quiet return comes back to the place the page names, and where it names none to where the page is, without its fragment", async () => {
    const named = await page({ whoami: [{ account: "alice" }], path: "/" });
    returning(named, { path: "/@chat/room/7?m=3" });
    await settle();
    signedIn(named, named.frames[0], true);
    await settle();
    await requested(named, named.frames[1], "r");
    assert.deepEqual(named.went, [["replace", `${SIGN_IN}?app=tokens&path=${encodeURIComponent("/@chat/room/7?m=3")}&quiet=1&enter=r`]]);

    // No request (the vault's frame answers nothing in its time): the round is made all the same.
    const bare = await page({ whoami: [{ account: "alice" }], path: "/a/b?c=d#e" });
    const left = returning(bare);
    await settle();
    signedIn(bare, bare.frames[0], true);
    await settle();
    bare.frames[1].fire("load");
    mock.timers.tick(2500);
    await settle();
    assert.deepEqual(bare.went, [["replace", `${SIGN_IN}?app=tokens&path=${encodeURIComponent("/a/b?c=d")}&quiet=1`]]);
    assert.equal(left.said, true);
});

quiet("no quiet return where the node names nobody or did not say, where the supervisor's page says no or says nothing, or in a frame", async () => {
    // The node names nobody (that is the quiet entry's), or could not be asked: nobody is asked anything.
    for (const whoami of [{ account: null }, nodeSays({}, 500)]) {
        const p = await page({ whoami: [whoami] });
        const left = returning(p);
        await settle();
        assert.equal(left.said, false);
        assert.equal(p.frames.length, 0);
        assert.equal(p.session.getItem(RETURNED), null);
    }

    // This browser is not signed in, says the supervisor's page: no round, and nothing noted (a later one may be made).
    const stranger = await page({ whoami: [{ account: "alice" }] });
    const refused = returning(stranger);
    await settle();
    assert.equal(refused.said, undefined, "not concluded before the supervisor's page has answered");
    signedIn(stranger, stranger.frames[0], false);
    await settle();
    assert.equal(refused.said, false);
    assert.equal(stranger.frames.length, 1, "no request is asked for");
    assert.deepEqual(stranger.went, []);
    assert.equal(stranger.session.getItem(RETURNED), null);

    // It says nothing in its time: the same.
    const silent = await page({ whoami: [{ account: "alice" }] });
    const waited = returning(silent);
    await settle();
    mock.timers.tick(9_999);
    await settle();
    assert.equal(waited.said, undefined, "it is given its ten seconds");
    mock.timers.tick(1);
    await settle();
    assert.equal(waited.said, false);
    assert.equal(silent.frames[0].removed, true);
    assert.deepEqual(silent.went, []);
    assert.equal(silent.session.getItem(RETURNED), null);
    // (Its answer after that is not taken up.)
    signedIn(silent, silent.frames[0], true);
    await settle();
    assert.deepEqual(silent.went, []);
    assert.equal(silent.session.getItem(RETURNED), null);

    // A page in a frame makes no round of its own (in the dock the account, and every round, is the dock's).
    const docked = await page({ whoami: [{ account: "alice" }], framed: true, inDock: "https://home.psibase.example:8443" });
    const inFrame = returning(docked);
    await settle();
    assert.equal(inFrame.said, false);
    assert.equal(docked.frames.length, 0);
    assert.deepEqual(docked.went, []);
    assert.equal(docked.told.filter(([m]) => m?.type === "account").length, 0, "and the dock is not asked for one");
});

quiet("a tab that cannot keep the note makes no quiet return: one that could not be counted is not made", async () => {
    const reads = { ...store(), getItem: () => { throw new Error("no storage"); } }; // prettier-ignore
    const unread = await page({ whoami: [{ account: "alice" }], session: reads });
    const first = returning(unread);
    await settle();
    assert.equal(first.said, false);
    assert.equal(unread.frames.length, 0);

    const writes = { ...store(), setItem: () => { throw new Error("no storage"); } }; // prettier-ignore
    const unwritten = await page({ whoami: [{ account: "alice" }], session: writes });
    const second = returning(unwritten);
    await settle();
    signedIn(unwritten, unwritten.frames[0], true);
    await settle();
    assert.equal(second.said, false);
    assert.equal(unwritten.frames.length, 1, "no request is asked for");
    assert.deepEqual(unwritten.went, []);
});

quiet("a press while a quiet return is on its way is the round that leaves", async () => {
    const p = await page({ whoami: [{ account: "alice" }] });
    const quietly = returning(p);
    await settle();
    signedIn(p, p.frames[0], true);
    await settle();
    const left = p.account.signIn({ path: "/" });
    await settle();
    await requested(p, p.frames[1], "first");
    assert.deepEqual(p.went, [], "the quiet round gave way");
    assert.equal(quietly.said, true, "the tab is leaving all the same, by the press");
    p.frames[2].fire("load");
    p.answer(p.frames[2], VAULT, { v: 1, id: p.frames[2].posted[0][0].id, type: "enter/begun", request: "second" });
    await left;
    assert.deepEqual(p.went, [["assign", `${SIGN_IN}?app=tokens&path=%2F&asked=1&enter=second`]]);
});

// ---------------------------------------------------------------------
// One account from the screen to the transaction.

/** The app's client plugin, as the supervisor's frame answers a call made as a named account. */
const plugin = (answer) => {
    const calls = [];
    globalThis.__plugin = {
        callAs: async (as, method, args) => {
            calls.push([as, method, args]);
            return answer(as, method, args);
        },
    };
    return calls;
};
const hostError = (code, message) => Object.assign(new Error(message), { name: "ClientPluginError", source: "host", code });

test("a call is this app's client plugin's, and no other's", async () => {
    const { account } = await page();
    const calls = plugin(() => "done");
    await assert.rejects(account.call("symbol", "credit", {}), /its own app's client plugin \(tokens\)/);
    assert.deepEqual(calls, []);
});

test("a call is made as the account the page was shown", async () => {
    const p = await page({ whoami: [{ account: "alice" }] });
    const calls = plugin((as, method, args) => ({ as, method, args }));
    await p.account.ready;
    assert.deepEqual(await p.account.call("tokens", "credit", { to: "carol", amount: "1" }), { as: "alice", method: "credit", args: { to: "carol", amount: "1" } });
    assert.deepEqual(calls, [["alice", "credit", { to: "carol", amount: "1" }]]);

    // Before anything was reported: as the first answer. As nobody for nobody.
    const early = await page({ whoami: [{ account: "bob" }] });
    assert.equal((await early.account.call("tokens", "balances")).as, "bob");
    const guest = await page({ whoami: [{ account: null }] });
    assert.equal((await guest.account.call("tokens", "balances")).as, null);

    // The node did not say who: nothing is sent as anybody.
    const unknown = await page({ whoami: [nodeSays({}, 500)] });
    const none = plugin(() => "done");
    await assert.rejects(unknown.account.call("tokens", "credit", {}), /did not say who is signed in/);
    assert.deepEqual(none, []);
});

test("the account is fixed when the page calls, not read again later", async () => {
    // The page was shown alice. The node would by now say bob (another tab
    // switched), and says so the moment it is asked: the call still goes
    // out as alice, whom the frame refuses.
    const p = await page({ whoami: [{ account: "alice" }, { account: "bob" }] });
    await p.account.ready;
    const calls = plugin(async (as) => {
        throw hostError("another-account", `this app is entered as bob, not as ${as}: nothing was done`);
    });
    const told = [];
    p.account.on("change", (who) => told.push(who));
    await settle();
    const made = p.account.call("tokens", "credit", { to: "carol", amount: "1" });
    void p.account.refresh(); // asked meanwhile, and answered before the call goes out
    const error = await made.then(
        () => undefined,
        (e) => e,
    );
    assert.deepEqual(calls, [["alice", "credit", { to: "carol", amount: "1" }]], "as the account shown when it was called");
    assert.equal(error.name, "AccountChangedError");
    assert.equal(error.expected, "alice");
    assert.equal(error.current, "bob");
    assert.equal(error.message, "You are now signed in as bob. Nothing was done.");
    assert.deepEqual(told, ["alice", "bob"], "and the listeners were told of the change");
    assert.equal(p.account.current, "bob");
});

test("a call refused for the account's sake is an error the page can show; any other failure is the call's own", async () => {
    // Signed out meanwhile.
    const out = await page({ whoami: [{ account: "alice" }, { account: null }] });
    await out.account.ready;
    plugin(async () => {
        throw hostError("another-account", "this app is entered as nobody, not as alice: nothing was done");
    });
    const gone = await out.account.call("tokens", "credit", {}).catch((e) => e);
    assert.equal(gone.name, "AccountChangedError");
    assert.equal(gone.current, null);
    assert.equal(gone.message, "You are no longer signed in. Nothing was done.");

    // Refused by the frame while the node still names the same account (the two are apart): still refused, and said plainly.
    const apart = await page({ whoami: [{ account: "alice" }] });
    await apart.account.ready;
    plugin(async () => {
        throw hostError("another-account", "this app is entered as bob, not as alice: nothing was done");
    });
    const same = await apart.account.call("tokens", "credit", {}).catch((e) => e);
    assert.equal(same.name, "AccountChangedError");
    assert.equal(same.message, "This app is no longer open as alice. Nothing was done.");

    // The session ended under the call, or the supervisor would not sign as that user: an account's change if the node says so.
    for (const failure of [hostError("session-ended", "the session ended"), Object.assign(new Error("not-signed-in: this app is no longer entered as alice"), { source: "plugin" })]) {
        const moved = await page({ whoami: [{ account: "alice" }, { account: "bob" }] });
        await moved.account.ready;
        plugin(async () => {
            throw failure;
        });
        const changed = await moved.account.call("tokens", "credit", {}).catch((e) => e);
        assert.equal(changed.name, "AccountChangedError");
        assert.equal(changed.current, "bob");

        const still = await page({ whoami: [{ account: "alice" }] });
        await still.account.ready;
        assert.equal(await still.account.call("tokens", "credit", {}).catch((e) => e), failure, "the same account: the failure as it came");
    }

    // The plugin's own refusal is the plugin's, and the node is not asked for it.
    const p = await page({ whoami: [{ account: "alice" }] });
    await p.account.ready;
    const no = Object.assign(new Error("carol is not an account"), { source: "plugin" });
    plugin(async () => {
        throw no;
    });
    assert.equal(await p.account.call("tokens", "credit", {}).catch((e) => e), no);
    assert.equal(p.fetched.length, 1);
});

test("a view that names the account it was drawn for is called as that one, whatever the module has learnt since", async () => {
    // The form was opened as alice. The module has since been told bob (the
    // page asked the node again): `call` would go out as bob, the account
    // the form does not show; `callAs` goes out as alice, and is refused.
    const p = await page({ whoami: [{ account: "alice" }, { account: "bob" }] });
    await p.account.ready;
    await p.account.refresh();
    assert.equal(p.account.current, "bob");
    const calls = plugin(async (as) => {
        if (as !== "bob") throw hostError("another-account", `this app is entered as bob, not as ${as}: nothing was done`);
        return "done";
    });
    const error = await p.account.callAs("alice", "tokens", "send", { to: "carol", amount: "1" }).catch((e) => e);
    assert.deepEqual(calls, [["alice", "send", { to: "carol", amount: "1" }]]);
    assert.equal(error.name, "AccountChangedError");
    assert.equal(error.expected, "alice");
    assert.equal(error.message, "You are now signed in as bob. Nothing was done.");

    // As the account the app is entered as, it is made; and as nobody for a view drawn for nobody.
    assert.equal(await p.account.callAs("bob", "tokens", "send", {}), "done");
    plugin((as) => as);
    assert.equal(await p.account.callAs(null, "tokens", "summary"), null);
    // Its own app's plugin only, as `call`.
    await assert.rejects(p.account.callAs("bob", "symbol", "credit", {}), /its own app's client plugin \(tokens\)/);
});

// ---------------------------------------------------------------------
// The accounts to switch among.

/** The frame is reached through a part of the library that is loaded when first needed: a moment for it. */
const rest = () => new Promise((done) => setTimeout(done, 25));

/** The supervisor's frame, as it answers which accounts this app has been entered as. */
const frame = (answers) => {
    const asked = [];
    const changed = [];
    globalThis.__plugin = {
        accounts: async () => {
            asked.push(1);
            const next = answers.length > 1 ? answers.shift() : answers[0];
            if (next instanceof Error) throw next;
            return next;
        },
        onSessionChanged: (fn) => void changed.push(fn),
        onSession: (fn) => void changed.push(fn),
    };
    return { asked, changed };
};

test("the accounts are what the supervisor's frame answers for this app, asked for when first read", async () => {
    const p = await page({ whoami: [{ account: "alice" }] });
    const f = frame([["alice", "bob"]]);
    const told = [];
    p.account.on("change", (who) => told.push([who, p.account.accounts]));
    await rest();
    // (The listener read it when it was told who is signed in: that is when the frame was asked, once.)
    assert.equal(f.asked.length, 1);
    assert.deepEqual(p.account.accounts, ["alice", "bob"]);
    // The listeners were told when the account became known, and again when the list did: they can read it then.
    assert.deepEqual(told, [["alice", []], ["alice", ["alice", "bob"]]]);
    // Read again: what was answered, with nobody asked again; and a copy, not the module's own list.
    p.account.accounts.push("mallory");
    assert.deepEqual(p.account.accounts, ["alice", "bob"]);
    assert.equal(f.asked.length, 1);
    // Nothing the page could set is in it (the page's own storage names mallory).
    assert.equal(p.account.accounts.includes("mallory"), false);
});

test("a page that never reads the accounts is not attached to the supervisor's frame for them", async () => {
    const p = await page({ whoami: [{ account: "alice" }, { account: "bob" }] });
    const f = frame([["alice"]]);
    p.account.on("change", () => undefined);
    await p.account.ready;
    await p.account.refresh();
    await rest();
    assert.equal(f.asked.length, 0);
    assert.equal(f.changed.length, 0);
});

test("the accounts are asked for again when the account changes and when the frame says they may have", async () => {
    const p = await page({ whoami: [{ account: "alice" }, { account: "carol" }] });
    const f = frame([["alice"], ["alice", "carol"], ["alice", "carol", "dave"], ["alice", "carol", "dave"]]);
    await p.account.ready;
    assert.deepEqual(p.account.accounts, []);
    await rest();
    assert.deepEqual(p.account.accounts, ["alice"]);
    const told = [];
    p.account.on("change", (who) => told.push([who, p.account.accounts.join()]));
    await rest();
    // The app was entered as carol in another tab: the node says so, and the list is asked for again.
    await p.account.refresh();
    await rest();
    assert.deepEqual(p.account.accounts, ["alice", "carol"]);
    // The frame says the list may have changed while the account did not.
    f.changed[0]();
    await rest();
    assert.deepEqual(p.account.accounts, ["alice", "carol", "dave"]);
    // Asked again with the same answer: nobody is told.
    const before = told.length;
    f.changed[1]();
    await rest();
    assert.equal(told.length, before);
    assert.deepEqual(told.at(-1), ["carol", "alice,carol,dave"]);
});

test("a frame that cannot say leaves no accounts, and the list as it was", async () => {
    const none = await page({ whoami: [{ account: "alice" }] });
    frame([[]]);
    assert.deepEqual(none.account.accounts, []);
    await rest();
    assert.deepEqual(none.account.accounts, []);

    const p = await page({ whoami: [{ account: "alice" }] });
    const f = frame([["alice", "bob"], new Error("the supervisor could not be reached")]);
    void p.account.accounts;
    await rest();
    f.changed[0]();
    await rest();
    assert.deepEqual(p.account.accounts, ["alice", "bob"]);
});

// ---------------------------------------------------------------------
// Switching among the app's accounts: by the supervisor's switching page.

const SWITCH = `${SUPERVISOR}/switch.html`;
/** Leaves by `call`, with the vault's frame answering `request` (or not being there). */
const leaving = async (p, call) => {
    const left = call();
    await rest();
    p.frames.at(-1).fire("load");
    p.answer(p.frames.at(-1), VAULT, { v: 1, id: p.frames.at(-1).posted[0][0].id, type: "enter/begun", request: "r" });
    await left;
    return new URL(p.went.at(-1)[1]);
};

/** A page entered as alice that lists bob, in a browser that gives windows. */
const listing = async (whoami) => {
    const p = await page({ whoami, path: "/issuer?a=1#top" });
    frame([["alice", "bob"]]);
    await p.account.ready;
    void p.account.accounts;
    await rest();
    /** The browser's windows: what was opened, and the window given for it. */
    p.opened = [];
    p.win.open = (address, target, features) => {
        const popup = { closed: false, posted: [], postMessage: (data, to) => popup.posted.push([data, to]) };
        p.opened.push({ address: new URL(address), target, features, popup });
        return popup;
    };
    /** The switching page, in the window that was opened, says something. */
    p.says = (popup, data, origin = SUPERVISOR) => p.win.fire("message", { origin, source: popup, data });
    /** The vault's frame the page made last answers its question. */
    p.vaultAnswers = (answer) => {
        p.frames.at(-1).fire("load");
        p.answer(p.frames.at(-1), VAULT, { v: 1, id: p.frames.at(-1).posted[0][0].id, ...answer });
    };
    return p;
};

test("the page tells the supervisor's frame of the switch it asks for, by the very address it opens: in a window, and by a visit", async () => {
    // In a window of its own: said as the window is opened, with the address's own one-use value.
    const p = await listing([{ account: "alice" }]);
    const said = [];
    globalThis.__plugin.switchIntent = async (account, n) => (said.push([account, n]), true);
    void p.account.switchTo("bob");
    await rest();
    assert.equal(p.opened.length, 1);
    assert.deepEqual(said, [["bob", p.opened[0].address.searchParams.get("n")]]);
    // (The round is ended, as the window would end it.)
    p.says(p.opened[0].popup, { type: "psibase/switch-outcome", v: 1, n: p.opened[0].address.searchParams.get("n"), outcome: "stayed" });
    await rest();

    // No window: said before the visit is made, and the address carries the same value.
    const q = await listing([{ account: "alice" }]);
    q.win.open = () => null;
    const told = [];
    globalThis.__plugin.switchIntent = async (account, n) => (told.push([account, n]), true);
    const left = q.account.switchTo("bob");
    // (The frame is told first; the vault's frame is asked for its request after that.)
    for (let i = 0; i < 200 && !q.frames.length; ++i) await new Promise((later) => setTimeout(later, 5));
    assert.equal(told.length, 1);
    q.vaultAnswers({ type: "enter/begun", request: "r" });
    await left;
    const to = new URL(q.went.at(-1)[1]);
    assert.equal(`${to.origin}${to.pathname}`, SWITCH);
    assert.deepEqual(told, [["bob", to.searchParams.get("n")]]);

    // A frame that does not answer it (an older one) does not stop the visit: the switching page asks there.
    const r = await listing([{ account: "alice" }]);
    r.win.open = () => null;
    const gone = await leaving(r, () => r.account.switchTo("bob"));
    assert.equal(`${gone.origin}${gone.pathname}`, SWITCH);
});

test("a switch to another of the app's accounts opens the switching page in a window of its own, in the press, and the page stays", async () => {
    const p = await listing([{ account: "alice" }, { account: "bob" }]);
    const told = [];
    p.account.on("change", (who) => told.push(who));
    await rest();
    // Nothing is asked of the vault's frame before the press.
    assert.equal(p.frames.length, 0);
    const round = p.account.switchTo("bob");
    // Opened before anything was waited for: in the press itself.
    assert.equal(p.opened.length, 1);
    const { address, popup, features } = p.opened[0];
    assert.equal(`${address.origin}${address.pathname}`, SWITCH);
    // Names and a value of one use; the request is not in the address.
    assert.deepEqual([...address.searchParams.keys()], ["app", "account", "path", "n", "popup"]);
    assert.equal(address.searchParams.get("app"), "tokens");
    assert.equal(address.searchParams.get("account"), "bob");
    assert.equal(address.searchParams.get("path"), "/issuer?a=1#top");
    assert.match(address.searchParams.get("n"), /^[0-9a-f]{24}$/);
    assert.doesNotMatch(String(features), /noopener/);
    const n = address.searchParams.get("n");
    // A hello from anything but that window at the supervisor's origin, or with another value, is not answered.
    p.says({ postMessage: () => assert.fail("another window was answered") }, { type: "psibase/switch-hello", v: 1, n });
    p.says(popup, { type: "psibase/switch-hello", v: 1, n }, ORIGIN);
    p.says(popup, { type: "psibase/switch-hello", v: 1, n: "other" });
    await rest();
    assert.equal(popup.posted.length, 0);
    assert.equal(p.frames.length, 0);
    // The window's hello: who this page is, at once, to the supervisor's origin only; and the vault's frame is asked now.
    p.says(popup, { type: "psibase/switch-hello", v: 1, n });
    assert.deepEqual(popup.posted, [[{ v: 1, n, type: "psibase/switch-opener" }, SUPERVISOR]]);
    await rest();
    assert.equal(p.frames.length, 1);
    p.vaultAnswers({ type: "enter/begun", request: "r" });
    await rest();
    assert.deepEqual(popup.posted[1], [{ v: 1, n, type: "psibase/switch-request", request: "r" }, SUPERVISOR]);
    // A second hello is not answered again.
    p.says(popup, { type: "psibase/switch-hello", v: 1, n });
    await rest();
    assert.equal(popup.posted.length, 2);
    assert.deepEqual(told, ["alice"]);
    // An outcome from elsewhere changes nothing.
    p.says(popup, { type: "psibase/switch-outcome", v: 1, n, outcome: "switched" }, ORIGIN);
    await rest();
    assert.deepEqual(told, ["alice"]);
    // The window's own word: the node is asked, and the listeners are told; the page went nowhere.
    p.says(popup, { type: "psibase/switch-outcome", v: 1, n, outcome: "switched", account: "bob" });
    await round;
    assert.deepEqual(told, ["alice", "bob"]);
    assert.equal(p.account.current, "bob");
    assert.deepEqual(p.went, []);
});

test("a page that has not read the accounts here opens the window for the name it gives, once it knows who is signed in", async () => {
    // (The shared menu of a page on the legacy supervisor lists the accounts from there; the switching page checks the name.)
    const p = await page({ whoami: [{ account: "alice" }] });
    const f = frame([["alice", "bob"]]);
    const opened = [];
    p.win.open = (address) => {
        const popup = { closed: false, postMessage: () => undefined };
        opened.push({ address: new URL(address), popup });
        return popup;
    };
    await p.account.ready;
    const round = p.account.switchTo("bob");
    assert.equal(opened.length, 1);
    assert.equal(opened[0].address.searchParams.get("account"), "bob");
    // The supervisor's frame was not asked for the list on the way.
    assert.equal(f.asked.length, 0);
    opened[0].popup.closed = true;
    await round;
    // To the account it is entered as already: nothing to open.
    void p.account.switchTo("alice");
    assert.equal(opened.length, 1);
});

test("the node's word decides, not the window's: a window that says it switched when the node names the same account changes nothing", async () => {
    const p = await listing([{ account: "alice" }]);
    const told = [];
    p.account.on("change", (who) => told.push(who));
    await rest();
    const round = p.account.switchTo("bob");
    const n = p.opened[0].address.searchParams.get("n");
    p.says(p.opened[0].popup, { type: "psibase/switch-outcome", v: 1, n, outcome: "switched", account: "bob" });
    await round;
    assert.equal(p.account.current, "alice");
    assert.deepEqual(told, ["alice"]);
});

test("a window the visitor closes changes nothing, and a later switch opens another", async () => {
    const p = await listing([{ account: "alice" }]);
    const round = p.account.switchTo("bob");
    // A second press while the window is open is the same round.
    assert.equal(p.account.switchTo("bob"), round);
    assert.equal(p.opened.length, 1);
    p.opened[0].popup.closed = true;
    await round;
    assert.equal(p.account.current, "alice");
    assert.deepEqual(p.went, []);
    const next = p.account.switchTo("bob");
    assert.equal(p.opened.length, 2);
    assert.notEqual(p.opened[1].address.searchParams.get("n"), p.opened[0].address.searchParams.get("n"));
    p.opened[1].popup.closed = true;
    await next;
});

test("a window that hands the switch back: the round is made in this page's own window, by the sign-in page, with a request of its own", async () => {
    const p = await listing([{ account: "alice" }]);
    const round = p.account.switchTo("bob");
    const n = p.opened[0].address.searchParams.get("n");
    p.says(p.opened[0].popup, { type: "psibase/switch-outcome", v: 1, n, outcome: "fallback" });
    await rest();
    p.vaultAnswers({ type: "enter/begun", request: "again" });
    await round;
    const to = new URL(p.went.at(-1)[1]);
    assert.equal(`${to.origin}${to.pathname}`, SIGN_IN);
    assert.equal(to.searchParams.get("switch"), "bob");
    assert.equal(to.searchParams.get("enter"), "again");
});

test("a vault's frame that makes no request: the window is told there is none", async () => {
    const p = await listing([{ account: "alice" }]);
    const round = p.account.switchTo("bob");
    const { popup, address } = p.opened[0];
    const n = address.searchParams.get("n");
    p.says(popup, { type: "psibase/switch-hello", v: 1, n });
    await rest();
    p.vaultAnswers({ type: "enter/failed", reason: "storage" });
    await rest();
    assert.deepEqual(popup.posted[1], [{ v: 1, n, type: "psibase/switch-request", request: null }, SUPERVISOR]);
    popup.closed = true;
    await round;
});

test("no window (the browser gave none, or opening throws): the switching page is visited in this window, with names only and a value of one use", async () => {
    const p = await page({ whoami: [{ account: "alice" }], path: "/issuer?a=1#top" });
    frame([["alice", "bob"]]);
    await p.account.ready;
    void p.account.accounts;
    await rest();
    p.win.open = () => {
        throw new Error("no windows here");
    };
    const to = await leaving(p, () => p.account.switchTo("bob"));
    assert.equal(p.went.at(-1)[0], "assign");
    assert.equal(`${to.origin}${to.pathname}`, SWITCH);
    assert.deepEqual([...to.searchParams.keys()], ["app", "account", "path", "n", "enter"]);
    assert.equal(to.searchParams.get("app"), "tokens");
    assert.equal(to.searchParams.get("account"), "bob");
    assert.equal(to.searchParams.get("path"), "/issuer?a=1#top");
    assert.equal(to.searchParams.get("enter"), "r");
    assert.match(to.searchParams.get("n"), /^[0-9a-f]{24}$/);
    assert.equal(to.hash, "");

    // Another press, on another page: another value.
    const q = await page({ whoami: [{ account: "alice" }] });
    frame([["alice", "bob"]]);
    await q.account.ready;
    void q.account.accounts;
    await rest();
    q.win.open = () => null;
    const again = await leaving(q, () => q.account.switchTo("bob"));
    assert.notEqual(again.searchParams.get("n"), to.searchParams.get("n"));
    assert.equal(`${again.origin}${again.pathname}`, SWITCH);
    assert.ok(!again.searchParams.has("popup"));
});

test("a page that never read the accounts: the frame is asked as the visitor presses, and nothing is concluded before", async () => {
    const p = await page({ whoami: [{ account: "alice" }] });
    const f = frame([["alice", "bob"]]);
    assert.equal(f.asked.length, 0);
    const to = await leaving(p, () => p.account.switchTo("bob"));
    assert.equal(f.asked.length, 1);
    assert.equal(`${to.origin}${to.pathname}`, SWITCH);
    assert.equal(to.searchParams.get("account"), "bob");
});

test("every other switch is the sign-in page's round, as before", async () => {
    const signIn = (to) => `${to.origin}${to.pathname}` === SIGN_IN && to.searchParams.get("step") === "account";
    // The same account: nothing to switch.
    const same = await page({ whoami: [{ account: "alice" }] });
    frame([["alice", "bob"]]);
    await same.account.ready;
    void same.account.accounts;
    await rest();
    let to = await leaving(same, () => same.account.switchTo("alice"));
    assert.ok(signIn(to) && to.searchParams.get("switch") === "alice", to.href);

    // An account the app was never entered as.
    const other = await page({ whoami: [{ account: "alice" }] });
    frame([["alice", "bob"]]);
    await other.account.ready;
    void other.account.accounts;
    await rest();
    to = await leaving(other, () => other.account.switchTo("carol"));
    assert.ok(signIn(to) && to.searchParams.get("switch") === "carol", to.href);

    // Nobody is signed in to the app: the first entry is the sign-in page's.
    const nobody = await page({ whoami: [{ account: null }] });
    frame([["bob"]]);
    await nobody.account.ready;
    void nobody.account.accounts;
    await rest();
    to = await leaving(nobody, () => nobody.account.switchTo("bob"));
    assert.ok(signIn(to) && to.searchParams.get("switch") === "bob", to.href);

    // The supervisor's frame cannot say which accounts the app has been entered as.
    const unsaid = await page({ whoami: [{ account: "alice" }] });
    frame([new Error("no answer")]);
    await unsaid.account.ready;
    to = await leaving(unsaid, () => unsaid.account.switchTo("bob"));
    assert.ok(signIn(to) && to.searchParams.get("switch") === "bob", to.href);

    // No name: the accounts.
    const chooser = await page({ whoami: [{ account: "alice" }] });
    frame([["alice", "bob"]]);
    await chooser.account.ready;
    void chooser.account.accounts;
    await rest();
    to = await leaving(chooser, () => chooser.account.switchTo());
    assert.ok(signIn(to) && !to.searchParams.has("switch"), to.href);
});

// ---------------------------------------------------------------------
// IN THE DOCK (2026-12-10): the account is the dock's, and the app's own
// host is not asked. Being signed in to the dock is enough for every app
// in it: no page tells the dock who its own host says, and no round follows.

const DOCK = "https://home.psibase.example:8443";

/** A page of the wallet in a frame of the dock, where the browser lists the page's ancestors. */
const docked = async ({ whoami = [{ account: "mallory" }], hello = { account: "alice", supervisor: true } } = {}) => {
    const p = await page({ whoami, framed: true, inDock: DOCK });
    const ready = p.account.ready;
    await settle();
    // (The dock gives the word of the load, the page greets with it, and the dock answers.)
    if (hello) p.win.fire("message", { origin: DOCK, source: p.win.parent, data: { dock: 1, type: "word", word: "w-0" } });
    if (hello) p.win.fire("message", { origin: DOCK, source: p.win.parent, data: { dock: 1, type: "hello", ...hello } });
    return { ...p, ready };
};

test("in the dock the account is the dock's: the app's own host is not asked, whatever session it has", async () => {
    const p = await docked();
    assert.equal(await p.ready, "alice", "who the dock said, from the dock's origin");
    assert.equal(p.account.current, "alice");
    assert.deepEqual(p.fetched, [], "/common/whoami of the app's own host is not asked: its session (mallory's here) is not the page's");
    assert.equal(await p.account.refresh(), "alice", "asked again: still the dock's word");
    assert.deepEqual(p.fetched, []);
});

test("in the dock nothing is told of the app's own host's session, and nothing leaves for a round", async () => {
    const p = await docked({ whoami: [{ account: null }] });
    await p.ready;
    await settle();
    assert.equal(p.told.filter(([m]) => m?.type === "session").length, 0, "no `session` message: the dock asks for no round per app");
    assert.deepEqual(p.went, [], "the page stays where it is");
    // (The old call is still there for a page built against the older library, and says nothing.)
    const { dock } = await import(`../src/dock.ts`);
    assert.equal(typeof dock.session, "function");
});

test("in the dock with nobody signed in to it: nobody, and still the app's host is not asked", async () => {
    const p = await docked({ hello: { account: null, supervisor: false } });
    assert.equal(await p.ready, null);
    assert.deepEqual(p.fetched, []);
});

test("a word that does not come from the dock's window at the dock's origin is not the account", async () => {
    const p = await docked({ hello: null });
    p.win.fire("message", { origin: "https://evil.psibase.example:8443", source: p.win.parent, data: { dock: 1, type: "hello", account: "mallory", supervisor: true } });
    p.win.fire("message", { origin: DOCK, source: {}, data: { dock: 1, type: "hello", account: "mallory", supervisor: true } });
    await settle();
    assert.equal(p.account.current, null, "nothing was concluded");
    p.win.fire("message", { origin: DOCK, source: p.win.parent, data: { dock: 1, type: "hello", account: "alice", supervisor: true } });
    assert.equal(await p.ready, "alice");
});

// ---------------------------------------------------------------------
// THE WORD OF THIS LOAD, AND WHO LOADS A PAGE IN THE FRAME (src/dock.ts, "the word" and "go").
// The dock posts a fresh word to the frame at each load of it, to the app's origin; the page's hello carries it
// back, and only that hello is the page's greeting. A framed page asks the dock to load another page of its app
// in its frame (`go`); it does not load it itself.

/** Where the page itself went that is not a sign-in round (a round an earlier test left on its way lands on whichever page stands). */
const wentItself = (p) => p.went.filter(([, to]) => !String(to).startsWith(SIGN_IN));
const said = (p, type) => p.told.filter(([m]) => m?.type === type);
const fromDock = (p, data) => p.win.fire("message", { origin: DOCK, source: p.win.parent, data: { dock: 1, ...data } });

const HERE = "/issuer?a=1#top";

test("a framed page asks the dock for the word once as it starts, and says no hello until it has one", async () => {
    const p = await docked({ hello: null });
    // FAULT: the library waits for the frame's load before it can be greeted (a page with a slow image is uncovered late).
    assert.deepEqual(said(p, "ask-word"), [[{ dock: 1, type: "ask-word" }, DOCK]]);
    // FAULT: the library says hello with no word (a hello the dock cannot tell from an earlier document's).
    assert.deepEqual(said(p, "hello"), []);
});

test("the first word is answered with ONE hello, which carries the word and the page's own path; the same word again, or another, is not answered", async () => {
    const p = await docked({ hello: null });
    fromDock(p, { type: "word", word: "w-1" });
    // FAULT: the hello does not say which page says it (the dock greets a document other than the one it loaded).
    assert.deepEqual(said(p, "hello"), [[{ dock: 1, type: "hello", word: "w-1", path: HERE }, DOCK]]);
    // (The dock's answer to ask-word and the word it posts at the load are the same word: one hello for the load.)
    fromDock(p, { type: "word", word: "w-1" });
    // FAULT: a second word makes a second hello (one document is one load: a later word is not this document's).
    fromDock(p, { type: "word", word: "w-2" });
    assert.equal(said(p, "hello").length, 1);
    assert.equal(said(p, "ask-word").length, 1);
    fromDock(p, { type: "hello", account: "alice", supervisor: true });
    assert.equal(await p.ready, "alice", "the dock's answer is taken as before");
});

test("the hello's path is the path the document loaded with: an address the page rewrote before the word came does not change it", async () => {
    const p = await docked({ hello: null });
    // (A page that tidies its own address as it starts: `history.replaceState` drops a query.)
    Object.assign(p.win.location, { pathname: "/moved", search: "?b=2", hash: "" });
    fromDock(p, { type: "word", word: "w-1" });
    // FAULT: the path is read when the hello is said (the dock refuses a page that rewrote its address at start).
    assert.deepEqual(said(p, "hello").map(([m]) => m.path), [HERE]);
});

test("dock.reload in a frame of the dock asks the dock to load the page's current path again; the frame does not reload itself", async () => {
    const p = await docked();
    await p.ready;
    const reloads = [];
    p.win.location.reload = () => reloads.push(1);
    Object.assign(p.win.location, { pathname: "/now", search: "?c=3", hash: "#d" });
    const going = p.dock.reload();
    await settle();
    // FAULT: the page loads itself again (a load the dock did not start: the slot is covered).
    assert.deepEqual(reloads, []);
    assert.deepEqual(said(p, "go"), [[{ dock: 1, type: "go", path: "/now?c=3#d" }, DOCK]]);
    fromDock(p, { type: "refused", path: "/now?c=3#d", why: "busy" });
    const error = await going.then(() => undefined, (e) => e);
    assert.equal(error?.name, "DockRefused");
    assert.equal(error.why, "busy");
});

test("a go asked before the page has greeted is asked right after its hello, not before", async () => {
    const p = await docked({ hello: null });
    const going = p.dock.go("/approve.html?request=1");
    going.catch(() => undefined);
    await settle();
    // FAULT: the dock hears the go before the hello and refuses it (the page is not yet its slot's page).
    assert.deepEqual(said(p, "go"), []);
    fromDock(p, { type: "word", word: "w-1" });
    assert.deepEqual(p.told.map(([m]) => m.type).filter((t) => t === "hello" || t === "go"), ["hello", "go"]);
    assert.deepEqual(said(p, "go"), [[{ dock: 1, type: "go", path: "/approve.html?request=1" }, DOCK]]);
});

test("dock.reload on a page of its own is the browser's reload", async () => {
    const own = await page({ whoami: [{ account: "alice" }] });
    own.win.parent = own.win;
    const reloads = [];
    own.win.location.reload = () => reloads.push(1);
    await own.dock.reload();
    assert.deepEqual(reloads, [1]);
    assert.deepEqual(said(own, "go"), []);
});

test("a word that is not from the dock's window at the dock's origin, or is not a word, is not answered", async () => {
    const p = await docked({ hello: null });
    p.win.fire("message", { origin: "https://evil.psibase.example:8443", source: p.win.parent, data: { dock: 1, type: "word", word: "w-1" } });
    p.win.fire("message", { origin: DOCK, source: {}, data: { dock: 1, type: "word", word: "w-1" } });
    fromDock(p, { type: "word" });
    fromDock(p, { type: "word", word: "" });
    fromDock(p, { type: "word", word: 7 });
    fromDock(p, { type: "word", word: "x".repeat(300) });
    assert.deepEqual(said(p, "hello"), []);
});

test("a route the dock names, on a page that does not move within itself: the dock is asked to load it; the frame does not load it itself", async () => {
    const p = await docked();
    await p.ready;
    fromDock(p, { type: "route", path: "/app/contacts?x=1" });
    // FAULT: the library loads the address in the frame (`location.assign`), a request the app's own page makes.
    assert.deepEqual(wentItself(p), [], "the frame went nowhere by itself");
    assert.deepEqual(said(p, "go"), [[{ dock: 1, type: "go", path: "/app/contacts?x=1" }, DOCK]]);
});

test("a page that moves within itself is handed the route, and the dock is asked nothing", async () => {
    const p = await docked();
    await p.ready;
    const routes = [];
    p.dock.onRoute((path) => routes.push(path));
    fromDock(p, { type: "route", path: "/app/contacts" });
    assert.deepEqual(routes, ["/app/contacts"]);
    assert.deepEqual(said(p, "go"), []);
    assert.deepEqual(wentItself(p), []);
});

test("dock.go in a frame of the dock asks the dock, and the dock's refusal rejects it in a sentence a person can read", async () => {
    const { refusedSentence } = await import("../src/dock.ts");
    const sentences = new Set();
    for (const why of ["bad-path", "not-your-slot", "keys-slot", "approval-open", "busy"]) {
        const p = await docked();
        await p.ready;
        const going = p.dock.go("/second?a=1");
        await settle();
        assert.deepEqual(said(p, "go"), [[{ dock: 1, type: "go", path: "/second?a=1" }, DOCK]]);
        assert.deepEqual(wentItself(p), []);
        fromDock(p, { type: "refused", path: "/second?a=1", why });
        const error = await going.then(() => undefined, (e) => e);
        assert.equal(error?.name, "DockRefused");
        assert.equal(error.why, why);
        assert.equal(error.path, "/second?a=1");
        assert.equal(error.message, refusedSentence(why));
        assert.match(error.message, /^[A-Z].*[a-z]\.$/, "a sentence");
        assert.ok(!error.message.includes(why), "not the code");
        sentences.add(error.message);
    }
    assert.equal(sentences.size, 5, "each reason has its own sentence");
    // A reason this library does not know: refused all the same, in the general sentence.
    const p = await docked();
    await p.ready;
    const going = p.dock.go("/second");
    await settle();
    fromDock(p, { type: "refused", path: "/second", why: "something-new" });
    const error = await going.then(() => undefined, (e) => e);
    assert.equal(error?.name, "DockRefused");
    assert.equal(error.message, refusedSentence(undefined));
    assert.ok(!sentences.has(error.message));
});

test("dock.go to an address that is not this app's is refused here, and the dock is not asked; on a page of its own the page goes itself", async () => {
    const p = await docked();
    await p.ready;
    const error = await p.dock.go("https://contacts.psibase.example:8443/").then(() => undefined, (e) => e);
    assert.equal(error?.name, "DockRefused");
    assert.equal(error.why, "bad-path");
    assert.deepEqual(said(p, "go"), []);
    assert.deepEqual(wentItself(p), []);

    const own = await page({ whoami: [{ account: "alice" }] });
    own.win.parent = own.win;
    await own.dock.go("/second");
    assert.deepEqual(wentItself(own), [["assign", "/second"]], "not framed: the page loads it, as before");
});

/** A press on a link, as the window hears it after the page's own handlers. */
const press = (p, link, event = {}) => {
    const e = { button: 0, defaultPrevented: false, target: { closest: () => ({ hasAttribute: () => false, target: "", ...link }) }, preventDefault: () => void (e.defaultPrevented = true), ...event };
    p.win.fire("click", e);
    return e;
};

test("a press on a link to another page of this app, in the dock: the dock is asked, and the frame does not follow the link", async () => {
    const p = await docked();
    await p.ready;
    const e = press(p, { href: `${ORIGIN}/second?a=1#b` });
    // FAULT: the link is left to the browser, which loads it in the frame.
    assert.equal(e.defaultPrevented, true, "the frame does not follow it");
    assert.deepEqual(said(p, "go"), [[{ dock: 1, type: "go", path: "/second?a=1#b" }, DOCK]]);
});

test("what is not such a press is left as it was: one the page handled, a place on this same page, a download, a window of its own, a held key", async () => {
    const p = await docked();
    await p.ready;
    press(p, { href: `${ORIGIN}/second` }, { defaultPrevented: true });
    press(p, { href: `${ORIGIN}/issuer?a=1#other` });
    press(p, { href: `${ORIGIN}/file`, hasAttribute: (name) => name === "download" });
    press(p, { href: `${ORIGIN}/second`, target: "_blank" });
    press(p, { href: `${ORIGIN}/second` }, { metaKey: true });
    press(p, { href: `${ORIGIN}/second` }, { button: 1 });
    assert.deepEqual(said(p, "go"), []);
});
