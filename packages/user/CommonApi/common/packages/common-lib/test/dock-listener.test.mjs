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
