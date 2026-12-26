// What the manage step, in a tab of its own, takes from the dock's frame (in-dock.ts): only a choice this origin's
// own page kept in this tab, under the one-time value the address carries, within two minutes, once.
import { beforeEach, describe, expect, it } from "vitest";

import { DOCK_ORIGIN, type KeysFacts, fromDock, inDock, keysAnswer, keysOpenWord, keysInDock, showView, takeDockAction, takeNotice } from "./in-dock";

const KEY = "psibase.sign-in.dock-action.v1";
const at = (query: string) => window.history.replaceState(null, "", `/sign-in.html${query}`);
const keep = (value: object) => window.sessionStorage.setItem(KEY, JSON.stringify(value));

describe("a choice made in the dock's frame, taken up in the tab", () => {
    beforeEach(() => window.sessionStorage.clear());

    it("a page at the top of its tab is not the dock's frame", () => expect(inDock).toBe(false));

    it("is taken once, with the mark out of the address", () => {
        at("?step=manage&dock=1&dock_do=abc");
        keep({ what: "rotate", account: "alice", state: "abc", at: Date.now() });
        expect(fromDock()).toBe(true);
        expect(takeDockAction()).toEqual({ what: "rotate", account: "alice" });
        expect(window.location.search).toBe("?step=manage&dock=1");
        expect(window.sessionStorage.getItem(KEY)).toBeNull();
        expect(takeDockAction()).toBeUndefined();
    });

    it("carries the argument of the action that has one", () => {
        at("?step=manage&dock=1&dock_do=s1");
        keep({ what: "partner", account: "alice", arg: "bob", state: "s1", at: Date.now() });
        expect(takeDockAction()).toEqual({ what: "partner", account: "alice", arg: "bob" });
    });

    it("an address alone starts nothing: nothing was kept in this tab", () => {
        at("?step=manage&dock=1&dock_do=abc");
        expect(takeDockAction()).toBeUndefined();
        expect(window.location.search).toBe("?step=manage&dock=1");
    });

    it("nor does an address with another value than the kept choice's, and the choice is gone", () => {
        at("?step=manage&dock=1&dock_do=other");
        keep({ what: "freeze", account: "alice", state: "abc", at: Date.now() });
        expect(takeDockAction()).toBeUndefined();
        expect(window.sessionStorage.getItem(KEY)).toBeNull();
    });

    it("nor a choice older than two minutes, or one from the future", () => {
        at("?step=manage&dock=1&dock_do=abc");
        keep({ what: "freeze", account: "alice", state: "abc", at: Date.now() - 121_000 });
        expect(takeDockAction()).toBeUndefined();
        at("?step=manage&dock=1&dock_do=abc");
        keep({ what: "freeze", account: "alice", state: "abc", at: Date.now() + 60_000 });
        expect(takeDockAction()).toBeUndefined();
    });

    it("nor on a page that was not reached from the dock (no `dock=1`): the kept choice is left alone", () => {
        at("?step=manage&dock_do=abc");
        keep({ what: "freeze", account: "alice", state: "abc", at: Date.now() });
        expect(fromDock()).toBe(false);
        expect(takeDockAction()).toBeUndefined();
    });

    it("what there is to say in the dock's frame is said once, and cut to a length", () => {
        window.sessionStorage.setItem("psibase.sign-in.dock-notice.v1", "x".repeat(900));
        expect(takeNotice()?.length).toBe(600);
        expect(takeNotice()).toBeUndefined();
    });
});

