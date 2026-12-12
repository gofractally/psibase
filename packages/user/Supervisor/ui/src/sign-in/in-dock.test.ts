// What the manage step, in a tab of its own, takes from the dock's frame (in-dock.ts): only a choice this origin's
// own page kept in this tab, under the one-time value the address carries, within two minutes, once.
import { beforeEach, describe, expect, it } from "vitest";

import { fromDock, inDock, takeDockAction, takeNotice } from "./in-dock";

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
