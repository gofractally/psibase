// WHAT THE MANAGE STEP, IN THE DOCK'S FRAME, READS OF ITS OWN STORAGE (keys-here.ts; gofractally/psibase#3338): the
// records as the sign-in pages keep them, in this window's storage. "A frame" is this window with another window at
// the top (as ../signed-mark.test.ts has it).
import { afterEach, describe, expect, it } from "vitest";

import { keysAnswer } from "./in-dock";
import { keysFacts } from "./keys-here";

const SESSION = "psibase.guest-session.v1";
const ACCOUNTS = "psibase.accounts.v1";
const MARK = "psibase.own-page.v1";
const seconds = () => Math.floor(Date.now() / 1000);
/** The page's session, good until `exp` (seconds since 1970). */
const session = (exp: number) => window.localStorage.setItem(SESSION, JSON.stringify({ token: "t", guest: "g", exp, publicKey: "", credentialId: "c" }));
const accounts = (...names: string[]) => window.localStorage.setItem(ACCOUNTS, JSON.stringify({ accounts: names.map((name) => ({ name })), current: names[0] }));

describe("what the framed manage step reads of its own storage", () => {
    const top = Object.getOwnPropertyDescriptor(window, "top");
    /** This document is framed: another window is at the top. */
    const asFrame = () => void Object.defineProperty(window, "top", { configurable: true, value: { name: "the dock" } });
    afterEach(() => {
        window.localStorage.clear();
        if (top) Object.defineProperty(window, "top", top);
        else delete (window as unknown as { top?: unknown }).top;
    });

    it("a frame that sees the sign-in pages' mark, their living session and their list of accounts: the keys are here", () => {
        window.localStorage.setItem(MARK, "1");
        session(seconds() + 3600);
        accounts("alice");
        asFrame();
        // FAULT: one of the three is read as missing where it is there, and the keys are never shown in the dock.
        expect(keysAnswer(keysFacts())).toBe("keys-ready");
    });

    it("A FRAME KEPT APART: no mark of the sign-in pages, though it holds a session and a list of its own making", () => {
        session(seconds() + 3600);
        accounts("alice");
        asFrame();
        // FAULT: the frame's own copies are taken for the sign-in pages' records.
        expect(keysFacts()).toEqual({ ownStorage: false, session: true, accounts: true });
    });

    it("A SESSION THAT RAN OUT, in a browser that shares storage (the dock's own session may be alive all the same): none", () => {
        window.localStorage.setItem(MARK, "1");
        session(seconds() - 1);
        accounts("alice");
        asFrame();
        // FAULT: a session is taken to be there because its record is; the page then finds none and draws its first form.
        expect(keysFacts()).toEqual({ ownStorage: true, session: false, accounts: true });
    });

    it("a session with no account in the list behind it", () => {
        window.localStorage.setItem(MARK, "1");
        session(seconds() + 3600);
        accounts();
        asFrame();
        // FAULT: the list is taken to be there because its record is; the page drops such a session and draws its first form.
        expect(keysFacts()).toEqual({ ownStorage: true, session: true, accounts: false });
    });
});