// THE DOCK OPENED THIS FRAME AS ITS KEYS VIEW (in-dock.ts `keysOpenWord`): the one message after which the manage
// step draws in a frame. An app's frame that loaded this page by itself is never sent it: the dock posts it to the
// frame it opened as "Account & keys", to this origin only.
describe("the dock's keys-open", () => {
    const parent = {} as Window;
    const from = (data: unknown, origin = DOCK_ORIGIN, source: unknown = parent) => keysOpenWord({ data, origin, source } as MessageEvent, parent, DOCK_ORIGIN);

    it("is the dock's window, at the dock's origin, saying keys-open with a word", () => {
        expect(from({ dock: 1, type: "keys-open", word: "w-1" })).toBe("w-1");
    });

    it("is not any other window's, nor any other origin's", () => {
        // FAULT: the page takes the message from whoever sent it (a frame beside it, a page of the app's origin).
        expect(from({ dock: 1, type: "keys-open", word: "w-1" }, DOCK_ORIGIN, {})).toBeUndefined();
        expect(from({ dock: 1, type: "keys-open", word: "w-1" }, "https://tokens.localhost:3000")).toBeUndefined();
        expect(from({ dock: 1, type: "keys-open", word: "w-1" }, `${DOCK_ORIGIN}.evil.example`)).toBeUndefined();
        expect(from({ dock: 1, type: "keys-open", word: "w-1" }, "null")).toBeUndefined();
    });

    it("is not the dock's other words (its hello, a load's word, its preferences), nor a keys-open without a word", () => {
        // FAULT: the page draws on any message of the dock's.
        expect(from({ dock: 1, type: "hello", account: "alice" })).toBeUndefined();
        expect(from({ dock: 1, type: "word", word: "w-1" })).toBeUndefined();
        expect(from({ dock: 1, type: "preferences", preferences: {} })).toBeUndefined();
        expect(from({ dock: 1, type: "keys-open" })).toBeUndefined();
        expect(from({ dock: 1, type: "keys-open", word: "" })).toBeUndefined();
        expect(from({ dock: 1, type: "keys-open", word: 7 })).toBeUndefined();
        expect(from({ type: "keys-open", word: "w-1" })).toBeUndefined();
        expect(from(null)).toBeUndefined();
    });
});

// WHETHER THE KEYS ARE IN THIS FRAME (in-dock.ts `keysAnswer`, gofractally/psibase#3338). In a browser that keeps a
// framed origin's storage apart the framed manage step found no session, and drew the sign-in page's first form in
// the dock's frame. It answers the dock's keys-open with `keys-ready` only with all three of these.
const HERE: KeysFacts = { ownStorage: true, session: true, accounts: true };

describe("the framed page's answer to keys-open: whether the keys are in this frame", () => {
    it("keys-ready: the sign-in pages' own storage, with a session and the list of accounts", () => {
        // FAULT: the page never shows the keys in the dock's frame.
        expect(keysAnswer(HERE)).toBe("keys-ready");
    });

    it("keys-not-here: the frame's storage is not the sign-in pages' own, whatever it holds", () => {
        // FAULT: a session and a list this frame made for itself are taken for the sign-in pages'.
        expect(keysAnswer({ ...HERE, ownStorage: false })).toBe("keys-not-here");
    });

    it("keys-not-here: their own storage, and no session in it", () => {
        // FAULT: the page goes on with nobody signed in, and its next thing is the first form.
        expect(keysAnswer({ ...HERE, session: false })).toBe("keys-not-here");
    });

    it("keys-not-here: a session, and no account in the list", () => {
        // FAULT: the page goes on, drops the session that has no account behind it, and draws the first form.
        expect(keysAnswer({ ...HERE, accounts: false })).toBe("keys-not-here");
    });
});

