// THE ENTERING PAGE'S SCRIPT (`/common/enter.js`, the string `enteringScript` in ../src/CommonApi.cpp), run as it
// is served, in a stand-in for the browser: a document, an address, a history, a session storage, and the vault's
// frame, which answers what each test says it answers. Nothing here is a browser: what a real one does with an
// address is walked by e2e/enter-fragment.mjs.
//
//   node --test packages/user/CommonApi/test/enter-page.test.mjs
//
// WHAT IS HELD: an app's own fragment (`forum.<root>/c/x/join#<secret>`) survives the round by the sign-in page and
// is on the address the page finally goes to, and nowhere else. Each test names the fault it catches.
import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";
import vm from "node:vm";

const source = fs.readFileSync(path.join(path.dirname(fileURLToPath(import.meta.url)), "../src/CommonApi.cpp"), "utf8");
const found = /enteringScript = R"js\(([\s\S]*?)\)js";/.exec(source);
assert.ok(found, "the entering page's script is the raw string `enteringScript` in CommonApi.cpp");
const script = found[1];

const ROOT = "net.example";
const APP = "forum";
const ORIGIN = `https://${APP}.${ROOT}`;
const VAULT = `https://vault.${ROOT}`;

/**
 * One load of the page at `address` (path, query and fragment, on the app's origin). `data`: what the node put in
 * the body's attributes. `storage`: the tab's session storage for this origin, which outlives the load. `answers`:
 * what the vault's frame answers to each message type. `now`: the clock.
 * Gives back everything the load did that leaves the page.
 */
const load = async ({ address, data, storage, answers = {}, now = 1_000_000 }) => {
    const at = new URL(address, ORIGIN);
    const went = []; // where the page sent the browser
    const posted = []; // what it said to a frame
    const frames = []; // the frames it made
    const timers = []; // what it asked to be run later (never run unless a test does)
    const listeners = [];
    const elements = new Map();
    const element = (id) => {
        if (!elements.has(id)) elements.set(id, { id, textContent: "", hidden: true, href: "" });
        return elements.get(id);
    };
    const location = {
        get protocol() {
            return at.protocol;
        },
        get pathname() {
            return at.pathname;
        },
        get search() {
            return at.search;
        },
        get hash() {
            return at.hash;
        },
        get href() {
            return at.href;
        },
        replace: (to) => went.push(String(to)),
    };
    const history = {
        replaceState: (_state, _title, to) => {
            const next = new URL(to, at);
            at.pathname = next.pathname;
            at.search = next.search;
            at.hash = next.hash;
        },
    };
    const sessionStorage = {
        getItem: (key) => (storage.has(key) ? storage.get(key) : null),
        setItem: (key, value) => void storage.set(key, String(value)),
        removeItem: (key) => void storage.delete(key),
    };
    const document = {
        body: {
            dataset: { root: ROOT, app: APP, ...data },
            append: (frame) => {
                frames.push(frame);
                queueMicrotask(() => frame.onload?.());
            },
        },
        getElementById: element,
        createElement: () => {
            const frame = { hidden: false, src: "", onload: undefined };
            frame.addEventListener = (_type, heard) => (frame.onload = heard);
            frame.contentWindow = {
                postMessage: (message, origin) => {
                    posted.push({ message, origin, src: frame.src });
                    const answer = answers[message.type];
                    if (!answer) return;
                    const event = { origin, source: frame.contentWindow, data: { v: 1, id: message.id, ...answer } };
                    queueMicrotask(() => [...listeners].forEach((heard) => heard(event)));
                },
            };
            return frame;
        },
    };
    const context = {
        document,
        location,
        history,
        sessionStorage,
        URLSearchParams,
        URL,
        crypto: globalThis.crypto,
        encodeURIComponent,
        JSON,
        Date: { now: () => now },
        setTimeout: (run, ms) => timers.push({ run, ms }),
        clearTimeout: () => undefined,
        addEventListener: (_type, heard) => listeners.push(heard),
        removeEventListener: (_type, heard) => listeners.splice(listeners.indexOf(heard), 1),
        queueMicrotask,
        Promise,
        Array,
        Uint8Array,
    };
    vm.runInNewContext(script, context);
    // (The page's work is promises and the frame's answers, which are microtasks here: a few turns end it.)
    for (let i = 0; i < 50; i += 1) await new Promise((done) => setImmediate(done));
    return { went, posted, frames, timers, element, address: () => at.pathname + at.search + at.hash, storage };
};

/** A whole round: the leaving load, then the returning one as the sign-in page posts it, in the same tab. */
const round = async ({ arrives, returnsTo, grant = "sealed.grant-1", answers = { "enter/finish": { type: "enter/kept" } }, later = 0 }) => {
    const storage = new Map();
    const arrived = new URL(arrives, ORIGIN);
    const asked = arrived.pathname + arrived.search; // what the gate puts in ?path= (a server is sent no fragment)
    const leaving = await load({
        address: `/common/enter?path=${encodeURIComponent(asked)}${arrived.hash}`,
        data: { path: asked },
        storage,
        answers: { "enter/begin": { type: "enter/begun", request: "req-1" } },
    });
    const returning = await load({
        address: `/common/enter#grant=${grant}`,
        data: { path: returnsTo ?? asked, returning: "1" },
        storage,
        answers,
        now: 1_000_000 + later,
    });
    return { leaving, returning, storage };
};

