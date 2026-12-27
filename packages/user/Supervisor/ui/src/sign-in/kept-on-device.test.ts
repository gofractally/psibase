// WHAT IS KEPT ON THE DEVICE, where the vault's frame under the sign-in page is kept apart from the vault's own
// storage (quiet-entry.ts rule 7; gofractally/psibase#3411).
//
// The frame says THAT it keeps a key of the account. In a browser where it sees the vault's own storage, that is the
// vault's word. In one that keeps a framed page's storage apart (Safari) it speaks for itself alone, and once the
// browser ended it keeps nothing: its "no" is then every return's, the device's own everyday state, and by it no such
// device was ever told that its keys were replaced. There this page's own record speaks: an account it has with a
// key held, and not signed out of, is kept on the device (device.ts `keyKeptOnDevice`, `recordSaysHeld`, `keptKeyOf`).
//
// NOT HELD HERE: main.ts `keptKey`, which hands `keptKeyOf` its two doors, and the two lines that tell it `apart`
// (`enterApp`, `goToDestination`). No test loads that page's main module.
import { beforeEach, describe, expect, it } from "vitest";

import { type DeviceEntry, type KeptKeyDoors, type KeysNow, keptKeyOf, keyKeptOnDevice, recordSaysHeld } from "./device";
import { QUIET_KEY } from "./quiet";
import { type EntryPage, afterFailedEntry, goesOnUnlessReplaced } from "./quiet-entry";

const DEVICE_KEY = "psibase.accounts.v1";
const record = (owner: unknown, active: unknown): KeysNow => ({ owner: { seq: owner }, active: { seq: active } });
/** The account's signing key was replaced twice on another device: the key record names 0 and 2. */
const elsewhere = record(0n, 2n);
/** The key record names what this browser's record has: nothing was replaced. */
const same = record(0n, 0n);
/** This browser's record: alice's key was made here from the numbers 0 and 0; carol's was brought in from a key file. */
const alice: DeviceEntry = { name: "alice", ownerSeq: "0", activeSeq: "0", held: true };
const carol: DeviceEntry = { name: "carol", ownerSeq: "0", activeSeq: "0", held: true, source: "imported" };
const put = (...accounts: DeviceEntry[]) => window.localStorage.setItem(DEVICE_KEY, JSON.stringify({ accounts }));

type Facts = {
    /** What the vault's frame under the page says it keeps; "fails": it cannot be asked at all. */
    frame: boolean | undefined | "fails";
    /** The account's key record as the network names it now; undefined: there is none; "fails": it cannot be read. */
    now: KeysNow | undefined | "fails";
};
/** The page's two doors, played, and what was asked at them, in order. */
const doors = (facts: Facts) => {
    const did: string[] = [];
    const does: KeptKeyDoors = {
        frameKeeps: async (account) => {
            did.push(`asks the frame of ${account}`);
            if (facts.frame === "fails") throw new Error("the vault's frame did not answer");
            return facts.frame;
        },
        keysNow: async (account) => {
            did.push(`reads ${account}`);
            if (facts.now === "fails") throw new Error("Could not read the account.");
            return facts.now;
        },
    };
    return { did, does };
};
/** What `keptKeyOf` answers for `account`, and what it asked for that. `apart`: the frame does not see the vault's own storage. */
const kept = async (account: string, apart: boolean, facts: Facts) => {
    const { did, does } = doors(facts);
    return { ...(await keptKeyOf(account, apart, does)), did };
};
const asked = (account: string) => [`asks the frame of ${account}`];
const askedAndRead = (account: string) => [`asks the frame of ${account}`, `reads ${account}`];

beforeEach(() => {
    window.localStorage.clear();
    put(alice, carol);
});

