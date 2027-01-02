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
    await assert.rejects(dock.submitSigned(Uint8Array.of(1)), (e) => e.message === "Open this app in Home.");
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

// A NEW ACCOUNT FOR A VISITOR, BEGUN BY THE HOST'S SIGN-UP APP (src/dock.ts `enroll`, `enrollment`, `activate`, and a
// guest's `submitSigned`): what the page posts to the dock, and what it makes of the dock's answer. THE DOCK IS
// PLAYED: it answers on the port it was handed and closes it, as Home does. Who may ask, the bounds and the sentences
// are Home's (Home ui src/enroll.ts, with its own cases): nothing of them is decided in this library.
const visitorInDock = (answer) => {
    const { framed } = inDockAt("/join.html", "");
    framed.w.top = framed.parent;
    framed.w.__psibaseDock.hello = { account: null, supervisor: false };
    framed.w.__psibaseDock.started = Promise.resolve({ account: null, supervisor: false });
    const sent = [];
    framed.parent.postMessage = (request, to, transfer) => {
        sent.push({ request, to, transfer });
        transfer[0].postMessage(answer(request));
        transfer[0].close();
    };
    return sent;
};
const ASKS = { name: "alice", request: new Uint8Array(32), resume: "/join.html" };
/** What the app asks to have sent as the new account's first transaction: its action, and 16 bytes of packed arguments made up here. */
const SENDS = { request: new Uint8Array(32), method: "confirm", data: new Uint8Array(16).fill(0x5a) };
/** What a rejected call was rejected with: the error's kind, its `why`, its sentence. */
const rejection = (call) => call.then(() => ["resolved"], (e) => [e.name, e.why, e.message]);
const UNREAD = ["Error", undefined, "Home's answer could not be read."];

test("while nobody is signed in a signed transaction IS posted, and Home's answer decides: a refusal rejects with Home's words and, where Home named its reason, that reason as `why`", async () => {
    const answers = [
        { status: 0, applied: false, why: "sign-in", error: "Sign in to send this transaction." },
        { status: 0, applied: false, error: "Home did not approve this transaction." },
        { status: 0, applied: false, why: 7, error: "A reason that is no text." },
        { status: 0, applied: false, why: "r".repeat(60), error: "A long reason." },
        { status: 200, applied: true },
    ];
    const sent = visitorInDock(() => answers.shift());
    const refused = [];
    for (let i = 0; i < 4; ++i) refused.push(await dock.submitSigned(Uint8Array.of(1, 2)).then(() => ["resolved"], (e) => [e.message, "why" in e, e.why]));
    const taken = await dock.submitSigned(Uint8Array.of(1, 2));
    assert.deepEqual(refused, [
        ["Sign in to send this transaction.", true, "sign-in"],
        ["Home did not approve this transaction.", false, undefined],
        ["A reason that is no text.", false, undefined],
        ["A long reason.", true, "r".repeat(40)],
    ]);
    assert.deepEqual([taken.applied, sent.length, sent.map((s) => s.request.type)], [true, 5, Array(5).fill("submit-signed")]);
});

test("a page the dock does not frame at the top of its tab asks for no new account: at the top of a tab, under a frame that is not the top page, and under a parent that is not the dock, `enroll`, `enrollment` and `activate` reject and nothing is posted", async () => {
    const top = windowOf({ framed: false, ancestors: [] });
    top.w.top = top.w;
    const nested = inDockAt("/join.html", "").framed;
    nested.w.top = {};
    nested.w.__psibaseDock.started = Promise.resolve({ account: null, supervisor: false });
    const stranger = windowOf({ framed: true, ancestors: ["https://evil.example"] });
    stranger.w.top = stranger.parent;
    // (A parent that would answer: a question wrongly put to it is seen, and nothing is left waiting.)
    for (const made of [nested, stranger])
        made.parent.postMessage = (message, to, transfer) => {
            made.posted.push({ message, to });
            transfer?.[0].postMessage({ state: "none" });
            transfer?.[0].close();
        };
    const got = [];
    for (const made of [top, nested, stranger]) {
        use(made);
        const before = made.posted.length;
        got.push([await rejection(dock.enroll(ASKS)), await rejection(dock.enrollment()), await rejection(dock.activate(SENDS)), made.posted.length - before]);
    }
    const NOT_IN_HOME = ["Error", undefined, "Open this app in Home."];
    assert.deepEqual(got, Array(3).fill([NOT_IN_HOME, NOT_IN_HOME, NOT_IN_HOME, 0]));
});

