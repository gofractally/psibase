// THE DOCK'S WORD IS HEARD FROM THE DOCK ONLY (src/dock.ts, `start`): the one `message` listener a framed page adds
// takes a message when its source is the page's parent AND its origin is the dock's on this network, both as the
// browser reports them. A page at the top of a tab adds no listener at all. Run with a window made here (this file
// is its own process: the other tests of dock.ts run with no window).
import assert from "node:assert/strict";
import { test } from "node:test";

const DOCK = "https://home.net.example:8443";
/** A window as a page of tokens.net.example has it: framed (`parent` is another window) or at the top of a tab. */
const windowOf = ({ framed, ancestors }) => {
    const listeners = [];
    const posted = [];
    const parent = { postMessage: (message, to) => posted.push({ message, to }) };
    const w = {
        location: { protocol: "https:", host: "tokens.net.example:8443", pathname: "/", search: "", hash: "", ancestorOrigins: ancestors },
        addEventListener: (type, listener) => listeners.push({ type, listener }),
    };
    w.parent = framed ? parent : w;
    const doc = { visibilityState: "visible", addEventListener: () => undefined };
    return { w, doc, parent, posted, hear: (event) => listeners.filter((l) => l.type === "message").forEach((l) => l.listener(event)), listeners };
};
const use = (made) => {
    globalThis.window = made.w;
    globalThis.document = made.doc;
};
const { dock } = await import("../src/dock.ts");

test("at the top of a tab no listener is added, and nothing is said to anybody: the answer is the document's", () => {
    const top = windowOf({ framed: false, ancestors: [] });
    use(top);
    assert.equal(dock.visible(), true);
    assert.deepEqual(top.listeners.filter((l) => l.type === "message"), []);
    assert.deepEqual(top.posted, []);
    top.doc.visibilityState = "hidden";
    assert.equal(dock.visible(), false);
});

test("under a parent that is not the dock (the browser lists it) no listener is added either", () => {
    const framed = windowOf({ framed: true, ancestors: ["https://evil.example"] });
    use(framed);
    assert.equal(dock.visible(), true);
    assert.deepEqual(framed.listeners.filter((l) => l.type === "message"), []);
    assert.deepEqual(framed.posted, []);
});

test("in the dock: the dock's own `shown` is taken; the same words from another origin, or from another window, are not", () => {
    const framed = windowOf({ framed: true, ancestors: undefined });
    // (In the dock already: the page's other copy of this file entered it. What is tested is who may speak then.)
    framed.w.__psibaseDock = { inDock: true, hello: { account: "alice", supervisor: true }, lastHeight: 0, windows: new Map(), nextWindow: 1 };
    use(framed);
    assert.equal(dock.visible(), true);
    assert.equal(framed.listeners.filter((l) => l.type === "message").length, 1, "one listener");
    // The hello goes to the dock's origin and to no other.
    assert.deepEqual(framed.posted.map((p) => p.to), [DOCK]);
    const heard = [];
    dock.onVisibility((visible) => heard.push(visible));
    const shown = (value) => ({ dock: 1, type: "shown", shown: value });
    // FORGED ORIGIN: the parent window itself, speaking from an origin that is not the dock's.
    for (const origin of ["https://evil.example", "https://tokens.net.example:8443", "http://home.net.example:8443", "https://home.net.example", "https://home.other.example:8443", "null", ""]) framed.hear({ source: framed.parent, origin, data: shown(false) });
    assert.equal(dock.visible(), true, "a forged origin is not heard");
    // FORGED SOURCE: the dock's origin claimed by a window that is not this page's parent (a sibling frame, a popup, the page itself).
    for (const source of [{}, framed.w, null, undefined]) framed.hear({ source, origin: DOCK, data: shown(false) });
    assert.equal(dock.visible(), true, "a forged source is not heard");
    assert.deepEqual(heard, []);
    // THE DOCK: its window and its origin.
    framed.hear({ source: framed.parent, origin: DOCK, data: shown(false) });
    assert.equal(dock.visible(), false);
    // And nothing forged brings the page back to the front either.
    framed.hear({ source: framed.parent, origin: "https://evil.example", data: shown(true) });
    framed.hear({ source: {}, origin: DOCK, data: shown(true) });
    assert.equal(dock.visible(), false);
    framed.hear({ source: framed.parent, origin: DOCK, data: shown(true) });
    assert.deepEqual(heard, [false, true]);
    // (Not the dock's protocol, or not a boolean: nothing.)
    framed.hear({ source: framed.parent, origin: DOCK, data: { dock: 2, type: "shown", shown: false } });
    framed.hear({ source: framed.parent, origin: DOCK, data: { dock: 1, type: "shown", shown: "no" } });
    assert.equal(dock.visible(), true);
});

