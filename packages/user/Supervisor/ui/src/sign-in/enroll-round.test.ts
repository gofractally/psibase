// AN ENROLLMENT'S ROUND ON THE SIGN-IN PAGE (enroll-round.ts): what the page does for an address that names a round,
// with its hands stood in for: the note it takes, its look for the round's word in its database, the visit to the
// vault's page, the new passkey's guest session, the outcome it keeps, and the way back to the dock.
import { describe, expect, it, vi } from "vitest";

import type { EnrollNote, EnrollOutcome } from "../enroll-note";
import { type RoundHands, enrollNamed, enrollStep } from "./enroll-round";
import { Cancelled, type Returned, type Unlocked, Unsupported } from "./passkey";

// (The vault's frame is not loaded for this: the page's passkey module is taken for its two failures' classes.)
vi.mock("../vault-client", () => ({ shareVaultFrame: () => undefined, warmVault: () => undefined, vaultRequest: async () => ({ ok: false, code: "unavailable" }) }));

/** Two rounds' words, made up here. */
const WORD = "a".repeat(32);
const OTHER = "b".repeat(32);
const ROUND = { word: WORD, name: "alice" };
const PATH = "/@shop/new";
const NOTE: EnrollNote = { word: WORD, name: "alice", path: PATH };

/** The page's hands, and what was done with them, in order. `note`: what lies for the page to take. `word`: whether the round's word lies in this page's database (it does, where nothing is said). `sent`: whether the visit to the vault's page begins. `session`: whether the node takes the guest login. */
const hands = (at: { note?: EnrollNote; word?: boolean; app?: string; sent?: boolean; session?: boolean } = {}) => {
    const did: string[] = [];
    const kept: EnrollOutcome[] = [];
    let note = at.note;
    const own: RoundHands = {
        going: { app: at.app ?? "home", path: PATH },
        note: () => {
            did.push("note");
            const taken = note;
            note = undefined;
            return taken;
        },
        found: async (word) => {
            did.push(`look for ${word === WORD ? "this round's word" : "another word"}`);
            return at.word !== false;
        },
        make: (named) => {
            did.push(`make ${named.name} ${named.word === WORD ? "this round" : "another round"}`);
            // (Sent: the page is left, and this never answers. Not sent: it fails, in the page's own words.)
            return at.sent === false ? Promise.reject(new Error("The vault did not answer, so nothing was started.")) : new Promise<never>(() => undefined);
        },
        session: async () => {
            did.push("session");
            if (at.session === false) throw new Error("The network did not accept the sign-in. Try again.");
        },
        keep: (outcome) => {
            did.push("keep");
            kept.push(outcome);
        },
        home: () => void did.push("home"),
    };
    return { own, did, kept };
};
/**
 * What a passkey unlocked, as far as the round uses it. At its `wipe` the vault is told to forget it ("given up"); or,
 * where the step marked it kept first, nothing is released and it is left with the vault ("left"): the page's own
 * does the same (passkey.ts `unlockedFrom`).
 */
const unlocked = (did: string[]): Unlocked => {
    const own = { kept: false, wipe: () => void did.push(own.kept ? "left" : "given up") };
    return own as unknown as Unlocked;
};
const back = (over: Partial<Returned> = {}): Returned => ({ resume: { kind: "enroll", name: "alice", word: WORD }, ...over });

describe("the round an address names", () => {
    const named = (search: string) => enrollNamed(new URLSearchParams(search));

    it("A WORD AND A NAME, each what it is to be: the round", () => {
        expect(named(`app=home&path=%2F&enroll=${WORD}&account=alice`)).toEqual(ROUND);
    });

    it.each([
        ["no name", `enroll=${WORD}`],
        ["no word", "account=alice"],
        ["a word that is none", "enroll=a-word&account=alice"],
        ["a name that is no account's", `enroll=${WORD}&account=Alice%21`],
    ])("%s: no round", (_what, search) => {
        expect(named(search)).toBeUndefined();
    });
});