describe("whether a key of the account is kept ON THE DEVICE (`keyKeptOnDevice`): the frame's answer, where the frame is kept apart, and what this page's record holds", () => {
    it("THE TRUTH TABLE: the frame's yes is a yes anywhere; where it is kept apart, a record that holds the account speaks in the place of its no or its silence", () => {
        const table: [frame: boolean | undefined, apart: boolean, held: boolean, kept: boolean | undefined][] = [
            [true, false, false, true],
            [true, false, true, true],
            [true, true, false, true],
            [true, true, true, true],
            [false, false, false, false],
            [false, true, false, false],
            [false, true, true, true],
            [undefined, false, false, undefined],
            [undefined, true, false, undefined],
            [undefined, true, true, true],
        ];
        for (const [frame, apart, held, is] of table) expect(keyKeptOnDevice(frame, apart, held), `${frame} ${apart} ${held}`).toBe(is);
    });

    it("SHARED: THE FRAME'S NO STAYS A NO, whatever this page's record holds; and a frame that does not say is not made to say", () => {
        expect(keyKeptOnDevice(false, false, true)).toBe(false);
        expect(keyKeptOnDevice(undefined, false, true)).toBe(undefined);
    });
});

describe("what this page's record holds (`recordSaysHeld`)", () => {
    it("an account it has with a key held; an entry that does not say is a held one", () => {
        expect(recordSaysHeld([alice], "alice")).toBe(true);
        expect(recordSaysHeld([{ name: "alice" }], "alice")).toBe(true);
    });

    it("NOT one marked as not held", () => {
        expect(recordSaysHeld([{ ...alice, held: false }], "alice")).toBe(false);
    });

    it("NOT ONE THE PERSON SIGNED OUT OF THE DOCK AS: its entry stays listed and still says held, and the vault has forgotten its key", () => {
        expect(recordSaysHeld([{ ...alice, signedOut: true }], "alice")).toBe(false);
    });

    it("not an account it has not, whoever else it holds", () => {
        expect(recordSaysHeld([alice], "bob")).toBe(false);
        expect(recordSaysHeld([], "alice")).toBe(false);
    });
});

describe("what is kept for an account and whether it was replaced (`keptKeyOf`), WHERE THE FRAME IS KEPT APART and keeps nothing: the browser ended", () => {
    it("THE KEYS WERE REPLACED ELSEWHERE: the record holds the account and its numbers are no longer the network's: replaced. The frame's own answer is handed on as it gave it", async () => {
        expect(await kept("alice", true, { frame: false, now: elsewhere })).toEqual({ vault: false, replaced: true, did: askedAndRead("alice") });
    });

    it("THE ORDINARY RETURN (gofractally/psibase#3208): the same device, and the numbers are the network's still: NOT replaced", async () => {
        expect(await kept("alice", true, { frame: false, now: same })).toEqual({ vault: false, replaced: false, did: askedAndRead("alice") });
    });

    it("A SIGNED-OUT ENTRY IS NO KEPT KEY: not replaced although its numbers are no longer the network's, and the network is not asked", async () => {
        put({ ...alice, signedOut: true });
        expect(await kept("alice", true, { frame: false, now: elsewhere })).toEqual({ vault: false, replaced: false, did: asked("alice") });
    });

    it("NOR IS AN ENTRY MARKED AS NOT HELD, nor an account the record has not", async () => {
        put({ ...alice, held: false });
        expect(await kept("alice", true, { frame: false, now: elsewhere })).toEqual({ vault: false, replaced: false, did: asked("alice") });
        expect(await kept("bob", true, { frame: false, now: elsewhere })).toEqual({ vault: false, replaced: false, did: asked("bob") });
    });

    it("A KEY THAT WAS BROUGHT IN is kept, and nothing is said of it: this browser's numbers do not speak for it", async () => {
        expect(await kept("carol", true, { frame: false, now: elsewhere })).toEqual({ vault: false, replaced: false, did: askedAndRead("carol") });
    });

    it("THE NETWORK DOES NOT SAY (no key record; the read fails): not replaced, and no failure", async () => {
        expect(await kept("alice", true, { frame: false, now: undefined })).toEqual({ vault: false, replaced: false, did: askedAndRead("alice") });
        expect(await kept("alice", true, { frame: false, now: "fails" })).toEqual({ vault: false, replaced: false, did: askedAndRead("alice") });
    });

    it("A FRAME THAT DOES NOT SAY, there: the record speaks in its place too", async () => {
        expect(await kept("alice", true, { frame: undefined, now: elsewhere })).toEqual({ vault: undefined, replaced: true, did: askedAndRead("alice") });
    });
});

