// THE DOCK'S CHALLENGE IS ANSWERED BY THE DOCUMENT THAT HOLDS THE WORD (src/dock.ts, "The dock's challenge"; the
// dock's side is Home's slot.ts, "A later load"). The one `message` listener a framed page adds (`start`) answers
// `{ dock: 1, type: "challenge", challenge }` from the dock with `{ dock: 1, type: "proof", word, challenge }`, at
// once, to the dock's origin only, and only when this document was given a word. Run with a window made here (this
// file is its own process), in which EVERY PLACE A LATER DOCUMENT OF THE ORIGIN COULD READ FROM (storage, the
// cookies, the address, the window's name) notes what is written to it.
//
// test/dock-proof.faults.mjs plants a fault for each thing held here and says which test it turns red.
import assert from "node:assert/strict";
import { test } from "node:test";

const DOCK = "https://home.net.example:8443";
const OWN = "https://tokens.net.example:8443";
const WORD = "ab".repeat(24);
const CHALLENGE = "cd".repeat(24);

/** A page of tokens.net.example in a frame, as its window has it, in the dock already and given no word yet. */
const framedPage = () => {
    const listeners = [];
    const posted = [];
    const written = [];
    const parent = { postMessage: (message, to) => posted.push({ message, to }) };
    const store = (name) => ({ getItem: () => null, removeItem: () => undefined, setItem: (key, value) => void written.push(`${name} ${key}=${value}`) });
    const location = new Proxy(
        { protocol: "https:", host: "tokens.net.example:8443", pathname: "/", search: "", hash: "", ancestorOrigins: undefined },
        { set: (at, key, value) => (written.push(`location.${String(key)}=${value}`), Reflect.set(at, key, value)) },
    );
    let name = "";
    const w = {
        location,
        parent,
        addEventListener: (type, listener) => listeners.push({ type, listener }),
        localStorage: store("localStorage"),
        sessionStorage: store("sessionStorage"),
        history: { state: null, pushState: (...said) => void written.push(`pushState ${JSON.stringify(said)}`), replaceState: (...said) => void written.push(`replaceState ${JSON.stringify(said)}`) },
        // (In the dock already: the page's other copy of this file entered it. What is tested is the one answer.)
        __psibaseDock: { inDock: true, hello: null, lastHeight: 0, windows: new Map(), nextWindow: 1, loadedAt: "/" },
    };
    Object.defineProperty(w, "name", { get: () => name, set: (value) => void ((name = String(value)), written.push(`window.name=${value}`)) });
    const doc = { visibilityState: "visible", addEventListener: () => undefined };
    Object.defineProperty(doc, "cookie", { get: () => "", set: (value) => void written.push(`cookie ${value}`) });
    globalThis.window = w;
    globalThis.document = doc;
    // (A script reaches these without naming the window too.)
    for (const one of ["localStorage", "sessionStorage", "history", "location"]) Object.defineProperty(globalThis, one, { value: w[one], configurable: true, writable: true });
    const hear = (data, from = {}) => listeners.filter((l) => l.type === "message").forEach((l) => l.listener({ source: "source" in from ? from.source : parent, origin: from.origin ?? DOCK, data }));
    return { w, parent, posted, written, hear, said: () => posted.map((p) => p.message.type) };
};
const { dock } = await import("../src/dock.ts");
/** The page's library is started (it adds its listener and asks for the word, once). */
const started = () => {
    const page = framedPage();
    assert.equal(dock.visible(), true);
    assert.deepEqual(page.posted, [{ message: { dock: 1, type: "ask-word" }, to: DOCK }]);
    return page;
};
/** And the dock gave it the word of its load: its one hello carried it back. */
const greeted = () => {
    const page = started();
    page.hear({ dock: 1, type: "word", word: WORD });
    assert.deepEqual(page.posted.at(-1), { message: { dock: 1, type: "hello", word: WORD, path: "/" }, to: DOCK });
    return page;
};
const challenge = (text) => ({ dock: 1, type: "challenge", challenge: text });