test("`activate` posts ONE message to the dock's origin with ONE port, the action's name as it was given, and a COPY of the request value and of the arguments, each no larger than itself; the dock's refusal rejects with a `DockEnrollRefused`: its words as the message, its reason as `why`", async () => {
    const sent = visitorInDock(() => ({ ok: false, why: "busy", words: "A new account is already being set up in this tab." }));
    const [value, packed] = [Uint8Array.from({ length: 32 }, (_, i) => i + 1), Uint8Array.from({ length: 16 }, (_, i) => 0xa0 + i)];
    // (Each as a part of a larger buffer: what is posted is the value alone, and the arguments alone.)
    const request = new Uint8Array(64).subarray(8, 40);
    request.set(value);
    const data = new Uint8Array(64).subarray(4, 20);
    data.set(packed);
    const asked = rejection(dock.activate({ request, method: "confirm", data }));
    request.fill(0);
    data.fill(0);
    assert.deepEqual(await asked, ["DockEnrollRefused", "busy", "A new account is already being set up in this tab."]);
    assert.deepEqual(sent.map((s) => [s.request, s.to, s.transfer.length, s.request.request.buffer.byteLength, s.request.data.buffer.byteLength]), [[{ dock: 1, type: "activate", request: value, method: "confirm", data: packed }, DOCK, 1, 32, 16]]);
});

test("a refusal of `activate` for a reason the dock has for it alone is named by that reason, each with the dock's words; and an answer that is no refusal is not taken as one: `activate` never resolves", async () => {
    const OWN = [
        ["no-enrollment", "No new account was made for that request in this tab."],
        ["bad-method", "That is not the name of an action."],
        ["bad-data", "The action's arguments are at most 1024 bytes."],
    ];
    const answers = [...OWN.map(([why, words]) => ({ ok: false, why, words })), { ok: true }, { state: "sent" }, null];
    visitorInDock(() => answers.shift());
    const got = [];
    for (let i = 0; i < 6; ++i) got.push(await rejection(dock.activate(SENDS)));
    assert.deepEqual(got, [...OWN.map(([why, words]) => ["DockEnrollRefused", why, words]), UNREAD, UNREAD, UNREAD]);
});

test("`enroll` posts ONE message to the dock's origin with ONE port and a COPY of the request value, no larger than the value; the dock's refusal rejects with a `DockEnrollRefused`: its words as the message, its reason as `why`", async () => {
    const sent = visitorInDock(() => ({ ok: false, why: "bad-name", words: "Alice is not an account name." }));
    const value = Uint8Array.from({ length: 32 }, (_, i) => i + 1);
    // (The value as a part of a larger buffer: what is posted is the value alone.)
    const request = new Uint8Array(64).subarray(8, 40);
    request.set(value);
    const asked = rejection(dock.enroll({ name: "Alice", request, resume: "/join.html?i=1" }));
    request.fill(0);
    assert.deepEqual(await asked, ["DockEnrollRefused", "bad-name", "Alice is not an account name."]);
    assert.deepEqual(sent.map((s) => [s.request, s.to, s.transfer.length, s.request.request.buffer.byteLength]), [[{ dock: 1, type: "enroll", name: "Alice", request: value, resume: "/join.html?i=1" }, DOCK, 1, 32]]);
});

test("a refusal whose reason this library does not know keeps the dock's words and is named `refused`; one with no words has this library's sentence; long words are cut; and an answer that is no refusal is not taken as one", async () => {
    const answers = [{ ok: false, why: "a-later-reason", words: "Not now." }, { ok: false, why: "busy" }, { ok: false, why: "busy", words: "w".repeat(400) }, { ok: true }, { ok: "false", why: "busy", words: "No." }, null];
    visitorInDock(() => answers.shift());
    const got = [];
    for (let i = 0; i < 6; ++i) got.push(await rejection(dock.enroll(ASKS)));
    assert.deepEqual(got, [["DockEnrollRefused", "refused", "Not now."], ["DockEnrollRefused", "busy", "Home did not take this request."], ["DockEnrollRefused", "busy", "w".repeat(300)], UNREAD, UNREAD, UNREAD]);
});

