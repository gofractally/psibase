// @vitest-environment node
// AN ERASABLE SUB-SEED IS MADE UNDER A NAME THAT IS A SUB-SEED'S NAME BY THE ONE RULE (session.ts `createErasable`;
// derive.ts `nameFault`): 1 to 32 BYTES, which is what a request that names a key is read by (answer.ts `refOf`). So
// a key can be asked for under every sub-seed that is made. A name of more bytes is refused in the rule's one
// sentence, as `invalid-input` at the vault's door, before the vault is looked at and with nothing written: one of 33
// letters, and one of fewer letters that are 33 bytes.
//
// THE STORE IS THE REAL ONE over the stand-in the vault's tests share (browser.testkit.ts), the vault is alice's own,
// and the door is the real one (answer.ts), asked as the app `notes` asks it on the vault's own page.
import { bytesToHex } from "@noble/hashes/utils";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { fakeIndexedDBOver } from "./browser.testkit";
import { ERASABLE } from "./core";
import { accountNumber } from "./derive";
import { rootFrom, vaultSecretOf, vaultWrapKey } from "./passkey/account-keys";
import { openVault } from "./vault.testkit";

const CHAIN = new Uint8Array(32).fill(7);
const ALICE = `${bytesToHex(CHAIN)}:alice`;

/** Everything this browser keeps for the vault's origin, as its storage keeps it. */
let rows: Map<string, unknown>;
let session: typeof import("./session");
let answer: typeof import("./answer").answer;
beforeEach(async () => {
    vi.resetModules();
    rows = new Map();
    vi.stubGlobal("indexedDB", fakeIndexedDBOver(rows));
    vi.stubGlobal("fetch", async () => new Response(JSON.stringify(bytesToHex(CHAIN))));
    // (The vault's own page: its storage is worked on directly. place.ts.)
    const w: Record<string, unknown> = {};
    w.top = w;
    vi.stubGlobal("window", w);
    session = await import("./session");
    answer = (await import("./answer")).answer;
    // (Alice's first vault, open: its passkey was found to be the account's.)
    const root = rootFrom(CHAIN, new Uint8Array(64).fill(0x2a));
    const n = accountNumber("alice");
    await openVault(session, await import("./store"), "alice", vaultWrapKey(CHAIN, root, n), new Uint8Array(16).fill(0x2a), { derived: vaultSecretOf(CHAIN, root, n), foundOwn: true });
});
afterEach(() => vi.unstubAllGlobals());

/** How a request of the app `notes` ended: `answered`, or the code and the words it was refused with. */
const ending = (request: Record<string, unknown>): Promise<string> =>
    answer("notes", "alice", request as never).then(
        () => "answered",
        (e: { code?: unknown; message?: unknown }) => `${String(e.code)}: ${String(e.message)}`,
    );
/** The app's erasable sub-seeds, as the vault lists them. */
const listed = async () => ((await answer("notes", "alice", { op: "list-erasable" } as never)) as { names: string[] }).names;
/**
 * A sub-seed is asked for under `seed`: how that ended, and the rows of the storage it wrote (the storage copies a row
 * as it is written, so any write leaves another).
 */
const making = async (seed: unknown) => {
    const before = new Map(rows);
    const ended = await ending({ op: "create-erasable", seed });
    return { making: ended, written: [...new Set([...rows.keys(), ...before.keys()])].filter((id) => rows.get(id) !== before.get(id)) };
};
/** The same, and how a request for a key under that name ended afterwards. */
const asked = async (seed: string) => ({ ...(await making(seed)), key: await ending({ op: "extended-public", key: { seed, suite: "bip39-bip32-k1-v1", path: [1, 2] } }) });

// (The prefix is 9 bytes, `b` is one and `é` is two.)
const OF_32_LETTERS = `${ERASABLE}${"b".repeat(23)}`;
const OF_32_BYTES_IN_21_LETTERS = `${ERASABLE}${"é".repeat(11)}b`;
const OF_33_LETTERS = `${ERASABLE}${"b".repeat(24)}`;
const OF_33_BYTES_IN_21_LETTERS = `${ERASABLE}${"é".repeat(12)}`;
const GOOD = `${ERASABLE}one`;

const NAME = "invalid-input: a sub-seed's name is 1 to 32 bytes";
const MADE = { making: "answered", written: [ALICE], key: "answered" };

describe("AN ERASABLE SUB-SEED'S NAME IS HELD TO A SUB-SEED NAME'S ONE RULE, BY ITS BYTES, WHERE IT IS MADE; alice's own vault, open, asked by the app `notes`", () => {
    it("A NAME OF 32 BYTES IS MADE, in 32 letters and in 21, AND THE NAME THAT WAS GOOD STAYS GOOD: each is written into the vault's record, a key is answered under each, and the vault lists the three", async () => {
        expect({
            of32Letters: await asked(OF_32_LETTERS),
            of32BytesIn21Letters: await asked(OF_32_BYTES_IN_21_LETTERS),
            good: await asked(GOOD),
            listed: (await listed()).sort(),
        }).toEqual({
            of32Letters: MADE,
            of32BytesIn21Letters: MADE,
            good: MADE,
            listed: [OF_32_LETTERS, OF_32_BYTES_IN_21_LETTERS, GOOD].sort(),
        });
    });

    it("A NAME OF 33 BYTES IS REFUSED IN THE RULE'S ONE SENTENCE, as `invalid-input`, AND NOTHING IS WRITTEN: one of 33 letters, and one of 21 letters; no key is answered under either, and the vault lists none", async () => {
        const refused = { making: NAME, written: [], key: NAME };
        expect({
            of33Letters: await asked(OF_33_LETTERS),
            of33BytesIn21Letters: await asked(OF_33_BYTES_IN_21_LETTERS),
            listed: await listed(),
        }).toEqual({
            of33Letters: refused,
            of33BytesIn21Letters: refused,
            listed: [],
        });
    });

    it("WHAT IS NO ERASABLE SUB-SEED'S NAME AT ALL is told so in the door's own sentence, as before, and nothing is written: a name without the prefix, a number, and no name", async () => {
        const PREFIX = `invalid-input: an erasable sub-seed's name starts with ${ERASABLE}`;
        expect({
            withoutThePrefix: await making("one"),
            aNumber: await making(7),
            none: await making(undefined),
            listed: await listed(),
        }).toEqual({
            withoutThePrefix: { making: PREFIX, written: [] },
            aNumber: { making: PREFIX, written: [] },
            none: { making: PREFIX, written: [] },
            listed: [],
        });
    });

    it("THE NAME IS JUDGED BEFORE THE VAULT IS LOOKED AT: with the vault locked, a name of 33 bytes is refused in the rule's sentence, and a name that is one is told that the vault is locked", async () => {
        await session.lockVault("alice");
        expect({
            of33BytesIn21Letters: await ending({ op: "create-erasable", seed: OF_33_BYTES_IN_21_LETTERS }),
            good: await ending({ op: "create-erasable", seed: GOOD }),
        }).toEqual({
            of33BytesIn21Letters: NAME,
            good: "locked: the vault is locked",
        });
    });
});