describe("`keptKeyOf` WHERE THE FRAME SEES THE VAULT'S OWN STORAGE, and the frame's yes anywhere: as it was", () => {
    it("SHARED: THE FRAME'S NO STAYS A NO. The record holds the account and its numbers were replaced: not replaced, and the network is not even asked", async () => {
        expect(await kept("alice", false, { frame: false, now: elsewhere })).toEqual({ vault: false, replaced: false, did: asked("alice") });
    });

    it("shared, a frame that does not say: nothing is said", async () => {
        expect(await kept("alice", false, { frame: undefined, now: elsewhere })).toEqual({ vault: undefined, replaced: false, did: asked("alice") });
    });

    it("THE FRAME KEEPS A KEY: replaced where the numbers are no longer the network's, shared or apart, whatever the record says of held", async () => {
        for (const apart of [false, true]) {
            expect(await kept("alice", apart, { frame: true, now: elsewhere }), String(apart)).toEqual({ vault: true, replaced: true, did: askedAndRead("alice") });
            expect(await kept("alice", apart, { frame: true, now: same }), String(apart)).toEqual({ vault: true, replaced: false, did: askedAndRead("alice") });
        }
        put({ ...alice, held: false });
        expect(await kept("alice", false, { frame: true, now: elsewhere })).toEqual({ vault: true, replaced: true, did: askedAndRead("alice") });
    });

    it("the frame keeps a key of an account the record has not: nothing is read, nothing is said", async () => {
        expect(await kept("bob", false, { frame: true, now: elsewhere })).toEqual({ vault: true, replaced: false, did: asked("bob") });
    });

    it("A FRAME THAT CANNOT BE ASKED AT ALL: the failure is the caller's, apart or not", async () => {
        for (const apart of [false, true]) await expect(kept("alice", apart, { frame: "fails", now: elsewhere }), String(apart)).rejects.toThrow("the vault's frame did not answer");
    });
});

describe("THROUGH RULE 7, on a device that keeps the vault's storage apart and whose browser ended (an iPhone's everyday state)", () => {
    const quiet = { quiet: true, entered: true };
    const place = { app: "home", path: "/@tokens/send" };
    const noKey = new Error("No key for this account is kept in this browser (PUB_K1_5hLq4aBcDeFg…). Sign in again.");
    /** The round, played to its end: whether it goes on by rule 2, and what the caller's rule then does with the failure. */
    const round = async (now: KeysNow) => {
        const keptKey = (account: string) => keptKeyOf(account, true, doors({ frame: false, now }).does);
        const did: string[] = [];
        const page: EntryPage = {
            round: quiet,
            going: place,
            account: "alice",
            keptKey,
            tab: { removeItem: (key) => void did.push(`forgets ${key === QUIET_KEY ? "the quiet round" : key}`) },
            pathname: "/sign-in.html",
            enter: () => ({}),
            word: (_app, account) => ({ relogin: account }),
            replace: (address) => void did.push(`goes to ${address}`),
            back: () => void did.push("goes back"),
            keyAgain: async () => true,
            accounts: () => undefined,
        };
        const goesOn = await goesOnUnlessReplaced(quiet, place, true, noKey, () => keptKey("alice"));
        return { goesOn, ends: goesOn ? "at the vault's own page" : await afterFailedEntry(noKey, page), did };
    };

    it("THE KEYS WERE REPLACED ON ANOTHER DEVICE: the round does not go on, and it ends on this page's screen for that state", async () => {
        expect(await round(elsewhere)).toEqual({ goesOn: false, ends: "replaced", did: ["forgets the quiet round", "goes to /sign-in.html?app=home&path=%2F%40tokens%2Fsend&relogin=alice&why=replaced"] });
    });

    it("THE ORDINARY RETURN: the round goes on by the vault's own page, as it did", async () => {
        expect(await round(same)).toEqual({ goesOn: true, ends: "at the vault's own page", did: [] });
    });

    it("THE PERSON SIGNED OUT OF THE DOCK AS THE ACCOUNT, and its keys were replaced since: the round goes on as it did, and no screen is shown", async () => {
        put({ ...alice, signedOut: true });
        expect(await round(elsewhere)).toEqual({ goesOn: true, ends: "at the vault's own page", did: [] });
    });
});