/** Everything a load let out of the page: addresses it went to, frames it asked for, what it told a frame. */
const letOut = (l) => JSON.stringify([l.went, l.frames.map((f) => f.src), l.posted]);

const SECRET = "k3Vq-secret_Zz9";

test("an app's fragment is on the address the page goes to after the round", async () => {
    // FAULT: the page reads the fragment as its own and erases it (the Forum invite link that "didn't work").
    const { leaving, returning } = await round({ arrives: `/c/x/join#${SECRET}` });
    assert.equal(leaving.went.length, 1, "the leaving page goes to one place");
    assert.ok(leaving.went[0].startsWith(`https://supervisor.${ROOT}/sign-in.html?`), "which is the sign-in page");
    assert.deepEqual(returning.went, [`/c/x/join#${SECRET}`]);
});

test("a fragment of several fields is carried whole", async () => {
    // FAULT: the fragment put back from a parsed form of it (fields reordered, re-encoded, or only one kept).
    const { returning } = await round({ arrives: "/c/x/join#x=1&y=%2F%20z&=odd" });
    assert.deepEqual(returning.went, ["/c/x/join#x=1&y=%2F%20z&=odd"]);
});

test("nothing of the fragment leaves the page on the way", async () => {
    // FAULT: the fragment sent on in the sign-in page's query, in a frame's address or in a message to a frame.
    const { leaving, returning } = await round({ arrives: `/c/x/join#${SECRET}` });
    assert.ok(!letOut(leaving).includes(SECRET), "the leaving page let the fragment out");
    const before = JSON.stringify([returning.frames.map((f) => f.src), returning.posted]);
    assert.ok(!before.includes(SECRET), "the returning page told a frame the fragment");
    assert.equal(leaving.address(), "/common/enter?path=%2Fc%2Fx%2Fjoin", "the fragment is off the address at once");
});

test("the page's own carrier is not an app's fragment, and is handled as before", async () => {
    // FAULT: a grant kept as if it were the app's, and put on the app's address; or the grant no longer handed on.
    const storage = new Map();
    await load({ address: "/common/enter?path=%2Fc%2Fx#grant=abc.DEF_1-2", data: { path: "/c/x" }, storage, answers: { "enter/begin": { type: "enter/begun", request: "r" } } });
    assert.equal(storage.size, 0, "a fragment of the carrier's exact shape is not kept");
    const { returning } = await round({ arrives: "/c/x", grant: "abc.DEF_1-2" });
    assert.equal(returning.posted.find((p) => p.message.type === "enter/finish")?.message.grant, "abc.DEF_1-2");
    assert.deepEqual(returning.went, ["/c/x"]);
});

test("a fragment that only mentions grant is the app's", async () => {
    // FAULT: "is it mine" decided by the word and not by the carrier's exact shape.
    for (const fragment of ["grant=abc&x=1", "x=1&grant=abc", "grant=a%20b", "grants=abc", "grant="]) {
        const { returning } = await round({ arrives: `/c/x/join#${fragment}` });
        assert.deepEqual(returning.went, [`/c/x/join#${fragment}`], fragment);
    }
});

test("a kept fragment is not put on another path", async () => {
    // FAULT: the fragment bound to the tab and not to the address it came with: a secret handed to another page.
    const { returning, storage } = await round({ arrives: `/c/x/join#${SECRET}`, returnsTo: "/c/other" });
    assert.deepEqual(returning.went, ["/c/other"]);
    assert.equal(storage.size, 0, "and it is not kept for a later visit");
});

test("a kept fragment is removed when it is used", async () => {
    // FAULT: the fragment left in the tab's storage, and put on a later visit to the same path.
    const { storage } = await round({ arrives: `/c/x/join#${SECRET}` });
    assert.equal(storage.size, 0);
    const again = await load({ address: "/common/enter#grant=g2", data: { path: "/c/x/join", returning: "1" }, storage, answers: { "enter/finish": { type: "enter/kept" } } });
    assert.deepEqual(again.went, ["/c/x/join"]);
});

test("a kept fragment is not used after ten minutes, and is removed", async () => {
    // FAULT: no expiry: a fragment from an abandoned sign-in put on an address much later.
    const fresh = await round({ arrives: `/c/x/join#${SECRET}`, later: 10 * 60 * 1000 - 1 });
    assert.deepEqual(fresh.returning.went, [`/c/x/join#${SECRET}`]);
    const stale = await round({ arrives: `/c/x/join#${SECRET}`, later: 10 * 60 * 1000 + 1 });
    assert.deepEqual(stale.returning.went, ["/c/x/join"]);
    assert.equal(stale.storage.size, 0);
});

