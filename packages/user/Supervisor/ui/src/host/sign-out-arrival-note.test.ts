// THE KEY STORE'S PART OF A SIGN-OUT FAILED (sign-out.ts `signOutOf`): THE NOTE OF AN ARRIVAL GOES ALL THE SAME.
//
// A sign-up ends at the app, and the supervisor's frame there notes the arrival for the sign-in pages
// (../arrived-list.ts). For five minutes a sign-in page that starts takes the note up: it lists the account as one
// that has just arrived, makes it the current one and records the app as entered as it, and asks for no sign-in. The
// frame's sign-out drops that note. It did so only after the key store's part, which can fail with half of it done
// (`endSession`: the plugins' logout first, then the host's cookie, and either can reject). The answer is then "not
// done", the app's page goes on to the sign-in page, and that page took the arrival up as if nobody had pressed
// "Log out".
//
// What stays as it was: where the key store's part fails NOTHING ELSE is done. The app's session may stand, and
// nothing says that it does not.
import { beforeEach, describe, expect, it } from "vitest";

import { forgetArrivals, noteArrival, settleArrivals } from "../arrived-list";
import { type SignOutDoors, signOutOf } from "./sign-out";
import { frameDoors } from "./sign-out-frame";

const MINE = "https://supervisor.net.test";
const HOME = "https://home.net.test";
const TOKENS = "https://tokens.net.test";
const RECORD = "psibase.accounts.v1";

/** Doors that write down what was asked of them, in order. The key store's part fails. */
const failing = (record: string | null) => {
    const done: string[] = [];
    const said = (...words: (string | boolean | undefined)[]) => void done.push(words.filter((word) => word !== undefined).join(" "));
    const doors: SignOutDoors = {
        logout: async () => {
            said("logout");
            throw new Error("the app's host kept its session (503)");
        },
        end: async (app, account) => said("end", app, account),
        settled: (app) => said("settled", app),
        left: async (app, account) => said("left", app, account),
        record: () => record,
        write: () => said("write"),
        note: (app, account) => said("note", app, account),
        arrived: (app, account) => said("arrived", app, account),
        keyStands: (account, stands) => said("keyStands", account, stands),
        asker: (app) => said("asker", app),
    };
    return { done, doors };
};

describe("THE KEY STORE'S PART FAILED: what the frame's sign-out still does (`signOutOf`)", () => {
    it("AN APP'S OWN \"Log out\": not done; the note of an arrival at the app is dropped, naming no account, AND NOTHING ELSE IS DONE", async () => {
        const { done, doors } = failing(JSON.stringify({ accounts: [{ name: "alice" }], apps: { tokens: "alice" } }));
        // FAULT: the failure is taken for a sign-out that was done, and the page shows the app's first page as signed out.
        expect(await signOutOf(TOKENS, doors, MINE)).toBe(false);
        // FAULT: the note stands, and the next sign-in page takes the arrival up. Or an account is named for an app's own "Log out", and that account's arrival at another app is dropped with it. Or the app is noted or recorded as left although its session may stand.
        expect(done).toEqual(["logout", "arrived tokens"]);
    });

    it("THE DOCK'S \"Sign out\": the note of an arrival at the dock, and of every arrival of the account the record says the dock is entered as", async () => {
        const { done, doors } = failing(JSON.stringify({ accounts: [{ name: "alice" }], apps: { home: "alice" } }));
        expect(await signOutOf(HOME, doors, MINE)).toBe(false);
        // FAULT: the dock's sign-out names nobody here: the account's arrival at another app stands, and the next sign-in page enters that app as it.
        expect(done).toEqual(["logout", "arrived home alice"]);
    });

    it("THE DOCK'S, WHERE THE RECORD IS NOT SEEN OR NAMES NOBODY FOR THE DOCK: the note of an arrival at the dock all the same", async () => {
        for (const record of [null, JSON.stringify({ accounts: [{ name: "alice" }], apps: { tokens: "alice" } })]) {
            const { done, doors } = failing(record);
            expect(await signOutOf(HOME, doors, MINE)).toBe(false);
            // FAULT: with nobody to name, nothing is dropped.
            expect(done, String(record)).toEqual(["logout", "arrived home"]);
        }
    });
});

describe("THE SAME AT THE REAL NOTE (../arrived-list.ts), by a frame's own doors (sign-out-frame.ts)", () => {
    /** A frame whose key store's part fails; the vault's frame would answer. */
    const frame = () =>
        frameDoors(
            async () => {
                throw new Error("the app's host kept its session (503)");
            },
            async () => undefined,
            async (request) => ({ ok: true, value: { dropped: 0, ...(request.account ? { forgot: request.account } : {}) } }),
        );
    /** What the next sign-in page takes up as it starts (sign-in/main.ts `begin`), each as `<app>:<account>`. (No arrival here carries a sign-in to exchange: nothing is fetched.) */
    const takenUp = async () => (await settleArrivals("https://transact.net.test/guest-login")).map((arrival) => `${arrival.app}:${arrival.account}`);

    beforeEach(() => {
        window.localStorage.clear();
        forgetArrivals();
    });

    it("AN APP'S OWN \"Log out\": the arrival at the app is not taken up by the next sign-in page; the same account's arrival at another app is, and another account's", async () => {
        window.localStorage.setItem(RECORD, JSON.stringify({ accounts: [{ name: "alice" }], apps: { tokens: "alice" } }));
        noteArrival({ app: "tokens", account: "alice", credentialId: "" });
        noteArrival({ app: "files", account: "alice", credentialId: "" });
        noteArrival({ app: "chat", account: "bob", credentialId: "" });
        expect(await signOutOf(TOKENS, frame(), MINE)).toBe(false);
        // FAULT: the account is listed as one that has just arrived and the app recorded as entered as it, by a page that asks for no sign-in, after "Log out" was pressed there.
        expect(await takenUp()).toEqual(["files:alice", "chat:bob"]);
    });

    it("THE DOCK'S \"Sign out\": no arrival of the account is taken up, at the dock or at another app; another account's is", async () => {
        window.localStorage.setItem(RECORD, JSON.stringify({ accounts: [{ name: "alice" }], apps: { home: "alice" } }));
        noteArrival({ app: "home", account: "alice", credentialId: "" });
        noteArrival({ app: "chat", account: "alice", credentialId: "" });
        noteArrival({ app: "tokens", account: "bob", credentialId: "" });
        expect(await signOutOf(HOME, frame(), MINE)).toBe(false);
        // FAULT: the person's sign-out leaves the account's arrival at another app noted.
        expect(await takenUp()).toEqual(["tokens:bob"]);
    });
});
