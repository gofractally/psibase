// THE ONE WIRING OF THE SUPERVISOR'S TWO FRAMES FOR A SIGN-OUT (sign-out-frame.ts `frameDoors`), RUN: the frame's
// sign-out (sign-out.ts `signOutOf`) over the two lists as they are (../left-list.ts, ../arrived-list.ts) and this
// document's storage, with three doors of this file's in the place of the three each frame gives. What is asked of
// the vault's frame, what is noted for the sign-in pages and what is dropped is read from where it lands. (What the
// sign-out answers, and what it does in which order, is held over doors that write it down: sign-out.test.ts,
// sign-out-person.test.ts; over a modelled browser and node: sign-out-sessions.test.ts.)
import { beforeEach, describe, expect, it } from "vitest";

import { forgetArrivals, noteArrival, takeUpArrivals } from "../arrived-list";
import { askerLeft, forgetAskerLeft, noteKeyStands, takeKeyStands, takeLeft, takeSignedOut } from "../left-list";
import { signOutOf } from "./sign-out";
import { frameDoors } from "./sign-out-frame";

const MINE = "https://supervisor.net.test";
const HOME = "https://home.net.test";
const TOKENS = "https://tokens.net.test";
const RECORD = "psibase.accounts.v1";

/**
 * A frame's doors. `said`: who the key store says the calling app was entered as. `kept`: the apps whose session
 * cannot be ended. `silent`: the vault's frame does not answer. `asked`: what the vault's frame was asked.
 */
const frame = (said: string | undefined, o: { kept?: string[]; silent?: boolean } = {}) => {
    const asked: unknown[] = [];
    return {
        asked,
        doors: frameDoors(
            async () => said,
            async (app) => {
                if (o.kept?.includes(app)) throw new Error(`the host of ${app} kept its session`);
            },
            // (The vault's frame, as it answers `ks/left`: Vault keystore.ts.)
            async (request) => {
                asked.push(request);
                if (o.silent) throw new Error("the vault did not answer");
                return { ok: true, value: { dropped: 0, ...(request.account ? { forgot: request.account } : {}) } };
            },
        ),
    };
};

describe("the doors of the supervisor's frames for a sign-out", () => {
    beforeEach(() => {
        window.localStorage.clear();
        takeLeft();
        takeSignedOut();
        takeKeyStands();
        forgetAskerLeft("home");
        forgetArrivals();
    });

    it("THE VAULT'S FRAME IS ASKED `ks/left` for the app, and from the dock AS THE ACCOUNT THAT LEAVES; another app's own \"Log out\" names the app alone", async () => {
        const dock = frame("alice");
        await signOutOf(HOME, dock.doors, MINE);
        expect(dock.asked).toEqual([{ op: "ks/left", app: "home", account: "alice" }]);
        const app = frame("alice");
        await signOutOf(TOKENS, app.doors, MINE);
        expect(app.asked).toEqual([{ op: "ks/left", app: "tokens" }]);
    });

    it("WHAT IS NOTED FOR THE SIGN-IN PAGES: from the dock THE ACCOUNT, and no app beside it; from another app, where no record is seen, THE APP", async () => {
        await signOutOf(HOME, frame("alice").doors, MINE);
        expect(takeSignedOut()).toEqual(["alice"]);
        // (This host's own session, the account's too, was noted until it was ended: it was, and the note is dropped.)
        expect(takeLeft()).toEqual([]);
        await signOutOf(TOKENS, frame("alice").doors, MINE);
        expect(takeLeft()).toEqual(["tokens"]);
    });

    it("THE NOTE OF EACH APP WHOSE SESSION WAS ENDED IS DROPPED, and one whose host kept its session stays noted; the record that is marked is this document's", async () => {
        window.localStorage.setItem(RECORD, JSON.stringify({ accounts: [{ name: "alice" }], apps: { home: "alice", chat: "alice", files: "alice" } }));
        await signOutOf(HOME, frame("alice", { kept: ["chat"] }).doors, MINE);
        expect(takeLeft()).toEqual(["chat"]);
        expect(JSON.parse(window.localStorage.getItem(RECORD)!)).toEqual({ accounts: [{ name: "alice", signedOut: true }], apps: { home: "", chat: "", files: "" } });
    });

    it("THE NOTES OF ARRIVALS: the one at the app that was left and those of the account that signed out are dropped; another account's at another app stays, and is what a sign-in page then takes up", async () => {
        noteArrival({ app: "home", account: "alice", credentialId: "" });
        noteArrival({ app: "chat", account: "alice", credentialId: "" });
        noteArrival({ app: "tokens", account: "bob", credentialId: "" });
        await signOutOf(HOME, frame("alice").doors, MINE);
        takeUpArrivals();
        expect((JSON.parse(window.localStorage.getItem(RECORD)!) as { apps: Record<string, string> }).apps).toEqual({ tokens: "bob" });
    });

    // gofractally/psibase#3400.
    it("THE VAULT'S FRAME DOES NOT ANSWER: not done, and THE ACCOUNT IS NOTED AS ONE WHOSE KEY STANDS", async () => {
        expect(await signOutOf(HOME, frame("alice", { silent: true }).doors, MINE)).toBe(false);
        expect(takeKeyStands()).toEqual(["alice"]);
    });

    it("A SIGN-OUT AS THAT ACCOUNT WHOSE VAULT STEP IS DONE DROPS THE OLDER NOTE OF ITS KEY, and nobody else's", async () => {
        noteKeyStands("alice");
        noteKeyStands("bob");
        await signOutOf(HOME, frame("alice").doors, MINE);
        expect(takeKeyStands()).toEqual(["bob"]);
    });

    // gofractally/psibase#3405. (When it is said and when not: sign-out.test.ts. What becomes of it: frame-asker-left.test.ts.)
    it("THE DOCK'S SIGN-OUT, IN A DOCUMENT WHOSE STORAGE HOLDS NO RECORD, LEAVES THE STANDING NOTE THAT THE DOCK WAS LEFT, for the sign-in probe (../left-list.ts `askerLeft`)", async () => {
        await signOutOf(HOME, frame("alice").doors, MINE);
        expect(askerLeft("home")).toBe(true);
    });
});
