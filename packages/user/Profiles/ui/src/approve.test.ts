// The approval page (approve.html, src/approve.ts) with the node's library answered here and the plugin's answers
// the plugin's own tests wrote (src/fixtures): the one request is WATCHED, shown with the app's reason, answered in
// one press, and seen to be decided elsewhere without asking again.
//
// A button takes a press only when the two have stood where they are for the library's moment (`standing`, which is
// the library's own here; gofractally/psibase#2945): `stand()` lets that moment pass on the played clock before a
// press. (That rule itself, with the frame played: approve-standing.test.ts.)
import fs from "node:fs";
import path from "node:path";
import { afterEach, beforeEach, expect, it, vi } from "vitest";

import { STANDING_MS } from "../../../CommonApi/common/packages/common-lib/src/standing";

type LiveItem = { block: number; pending: boolean; followed: boolean; answer: Uint8Array };
const lib = vi.hoisted(() => {
    const opened: { query: Uint8Array; onItem: (item: { block: number; pending: boolean; followed: boolean; answer: Uint8Array }) => void }[] = [];
    const calls: { method: string; args: unknown; done: () => void; fail: (e: Error) => void }[] = [];
    return { opened, calls, state: { status: "live", user: "alice", reason: "" } };
});
vi.mock("@psibase/common-lib", async () => ({
    ...(await vi.importActual<typeof import("../../../CommonApi/common/packages/common-lib/src/standing")>("../../../CommonApi/common/packages/common-lib/src/standing")),
    clientPlugin: () => ({
        state: () => lib.state,
        onState: (handler: (state: typeof lib.state) => void) => {
            handler(lib.state);
            return () => {};
        },
        onSession: () => () => {},
        live: (query: Uint8Array, onItem: (item: LiveItem) => void) => {
            lib.opened.push({ query, onItem });
            return () => {};
        },
        call: (method: string, args: unknown) => new Promise<void>((done, fail) => void lib.calls.push({ method, args, done, fail })),
    }),
}));

const fixture = (name: string) => new Uint8Array(fs.readFileSync(path.resolve(__dirname, "fixtures", `${name}.bin`)));
const ID = new TextDecoder().decode(fixture("request.id"));
const MARKUP = fs.readFileSync(path.resolve(__dirname, "../approve.html"), "utf8");
const BODY = MARKUP.slice(MARKUP.indexOf("<body>") + 6, MARKUP.indexOf("</body>")).replace(/<script[\s\S]*?<\/script>/g, "");
const at = (id: string) => document.getElementById(id)!;
const settled = async () => {
    for (let i = 0; i < 8; i++) await Promise.resolve();
};
/** The moment the buttons have to stand before one takes a press. */
const stand = () => vi.advanceTimersByTimeAsync(STANDING_MS);
const answerOf = (id: string) => ({ block: 41, pending: false, followed: true, answer: fixture(id) });

const open = async (search: string) => {
    vi.resetModules();
    lib.opened.length = 0;
    lib.calls.length = 0;
    document.body.innerHTML = BODY;
    (window as unknown as { happyDOM: { setURL: (url: string) => void } }).happyDOM.setURL(`https://profiles.psibase.example/approve.html${search}`);
    // The sheet is in Home's window: a frame of another page. (What it does at the top of a tab: approve-entry.test.ts.)
    Object.defineProperty(window, "top", { configurable: true, value: {} });
    await import("./approve");
};

beforeEach(() => {
    // (The page's own clock too: the moment is counted on `performance.now`.)
    vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout", "performance"] });
    lib.state = { status: "live", user: "alice", reason: "" };
});
afterEach(() => {
    vi.clearAllTimers();
    vi.useRealTimers();
});

it("the one request is watched by its id, and shown with who asks and the app's reason in its own words", async () => {
    await open(`?request=${ID}`);
    expect(lib.opened.map((o) => [...o.query])).toEqual([[...fixture("request.request")]]);
    expect(at("wait").hidden).toBe(false);
    lib.opened[0].onItem(answerOf("request.answer"));
    expect([at("decide").hidden, at("asker").textContent, at("allow").textContent]).toEqual([false, "@shop", "Allow shop"]);
    expect([at("reason").hidden, at("reason").textContent]).toEqual([false, "It says: “to show who you trade with”"]);
});