test("where the browser lists no ancestors, a hello forged by a parent that is not the dock does not put the page in the dock, and its `shown` is nothing", () => {
    const framed = windowOf({ framed: true, ancestors: undefined });
    use(framed);
    assert.equal(dock.visible(), true);
    framed.hear({ source: framed.parent, origin: "https://evil.example", data: { dock: 1, type: "hello", account: "mallory", supervisor: true, shown: false } });
    framed.hear({ source: framed.parent, origin: "https://evil.example", data: { dock: 1, type: "shown", shown: false } });
    assert.equal(framed.w.__psibaseDock.inDock, false);
    assert.equal(dock.visible(), true);
    // (And the real dock's `shown` before any hello of its own: the page is not in the dock yet, so the document's word stands.)
    framed.hear({ source: framed.parent, origin: DOCK, data: { dock: 1, type: "shown", shown: false } });
    assert.equal(dock.visible(), true);
});

// A PLACE ON THIS SAME PAGE IS NO OTHER PAGE (src/dock.ts `ownPath`: what `dock.go` and a pressed link of the page
// are both judged by). The frame goes to it itself, at once, as a browser does for any page: nothing is loaded, and
// the dock is not asked. AN EMPTY FRAGMENT IS ONE (`href="#"`, a page's way back to its first view): a browser moves
// within the page for it and loads nothing, and the address keeps its `#`. The same path with NO fragment is the
// page loaded afresh, which is the dock's to do.
const inDockAt = (pathname, hash) => {
    const framed = windowOf({ framed: true, ancestors: undefined });
    const went = [];
    Object.assign(framed.w.location, { origin: "https://tokens.net.example:8443", pathname, hash, assign: (to) => went.push(to) });
    framed.w.__psibaseDock = { inDock: true, hello: { account: "alice", supervisor: true }, word: "w1", lastHeight: 0, windows: new Map(), nextWindow: 1 };
    use(framed);
    // (The page's one listener, which hears what the dock answers.)
    dock.visible();
    return { framed, went, asked: () => framed.posted.filter((p) => p.message?.type === "go").map((p) => p.message.path) };
};

test("in the dock, a place on this same page is gone to at once, and the dock is not asked", async () => {
    const { went, asked } = inDockAt("/new.html", "#new");
    const gone = dock.go("#how");
    gone.catch(() => undefined);
    // (Looked at before the promise is awaited: where the dock is asked, the promise waits for the dock.)
    assert.deepEqual(went, ["/new.html#how"]);
    assert.deepEqual(asked(), []);
    await gone;
});

test("an EMPTY fragment (`#`) is a place on this same page too: gone to at once with its `#` kept, and the dock is not asked", async () => {
    const { went, asked } = inDockAt("/new.html", "#new");
    const gone = dock.go("#");
    gone.catch(() => undefined);
    assert.deepEqual(went, ["/new.html#"]);
    assert.deepEqual(asked(), []);
    await gone;
});

test("the same path with NO fragment is the page loaded afresh, and another path is another page (an empty fragment after it is not sent): the dock is asked for each, and the frame loads nothing itself", async () => {
    const { framed, went, asked } = inDockAt("/new.html", "#new");
    const afresh = dock.go("/new.html"), other = dock.go("/"), top = dock.go("/other.html#"); // prettier-ignore
    assert.deepEqual(asked(), ["/new.html", "/", "/other.html"]);
    assert.deepEqual(went, []);
    // (The dock refuses them here, so that nothing is left waiting: each then says the dock's refusal.)
    for (const path of ["/new.html", "/", "/other.html"]) framed.hear({ source: framed.parent, origin: DOCK, data: { dock: 1, type: "refused", path, why: "not-shown" } });
    await assert.rejects(afresh, (e) => e.path === "/new.html");
    await assert.rejects(other, (e) => e.path === "/");
    await assert.rejects(top, (e) => e.path === "/other.html");
});

test("a standalone page cannot ask for independent submission", async () => {
    const top = windowOf({ framed: false, ancestors: [] });
    top.w.top = top.w;
    use(top);
    await assert.rejects(dock.submitSigned(Uint8Array.of(1)), /Open this app in Home/);
    assert.equal(top.posted.length, 0);
});

test("the dock sends one copy of the supplied bytes to Home through a private reply port", async () => {
    const { framed } = inDockAt("/", "");
    framed.w.top = framed.parent;
    framed.w.__psibaseDock.started = Promise.resolve({account: "alice", supervisor: true});
    const sent = [];
    framed.parent.postMessage = (request, to, [port, buffer]) => {
        sent.push({request, to, buffer});
        port.postMessage({status: 200, applied: true});
        port.close();
    };
    const bytes = Uint8Array.of(4, 5, 6);
    const answer = dock.submitSigned(bytes);
    bytes.fill(0);
    assert.equal((await answer).applied, true);
    assert.equal(sent.length, 1);
    assert.equal(sent[0].to, DOCK);
    assert.deepEqual(sent[0].request, {dock: 1, type: "submit-signed", signed: Uint8Array.of(4, 5, 6)});
    assert.equal(sent[0].buffer, sent[0].request.signed.buffer);
    await assert.rejects(dock.submitSigned(new Uint8Array(16385)), /16 KiB/);
    assert.equal(sent.length, 1);
});