// THE FRAMED PAGE'S SIDE OF THE DOCK'S KEYS VIEW (in-dock.ts `keysInDock`), with the page's document and its words to
// the dock handed in: what is said, whether the document is shown, and whether the page's start goes on.
describe("the framed page's side of the dock's keys view", () => {
    const PATH = "/sign-in.html?step=manage&app=home";
    const framed = () => {
        const said: object[] = [];
        const page = { hidden: true };
        const view = keysInDock({ say: (message) => void said.push(message), hide: () => void (page.hidden = true), show: () => void (page.hidden = false), path: () => PATH });
        return { said, page, view };
    };
    /** The page's start waits for the keys view: whether it went on. */
    const started = (f: ReturnType<typeof framed>, facts: KeysFacts) => {
        const went = { on: false };
        void f.view.opened(() => facts).then(() => void (went.on = true));
        return went;
    };
    /** What waits on a promise that is settled has run. */
    const settled = async () => {
        for (let i = 0; i < 4; i += 1) await Promise.resolve();
    };

    it("the keys are here: nothing before the dock's keys-open; then keys-ready with the dock's word, the document shown, and the start goes on", async () => {
        const f = framed();
        f.view.word("w-load");
        const went = started(f, HERE);
        await settled();
        // FAULT: the page answers, and draws, before the dock said it opened this frame as its keys view.
        expect([f.said, f.page.hidden, went.on]).toEqual([[{ type: "hello", word: "w-load", path: PATH }], true, false]);
        f.view.keysOpen("w-keys");
        await settled();
        // FAULT: the dock is not answered, and its cover stays over a page that is drawn.
        expect(f.said.slice(1)).toEqual([{ type: "keys-ready", word: "w-keys" }]);
        // FAULT: the dock lifts its cover over a document that is still hidden.
        expect(f.page.hidden).toBe(false);
        // FAULT: the page is shown and nothing of the manage step is ever drawn in it.
        expect(went.on).toBe(true);
    });

    it("the keys are NOT here: keys-not-here with the dock's word, the document stays hidden, and the start never goes on", async () => {
        const f = framed();
        f.view.word("w-load");
        const went = started(f, { ...HERE, ownStorage: false });
        f.view.keysOpen("w-keys");
        await settled();
        // FAULT: the dock hears keys-ready, lifts its cover, and the person is left before whatever this page draws.
        expect(f.said.slice(1)).toEqual([{ type: "keys-not-here", word: "w-keys" }]);
        // FAULT: the document is shown although the keys are not here.
        expect(f.page.hidden).toBe(true);
        // FAULT: the start goes on with no session, to the first form.
        expect(went.on).toBe(false);
    });

    it("a keys-open said again is answered again as it was answered, with the word it came with", async () => {
        const f = framed();
        started(f, HERE);
        f.view.keysOpen("w-keys");
        f.view.keysOpen("w-again");
        // FAULT: a dock that says it twice hears nothing the second time.
        expect(f.said.slice(2)).toEqual([{ type: "keys-ready", word: "w-again" }]);
    });

    it("THE FIRST FORM IS NEVER DRAWN IN THE FRAME: asked for after keys-ready, no view is drawn, the document is hidden again and the dock is told keys-not-here with its word, once", async () => {
        const f = framed();
        f.view.word("w-load");
        started(f, HERE);
        f.view.keysOpen("w-keys");
        await settled();
        const hidden: Record<string, boolean> = {};
        const draw = (view: string) => showView(view, ["welcome", "manage", "working"], (v, is) => void (hidden[v] = is), true, f.view.notHere);
        draw("working");
        // FAULT: the manage step's own line while something is done is not drawn in the frame.
        expect(hidden).toEqual({ welcome: true, manage: true, working: false });
        draw("manage");
        // FAULT: the manage step itself is not drawn in the frame.
        expect([hidden, f.page.hidden]).toEqual([{ welcome: true, manage: false, working: true }, false]);
        draw("welcome");
        // FAULT: the page that found no session after all draws its first form in the dock's frame (the old fall-through).
        expect(hidden).toEqual({ welcome: true, manage: true, working: true });
        // FAULT: the form is not drawn, and the document with whatever else it holds stays in sight.
        expect(f.page.hidden).toBe(true);
        draw("welcome");
        // FAULT: the dock is told at every view that is not drawn (or never), and takes the tab more than once (or never).
        expect(f.said.slice(2)).toEqual([{ type: "keys-not-here", word: "w-keys" }]);
    });

    it("asked for before the dock's word has come: keys-not-here is the answer when it comes", () => {
        const f = framed();
        f.view.notHere();
        f.view.keysOpen("w-keys");
        // FAULT: the dock's keys-open is never answered, and its stage waits for good.
        expect(f.said).toEqual([
            { type: "hello", word: "w-keys", path: PATH },
            { type: "keys-not-here", word: "w-keys" },
        ]);
    });

    it("on a page of its own every view is drawn as before, the first form too, and nobody is told anything", () => {
        const hidden: Record<string, boolean> = {};
        let told = 0;
        showView("welcome", ["welcome", "manage"], (v, is) => void (hidden[v] = is), false, () => void (told += 1));
        // FAULT: the sign-in page in a tab of its own no longer draws its first form.
        expect([hidden, told]).toEqual([{ welcome: false, manage: true }, 0]);
    });
});