test("`enrollment` asks the dock each time and resolves with the shapes it knows and nothing beside them, bytes as bytes: none; made, sent and active with the new account's two public keys; made with the words of a first transaction that was not applied; cancelled with its cause and its words", async () => {
    const [request, owner, active] = [Uint8Array.from({ length: 32 }, (_, i) => 255 - i), Uint8Array.of(1, 2, 3), Uint8Array.of(4, 5, 6)];
    const answers = [
        { state: "none", name: "alice" },
        { state: "made", name: "alice", request, owner, active, beside: "x" },
        { state: "made", name: "alice", request, owner, active, words: "alice was not finished. The network said: no", beside: "x" },
        { state: "sent", name: "alice", request, owner, active, words: "Words beside a state that has none." },
        { state: "active", name: "alice", request, owner, active },
        { state: "cancelled", name: "alice", request, cause: "taken", words: "alice is already taken. Choose another name.", owner },
    ];
    const sent = visitorInDock(() => answers.shift());
    const got = [];
    for (let i = 0; i < 6; ++i) got.push(await dock.enrollment());
    assert.deepEqual(got, [
        { state: "none" },
        { state: "made", name: "alice", request, owner, active },
        { state: "made", name: "alice", request, owner, active, words: "alice was not finished. The network said: no" },
        { state: "sent", name: "alice", request, owner, active },
        { state: "active", name: "alice", request, owner, active },
        { state: "cancelled", name: "alice", request, cause: "taken", words: "alice is already taken. Choose another name." },
    ]);
    assert.deepEqual(sent.map((s) => [s.request, s.to, s.transfer.length]), Array(6).fill([{ dock: 1, type: "enrollment" }, DOCK, 1]));
});

test("a cancelled round's cause is handed on where it is one of the seven the dock names, each by its name; with any other (one this library does not know, a refusal's reason, one that is no text, none) the round is handed on as cancelled all the same, with the cause `not-made` and the dock's own words", async () => {
    const cancelled = { state: "cancelled", name: "alice", request: new Uint8Array(32), words: "No vault was made." };
    const SEVEN = ["taken", "held", "not-read", "no-secret", "not-made", "kept-apart", "other-keys"];
    const answers = [...SEVEN.map((cause) => ({ ...cancelled, cause })), { ...cancelled, cause: "a-later-cause", words: "A sentence for a later cause." }, { ...cancelled, cause: "busy" }, { ...cancelled, cause: 7 }, cancelled];
    visitorInDock(() => answers.shift());
    const got = [];
    for (let i = 0; i < 11; ++i) got.push(await dock.enrollment().then((said) => [said.state, said.cause, said.words], (e) => [e.name, e.why, e.message]));
    assert.deepEqual(got, [
        ...SEVEN.map((cause) => ["cancelled", cause, "No vault was made."]),
        ["cancelled", "not-made", "A sentence for a later cause."],
        ...Array(3).fill(["cancelled", "not-made", "No vault was made."]),
    ]);
});

test("`enrollment` rejects an answer that is none of those shapes (a key as text, a key missing, a name or a request value that is not one, a state it does not know, made with words that are no text, sent with a key as text, cancelled with a cause and no words, nothing), and the dock's refusal as a `DockEnrollRefused`", async () => {
    const made = { state: "made", name: "alice", request: new Uint8Array(32), owner: Uint8Array.of(1), active: Uint8Array.of(2) };
    const answers = [
        { ...made, owner: "01" },
        { ...made, active: undefined },
        { ...made, name: 7 },
        { ...made, request: "00".repeat(32) },
        { ...made, state: "gone" },
        { ...made, words: 7 },
        { ...made, state: "sent", owner: "01" },
        { state: "cancelled", name: "alice", request: new Uint8Array(32), cause: "taken" },
        null,
        { ok: false, why: "not-in-front", words: "This app is not the one in front." },
    ];
    visitorInDock(() => answers.shift());
    const got = [];
    for (let i = 0; i < 10; ++i) got.push(await rejection(dock.enrollment()));
    assert.deepEqual(got, [...Array(9).fill(UNREAD), ["DockEnrollRefused", "not-in-front", "This app is not the one in front."]]);
});