test("the document that holds the word answers the dock's challenge AT ONCE: the word and the challenge as it came, and nothing else, to the dock's origin only", () => {
    const page = greeted();
    const before = page.posted.length;
    page.hear(challenge(CHALLENGE));
    // (At once: the answer is there when the listener returns, not at a later turn of the page.)
    assert.equal(page.posted.length, before + 1);
    assert.deepEqual(page.posted.at(-1), { message: { dock: 1, type: "proof", word: WORD, challenge: CHALLENGE }, to: DOCK });
});

test("EVERY challenge is answered, each with its own: the dock asks once at each later load of the frame", () => {
    const page = greeted();
    const before = page.posted.length;
    const asked = ["01".repeat(24), "23".repeat(24), "01".repeat(24)];
    for (const one of asked) page.hear(challenge(one));
    assert.deepEqual(page.posted.slice(before), asked.map((one) => ({ message: { dock: 1, type: "proof", word: WORD, challenge: one }, to: DOCK })));
});

test("a document that was given NO WORD answers nothing, and is not kept from its word and its hello by having been asked", () => {
    const page = started();
    page.hear(challenge(CHALLENGE));
    assert.deepEqual(page.said(), ["ask-word"]);
    // (The word of its load comes after: its hello, and from then on its answer.)
    page.hear({ dock: 1, type: "word", word: WORD });
    page.hear(challenge(CHALLENGE));
    assert.deepEqual(page.said(), ["ask-word", "hello", "proof"]);
    assert.deepEqual(page.posted.at(-1), { message: { dock: 1, type: "proof", word: WORD, challenge: CHALLENGE }, to: DOCK });
});

test("ONLY THE DOCK IS ANSWERED: the same challenge from another origin, or from a window that is not the page's parent, gets nothing", () => {
    const page = greeted();
    const before = page.posted.length;
    // FORGED ORIGIN: the parent window, speaking from an origin that is not the dock's (the app's own among them).
    for (const origin of ["https://evil.example", OWN, "http://home.net.example:8443", "https://home.net.example", "https://home.other.example:8443", "null", ""]) page.hear(challenge(CHALLENGE), { origin });
    // FORGED SOURCE: the dock's origin claimed by a window that is not this page's parent (a frame of the page's own, a popup, the page itself).
    for (const source of [{}, page.w, null, undefined]) page.hear(challenge(CHALLENGE), { source });
    assert.deepEqual(page.posted.slice(before), []);
    // (And what is not the dock's protocol is no challenge.)
    page.hear({ dock: 2, type: "challenge", challenge: CHALLENGE });
    page.hear({ type: "challenge", challenge: CHALLENGE });
    assert.deepEqual(page.posted.slice(before), []);
});

test("what is no challenge is not answered: not text, empty, or longer than a word may be", () => {
    const page = greeted();
    const before = page.posted.length;
    for (const not of [undefined, null, 7, true, "", {}, [CHALLENGE], "c".repeat(129)]) page.hear(challenge(not));
    assert.deepEqual(page.posted.slice(before), []);
    // (The longest that is one: answered as it came.)
    page.hear(challenge("c".repeat(128)));
    assert.deepEqual(page.posted.slice(before), [{ message: { dock: 1, type: "proof", word: WORD, challenge: "c".repeat(128) }, to: DOCK }]);
});

test("being asked changes nothing the page holds: the word as it was, no second hello, and a word posted after is still not this document's", () => {
    const page = greeted();
    page.hear(challenge(CHALLENGE));
    assert.equal(page.w.__psibaseDock.word, WORD);
    page.hear({ dock: 1, type: "word", word: "ef".repeat(24) });
    page.hear(challenge("45".repeat(24)));
    assert.deepEqual(page.said(), ["ask-word", "hello", "proof", "proof"]);
    assert.deepEqual(page.posted.at(-1), { message: { dock: 1, type: "proof", word: WORD, challenge: "45".repeat(24) }, to: DOCK });
    assert.equal(page.w.__psibaseDock.word, WORD);
});

test("THE WORD IS WRITTEN NOWHERE A LATER DOCUMENT OF THIS ORIGIN COULD READ IT: not storage, a cookie, the address or the window's name", () => {
    const page = greeted();
    page.hear(challenge(CHALLENGE));
    assert.equal(page.posted.at(-1).message.type, "proof");
    // (Nothing at all is written for the word, the hello, the challenge or the answer; and the name is as it was.)
    assert.deepEqual(page.written, []);
    assert.equal(page.w.name, "");
});