describe("the tab arrives from the dock", () => {
    it("THE NOTE IS THIS ROUND'S (its word, its name, its path, and the address names the dock) AND THE ROUND'S WORD LIES IN THIS PAGE'S DATABASE: looked for first, then the visitor is sent to the vault's page for the new name, and the page does nothing more", async () => {
        const h = hands({ note: NOTE });
        void enrollStep(ROUND, undefined, h.own);
        await vi.waitFor(() => expect(h.did).toEqual(["note", "look for this round's word", "make alice this round"]));
        expect(h.kept).toEqual([]);
    });

    it("THE NOTE IS THIS ROUND'S AND THE ROUND'S WORD IS NOT IN THIS PAGE'S DATABASE (its databases are not the frame's, or cannot be read): NOTHING IS ASKED OF THE VAULT'S PAGE. Kept as a round that made no vault because this browser keeps them apart, and the tab goes back", async () => {
        const h = hands({ note: NOTE, word: false });
        await enrollStep(ROUND, undefined, h.own);
        expect([h.did, h.kept]).toEqual([["note", "look for this round's word", "keep", "home"], [{ ...ROUND, is: "cancelled", cause: "kept-apart" }]]);
    });

    it("NO NOTE (an address names a round and makes nothing by itself): the database is not looked into, nothing is made and nothing is kept; the tab goes back to the dock", async () => {
        const h = hands();
        await enrollStep(ROUND, undefined, h.own);
        expect([h.did, h.kept]).toEqual([["note", "home"], []]);
    });

    it.each([
        ["another round's word", { ...NOTE, word: OTHER }],
        ["another name", { ...NOTE, name: "bob" }],
        ["another path", { ...NOTE, path: "/@shop/other" }],
    ])("THE NOTE THAT LIES THERE HAS %s: it is taken, the database is not looked into, nothing is made and nothing is kept; the tab goes back", async (_what, note) => {
        const h = hands({ note });
        await enrollStep(ROUND, undefined, h.own);
        expect([h.did, h.kept]).toEqual([["note", "home"], []]);
    });

    it("THE ADDRESS NAMES ANOTHER APP THAN THE DOCK: no round. The note is not taken, nothing is made, and the tab goes where the address says", async () => {
        const h = hands({ note: NOTE, app: "shop" });
        await enrollStep(ROUND, undefined, h.own);
        expect(h.did).toEqual(["home"]);
    });

    it("THE ADDRESS NAMES NO ROUND WHOLE: the note is not taken, nothing is made, and the tab goes back", async () => {
        const h = hands({ note: NOTE });
        await enrollStep(undefined, undefined, h.own);
        expect(h.did).toEqual(["home"]);
    });

    it("THE VISITOR WAS NOT SENT TO THE VAULT'S PAGE (its frame here did not begin the visit): kept as a round that made no vault, and the tab goes back", async () => {
        const h = hands({ note: NOTE, sent: false });
        await enrollStep(ROUND, undefined, h.own);
        expect([h.did, h.kept]).toEqual([["note", "look for this round's word", "make alice this round", "keep", "home"], [{ ...ROUND, is: "cancelled", cause: "not-made" }]]);
    });
});

describe("the tab is back from the vault's page", () => {
    it("A VAULT WAS MADE: the new passkey's guest session is made first, WHAT THE PASSKEY UNLOCKED IS LEFT WITH THE VAULT (for the new account's first transaction), the outcome is kept as made, and the tab goes back; no note is taken", async () => {
        const h = hands({ note: NOTE });
        await enrollStep(ROUND, back({ unlocked: unlocked(h.did) }), h.own);
        expect([h.did, h.kept]).toEqual([["session", "left", "keep", "home"], [{ ...ROUND, is: "made" }]]);
    });

    it("A VAULT WAS MADE AND THE NODE DID NOT TAKE THE GUEST LOGIN: kept as a round that made no vault (the frame could read nothing of the new account); what the passkey unlocked is given up", async () => {
        const h = hands({ session: false });
        await enrollStep(ROUND, back({ unlocked: unlocked(h.did) }), h.own);
        expect([h.did, h.kept]).toEqual([["session", "given up", "keep", "home"], [{ ...ROUND, is: "cancelled", cause: "not-made" }]]);
    });

    it.each([
        ["the person gave it up", { error: new Cancelled() }, "not-made"],
        ["the person gave it up, whatever word the address carries beside it", { error: new Cancelled(), cause: "taken" }, "not-made"],
        ["the device's passkey cannot give the secret", { error: new Unsupported("This device made a passkey, but it can't produce the secret this network derives your keys from.") }, "no-secret"],
        ["the chain says the name is an account's", { error: new Error("alice is already an account."), cause: "taken" }, "taken"],
        ["this browser already holds the name", { error: new Error("Something went wrong. Try again."), cause: "held" }, "held"],
        ["the chain did not say", { error: new Error("The network could not be asked about alice. No passkey was made."), cause: "not-read" }, "not-read"],
        ["the making failed, with no word of why", { error: new Error("The vault was locked while it was being opened. Use the passkey again.") }, "not-made"],
        ["a word the vault's page does not say of a new name (the cause this page says by its own look is not taken from an address)", { error: new Error("Something went wrong. Try again."), cause: "kept-apart" }, "not-made"],
    ] as [string, Partial<Returned>, string][])("NO VAULT WAS MADE, because %s: kept as cancelled with that cause, no session is made, and the tab goes back", async (_what, returned, cause) => {
        const h = hands();
        await enrollStep(ROUND, back(returned), h.own);
        expect([h.did, h.kept]).toEqual([["keep", "home"], [{ ...ROUND, is: "cancelled", cause }]]);
    });

    it.each([
        ["for another round's word", back({ resume: { kind: "enroll", name: "alice", word: OTHER } })],
        ["for another name", back({ resume: { kind: "enroll", name: "bob", word: WORD } })],
        ["as a sign-in, not a round", back({ resume: { kind: "signin", name: "alice" } })],
    ])("WHAT THIS TAB ASKED FOR THERE WAS %s: it is no outcome of this round. Nothing is kept, no session is made, what the passkey unlocked is given up, and the tab goes back", async (_what, returned) => {
        const h = hands({ note: NOTE });
        await enrollStep(ROUND, { ...returned, unlocked: unlocked(h.did) }, h.own);
        expect([h.did, h.kept]).toEqual([["given up", "home"], []]);
    });

    it("AT AN ADDRESS THAT NAMES ANOTHER APP THAN THE DOCK: no round, whatever the tab came back with. Nothing is kept, and what the passkey unlocked is given up", async () => {
        const h = hands({ app: "shop" });
        await enrollStep(ROUND, back({ unlocked: unlocked(h.did) }), h.own);
        expect([h.did, h.kept]).toEqual([["given up", "home"], []]);
    });
});
