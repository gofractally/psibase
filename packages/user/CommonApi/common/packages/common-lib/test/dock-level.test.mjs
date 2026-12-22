// HOW THE DOCK'S WINDOW RUNS, AND ITS SHEET "IMPROVE YOUR EXPERIENCE" (src/dock.ts: `dock.level`, `dock.onLevel`,
// `dock.improve`). What is held: the word is one of four and is the dock's own (its hello's, and each change it says
// afterwards); a page reads it at start and hears a change; `improve` asks the dock once, is answered for the call
// that was made, and never rejects. Run with a window made here (this file is its own process).
import assert from "node:assert/strict";
import { test } from "node:test";

const DOCK = "https://home.net.example:8443";
/** A window as a page of activity.net.example has it, framed by the dock (the browser lists no ancestors: the dock's word decides). */
const framedPage = (hello) => {
    const listeners = [];
    const posted = [];
    const parent = { postMessage: (message, to) => posted.push({ message, to }) };
    const w = {
        location: { protocol: "https:", host: "activity.net.example:8443", pathname: "/", search: "", hash: "", ancestorOrigins: undefined },
        addEventListener: (type, listener) => listeners.push({ type, listener }),
        parent,
        // (In the dock already: the page's other copy of this file entered it. What is tested is what is heard then.)
        __psibaseDock: { inDock: true, hello: null, lastHeight: 0, windows: new Map(), nextWindow: 1 },
    };
    globalThis.window = w;
    globalThis.document = { visibilityState: "visible", addEventListener: () => undefined };
    const hear = (data, from = { source: parent, origin: DOCK }) => listeners.filter((l) => l.type === "message").forEach((l) => l.listener({ ...from, data }));
    return {
        w,
        parent,
        hear,
        /** What the page posted the dock, less the question for the word of its load. */
        asked: () => posted.filter((p) => p.message.type !== "ask-word"),
        /** The page starts, and the dock greets it. */
        greet: async (dock) => {
            const ready = dock.ready;
            hear({ dock: 1, type: "hello", account: "alice", supervisor: true, ...hello });
            return ready;
        },
    };
};
const turn = () => new Promise((r) => setTimeout(r, 0));
const { dock, improveOf, improvedHeard, levelHeard, levelOf } = await import("../src/dock.ts");

test("the word is one of the four, and anything else is no word", () => {
    assert.deepEqual(["web", "installed", "light", "full"].map(levelOf), ["web", "installed", "light", "full"]);
    assert.deepEqual([undefined, null, "", "Web", "tab", "desktop", 1, true, ["web"], { level: "web" }].map(levelOf), Array(10).fill(undefined));
});

test("the level is read from the dock's hello: `dock.level`, and the hello `dock.ready` resolves with", async () => {
    const page = framedPage({ level: "web" });
    assert.equal(dock.level, undefined, "before the dock has greeted the page there is no word");
    const hello = await page.greet(dock);
    assert.deepEqual([hello.level, dock.level], ["web", "web"]);
});

test("a dock that says no level, or a word that is none of the four: no level, and nothing is guessed", async () => {
    for (const said of [{}, { level: "tab" }, { level: 1 }]) {
        const page = framedPage(said);
        const hello = await page.greet(dock);
        assert.deepEqual([Object.prototype.hasOwnProperty.call(hello, "level"), dock.level], [false, undefined]);
    }
});

test("a change the dock says is heard once, and is the word from then on", async () => {
    const page = framedPage({ level: "web" });
    const heard = [];
    const stop = dock.onLevel((level) => heard.push(level));
    const hello = await page.greet(dock);
    page.hear({ dock: 1, type: "level", level: "installed" });
    assert.deepEqual([heard, dock.level, hello.level, (await dock.ready).level], [["installed"], "installed", "installed", "installed"]);
    // (Said again, it is no change; a word that is none of the four is nothing, and the level stays.)
    page.hear({ dock: 1, type: "level", level: "installed" });
    page.hear({ dock: 1, type: "level", level: "tab" });
    page.hear({ dock: 1, type: "level" });
    assert.deepEqual([heard, dock.level], [["installed"], "installed"]);
    // (Whoever stopped hearing is told no more; the word itself still follows the dock.)
    stop();
    page.hear({ dock: 1, type: "level", level: "full" });
    assert.deepEqual([heard, dock.level], [["installed"], "full"]);
});