it("one press answers it; the watch saying it is decided meanwhile does not take the question away, and then it says what was answered", async () => {
    await open(`?request=${ID}`);
    lib.opened[0].onItem(answerOf("request.answer"));
    await stand();
    at("decline").click();
    expect(lib.calls.map((c) => [c.method, c.args])).toEqual([["answer_request", { id: ID, allow: false }]]);
    // The plugin's watch is ahead of its call's reply.
    lib.opened[0].onItem(answerOf("request.decided.answer"));
    expect(at("decide").hidden).toBe(false);
    lib.calls[0].done();
    await settled();
    expect([at("other").hidden, at("other-title").textContent]).toEqual([false, "Not allowed"]);
});

it("decided elsewhere meanwhile: the page says so, having asked nothing again", async () => {
    await open(`?request=${ID}`);
    lib.opened[0].onItem(answerOf("request.answer"));
    lib.opened[0].onItem(answerOf("request.decided.answer"));
    expect([at("decide").hidden, at("other-title").textContent]).toEqual([true, "This was answered already"]);
    expect([lib.opened.length, lib.calls.length]).toEqual([1, 0]);
});

it("an answer of the watch that cannot be read is said to be so", async () => {
    await open(`?request=${ID}`);
    lib.opened[0].onItem({ block: 41, pending: false, followed: true, answer: new Uint8Array([9, 9]) });
    expect([at("decide").hidden, at("other-title").textContent]).toEqual([true, "The request could not be read"]);
});

it("an answer that was not taken is said, and the question is there again", async () => {
    await open(`?request=${ID}`);
    lib.opened[0].onItem(answerOf("request.answer"));
    await stand();
    at("allow").click();
    lib.calls[0].fail(new Error("the request is not known"));
    await settled();
    expect([at("decide").hidden, at("status").textContent]).toEqual([false, "Not saved: the request is not known"]);
    expect((at("allow") as HTMLButtonElement).disabled).toBe(false);
});

it("an address with no request in the form of one watches nothing and says so", async () => {
    await open("?request=not%20an%20id");
    expect(lib.opened.length).toBe(0);
    expect(at("other-title").textContent).toBe("This request is not known here");
});

it("made as another account than the one the page is open as: nothing of it is shown", async () => {
    await open(`?request=${ID}&user=bob`);
    lib.opened[0]?.onItem(answerOf("request.answer"));
    expect([at("decide").hidden, at("other-title").textContent]).toEqual([true, "This request was made as another account"]);
});

it("while its plugin starts it says that it reads, and nothing else is shown", async () => {
    lib.state = { status: "starting", user: "", reason: "" };
    await open(`?request=${ID}`);
    expect([at("wait").hidden, at("decide").hidden, at("other").hidden]).toEqual([false, true, true]);
});

it("has nothing to press but the answer: no sign-in, no choice of account and no way out of its own, for nobody, for another account and once answered", async () => {
    const pressed = () => [...at("other").querySelectorAll("button, a")].map((e) => e.textContent);
    lib.state = { status: "live", user: "", reason: "" };
    await open(`?request=${ID}`);
    expect([at("other").hidden, at("other-title").textContent, pressed()]).toEqual([false, "Sign in to answer this", []]);
    lib.state = { status: "live", user: "alice", reason: "" };
    await open(`?request=${ID}&user=bob`);
    expect([at("other").hidden, at("other-title").textContent, pressed()]).toEqual([false, "This request was made as another account", []]);
    await open(`?request=${ID}`);
    lib.opened[0].onItem(answerOf("request.answer"));
    await stand();
    at("allow").click();
    lib.calls[0].done();
    await settled();
    expect([at("other").hidden, at("other-title").textContent, pressed()]).toEqual([false, "Allowed", []]);
});