test("a fragment longer than 4096 characters is dropped and the round goes on", async () => {
    // FAULT: no bound: an address fills the tab's storage; or a long fragment stops the sign-in.
    const most = "a".repeat(4096);
    assert.deepEqual((await round({ arrives: `/c/x/join#${most}` })).returning.went, [`/c/x/join#${most}`]);
    const { leaving, returning, storage } = await round({ arrives: `/c/x/join#${most}a` });
    assert.equal(leaving.went.length, 1, "the visitor is still sent to sign in");
    assert.deepEqual(returning.went, ["/c/x/join"]);
    assert.equal(storage.size, 0);
    // (And it is never written: not kept and then refused on the way back.)
    const alone = new Map();
    await load({ address: `/common/enter?path=%2Fc%2Fx%2Fjoin#${most}a`, data: { path: "/c/x/join" }, storage: alone, answers: { "enter/begin": { type: "enter/begun", request: "r" } } });
    assert.equal(alone.size, 0, "a fragment over the bound is not written to the storage");
});

test("a path that has a fragment of its own is left as it is", async () => {
    // FAULT: two fragments joined into one address.
    const storage = new Map();
    await load({ address: `/common/enter?path=%2Fc%2Fx%23own#${SECRET}`, data: { path: "/c/x#own" }, storage, answers: { "enter/begin": { type: "enter/begun", request: "r" } } });
    const back = await load({ address: "/common/enter#grant=g", data: { path: "/c/x#own", returning: "1" }, storage, answers: { "enter/finish": { type: "enter/kept" } } });
    assert.deepEqual(back.went, ["/c/x#own"]);
    assert.equal(storage.size, 0);
});

test("the ways on that the page offers carry the fragment too", async () => {
    // FAULT: the fragment put back on the page's own navigation only, and lost by a visitor who presses a link.
    // The key did not come: "Go on without it" is the app's address; "Try again" is one more round, with the
    // fragment where a server is not sent it.
    const failed = await round({ arrives: `/c/x/join#${SECRET}`, answers: { "enter/finish": { type: "enter/failed" } } });
    assert.deepEqual(failed.returning.went, []);
    assert.equal(failed.returning.element("on").href, `/c/x/join#${SECRET}`);
    assert.equal(failed.returning.element("again").href, `/common/enter?path=%2Fc%2Fx%2Fjoin#${SECRET}`);
    assert.equal(failed.storage.size, 0, "the key is removed when the links are made");
    // What was asked for did not open as a page: after four seconds, "Ask for it again".
    const slow = await round({ arrives: `/c/x/join#${SECRET}` });
    const landed = slow.returning.timers.find((timer) => timer.ms === 4000);
    assert.ok(landed, "the page waits four seconds for what it went to");
    landed.run();
    assert.equal(slow.returning.element("again").href, `/c/x/join#${SECRET}`);
    assert.equal(slow.returning.element("on").href, "/", "the app's front page has no fragment");
});

test("a second round keeps the fragment for the visit that ends it", async () => {
    // FAULT: the fragment taken out of storage by a returning page that sends the visitor round once more.
    const storage = new Map();
    await load({ address: `/common/enter?path=%2Fc%2Fx%2Fjoin#${SECRET}`, data: { path: "/c/x/join" }, storage, answers: { "enter/begin": { type: "enter/begun", request: "r" } } });
    const once = await load({ address: "/common/enter#grant=g1", data: { path: "/c/x/join", returning: "1" }, storage, answers: { "enter/finish": { type: "enter/again", request: "r2" } } });
    assert.equal(once.went.length, 1);
    assert.ok(once.went[0].includes("enterAgain=1") && !once.went[0].includes(SECRET));
    const twice = await load({ address: "/common/enter#grant=g2", data: { path: "/c/x/join", returning: "1", again: "1" }, storage, answers: { "enter/finish": { type: "enter/kept" } } });
    assert.deepEqual(twice.went, [`/c/x/join#${SECRET}`]);
});

test("a visit with no fragment keeps nothing", async () => {
    // FAULT: an empty record written on every sign-in.
    const { leaving, returning, storage } = await round({ arrives: "/c/x/join" });
    assert.equal(leaving.storage.size, 0);
    assert.deepEqual(returning.went, ["/c/x/join"]);
    assert.equal(storage.size, 0);
});

test("a browser that refuses the storage still signs the visitor in", async () => {
    // FAULT: a storage that throws (a private window, a full one) stops the page before it leaves.
    const refusing = { has: () => false, get: () => null, set: () => { throw new Error("QuotaExceededError"); }, delete: () => { throw new Error("SecurityError"); }, size: 0 };
    const leaving = await load({ address: `/common/enter?path=%2Fc%2Fx%2Fjoin#${SECRET}`, data: { path: "/c/x/join" }, storage: refusing, answers: { "enter/begin": { type: "enter/begun", request: "r" } } });
    assert.equal(leaving.went.length, 1);
    const returning = await load({ address: "/common/enter#grant=g", data: { path: "/c/x/join", returning: "1" }, storage: refusing, answers: { "enter/finish": { type: "enter/kept" } } });
    assert.deepEqual(returning.went, ["/c/x/join"]);
});