test("only the dock says the level: the same words from another origin, or another window, are not heard", async () => {
    const page = framedPage({ level: "web" });
    const heard = [];
    dock.onLevel((level) => heard.push(level));
    await page.greet(dock);
    for (const origin of ["https://evil.example", "https://activity.net.example:8443", "http://home.net.example:8443", "null"]) page.hear({ dock: 1, type: "level", level: "full" }, { source: page.parent, origin });
    for (const source of [{}, page.w, null]) page.hear({ dock: 1, type: "level", level: "full" }, { source, origin: DOCK });
    page.hear({ dock: 2, type: "level", level: "full" });
    assert.deepEqual([heard, dock.level], [[], "web"]);
});

test("a level said before the dock has greeted the page is nothing: there is no hello to hold it", () => {
    const state = { hello: null, levelHandlers: new Set([() => assert.fail("nobody is told")]) };
    levelHeard(state, "installed");
    assert.equal(state.hello, null);
});

test("`improve` asks the dock once, at the dock's origin, and resolves with what the dock answers for that call", async () => {
    const page = framedPage({ level: "web" });
    await page.greet(dock);
    const first = dock.improve();
    const second = dock.improve();
    await turn();
    assert.deepEqual(page.asked(), [
        { message: { dock: 1, type: "improve", id: 1 }, to: DOCK },
        { message: { dock: 1, type: "improve", id: 2 }, to: DOCK },
    ]);
    let settled = 0;
    void first.then(() => settled++);
    void second.then(() => settled++);
    await turn();
    assert.equal(settled, 0, "nothing is answered before the dock's word: the sheet may be up for as long as the person reads it");
    // (Answered in the other order: each call has its own answer.)
    page.hear({ dock: 1, type: "improved", id: 2, shown: false, why: "no-press" });
    page.hear({ dock: 1, type: "improved", id: 1, shown: true });
    assert.deepEqual([await first, await second], [{ shown: true }, { shown: false, why: "no-press" }]);
});

test("an answer is taken once, for a call that was made, and from the dock only", async () => {
    const page = framedPage({ level: "web" });
    await page.greet(dock);
    const call = dock.improve();
    await turn();
    let said;
    void call.then((answer) => (said = answer));
    page.hear({ dock: 1, type: "improved", id: 7, shown: true });
    page.hear({ dock: 1, type: "improved", id: "1", shown: true });
    page.hear({ dock: 1, type: "improved", id: 1, shown: true }, { source: page.parent, origin: "https://evil.example" });
    page.hear({ dock: 1, type: "improved", id: 1, shown: true }, { source: {}, origin: DOCK });
    await turn();
    assert.equal(said, undefined);
    // (Anything but `true` is "not shown"; a reason that is not words is the general one, and a long one is cut.)
    page.hear({ dock: 1, type: "improved", id: 1, shown: "yes", why: 5 });
    page.hear({ dock: 1, type: "improved", id: 1, shown: true });
    assert.deepEqual(await call, { shown: false, why: "refused" });
    const state = { next: 1, waiting: new Map() };
    const long = improveOf({ hello: async () => ({ account: "alice", supervisor: true, level: "web" }), inDock: () => true, post: () => undefined, state: () => state })();
    await turn();
    improvedHeard(state, { id: 1, shown: false, why: "x".repeat(200) });
    assert.deepEqual([(await long).why.length, state.waiting.size], [40, 0]);
});

test("not in the dock, or a dock from before the call (it says no level): answered at once, nothing is posted, nothing waits", async () => {
    for (const [hello, inDock] of [
        [null, false],
        [{ account: "alice", supervisor: true, level: "web" }, false],
        [{ account: "alice", supervisor: true }, true],
    ]) {
        const state = { next: 1, waiting: new Map() };
        const sent = [];
        const improve = improveOf({ hello: async () => hello, inDock: () => inDock, post: (m) => sent.push(m), state: () => state });
        assert.deepEqual([await improve(), sent, state.waiting.size], [{ shown: false, why: "no-dock" }, [], 0]);
    }
    // (And where the dock's hello itself failed: the same, never a rejection.)
    const failing = improveOf({ hello: () => Promise.reject(new Error("no hello")), inDock: () => true, post: () => assert.fail("nothing is posted"), state: () => assert.fail("nothing waits") });
    assert.deepEqual(await failing(), { shown: false, why: "no-dock" });
});
