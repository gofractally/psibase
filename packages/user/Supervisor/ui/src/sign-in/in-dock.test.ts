// What the manage step, in a tab of its own, takes from the dock's frame (in-dock.ts): only a choice this origin's
// own page kept in this tab, under the one-time value the address carries, within two minutes, once.
import { beforeEach, describe, expect, it } from "vitest";

import { DOCK_ORIGIN, fromDock, inDock, keysOpenWord, takeDockAction, takeNotice } from "./in-dock";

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
