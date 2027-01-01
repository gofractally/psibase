// @vitest-environment node
// The dock's door to an account's published keys (publish-roots.ts): who may ask, that nothing is sent without the
// person's press, what a remove sends, and that nothing a page or a plugin asks for can carry the same action
// (consent.ts). NOTHING IS PUBLISHED FROM THIS DOOR: publications ride a transaction (publications.test.ts).
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { runInNewContext } from "node:vm";

import { sha256 } from "@noble/hashes/sha256";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";

import { signatureBudget, signedPreimage } from "../../../../CommonApi/common/packages/common-lib/src/transaction-bytes";
import { type SigningHead, readSigningHead } from "@psibase/common-lib/tapos";
import type { AppKeySaid } from "./app-keys";
import { denied } from "./consent";
import { fakeIndexedDb, fakeKeyRange } from "./idb-fake";
import { MARKS_TABLE, isOtherMark, isRemovedMark, markBytes, markKey, removedMark } from "./publications";
import { type KeyRow, ListChanged, OutcomeUnknown, type PressedRow, type RootsDoors, keyRowsAsked, keyRowsFailed, packRemove, packRemoveAccount, rootsWhose } from "./publish-roots";
import { rootsDoors } from "./publish-roots-doors";
import { setFold } from "./signed-log";
import { HOST_OWN_APP, HOST_TABLES_DB, HOST_TABLES_ROWS, HOST_TABLES_VERSION } from "./storage-keys";
import { MAX_PAGE, OpenHeldUp, indexedDbBackend } from "./tables";
import { accountNumber, actionsOf, claimsOf, methodNumber, signedOf, taposOf } from "./transaction";

const hex = (bytes: Uint8Array) => Array.from(bytes, (b) => b.toString(16).padStart(2, "0")).join("");
const bytes = (text: string) => Uint8Array.from(text.match(/../g) ?? [], (b) => parseInt(b, 16));
// (The account's key and the vault's signature, written here as hex and handed to the door under test as bytes.)
const DER = "3059301306072a8648ce3d020106082a8648ce3d030107034200" + "ab".repeat(32);
const SIGNATURE = "cd".repeat(64);
// The chain's head as a node packs it: the vector file's first (doc/consensus/vectors/signed-transaction.json; read, not copied).
const HEAD = readSigningHead(
    Uint8Array.from(
        (JSON.parse(readFileSync(resolve(import.meta.dirname, "../../../../../../doc/consensus/vectors/signed-transaction.json"), "utf8")) as { signingHead: { packed: string }[] }).signingHead[0].packed.match(/../g)!,
        (b) => parseInt(b, 16),
    ),
);

/**
 * Two hashes of checker code as an account's record answers them beside a key, all 32 bytes, in order: verify-r1's
 * and verify-k1's of the vector file's list of the three default checkers (doc/consensus/vectors/checkers.json; read,
 * not copied).
 */
const DEFAULTS = (
    JSON.parse(readFileSync(resolve(import.meta.dirname, "../../../../../../doc/consensus/vectors/checkers.json"), "utf8")) as { cases: { name: string; entries: { codeHash: string }[] }[] }
).cases.find((c) => c.name === "the default checker of each key type (verify-k1, verify-r1, verify-384) with the three hashes")!;
const [K1, P256] = DEFAULTS.entries.map((entry) => Uint8Array.from(entry.codeHash.match(/../g)!, (b) => parseInt(b, 16)));

/** The six doors that keep and read this device's marks. */
type Marks = Pick<RootsDoors, "hold" | "release" | "held" | "others" | "markFor" | "rootsMarked">;
/**
 * `checker`: what the account's record answers beside the key it signs with (not given: verify-r1's above).
 * `marks`: the marks' doors as the frame has them (publish-roots-doors.ts), in place of the ones made here.
 * `push`: the push fails with this, and the chain takes nothing. `applied`: THE CHAIN TAKES THE TRANSACTION (its row
 * is gone) AND THE PUSH THEN FAILS WITH THIS: what the sender is answered where the same bytes arrive a second time.
 * `unread`: from the first push on, the rows and the account's own row cannot be read: both reads fail with this.
 */
const made = (
    o: {
        signs?: AppKeySaid;
        push?: Error;
        applied?: Error;
        unread?: Error;
        rows?: KeyRow[] | Error;
        others?: string[];
        accountRow?: boolean;
        mine?: boolean | "untold";
        rootsMarked?: boolean;
        rootsMine?: boolean | "untold";
        head?: SigningHead;
        checker?: unknown;
        der?: unknown;
        marks?: Marks;
    } = {},
) => {
    let rows: KeyRow[] | Error = o.rows ?? [];
    let unread: Error | undefined;
    const asked: string[] = [];
    // WHAT THE DOORS THAT ONLY LOOK WERE ASKED (a mark, the list of marks, the holds, the account's own row, the key
    // it signs with), in a list of their own: `asked` is compared whole and in order by many cases, and these doors
    // are asked between its entries. A case that holds "nothing is read" compares both.
    const looked: string[] = [];
    const pushed: Uint8Array[] = [];
    const held = new Set<string>();
    const others = new Set<string>(o.others ?? []);
    let accountRow = o.accountRow ?? false;
    let now = 1_000_000;
    const doors: RootsDoors = {
        chain: "c0ffee",
        vault: async (request) => {
            asked.push(`${request.op} ${request.account}`);
            return { ok: false, code: "invalid-input" };
        },
        // (The signing is handed BYTES, and answers bytes: what it was handed is written down by its hex, and a member that is not a Uint8Array fails the case here.)
        sign: async (request) => {
            if (!(request.digest instanceof Uint8Array) || !(request.publicKey instanceof Uint8Array)) throw new Error("the signing was handed what is not bytes");
            asked.push(`sign ${hex(request.publicKey)} ${hex(request.digest)}`);
            return o.signs ?? { ok: true, value: { signature: bytes(SIGNATURE) } };
        },
        rows: async (account) => {
            asked.push(`rows ${account}`);
            if (unread) throw unread;
            if (rows instanceof Error) throw rows;
            return rows.map((row) => ({ ...row }));
        },
        activeKey: async (account) => (looked.push(`activeKey ${account}`), { checker: "checker" in o ? o.checker : P256, der: ("der" in o ? o.der : bytes(DER)) as Uint8Array }),
        head: async () => (asked.push("head"), o.head ?? HEAD),
        push: async (signed) => {
            unread = o.unread;
            if (o.push) throw o.push;
            pushed.push(signed);
            // (What the chain does with it: a `removeAppKey` takes that app's row away, a `removeAccount` the account's.)
            const sent = actionsOf(signedOf(signed).transaction)[0];
            if (sent.method === methodNumber("removeAccount")) accountRow = false;
            else if (sent.method === methodNumber("removeAppKey") && !(rows instanceof Error)) rows = rows.filter((r) => hex(packRemove(r.app)!) !== hex(sent.data));
            else throw new Error(`the door sent ${String(sent.method)}: it sends removes and nothing else`);
            if (o.applied) throw o.applied;
        },
        hold: async (account, app) => void (asked.push(`hold ${account} ${app}`), held.add(app)),
        release: async (account, app) => void (asked.push(`release ${account} ${app}`), held.delete(app), others.delete(app)),
        accountRow: async (account) => {
            looked.push(`accountRow ${account}`);
            if (unread) throw unread;
            return accountRow;
        },
        others: async (account) => (looked.push(`others ${account}`), [...others]),
        // (What the chain and the vault say now of a row: by default a marked row is not this device's.)
        rootsMarked: async (account) => (looked.push(`rootsMarked ${account}`), o.rootsMarked ?? false),
        rootsMine: async (account) => (asked.push(`rootsMine ${account}`), o.rootsMine === "untold" || o.rootsMine === undefined ? undefined : o.rootsMine),
        mine: async (account, app) => (asked.push(`mine ${account} ${app}`), o.mine === "untold" ? undefined : (o.mine ?? !others.has(app))),
        held: async (account) => (looked.push(`held ${account}`), [...held]),
        markFor: async (account, app) => (looked.push(`markFor ${account} ${app}`), held.has(app) ? "removed" : others.has(app) ? "other" : undefined),
        now: () => now,
        // (The marks' doors as the frame has them, where a test brings them: they take the place of the six made here.)
        ...o.marks,
    };
    return { doors, asked, looked, pushed, held, others, hasAccountRow: () => accountRow, later: (ms: number) => void (now += ms) };
};
/**
 * THE ROW A PRESS NAMES, WITH WHAT IT SHOWED: the row's own kind as the dock's panel was given it (0: a removed app,
 * held; 1 or 2: an app's row with a key; 3: the account's own row). `shown` left out: the press says nothing of it.
 * `other`: the row was shown as holding a key that is not this device's.
 */
const on = (app: string, shown?: number, other = false): PressedRow => ({ app, shown, other });

describe("the door: whose keys the dock's request is about (`rootsWhose`)", () => {
    const dock = { app: "home" };

    it("the dock's own channel, for the account its host runs as; the press is the boolean true and nothing else", () => {
        expect(rootsWhose("home", dock, "alice", { as: "alice", press: true })).toEqual({ ok: true, account: "alice", press: true });
        expect(rootsWhose("home", dock, "alice", { as: "alice", press: false })).toEqual({ ok: true, account: "alice", press: false });
        for (const press of [undefined, 1, "true", {}, null]) expect(rootsWhose("home", dock, "alice", { as: "alice", press })).toEqual({ ok: true, account: "alice", press: false });
    });

    it("REFUSED FROM ANY OTHER ORIGIN: an app's page at its own address, an app's page the dock shows, the sign-in pages", () => {
        for (const press of [true, false]) {
            expect(rootsWhose("chat", { app: "chat" }, "alice", { as: "alice", press })).toMatchObject({ ok: false, code: "refused" });
            expect(rootsWhose("key-roots", { app: "key-roots" }, "alice", { as: "alice", press })).toMatchObject({ ok: false, code: "refused" });
            expect(rootsWhose("supervisor", { app: "supervisor" }, "alice", { as: "alice", press })).toMatchObject({ ok: false, code: "refused" });
            expect(rootsWhose("home", { app: "chat", shell: "home" }, "alice", { as: "alice", press })).toMatchObject({ ok: false, code: "refused" });
        }
    });

    it("only for the account the dock's host runs as", () => {
        expect(rootsWhose("home", dock, "alice", { as: "bob", press: true })).toMatchObject({ ok: false, code: "another-account" });
        expect(rootsWhose("home", dock, undefined, { as: "alice", press: true })).toMatchObject({ ok: false, code: "another-account" });
        expect(rootsWhose("home", dock, "", { as: "", press: true })).toMatchObject({ ok: false, code: "another-account" });
        expect(rootsWhose("home", dock, "alice", { as: 7, press: true })).toMatchObject({ ok: false, code: "another-account" });
    });

    it("THE ROW IT NAMES, WITH WHAT THE ROW SHOWED: `remove` where it is text and `shown` where it is a number; what is no number says nothing of what was shown, and what is no text names no row", () => {
        const row = (more: object) => {
            const whose = rootsWhose("home", dock, "alice", { as: "alice", press: true, ...more });
            return whose.ok ? whose.row : "not taken";
        };
        expect([row({ remove: "chat", shown: 2 }), row({ remove: "chat", shown: 0 }), row({ remove: "", shown: 3 })]).toStrictEqual([on("chat", 2), on("chat", 0), on("", 3)]);
        for (const shown of [undefined, "0", "2", true, false, null, {}, [0]]) expect(row({ remove: "chat", shown }), JSON.stringify(shown)).toStrictEqual(on("chat"));
        for (const remove of [undefined, 7, null, true, {}]) expect(row({ remove, shown: 2 }), JSON.stringify(remove)).toBeUndefined();
    });

    it("THAT THE ROW WAS SHOWN AS HOLDING ANOTHER PASSKEY'S KEY (`other`) is the boolean true and nothing else", () => {
        const other = (said: unknown) => {
            const whose = rootsWhose("home", dock, "alice", { as: "alice", press: true, remove: "chat", shown: 2, other: said });
            return whose.ok ? whose.row?.other : "not taken";
        };
        expect(other(true)).toBe(true);
        for (const said of [undefined, false, "true", 1, {}, null]) expect(other(said), JSON.stringify(said)).toBe(false);
    });
});

describe("the account's own published keys, for the dock's panel (`key-rows`)", () => {
    const ROWS: KeyRow[] = [
        { app: "chat", kind: 2 },
        { app: "notes-x", kind: 1 },
    ];
    // (A case below listens to the console in place of it.)
    afterEach(() => vi.restoreAllMocks());
    // WHAT A PRESS FAILS WITH where this device's mark of the pressed row could not be read or changed BEFORE
    // ANYTHING WAS SENT (publish-roots.ts `unkept`), whole, for a failure of the store that is not its held-up open
    // (`STORE` below). What to do is said after it only for that one: the cases of the last describe of this file.
    const UNKEPT = "host: what this device remembers of that key could not be read or changed just now: nothing was sent.";
    /** What a door of the marks fails with in these cases: the store's own failure, in words that are not the host's. */
    const STORE = new Error("the tables of this test could not be read");
    /** `door` of `h` fails with `STORE` from here on; the function answered has it work again. */
    const failing = (h: ReturnType<typeof made>, door: "markFor" | "hold" | "release") => {
        const real = h.doors[door] as (account: string, app: string) => Promise<never>;
        let fails = true;
        h.doors[door] = (account: string, app: string): Promise<never> => (fails ? Promise.reject(STORE) : real(account, app));
        return () => void (fails = false);
    };
    /**
     * ONE PRESS on the row of `app`, which showed `shown` (and, with `other`, a key that is not this device's), and
     * what came of it: what it failed with (the rows, where it answered), whether the failure carries `STORE` itself
     * as its cause, and HOW MANY transactions were pushed and how many signatures the vault was asked for since `h`
     * was made.
     */
    const pressed = async (h: ReturnType<typeof made>, app: string, shown: number, other = false) => {
        let cause: unknown;
        const said = await keyRowsAsked("bob", on(app, shown, other), true, h.doors).catch((e: Error) => ((cause = e.cause), e.message));
        return [said, cause === STORE, h.pushed.length, h.asked.filter((a) => a.startsWith("sign")).length];
    };

    it("WITHOUT A PRESS NOTHING IS SENT, whatever row is named and whatever it is said to have shown: the rows are read and the vault is not asked; and a press that names no row is a read", async () => {
        const h = made({ rows: ROWS });
        expect(await keyRowsAsked("bob", undefined, false, h.doors)).toEqual(ROWS);
        expect(await keyRowsAsked("bob", on("chat", 2), false, h.doors)).toEqual(ROWS);
        expect(await keyRowsAsked("bob", on("chat", 2), "yes" as unknown as boolean, h.doors)).toEqual(ROWS);
        // (A row that is said to have shown what it does not, or nothing: without the press it is not looked at.)
        expect(await keyRowsAsked("bob", on("chat", 0), false, h.doors)).toEqual(ROWS);
        expect(await keyRowsAsked("bob", on("chat"), false, h.doors)).toEqual(ROWS);
        expect(await keyRowsAsked("bob", undefined, true, h.doors)).toEqual(ROWS);
        expect(h.pushed).toEqual([]);
        expect(h.asked).toEqual(["rows bob", "rows bob", "rows bob", "rows bob", "rows bob", "rows bob"]);
    });

    it("WITH THE PRESS: ONE transaction of one action, key-roots::removeAppKey(that app), sent by the account and signed over its bytes; then the rows as they are", async () => {
        const h = made({ rows: ROWS });
        // (The removed app stays listed, with no row: `kind` 0.)
        expect(await keyRowsAsked("bob", on("chat", 2), true, h.doors)).toEqual([{ app: "notes-x", kind: 1 }, { app: "chat", kind: 0 }]);
        expect(h.pushed.length).toBe(1);
        const { transaction, proofs } = signedOf(h.pushed[0]);
        const actions = actionsOf(transaction);
        expect(actions.map((a) => [a.sender, a.service, a.method, hex(a.data)])).toEqual([[accountNumber("bob"), accountNumber("key-roots"), methodNumber("removeAppKey"), hex(packRemove("chat")!)]]);
        expect(claimsOf(transaction).map((c) => [hex(c.verifier), hex(c.data)])).toEqual([[hex(P256), DER]]);
        expect(proofs.map(hex)).toEqual([SIGNATURE]);
        // ITS HEADER IS FOR THE HEAD THAT WAS READ: the head's block, 8 seconds of life from the head's time, the budget for its one signature.
        expect(taposOf(transaction)).toEqual({ expiration: HEAD.headTime + 8n, flags: 0, refBlockIndex: HEAD.refBlockIndex, claimBudget: signatureBudget(HEAD.claimGasLimit, HEAD.claimGasSetup, 1) });
        // (THE HOLD IS WRITTEN BEFORE ANYTHING IS SENT: a frame closed while the transaction is out leaves the row held.)
        // THE HEAD IS READ ONCE, after the press; and what the vault is asked to sign is the hash for the head's
        // block and this transaction's id, not the bare id.
        expect(h.asked).toEqual(["rows bob", "hold bob chat", "head", `sign ${DER} ${hex(sha256(signedPreimage(HEAD.refBlockId, sha256(transaction))))}`, "rows bob"]);
        // A vault that does not sign, and a chain that refuses: nothing stays held. THE VAULT THAT DID NOT SIGN is said
        // in these words and under this code, whatever the vault's own were.
        for (const [o, words] of [
            [{ signs: { ok: false, code: "locked", message: "locked" } as AppKeySaid }, "vault-locked: this device's vault could not sign for the account just now: nothing was sent"],
            [{ signs: { ok: false, code: "no-key", message: "no key is kept" } as AppKeySaid }, "vault-locked: this device's vault could not sign for the account just now: nothing was sent"],
            [{ push: new Error("chain: refused") }, "chain: refused"],
        ] as const) {
            const not = made({ rows: ROWS, ...o });
            const said = await keyRowsAsked("bob", on("chat", 2), true, not.doors).then(
                () => "done",
                (e: Error) => e.message,
            );
            expect(said).toBe(words);
            expect([...not.held]).toEqual([]);
            expect(not.asked.filter((a) => a.startsWith("hold") || a.startsWith("release"))).toEqual(["hold bob chat", "release bob chat"]);
        }
        // THE REMOVE HOLDS: the app is not let publish the row again from this device.
        expect([...h.held]).toEqual(["chat"]);
    });

    it("THE VAULT'S SIGNATURE IS EXACTLY 64 BYTES, READ BY WHAT IT IS: its hex as text, a byte short, a byte more, a list of numbers, an ArrayBuffer and nothing are no signature: THE VAULT'S ANSWER WAS NOT UNDERSTOOD, which is said so and not as a vault that could not sign (nothing is sent, nothing stays held); 64 bytes cut out of a larger buffer, and 64 bytes of another window, are one", async () => {
        const good = bytes(SIGNATURE);
        for (const signature of [SIGNATURE, good.subarray(1), Uint8Array.of(...good, 0), Array.from(good), good.buffer, undefined]) {
            const h = made({ rows: ROWS, signs: { ok: true, value: { signature } } });
            const said = await keyRowsAsked("bob", on("chat", 2), true, h.doors).then(
                () => "done",
                (e: Error) => e.message,
            );
            // THE FAULTS: a reader that makes bytes of the text; one that holds the bytes to no size; an answer that is not understood said as `vault-locked`.
            expect([said, h.pushed, [...h.held]], Object.prototype.toString.call(signature)).toEqual([expect.stringMatching(/^host: the vault's answer was not understood \(the signature [^)]+\): nothing was sent\. Load the page again\.$/), [], []]);
        }
        // (An array made in another realm, as an answer is that the page above this frame heard: `instanceof` says no of it.)
        const elsewhere = runInNewContext("new Uint8Array(64).fill(0xcd)") as Uint8Array;
        expect(elsewhere instanceof Uint8Array).toBe(false);
        for (const signature of [Uint8Array.of(9, ...good, 9).subarray(1, 65), elsewhere]) {
            const h = made({ rows: ROWS, signs: { ok: true, value: { signature } } });
            await keyRowsAsked("bob", on("chat", 2), true, h.doors);
            // THE FAULT: a reader that asks `instanceof`.
            expect(h.pushed.map((signed) => signedOf(signed).proofs.map(hex))).toEqual([[SIGNATURE]]);
        }
    });

    it("THE CHAIN'S LIMIT FOR PROOFS COVERS NO SIGNATURE: the vault is not asked to sign with a budget of 0, nothing is sent, nothing stays held, and the person reads that sentence", async () => {
        // (A limit of 1: no budget of it pays for the check of one signature.)
        const h = made({ rows: ROWS, head: { ...HEAD, claimGasLimit: 1n } });
        const said = await keyRowsAsked("bob", on("chat", 2), true, h.doors).then(
            () => "done",
            (e: Error) => e.message,
        );
        expect([said, h.asked, h.pushed, [...h.held]]).toEqual(["host: the chain's limit for proofs does not cover one signature: nothing was signed", ["rows bob", "hold bob chat", "head", "release bob chat"], [], []]);
    });

    it("THE CLAIM'S CHECKER IS THE ONE THE ACCOUNT'S RECORD HOLDS BESIDE ITS KEY (gofractally/psibase#3275): another of the chain's key checkers is carried as it is", async () => {
        const h = made({ rows: ROWS, checker: K1 });
        await keyRowsAsked("bob", on("chat", 2), true, h.doors);
        expect(h.pushed.map((signed) => claimsOf(signedOf(signed).transaction).map((c) => [hex(c.verifier), hex(c.data)]))).toEqual([[[hex(K1), DER]]]);
    });

    it("A RECORD THAT GIVES NO CHECKER BESIDE THE KEY: the key could not be read; the vault is not asked to sign, nothing is sent, nothing stays held", async () => {
        // (Nothing; what is not 32 bytes: the first eight of a hash, a hash one byte short, one byte more; 32 zero bytes, which
        // name no code; and AN ACCOUNT'S NAME or a hash as text: no hash is read from text.)
        for (const checker of [undefined, null, "", 7, "verify-sig", hex(P256), P256.subarray(0, 8), P256.subarray(1), Uint8Array.of(...P256, 0), new Uint8Array(32)]) {
            const h = made({ rows: ROWS, checker });
            const said = await keyRowsAsked("bob", on("chat", 2), true, h.doors).then(
                () => "done",
                (e: Error) => e.message,
            );
            expect([said, h.asked, h.pushed, [...h.held]], String(checker)).toEqual(["host: the account's key could not be read", ["rows bob", "hold bob chat", "head", "release bob chat"], [], []]);
        }
    });

    it("THE KEY THE RECORD GIVES IS BYTES: its hex as text, no bytes, a list of numbers, an ArrayBuffer and nothing are a key that could not be read; the vault is not asked to sign, nothing is sent, nothing stays held", async () => {
        for (const der of [DER, new Uint8Array(0), Array.from(bytes(DER)), bytes(DER).buffer, undefined, null]) {
            const h = made({ rows: ROWS, der });
            const said = await keyRowsAsked("bob", on("chat", 2), true, h.doors).then(
                () => "done",
                (e: Error) => e.message,
            );
            expect([said, h.asked, h.pushed, [...h.held]], Object.prototype.toString.call(der)).toEqual(["host: the account's key could not be read", ["rows bob", "hold bob chat", "head", "release bob chat"], [], []]);
        }
    });

    it("THE PRESS ON A REMOVED APP ('Publish again') lifts the hold and SENDS NOTHING; without a press nothing changes; a held app that has a row again is listed as the row", async () => {
        const h = made({ rows: ROWS });
        await keyRowsAsked("bob", on("chat", 2), true, h.doors);
        expect(await keyRowsAsked("bob", on("chat", 0), false, h.doors)).toEqual([{ app: "notes-x", kind: 1 }, { app: "chat", kind: 0 }]);
        expect([...h.held]).toEqual(["chat"]);
        expect(await keyRowsAsked("bob", on("chat", 0), true, h.doors)).toEqual([{ app: "notes-x", kind: 1 }]);
        expect([...h.held]).toEqual([]);
        expect(h.pushed.length).toBe(1);
        expect(h.asked.slice(-3)).toEqual(["rows bob", "release bob chat", "rows bob"]);
        // (Another device published it again while this one holds: what the chain has is what is listed.)
        const again = made({ rows: ROWS });
        again.held.add("chat");
        expect(await keyRowsAsked("bob", undefined, false, again.doors)).toEqual(ROWS);
    });

    it("A ROW THAT HOLDS ANOTHER PASSKEY'S KEY is listed as such; its Remove sends removeAppKey and DOES NOT HOLD: the mark goes and the app may publish this device's key", async () => {
        const h = made({ rows: ROWS, others: ["chat"] });
        expect(await keyRowsAsked("bob", undefined, false, h.doors)).toEqual([{ app: "chat", kind: 2, other: true }, { app: "notes-x", kind: 1 }]);
        expect(h.pushed).toEqual([]);
        // (The press says what the row showed: a key that is not this device's.)
        expect(await keyRowsAsked("bob", on("chat", 2, true), true, h.doors)).toEqual([{ app: "notes-x", kind: 1 }]);
        expect(h.pushed.length).toBe(1);
        expect(actionsOf(signedOf(h.pushed[0]).transaction).map((a) => [a.method, hex(a.data)])).toEqual([[methodNumber("removeAppKey"), hex(packRemove("chat")!)]]);
        expect(h.asked.filter((a) => a.startsWith("hold") || a.startsWith("release"))).toEqual(["release bob chat"]);
        expect([...h.held]).toEqual([]);
        expect([...h.others]).toEqual([]);
        // (A mark of a row that is gone lists nothing.)
        const gone = made({ rows: [{ app: "notes-x", kind: 1 }], others: ["chat"] });
        expect(await keyRowsAsked("bob", undefined, false, gone.doors)).toEqual([{ app: "notes-x", kind: 1 }]);
    });

    it("A PRESS ON A ROW WHOSE MARK CANNOT BE READ FAILS IN THE HOST'S ONE SENTENCE, the store's failure its cause: nothing is written (no hold), the vault is not asked and nothing is sent, so a row that holds another passkey's key is not removed as this device's own and held; read again, its Remove does not hold", async () => {
        const h = made({ rows: ROWS, others: ["chat"] });
        // The door that reads a named app's mark fails (a store that cannot be read just now), then does not.
        const mend = failing(h, "markFor");
        // (What is written, and the signature, IN THE ORDER THEY ARE ASKED: the mark goes only after the Remove was signed and sent.)
        const marks = () => h.asked.filter((a) => a.startsWith("hold") || a.startsWith("release") || a.startsWith("sign")).map((a) => a.split(" ")[0]);
        const failed = [await pressed(h, "chat", 2, true), marks(), [...h.held], [...h.others]];
        mend();
        const read = [await pressed(h, "chat", 2, true), marks(), [...h.held], [...h.others]];
        expect([failed, read]).toEqual([
            [[UNKEPT, true, 0, 0], [], [], ["chat"]],
            [[[{ app: "notes-x", kind: 1 }], false, 1, 1], ["sign", "release"], [], []],
        ]);
    });

    it("THE PRESS ON A REMOVED APP ('Publish again') WHOSE MARK CANNOT BE READ FAILS IN THAT SENTENCE: the hold is not lifted and nothing is sent; read again, the same press lifts it", async () => {
        // The person removed the app's key and it is held: no row of it on the chain, and the mark on this device.
        const h = made({ rows: [{ app: "notes-x", kind: 1 }] });
        h.held.add("chat");
        const mend = failing(h, "markFor");
        const lifted = () => h.asked.filter((a) => a.startsWith("release"));
        const failed = [await pressed(h, "chat", 0), lifted(), [...h.held]];
        mend();
        const read = [await pressed(h, "chat", 0), lifted(), [...h.held]];
        expect([failed, read]).toEqual([
            [[UNKEPT, true, 0, 0], [], ["chat"]],
            [[[{ app: "notes-x", kind: 1 }], false, 0, 0], ["release bob chat"], []],
        ]);
    });

    it("THE HOLD THAT CANNOT BE WRITTEN FAILS THE REMOVE OF THIS DEVICE'S OWN KEY IN THAT SENTENCE, BEFORE ANYTHING IS SENT: the vault is not asked to sign, nothing is pushed, nothing is held and the row is there", async () => {
        const h = made({ rows: ROWS });
        failing(h, "hold");
        expect([await pressed(h, "chat", 2), [...h.held], await keyRowsAsked("bob", undefined, false, h.doors)]).toEqual([[UNKEPT, true, 0, 0], [], ROWS]);
    });

    it.each([
        ["the vault did not sign", { signs: { ok: false, code: "locked", message: "locked" } as AppKeySaid }, "vault-locked: this device's vault could not sign for the account just now: nothing was sent"],
        ["the chain refused", { push: new Error("chain: refused") }, "chain: refused"],
    ])("A REMOVE WHOSE SEND FAILED WITH NOTHING LEFT FOR THE NODE (%s), AND THE TAKING BACK OF ITS HOLD FAILS TOO: the dock is told what the send failed with UNDER A CODE OF ITS OWN (`hold-stands`), the store's failure goes to the console, and the hold stands with the row still there", async (_why, world, words) => {
        const debug = vi.spyOn(console, "debug").mockImplementation(() => undefined);
        const h = made({ rows: ROWS, ...world });
        failing(h, "release");
        const failed: unknown = await keyRowsAsked("bob", on("chat", 2), true, h.doors).catch((e: unknown) => e);
        // (THE CODE, AND THE STATE LEFT: the vault was asked to sign once, no transaction was taken by the chain, this device holds the app, and its row is listed as any published row.)
        expect([keyRowsFailed(failed), debug.mock.calls.map((call) => call[1] === STORE), h.asked.filter((a) => a.startsWith("sign")).length, h.pushed.length, [...h.held], await keyRowsAsked("bob", undefined, false, h.doors)]).toEqual([{ code: "hold-stands", message: words }, [true], 1, 0, ["chat"], ROWS]);
    });

    it("THE HOLD THAT CANNOT BE LIFTED FAILS THE PRESS ON A REMOVED APP ('Publish again') IN THAT SENTENCE: nothing is sent and the app stays listed as removed; once the store answers, the same press lifts it", async () => {
        const h = made({ rows: [{ app: "notes-x", kind: 1 }] });
        h.held.add("chat");
        const mend = failing(h, "release");
        const failed = [await pressed(h, "chat", 0), await keyRowsAsked("bob", undefined, false, h.doors)];
        mend();
        expect([failed, await pressed(h, "chat", 0)]).toEqual([
            [[UNKEPT, true, 0, 0], [{ app: "notes-x", kind: 1 }, { app: "chat", kind: 0 }]],
            [[{ app: "notes-x", kind: 1 }], false, 0, 0],
        ]);
    });

    it("A STALE MARK OF THE ACCOUNT'S OWN ROW THAT CANNOT BE TAKEN AWAY FAILS THE PRESS IN THAT SENTENCE: nothing is sent, the row is there and stays listed", async () => {
        // (Stale: the row holds this device's key, so the press removes nothing and takes the mark away.)
        const h = made({ rows: ROWS, accountRow: true, others: [""], mine: true });
        failing(h, "release");
        expect([await pressed(h, "", 3), h.hasAccountRow(), await keyRowsAsked("bob", undefined, false, h.doors)]).toEqual([[UNKEPT, true, 0, 0], true, [{ app: "", kind: 3, other: true }, ...ROWS]]);
    });

    it.each([
        ["an app's row", "chat", 2, { others: ["chat"] }, [{ app: "notes-x", kind: 1 }]],
        ["the account's own row", "", 3, { accountRow: true, others: [""] }, ROWS],
    ])("THE REMOVE OF ANOTHER PASSKEY'S KEY (%s) WAS SENT AND APPLIED, AND THE MARK CANNOT BE TAKEN AWAY: the press does not fail, the rows answered are those read after it (the row is gone), and the store's failure goes to the console", async (_which, app, shown, world, rows) => {
        const debug = vi.spyOn(console, "debug").mockImplementation(() => undefined);
        const h = made({ rows: ROWS, ...world });
        failing(h, "release");
        // (One transaction and one signature: the Remove's. The mark stays on the device.)
        expect([await pressed(h, app, shown, true), [...h.others]]).toEqual([[rows, false, 1, 1], [app]]);
        expect(debug.mock.calls.map((call) => call[1] === STORE)).toEqual([true]);
    });

    it("WHAT THE DOCK IS TOLD OF A PRESS THAT FAILED (`keyRowsFailed`): the failure's sentence, whole; the store's failure it carries goes to the console and is no part of what is told; a failure that carries none writes nothing there", async () => {
        const debug = vi.spyOn(console, "debug").mockImplementation(() => undefined);
        const h = made({ rows: ROWS });
        failing(h, "hold");
        const failure: unknown = await keyRowsAsked("bob", on("chat", 2), true, h.doors).catch((e: unknown) => e);
        const told = [keyRowsFailed(failure), keyRowsFailed(new Error("chain: refused")), keyRowsFailed("words that are no Error")].map((said) => said.message);
        expect([told, debug.mock.calls.map((call) => call[1] === STORE)]).toEqual([[UNKEPT, "chain: refused", "words that are no Error"], [true]]);
    });

    it("what the dock is told of a press that failed is cut at 200 characters", () => {
        expect(keyRowsFailed(new Error("x".repeat(250))).message).toBe("x".repeat(200));
    });

    it("THE CODE THE DOCK IS TOLD A FAILED PRESS UNDER (`keyRowsFailed`): `changed` for the refusal because the list changed, whose one sentence has no kind word before it; `unavailable` for every other failure, also one whose words are that sentence", () => {
        expect([keyRowsFailed(new ListChanged()), keyRowsFailed(new Error("The list changed; look again.")), keyRowsFailed(new Error("chain: refused")), keyRowsFailed("words that are no Error")]).toEqual([
            { code: "changed", message: "The list changed; look again." },
            { code: "unavailable", message: "The list changed; look again." },
            { code: "unavailable", message: "chain: refused" },
            { code: "unavailable", message: "words that are no Error" },
        ]);
    });

    it("THE PRESS ON THE ACCOUNT'S OWN ROW WHILE THE LIST OF MARKS CANNOT BE READ removes nothing, sends nothing and does not fail, and the account's own row is not among the rows answered; read again, the row is listed and its Remove is sent", async () => {
        const h = made({ rows: ROWS, accountRow: true, others: [""] });
        // The door that lists the marks fails (a store that cannot be read just now), then does not.
        const { others } = h.doors;
        let unread = true;
        h.doors.others = (...whose) => (unread ? Promise.reject(new Error("the tables of this test could not be read")) : others(...whose));
        const done = () => h.asked.filter((a) => a.startsWith("mine") || a.startsWith("sign") || a.startsWith("release")).map((a) => a.split(" ")[0]);
        const pressed = [await keyRowsAsked("bob", on("", 3), true, h.doors).then((rows) => rows, (e: Error) => e.message), done(), h.pushed.length, h.hasAccountRow(), [...h.others]];
        unread = false;
        const read = [await keyRowsAsked("bob", undefined, false, h.doors), await keyRowsAsked("bob", on("", 3), true, h.doors), done(), h.pushed.length, h.hasAccountRow(), [...h.others]];
        expect([pressed, read]).toEqual([
            [ROWS, [], 0, true, [""]],
            [[{ app: "", kind: 3, other: true }, ...ROWS], ROWS, ["mine", "sign", "release"], 1, false, []],
        ]);
    });

    it("THE ACCOUNT'S OLDER KEY ROOTS OF ANOTHER PASSKEY are listed (no app's name, kind 4), and only where the host marked them AND the chain and the vault say so now; a press on that row sends nothing", async () => {
        const ROOTS = { app: "", kind: 4, other: true };
        const wrong = made({ rows: ROWS, rootsMarked: true, rootsMine: false });
        expect(await keyRowsAsked("bob", undefined, false, wrong.doors)).toEqual([ROOTS, ...ROWS]);
        // Beside the account's own wrong row, after it: two rows with no app's name, told apart by their kind.
        const both = made({ rows: ROWS, accountRow: true, others: [""], rootsMarked: true, rootsMine: false });
        expect(await keyRowsAsked("bob", undefined, false, both.doors)).toEqual([{ app: "", kind: 3, other: true }, ROOTS, ...ROWS]);
        // A STALE MARK (this device's pair is there now), or what cannot be told: not listed. No mark: the chain and the vault are not asked.
        for (const rootsMine of [true, "untold"] as const) expect(await keyRowsAsked("bob", undefined, false, made({ rows: ROWS, rootsMarked: true, rootsMine }).doors)).toEqual(ROWS);
        const unmarked = made({ rows: ROWS, rootsMine: false });
        expect(await keyRowsAsked("bob", undefined, false, unmarked.doors)).toEqual(ROWS);
        expect(unmarked.asked.filter((a) => a.startsWith("rootsMine"))).toEqual([]);
        // The roots have no removal: the press on the empty name is the ACCOUNT's row's, whatever kind it says it showed; that row is not listed here, so nothing is sent.
        expect(await keyRowsAsked("bob", on("", 4), true, wrong.doors)).toEqual([ROOTS, ...ROWS]);
        expect(wrong.pushed).toEqual([]);
    });

    it("THE DOCK'S LOOK AT ITS START (`marked`): with no mark on this device NOTHING IS ASKED (no rows read, no vault, no chain) and no rows are said; with a mark the rows are read as ever; a removal is never one", async () => {
        const none = made({ rows: ROWS });
        expect(await keyRowsAsked("bob", undefined, false, none.doors, true)).toEqual([]);
        expect(none.asked).toEqual([]);
        // The same request without `marked` (the panel's) reads them.
        expect(await keyRowsAsked("bob", undefined, false, none.doors)).toEqual(ROWS);
        expect(none.asked).toEqual(["rows bob"]);
        // A mark of an app's row, of the account's row, or of the older roots: read.
        for (const o of [{ others: ["chat"] }, { others: [""], accountRow: true }, { rootsMarked: true, rootsMine: false as const }]) {
            const h = made({ rows: ROWS, ...o });
            expect((await keyRowsAsked("bob", undefined, false, h.doors, true)).some((row) => row.other)).toBe(true);
            expect(h.asked).toContain("rows bob");
        }
        // (The person's press on a row is done whatever else the request says.)
        const pressed = made({ rows: ROWS });
        expect(await keyRowsAsked("bob", on("chat", 2), true, pressed.doors, true)).toEqual([{ app: "notes-x", kind: 1 }, { app: "chat", kind: 0 }]);
        expect(pressed.pushed.length).toBe(1);
    });

    it("THE ACCOUNT'S OWN ROW is listed only where it holds another passkey's key; its Remove is ONE removeAccount, with no hold", async () => {
        // This device's key (no mark), or no row: not listed, and a press on it sends nothing.
        for (const o of [{ accountRow: true }, { accountRow: false, others: [""] }, {}]) {
            const h = made({ rows: ROWS, ...o });
            expect(await keyRowsAsked("bob", on("", 3), true, h.doors)).toEqual(ROWS);
            expect(h.pushed).toEqual([]);
        }
        const h = made({ rows: ROWS, accountRow: true, others: [""] });
        expect(await keyRowsAsked("bob", undefined, false, h.doors)).toEqual([{ app: "", kind: 3, other: true }, ...ROWS]);
        // Without a press nothing is sent.
        expect(await keyRowsAsked("bob", on("", 3), false, h.doors)).toEqual([{ app: "", kind: 3, other: true }, ...ROWS]);
        expect(h.pushed).toEqual([]);
        expect(await keyRowsAsked("bob", on("", 3), true, h.doors)).toEqual(ROWS);
        expect(h.pushed.length).toBe(1);
        const { transaction, proofs } = signedOf(h.pushed[0]);
        expect(actionsOf(transaction).map((a) => [a.sender, a.service, a.method, hex(a.data)])).toEqual([[accountNumber("bob"), accountNumber("key-roots"), methodNumber("removeAccount"), "00"]]);
        expect(hex(packRemoveAccount())).toBe("00");
        expect(proofs.map(hex)).toEqual([SIGNATURE]);
        expect(h.hasAccountRow()).toBe(false);
        expect(h.asked.filter((a) => a.startsWith("hold") || a.startsWith("release"))).toEqual(["release bob "]);
        expect([...h.held]).toEqual([]);
        // A STALE MARK on the account's row: the row holds this device's key. NOTHING IS REMOVED, and the mark goes.
        const stale = made({ rows: ROWS, accountRow: true, others: [""], mine: true });
        expect(await keyRowsAsked("bob", on("", 3), true, stale.doors)).toEqual(ROWS);
        expect(stale.pushed).toEqual([]);
        expect(stale.hasAccountRow()).toBe(true);
        expect([...stale.others]).toEqual([]);
        // Where it cannot be told whose key the row holds: nothing is removed, and the person is told.
        const untold = made({ rows: ROWS, accountRow: true, others: [""], mine: "untold" });
        await expect(keyRowsAsked("bob", on("", 3), true, untold.doors)).rejects.toThrow(/could not be told/);
        expect(untold.pushed).toEqual([]);
        expect(untold.hasAccountRow()).toBe(true);
        // A vault that does not sign: nothing is sent and the mark stays.
        const locked = made({ rows: ROWS, accountRow: true, others: [""], signs: { ok: false, code: "locked", message: "locked" } as AppKeySaid });
        await expect(keyRowsAsked("bob", on("", 3), true, locked.doors)).rejects.toThrow(/^vault-locked: /);
        expect(locked.pushed).toEqual([]);
        expect([...locked.others]).toEqual([""]);
    });

    it("what is not an app is refused, and what is not an account", async () => {
        const h = made({ rows: ROWS });
        await expect(keyRowsAsked("bob", on("Not An App", 2), true, h.doors)).rejects.toThrow(/^host: not an app$/);
        await expect(keyRowsAsked("", undefined, false, h.doors)).rejects.toThrow(/^host: not an account$/);
        expect(h.pushed).toEqual([]);
    });

    it("a vault that does not sign, a chain that refuses, rows that cannot be read: it throws and nothing is forgotten", async () => {
        const locked = made({ rows: ROWS, signs: { ok: false, code: "locked", message: "x" } as AppKeySaid });
        await expect(keyRowsAsked("bob", on("chat", 2), true, locked.doors)).rejects.toThrow(/^vault-locked: /);
        expect(locked.pushed).toEqual([]);
        expect([...locked.held]).toEqual([]);
        const refused = made({ rows: ROWS, push: new Error("chain: no fuel") });
        await expect(keyRowsAsked("bob", on("chat", 2), true, refused.doors)).rejects.toThrow("no fuel");
        await expect(keyRowsAsked("bob", undefined, false, made({ rows: new Error("host: the node") }).doors)).rejects.toThrow("the node");
    });

    it("the door is the dock's own channel and no other, as for the roots; and no page or plugin can have removeAppKey signed", () => {
        const dock = { app: "home" };
        expect(rootsWhose("home", dock, "bob", { as: "bob", press: true })).toEqual({ ok: true, account: "bob", press: true });
        expect(rootsWhose("chat", { app: "chat" }, "bob", { as: "bob", press: true }).ok).toBe(false);
        expect(rootsWhose("home", { app: "chat", shell: "home" }, "bob", { as: "bob", press: true }).ok).toBe(false);
        expect(rootsWhose("home", dock, "bob", { as: "alice", press: true }).ok).toBe(false);
        expect(denied(accountNumber("key-roots")!)).toBe(true);
        // The frame answers `key-rows` with that same test and calls the reader nowhere else.
        const frame = readFileSync(new URL("./frame.ts", import.meta.url), "utf8");
        expect(frame.match(/legacy\.keyRows\(/g)?.length).toBe(1);
        expect(frame).toMatch(/request\.action === "key-rows"[\s\S]{0,400}rootsWhose\(app, page\.channel/);
    });
});

// THE LIST A PANEL SHOWS CAN BE OLDER THAN THE CHAIN (another device published the row again, or removed it), and the
// same button would then do the other thing. So a press says what its row showed (`shown`: the row's own kind), and
// it is done only while the app's row is in that state. In every other state the press fails in one sentence that the
// dock is told under a code of its own, and NOTHING IS SENT, NOTHING IS SIGNED AND NO HOLD IS WRITTEN.
describe("a press on an app's row is done only while the row is as the press says it showed (`shown`)", () => {
    const ROWS: KeyRow[] = [
        { app: "chat", kind: 2 },
        { app: "notes-x", kind: 1 },
    ];
    /** The chain has no row of `chat`. */
    const GONE: KeyRow[] = [{ app: "notes-x", kind: 1 }];
    // (A case below listens to the console in place of it.)
    afterEach(() => vi.restoreAllMocks());
    /** WHAT THE DOCK IS TOLD of a press refused because the list changed, whole: the code, and the one sentence with no kind word before it. */
    const CHANGED = { code: "changed", message: "The list changed; look again." };
    /** ONE PRESS, and what came of it: the rows it answered, or what the dock is told of its failure (`keyRowsFailed`). */
    const press = (h: ReturnType<typeof made>, row: PressedRow) =>
        keyRowsAsked("bob", row, true, h.doors).then(
            (rows): unknown => rows,
            (e: unknown): unknown => keyRowsFailed(e),
        );
    /** What `made` wrote down of the doors: each read of the rows, a hold written or lifted, what the vault was asked, the head read (a signature as the one word). */
    const asked = (h: ReturnType<typeof made>) => h.asked.map((a) => (a.startsWith("sign") ? "sign" : a));
    /** The actions of the transactions that were pushed. */
    const sent = (h: ReturnType<typeof made>) => h.pushed.map((signed) => actionsOf(signedOf(signed).transaction).map((a) => [a.method, hex(a.data)]));

    const CAME_BACK: [string, { holds?: true; others?: string[] }, KeyRow[]][] = [
        ["this device holds", { holds: true }, [{ app: "chat", kind: 2 }]],
        ["this device marked the row as another passkey's", { others: ["chat"] }, [{ app: "chat", kind: 2, other: true }]],
        ["this device has no mark", {}, [{ app: "chat", kind: 2 }]],
    ];
    it.each(CAME_BACK)("SHOWN AS REMOVED (0: 'Publish again'), AND THE CHAIN HAS A ROW AGAIN (%s): REFUSED. No hold is written and none is lifted, the vault is not asked, nothing is sent; the rows read afterwards have the row", async (_which, world, listed) => {
        const h = made({ rows: ROWS, others: world.others });
        if (world.holds) h.held.add("chat");
        const marks = [[...h.held], [...h.others]];
        expect([await press(h, on("chat", 0)), asked(h), h.pushed.length, [[...h.held], [...h.others]]]).toEqual([CHANGED, ["rows bob"], 0, marks]);
        expect((await keyRowsAsked("bob", undefined, false, h.doors)).filter((row) => row.app === "chat")).toEqual(listed);
    });

    it("SHOWN WITH A KEY ('Remove'), AND THERE IS NO ROW AND THIS DEVICE HOLDS: REFUSED. The hold stands and nothing is sent; the rows read afterwards list the app as removed", async () => {
        const h = made({ rows: GONE });
        h.held.add("chat");
        expect([await press(h, on("chat", 2)), asked(h), h.pushed.length, [...h.held]]).toEqual([CHANGED, ["rows bob"], 0, ["chat"]]);
        expect(await keyRowsAsked("bob", undefined, false, h.doors)).toEqual([...GONE, { app: "chat", kind: 0 }]);
    });

    it("SHOWN WITH A KEY ('Remove'), AND THERE IS NO ROW AND NO HOLD (another device removed it): REFUSED. Nothing changes and nothing is sent", async () => {
        const h = made({ rows: GONE });
        expect([await press(h, on("chat", 2)), asked(h), h.pushed.length, [...h.held]]).toEqual([CHANGED, ["rows bob"], 0, []]);
        expect(await keyRowsAsked("bob", undefined, false, h.doors)).toEqual(GONE);
    });

    it.each([
        ["no mark", [] as string[]],
        ["a mark that the row held another passkey's key", ["chat"]],
    ])("SHOWN AS REMOVED (0), AND THERE IS NO ROW AND NO HOLD (%s): REFUSED. No mark is taken away and nothing is sent", async (_which, others) => {
        const h = made({ rows: GONE, others });
        expect([await press(h, on("chat", 0)), asked(h), h.pushed.length, [...h.others]]).toEqual([CHANGED, ["rows bob"], 0, others]);
    });

    it("SHOWN AS REMOVED (0), AND STILL NO ROW AND THE HOLD: the hold is lifted and nothing is sent", async () => {
        const h = made({ rows: GONE });
        h.held.add("chat");
        expect([await press(h, on("chat", 0)), asked(h), h.pushed.length, [...h.held]]).toEqual([GONE, ["rows bob", "release bob chat", "rows bob"], 0, []]);
    });

    it.each([
        ["this device's own key: the Remove holds", [] as string[], ["rows bob", "hold bob chat", "head", "sign", "rows bob"], ["chat"], [...GONE, { app: "chat", kind: 0 }]],
        ["another passkey's key, shown as such: the Remove does not hold, and the mark goes", ["chat"], ["rows bob", "mine bob chat", "head", "sign", "release bob chat", "rows bob"], [] as string[], GONE],
    ])("SHOWN WITH A KEY, AND THE CHAIN HAS A ROW FOR THE APP (%s): ONE removeAppKey, whichever kind of key the row showed", async (_which, others, doors, held, rows) => {
        // (The chain's row is of kind 2: a row that showed kind 1 showed a key all the same.)
        for (const shown of [1, 2]) {
            const h = made({ rows: ROWS, others });
            expect([await press(h, on("chat", shown, others.length > 0)), asked(h), sent(h), [...h.held], [...h.others]], String(shown)).toEqual([rows, doors, [[[methodNumber("removeAppKey"), hex(packRemove("chat")!)]]], held, []]);
        }
    });

    /** WHOSE KEY THE ROW HOLDS COULD NOT BE TOLD at the press, on a row shown as another passkey's: what the dock is told, whole. */
    const UNTOLD = { code: "unavailable", message: "host: whether that key is this device's could not be told just now: nothing was removed" };
    it("SHOWN AS ANOTHER PASSKEY'S KEY, AND NO MARK SAYS SO BY NOW (the list shows an ordinary row): REFUSED. Whose key it is is not asked, nothing is written and nothing is sent", async () => {
        const h = made({ rows: ROWS });
        expect([await press(h, on("chat", 2, true)), asked(h), h.pushed.length, [...h.held]]).toEqual([CHANGED, ["rows bob"], 0, []]);
    });

    it("SHOWN AS ANOTHER PASSKEY'S KEY, AND THE ROW HOLDS THIS DEVICE'S KEY (the mark is stale): THE MARK IS TAKEN AWAY and the press is REFUSED; nothing is signed or sent and no hold is written", async () => {
        const h = made({ rows: ROWS, others: ["chat"], mine: true });
        expect([await press(h, on("chat", 2, true)), asked(h), h.pushed.length, [...h.held], [...h.others]]).toEqual([CHANGED, ["rows bob", "mine bob chat", "release bob chat"], 0, [], []]);
    });

    it("AFTER THAT PRESS THE SECOND LOOK SHOWS THE ROW AS THIS DEVICE'S: the list read before the press says another passkey's key, the list read after it an ordinary row", async () => {
        const h = made({ rows: ROWS, others: ["chat"], mine: true });
        const first = await keyRowsAsked("bob", undefined, false, h.doors);
        await press(h, on("chat", 2, true));
        // LOOKING AGAIN SHOWS SOMETHING ELSE, which is what the sentence of the refusal says.
        expect([first, await keyRowsAsked("bob", undefined, false, h.doors)]).toEqual([[{ app: "chat", kind: 2, other: true }, { app: "notes-x", kind: 1 }], ROWS]);
    });

    it("SHOWN AS ANOTHER PASSKEY'S KEY, AND WHOSE KEY IT IS CANNOT BE TOLD at the press: the press fails in the one sentence for that; nothing is removed, nothing is held and the mark stays", async () => {
        const h = made({ rows: ROWS, others: ["chat"], mine: "untold" });
        expect([await press(h, on("chat", 2, true)), asked(h), h.pushed.length, [...h.held], [...h.others]]).toEqual([UNTOLD, ["rows bob", "mine bob chat"], 0, [], ["chat"]]);
        // (The account's own row fails in the same sentence where it cannot be told.)
        expect(await press(made({ rows: ROWS, accountRow: true, others: [""], mine: "untold" }), on("", 3, true))).toEqual(UNTOLD);
    });

    it("THE STALE MARK THAT CANNOT BE TAKEN AWAY fails that press in the host's sentence for a mark that could not be changed: nothing is sent, and the mark and the row are as they were", async () => {
        // (What the press failed with goes to the console: not into this run's output.)
        vi.spyOn(console, "debug").mockImplementation(() => undefined);
        const h = made({ rows: ROWS, others: ["chat"], mine: true });
        h.doors.release = () => Promise.reject(new Error("the tables of this test could not be read"));
        const said = (await press(h, on("chat", 2, true))) as { code: string; message: string };
        expect([said.code, said.message.startsWith("host: what this device remembers of that key could not be read or changed just now: nothing was sent."), h.pushed.length, [...h.others]]).toEqual(["unavailable", true, 0, ["chat"]]);
    });

    it("SHOWN AS THIS DEVICE'S OWN, AND THE ROW HOLDS ANOTHER PASSKEY'S KEY, WHICH THE LIST NOW SHOWS: REFUSED. Nothing is written, signed or sent; the rows read afterwards list it as another passkey's", async () => {
        const h = made({ rows: ROWS, others: ["chat"] });
        expect([await press(h, on("chat", 2)), asked(h), h.pushed.length, [...h.held], [...h.others]]).toEqual([CHANGED, ["rows bob", "mine bob chat"], 0, [], ["chat"]]);
        expect(await keyRowsAsked("bob", undefined, false, h.doors)).toEqual([{ app: "chat", kind: 2, other: true }, { app: "notes-x", kind: 1 }]);
    });

    it("SHOWN AS THIS DEVICE'S OWN, AND THE ROW HOLDS ANOTHER PASSKEY'S KEY THAT THE LIST DOES NOT SHOW (its mark is past the lists' one page): looking again would show the same, so the Remove goes on as a wrong key's: one removeAppKey, not held, and the mark goes", async () => {
        const h = made({ rows: ROWS, others: ["chat"] });
        // (The app's own mark says "other"; the page of marks the lists are made of does not have it.)
        h.doors.others = async () => [];
        expect([await press(h, on("chat", 2)), sent(h), [...h.held], [...h.others]]).toEqual([GONE, [[[methodNumber("removeAppKey"), hex(packRemove("chat")!)]]], [], []]);
    });

    it.each([
        ["the row holds this device's key", true as const],
        ["whose key it is cannot be told", "untold" as const],
    ])("SHOWN AS THIS DEVICE'S OWN, THE MARK SAYS ANOTHER PASSKEY'S, AND %s: the mark alone does not make the row a wrong key's (the chain and the vault do not say it holds another passkey's key), so the Remove removes and holds, as the row showed", async (_which, mine) => {
        const h = made({ rows: ROWS, others: ["chat"], mine });
        expect([await press(h, on("chat", 2)), h.pushed.length, [...h.held]]).toEqual([[...GONE, { app: "chat", kind: 0 }], 1, ["chat"]]);
    });

    const NOTHING_SHOWN: [string, string, { rows: KeyRow[]; accountRow?: boolean; others?: string[] }, boolean][] = [
        ["an app's row that is there", "chat", { rows: ROWS }, false],
        ["a removed app that this device holds", "chat", { rows: GONE }, true],
        ["the account's own row, which holds another passkey's key", "", { rows: ROWS, accountRow: true, others: [""] }, false],
    ];
    /** WHAT THE DOCK IS TOLD of a press that says nothing of what its row showed, whole: a plain failure's code, and the sentence of its own. */
    const UNSAID = { code: "unavailable", message: "host: nothing was done, because this page did not say what the list showed when the button was pressed. Load this page again." };
    it.each(NOTHING_SHOWN)("A PRESS THAT SAYS NOTHING OF WHAT ITS ROW SHOWED (%s): it fails IN A SENTENCE OF ITS OWN, under the code of any other failure and not as a list that changed, before anything is read (no door is asked: not the rows, not a mark, not the account's own row); nothing is written, the vault is not asked and nothing is sent", async (_which, app, world, holds) => {
        const h = made(world);
        if (holds) h.held.add("chat");
        const before = [[...h.held], [...h.others], h.hasAccountRow()];
        // (`asked` and `looked`: every door of the double writes into one of the two, but `push`, which has `pushed`,
        // and the clock, which reads nothing that is kept.)
        expect([await press(h, on(app)), asked(h), h.looked, h.pushed.length, [[...h.held], [...h.others], h.hasAccountRow()]]).toEqual([UNSAID, [], [], 0, before]);
    });

    it("THAT SENTENCE PASSES THE DOCK'S PANEL WHOLE: the panel puts its few words before a failure (13 characters, 'Not removed: ' or 'Not changed: ') and cuts the line at 200, so the sentence the frame throws is 187 characters at most", async () => {
        const said = (await press(made({ rows: ROWS }), on("chat"))) as { message: string };
        expect(said.message.length).toBeLessThanOrEqual(200 - "Not removed: ".length);
    });

    it("THE ACCOUNT'S OWN ROW IS NOT COMPARED: its press is its one Remove (removeAccount), whatever number the press says the row showed", async () => {
        for (const shown of [3, 0, 4]) {
            const h = made({ rows: ROWS, accountRow: true, others: [""] });
            expect([await press(h, on("", shown)), sent(h), h.hasAccountRow()], String(shown)).toEqual([ROWS, [[[methodNumber("removeAccount"), "00"]]], false]);
        }
    });
});

// THE REMOVE OF THIS DEVICE'S OWN KEY WRITES ITS HOLD BEFORE IT SENDS. That hold is taken back only where the row is
// known to be as it was (nothing left for the node; or the node refused, and the row read after the refusal is still
// there), and only where the press wrote it; a Remove whose outcome is not known leaves it, and the dock
// is told so under a code of its own. (What the doors' `push` takes for "not known": publish-roots-doors.test.ts.)
describe("the hold of a Remove: when it is taken back, and what the dock is told where the outcome is not known", () => {
    const ROWS: KeyRow[] = [
        { app: "chat", kind: 2 },
        { app: "notes-x", kind: 1 },
    ];
    /** A push that left for the node, with nothing answered that says it applied or will not: as the doors' `push` throws it. */
    const unknown = () => new OutcomeUnknown("chain: the node answered 502");
    /** WHAT THE DOCK IS TOLD of it: the code, and the door's own words (the dock's panel shows none of them). */
    const NOT_KNOWN = { code: "not-known", message: "chain: the node answered 502" };
    /** ONE PRESS, and what came of it: the rows it answered, or what the dock is told of its failure (`keyRowsFailed`). */
    const press = (h: ReturnType<typeof made>, row: PressedRow) =>
        keyRowsAsked("bob", row, true, h.doors).then(
            (rows): unknown => rows,
            (e: unknown): unknown => keyRowsFailed(e),
        );
    /** The marks written and taken away and the signature, in the order they were asked (a signature as the one word). */
    const marks = (h: ReturnType<typeof made>) => h.asked.filter((a) => a.startsWith("hold") || a.startsWith("release") || a.startsWith("sign")).map((a) => (a.startsWith("sign") ? "sign" : a));

    it("A REMOVE THAT LEFT FOR THE NODE, ITS OUTCOME NOT KNOWN: THE HOLD STAYS (the transaction may still apply), nothing is taken back, and the dock is told under the code `not-known`", async () => {
        const h = made({ rows: ROWS, push: unknown() });
        expect([await press(h, on("chat", 2)), marks(h), [...h.held]]).toEqual([NOT_KNOWN, ["hold bob chat", "sign"], ["chat"]]);
    });

    // (The case below puts a `fetch` and a page's address among the globals. The frame's own `push` notes what it
    // sends and what is answered in the log of signed transactions, and a noted answer starts the log's fold, which
    // loads a module and asks a node on its own, waited for by nothing: it is turned off, as the doors' own cases
    // turn it off. Nothing of the log is these cases'.)
    beforeAll(() => setFold(undefined));
    afterEach(() => vi.unstubAllGlobals());
    it("A REMOVE THE NODE REFUSES WITH STATUS 500 AND ITS REFUSAL OBJECT (the frame's own `push` against such an answer: the transaction's time has passed): THE HOLD THIS PRESS WROTE IS TAKEN BACK, the dock is told a plain failure in the object's words, and the row is listed as before", async () => {
        // (The frame's `push` asks the node at an address beside the page's own, and this file's cases run with no page.)
        vi.stubGlobal("window", { location: { href: "https://supervisor.network.test/host.html" } });
        const words = "transaction has expired";
        const refusal = { cause: "service", error: { trxId: "", actionIndex: null, service: null, method: null, bytes: hex(new TextEncoder().encode(words)) }, text: words };
        vi.stubGlobal("fetch", async () => new Response(JSON.stringify(refusal), { status: 500, headers: { "Content-Type": "application/json" } }));
        const unasked = async (): Promise<AppKeySaid> => ({ ok: false, code: "invalid-input", message: "not asked here" });
        const h = made({ rows: ROWS });
        h.doors.push = rootsDoors("c0ffee", async () => undefined, unasked, unasked).push;
        expect([await press(h, on("chat", 2)), marks(h), [...h.held], await keyRowsAsked("bob", undefined, false, h.doors)]).toEqual([{ code: "unavailable", message: `chain: ${words}` }, ["hold bob chat", "sign", "release bob chat"], [], ROWS]);
    });

    // A REFUSAL SPEAKS FOR THE REQUEST IT ANSWERS: the same bytes arriving a second time after the transaction's time
    // are refused as expired also where the first arrival applied (publish-roots-doors.ts `pushSaid`). So after a
    // refusal the row is read once, and what is undone goes by that read (publish-roots.ts `thereAfter`). The
    // double's `applied` is such a push: the chain takes the row away, and the push then fails as a refusal does.
    describe("after the node refused a Remove, its row is read once before anything is undone", () => {
        // (`keyRowsFailed` writes a failure's cause to the console: a case that looks at it listens in its place.)
        afterEach(() => vi.restoreAllMocks());
        const expired = () => new Error("chain: transaction has expired");
        /** WHAT THE DOCK IS TOLD where the row could not be read after that refusal: a code of its own (not the one of an outcome that is not known), and the refusal's own words. */
        const REFUSED_UNREAD = { code: "refused-unread", message: "chain: transaction has expired" };
        /** What the read of the rows, and of the account's own row, fails with from the push on (the double's `unread`). */
        const UNREAD = new Error("host: the directory did not answer");
        const LOCKED: AppKeySaid = { ok: false, code: "locked", message: "locked" };
        /** What the doors that write into `asked` were asked, whole and in order (a signature as the one word). */
        const asked = (h: ReturnType<typeof made>) => h.asked.map((a) => (a.startsWith("sign") ? "sign" : a));
        /** How often the rows were read, and how often the account's own row was looked for. */
        const reads = (h: ReturnType<typeof made>) => [h.asked.filter((a) => a.startsWith("rows")).length, h.looked.filter((a) => a.startsWith("accountRow")).length];

        it("THE APP'S ROW IS GONE AFTER THE REFUSAL (the chain took the Remove, and the push failed as expired): THE HOLD STAYS, no release is asked, and the press answers the rows as after a Remove that applied", async () => {
            const h = made({ rows: ROWS, applied: expired() });
            expect([await press(h, on("chat", 2)), marks(h), [...h.held]]).toEqual([[{ app: "notes-x", kind: 1 }, { app: "chat", kind: 0 }], ["hold bob chat", "sign"], ["chat"]]);
        });

        it("THE ROWS CANNOT BE READ AFTER THE REFUSAL: THE HOLD STAYS, no release is asked, the dock is told under a code of its own (`refused-unread`) in the refusal's words, and the read's failure goes to the console", async () => {
            const debug = vi.spyOn(console, "debug").mockImplementation(() => undefined);
            const h = made({ rows: ROWS, applied: expired(), unread: UNREAD });
            expect([await press(h, on("chat", 2)), debug.mock.calls.map((call) => call[1] === UNREAD), marks(h), [...h.held]]).toEqual([REFUSED_UNREAD, [true], ["hold bob chat", "sign"], ["chat"]]);
        });

        // THE PANEL'S TWO OTHER SENDS go by the same rule, with the mark of another passkey's key in the hold's place:
        // a wrong key's Remove of an app's row by the same read of the rows, the Remove of the account's own row by the
        // read that says whether that row is there (`accountRow`).
        /** A send: the pressed row and what it showed; the world it is pressed in; the rows answered once it is gone; and how often each read is made where the node refuses (the rows, the account's own row). */
        const SENDS: [which: string, app: string, shown: number, world: { accountRow?: boolean; others: string[] }, rows: KeyRow[], read: number[]][] = [
            ["a wrong key's Remove of an app's row", "chat", 2, { others: ["chat"] }, [{ app: "notes-x", kind: 1 }], [2, 0]],
            ["the Remove of the account's own row", "", 3, { accountRow: true, others: [""] }, ROWS, [0, 2]],
        ];

        it.each(SENDS)("%s, THE ROW GONE AFTER THE REFUSAL: the mark is taken away and the press answers the rows, as after a Remove that applied", async (_which, app, shown, world, rows) => {
            const h = made({ rows: ROWS, ...world, applied: expired() });
            expect([await press(h, on(app, shown, true)), marks(h), [...h.others]]).toEqual([rows, ["sign", `release bob ${app}`], []]);
        });

        it.each(SENDS)("%s, THE ROW NOT READ AFTER THE REFUSAL: the dock is told under that code (`refused-unread`) in the refusal's words, and the mark stays", async (_which, app, shown, world) => {
            const debug = vi.spyOn(console, "debug").mockImplementation(() => undefined);
            const h = made({ rows: ROWS, ...world, applied: expired(), unread: UNREAD });
            expect([await press(h, on(app, shown, true)), debug.mock.calls.map((call) => call[1] === UNREAD), marks(h), [...h.others]]).toEqual([REFUSED_UNREAD, [true], ["sign"], [app]]);
        });

        it.each(SENDS)("%s, THE ROW STILL THERE AFTER THE REFUSAL: the press fails in the refusal's words, a plain failure, and the mark stays; the row was looked for by its own read, once", async (_which, app, shown, world, _rows, read) => {
            const h = made({ rows: ROWS, ...world, push: expired() });
            expect([await press(h, on(app, shown, true)), marks(h), [...h.others], reads(h)]).toEqual([{ code: "unavailable", message: "chain: transaction has expired" }, ["sign"], [app], read]);
        });

        it.each([
            ["the Remove of this device's own key, and the vault does not sign", "chat", 2, false, { signs: LOCKED }, ["rows bob", "hold bob chat", "head", "sign", "release bob chat"], [1, 0]],
            ["the Remove of this device's own key, and the vault's answer is no signature", "chat", 2, false, { signs: { ok: true, value: {} } as AppKeySaid }, ["rows bob", "hold bob chat", "head", "sign", "release bob chat"], [1, 0]],
            ["a wrong key's Remove of an app's row, and the vault does not sign", "chat", 2, true, { others: ["chat"], signs: LOCKED }, ["rows bob", "mine bob chat", "head", "sign"], [1, 0]],
            ["the Remove of the account's own row, and the vault does not sign", "", 3, true, { accountRow: true, others: [""], signs: LOCKED }, ["mine bob ", "head", "sign"], [0, 1]],
        ])("A FAILURE FROM BEFORE THE PUSH SENT NOTHING, AND NO ROW IS READ AFTER IT (%s): the doors were asked what they are asked before a send, and nothing more", async (_which, app, shown, other, world, doors, read) => {
            const h = made({ rows: ROWS, ...world });
            const said = (await press(h, on(app, shown, other))) as { code?: string };
            expect([said.code, h.pushed.length, asked(h), reads(h)]).toEqual(["unavailable", 0, doors, read]);
        });
    });

    it.each([
        ["the vault does not sign", { signs: { ok: false, code: "locked", message: "locked" } as AppKeySaid }, "vault-locked: this device's vault could not sign for the account just now: nothing was sent"],
        ["the chain refuses", { push: new Error("chain: refused") }, "chain: refused"],
    ])("A HOLD THAT STOOD BEFORE THE PRESS IS NOT TAKEN BACK (a held app whose row is on the chain again; Remove; %s): the press fails as any, nothing is lifted and the app stays held", async (_why, world, words) => {
        const h = made({ rows: ROWS, ...world });
        h.held.add("chat");
        expect([await press(h, on("chat", 2)), marks(h), [...h.held]]).toEqual([{ code: "unavailable", message: words }, ["hold bob chat", "sign"], ["chat"]]);
    });

    it.each([
        ["a wrong key's Remove", "chat", 2, { others: ["chat"] }],
        ["the Remove of the account's own row", "", 3, { accountRow: true, others: [""] }],
    ])("AN OUTCOME THAT IS NOT KNOWN IS TOLD UNDER THE SAME CODE ON THE PANEL'S OTHER SENDS (%s): no mark is written and none is taken away for it", async (_which, app, shown, world) => {
        const h = made({ rows: ROWS, ...world, push: unknown() });
        expect([await press(h, on(app, shown, true)), marks(h), [...h.held], [...h.others]]).toEqual([NOT_KNOWN, ["sign"], [], [app]]);
    });
});

// MORE MARKS THAN THE LISTS' ONE PAGE HAS (publish-roots-doors.ts `appMarks`), with the marks' doors as the frame has
// them, over the tests' in-memory IndexedDB (idb-fake.ts): WHAT A PRESS DOES TO THE APP IT NAMES DOES NOT TURN ON THE
// LISTS. The chain's side is this file's own (`made`).
describe("a press that names an app the lists do not reach (more marks than their one page has)", () => {
    afterEach(() => vi.unstubAllGlobals());
    const name = (i: number) => `app${String(i).padStart(3, "0")}`;
    let devices = 0;
    /**
     * A device that holds marks for more apps than a page has, in the order of their keys: every second one a
     * removal, the others a key of another passkey. (The doors keep one backend an account and chain while their
     * module lives, so each test names another chain.) `kind`: what the table itself keeps for an app, by its key.
     */
    const device = async () => {
        vi.stubGlobal("indexedDB", fakeIndexedDb().idb);
        vi.stubGlobal("IDBKeyRange", fakeKeyRange);
        const chain = `c0ffee1${++devices}`;
        const unasked = async (): Promise<AppKeySaid> => ({ ok: false, code: "invalid-input", message: "not asked here" });
        const { hold, release, held, others, markFor, rootsMarked } = rootsDoors(chain, async () => undefined, unasked, unasked);
        const table = indexedDbBackend(chain, "bob")(HOST_OWN_APP, MARKS_TABLE);
        await table.put(Array.from({ length: MAX_PAGE + 7 }, (_, i): [Uint8Array, Uint8Array] => [markKey(name(i)), i % 2 ? removedMark(1) : markBytes({ what: "other", at: 1 })]));
        const kind = async (app: string) => {
            const kept = await table.get(markKey(app));
            return kept === null ? "none" : isRemovedMark(kept) ? "removed" : isOtherMark(kept) ? "other" : "another";
        };
        return { marks: { hold, release, held, others, markFor, rootsMarked }, kind };
    };
    /** WHAT THE PANEL IS GIVEN for each of `apps`: the rows of an answer of `keyRowsAsked` that name it (none: `[]`). */
    const shownFor = (answer: KeyRow[], ...apps: string[]) => apps.map((app) => answer.filter((row) => row.app === app));

    it("THE REMOVE OF A ROW THAT HOLDS ANOTHER PASSKEY'S KEY DOES NOT HOLD, past the page exactly as inside it: one removeAppKey each, and the mark goes", async () => {
        const d = await device();
        const [inside, past] = [name(2), name(MAX_PAGE + 4)];
        const h = made({ rows: [{ app: inside, kind: 1 }, { app: past, kind: 1 }], mine: false, marks: d.marks });
        const before = [await d.kind(inside), await d.kind(past)];
        // (The answers: of a look without a press, then of each press.)
        const shown = [shownFor(await keyRowsAsked("bob", undefined, false, h.doors), inside, past)];
        // (Each press says what its row showed: the one inside the page a key that is not this device's, the one
        // past it an ordinary row. The list as it would be answered at the second press does not show that row as
        // another's either, so its Remove is not refused.)
        shown.push(shownFor(await keyRowsAsked("bob", on(inside, 1, true), true, h.doors), inside, past));
        shown.push(shownFor(await keyRowsAsked("bob", on(past, 1), true, h.doors), inside, past));
        const sent = h.pushed.map((signed) => actionsOf(signedOf(signed).transaction).map((a) => [a.method, hex(a.data)]));
        expect([before, sent, await d.kind(inside), await d.kind(past)]).toEqual([
            ["other", "other"],
            [[[methodNumber("removeAppKey"), hex(packRemove(inside)!)]], [[methodNumber("removeAppKey"), hex(packRemove(past)!)]]],
            "none",
            "none",
        ]);
        // WHAT THE PANEL IS GIVEN: the row inside the page is said to hold another key; THE ROW PAST THE PAGE IS NOT
        // (it is given as a row like any other, though its Remove is that of a wrong key). Each is gone from the
        // answer of its own Remove, and no row is listed in its place.
        expect(shown).toEqual([
            [[{ app: inside, kind: 1, other: true }], [{ app: past, kind: 1 }]],
            [[], [{ app: past, kind: 1 }]],
            [[], []],
        ]);
    });

    it("THE PRESS THAT NAMES A REMOVED APP LIFTS ITS HOLD AND SENDS NOTHING, past the page exactly as inside it; and the Remove of this device's own key there holds until that press", async () => {
        const d = await device();
        const [inside, past, own] = [name(1), name(MAX_PAGE + 5), name(MAX_PAGE + 20)];
        const h = made({ rows: [{ app: own, kind: 1 }], marks: d.marks });
        const before = [await d.kind(inside), await d.kind(past), await d.kind(own)];
        // (The answers: of a look without a press, then of each press.)
        const shown = [shownFor(await keyRowsAsked("bob", undefined, false, h.doors), inside, past, own)];
        // (A removed app's press says its row showed no key: 0. The one past the page is listed nowhere, and a press
        // that names it so is done all the same.)
        shown.push(shownFor(await keyRowsAsked("bob", on(inside, 0), true, h.doors), inside, past, own));
        shown.push(shownFor(await keyRowsAsked("bob", on(past, 0), true, h.doors), inside, past, own));
        const lifted = [await d.kind(inside), await d.kind(past), h.pushed.length];
        // (An app past the page with no mark, whose row holds this device's key: its Remove sends one transaction and holds.)
        shown.push(shownFor(await keyRowsAsked("bob", on(own, 1), true, h.doors), inside, past, own));
        const held = [await d.kind(own), h.pushed.length];
        shown.push(shownFor(await keyRowsAsked("bob", on(own, 0), true, h.doors), inside, past, own));
        expect([before, lifted, held, await d.kind(own), h.pushed.length]).toEqual([["removed", "removed", "none"], ["none", "none", 0], ["removed", 1], "none", 1]);
        // WHAT THE PANEL IS GIVEN: the removed app inside the page is listed (`kind` 0) until its hold is lifted. THE
        // REMOVED APP PAST THE PAGE HAS NO ROW, before its press as after it. And the app past the page whose own key
        // is removed has its row until then and NO ROW FROM THEN ON, while it is held as once the hold is lifted.
        const row = [{ app: own, kind: 1 }];
        expect(shown).toEqual([
            [[{ app: inside, kind: 0 }], [], row],
            [[], [], row],
            [[], [], row],
            [[], [], []],
            [[], [], []],
        ]);
    });
});

// THE HOST'S SENTENCE FOR A MARK THAT COULD NOT BE READ OR CHANGED (publish-roots.ts `unkept`), BY ITS CAUSE. WHAT A
// PERSON CAN DO IS SAID ONLY FOR THE CAUSE IT IS TRUE OF: where the store's open is held up by another connection
// (tables.ts `OpenHeldUp`, told by its kind and never by its words) the three steps follow the sentence; every other
// failure of the store gets the sentence alone. Where a case says "through the store itself", the marks' doors are
// the frame's own over the tests' in-memory IndexedDB (idb-fake.ts); the chain's side is this file's own (`made`).
describe("the sentence for a mark that could not be read or changed says what to do only where the store's open is held up", () => {
    afterEach(() => {
        vi.restoreAllMocks();
        vi.unstubAllGlobals();
    });
    const ROWS: KeyRow[] = [
        { app: "chat", kind: 2 },
        { app: "notes-x", kind: 1 },
    ];
    /** The sentence alone, whole; and the sentence with the three steps after it, whole. */
    const ALONE = "host: what this device remembers of that key could not be read or changed just now: nothing was sent.";
    const WITH_STEPS = "host: what this device remembers of that key could not be read or changed just now: nothing was sent. Close the other tabs of this network, load this page again, then press again.";
    let devices = 0;
    /**
     * A device (the tests' IndexedDB) with the marks' doors as the frame has them. (The doors keep one backend an
     * account and chain while their module lives, so each device names another chain.)
     */
    const device = () => {
        const fake = fakeIndexedDb();
        vi.stubGlobal("indexedDB", fake.idb);
        vi.stubGlobal("IDBKeyRange", fakeKeyRange);
        const unasked = async (): Promise<AppKeySaid> => ({ ok: false, code: "invalid-input", message: "not asked here" });
        const { hold, release, held, others, markFor, rootsMarked } = rootsDoors(`c0ffee2${++devices}`, async () => undefined, unasked, unasked);
        return { fake, marks: { hold, release, held, others, markFor, rootsMarked } };
    };
    /** The tables' database of `fake`, made at `version` with its store as a host of that version leaves it; answers the connection that made it, still open. */
    const madeAt = (fake: ReturnType<typeof fakeIndexedDb>, version: number) =>
        new Promise<IDBDatabase>((resolve, reject) => {
            const open = fake.idb.open(HOST_TABLES_DB, version);
            open.onupgradeneeded = () => open.result.createObjectStore(HOST_TABLES_ROWS);
            open.onerror = () => reject(open.error);
            open.onsuccess = () => resolve(open.result);
        });
    /**
     * A DEVICE WHOSE HOST'S OPEN OF THE TABLES IS HELD UP: its database is as an older version of the host left it,
     * and a connection to it has not closed.
     */
    const heldUp = async () => {
        const d = device();
        await madeAt(d.fake, HOST_TABLES_VERSION - 1);
        d.fake.holdUp(HOST_TABLES_DB);
        return d;
    };
    /** ONE PRESS on `row` in the world `h`, and what the dock is told of its failure (publish-roots.ts `keyRowsFailed`); the rows, where it did not fail. */
    const told = (h: ReturnType<typeof made>, row: PressedRow) => keyRowsAsked("bob", row, true, h.doors).then((rows): unknown => rows, keyRowsFailed);
    /** THE STORE'S OWN WORDS for its open that is held up, taken from the store itself: what a read of a mark fails with on such a device. */
    let heldUpWords = "";
    beforeAll(async () => {
        const d = await heldUp();
        heldUpWords = await d.marks.markFor("bob", "chat").then(
            () => {
                throw new Error("the open of this device's tables was not held up");
            },
            (e: Error) => e.message,
        );
        vi.unstubAllGlobals();
    });

    it.each([
        ["Remove on an app's row", ROWS, on("chat", 2)],
        ["'Publish again' on a removed app", [{ app: "notes-x", kind: 1 }], on("chat", 0)],
    ] as [string, KeyRow[], PressedRow][])("THROUGH THE STORE ITSELF, ITS OPEN HELD UP (%s, which reads the app's mark first): the press fails in the sentence WITH THE THREE STEPS", async (_press, rows, row) => {
        // (What the press failed with goes to the console: not into this run's output.)
        vi.spyOn(console, "debug").mockImplementation(() => undefined);
        const d = await heldUp();
        expect(await told(made({ rows, marks: d.marks }), row)).toEqual({ code: "unavailable", message: WITH_STEPS });
    });

    it("THROUGH THE STORE ITSELF, ITS OPEN REFUSED BY THE BROWSER (the database is at a newer version than this host asks for): the press fails in the sentence ALONE, and what it carries as its cause is the browser's own failure", async () => {
        vi.spyOn(console, "debug").mockImplementation(() => undefined);
        const d = device();
        (await madeAt(d.fake, HOST_TABLES_VERSION + 1)).close();
        const h = made({ rows: ROWS, marks: d.marks });
        const failed: unknown = await keyRowsAsked("bob", on("chat", 2), true, h.doors).catch((e: unknown) => e);
        expect([keyRowsFailed(failed), ((failed as Error).cause as Error | undefined)?.name]).toEqual([{ code: "unavailable", message: ALONE }, "VersionError"]);
    });

    type Door = "markFor" | "hold" | "release" | "others";
    /** ONE PRESS on `row` in a world made of `world`, with `holds` held at its start, whose marks' door `door` fails with `failure`: what the dock is told. */
    const toldWhere = (world: NonNullable<Parameters<typeof made>[0]>, holds: string[], door: Door, failure: unknown, row: PressedRow) => {
        const h = made(world);
        for (const app of holds) h.held.add(app);
        Object.assign(h.doors, { [door]: () => Promise.reject(failure) });
        return told(h, row);
    };
    /** THE SEVEN PLACES where a press asks a marks' door before anything is sent: the world, what is held in it, the door asked there, and the press. */
    const PLACES: [string, NonNullable<Parameters<typeof made>[0]>, string[], Door, PressedRow][] = [
        ["the read of the pressed row's mark", { rows: ROWS }, [], "markFor", on("chat", 2)],
        ["the write of the hold", { rows: ROWS }, [], "hold", on("chat", 2)],
        ["the read of the list, for a row shown as this device's own that holds another passkey's key", { rows: ROWS, others: ["chat"] }, [], "others", on("chat", 2)],
        ["the taking away of an app's stale mark", { rows: ROWS, others: ["chat"], mine: true }, [], "release", on("chat", 2, true)],
        ["the read of a removed app's mark, at 'Publish again'", { rows: [{ app: "notes-x", kind: 1 }] }, ["chat"], "markFor", on("chat", 0)],
        ["the lifting of the hold, at 'Publish again'", { rows: [{ app: "notes-x", kind: 1 }] }, ["chat"], "release", on("chat", 0)],
        ["the taking away of the account's own row's stale mark", { rows: ROWS, accountRow: true, others: [""], mine: true }, [], "release", on("", 3, true)],
    ];
    it.each(PLACES)("AT EACH PLACE A MARKS' DOOR IS ASKED BEFORE ANYTHING IS SENT (%s): a failure of the held-up open's KIND gets the steps, whatever its words; one that is not of that kind gets the sentence alone, EVEN IN THE HELD-UP OPEN'S VERY WORDS", async (_place, world, holds, door, row) => {
        vi.spyOn(console, "debug").mockImplementation(() => undefined);
        expect([await toldWhere(world, holds, door, new OpenHeldUp("words of this test's own"), row), await toldWhere(world, holds, door, new Error(heldUpWords), row)]).toEqual([
            { code: "unavailable", message: WITH_STEPS },
            { code: "unavailable", message: ALONE },
        ]);
    });

    it.each([
        ["a read that aborts, where the browser gives no error of its own (the store's words)", "markFor", new Error("table read aborted")],
        ["a write that aborts, where the browser gives no error of its own (the store's words)", "hold", new Error("table write aborted")],
        ["a write that aborts because the device gives the store no room (the browser's error)", "hold", new DOMException("The quota has been exceeded.", "QuotaExceededError")],
    ] as [string, Door, Error][])("EVERY OTHER CAUSE THE STORE GIVES THERE (%s) gets the sentence ALONE: no step is said", async (_cause, door, failure) => {
        vi.spyOn(console, "debug").mockImplementation(() => undefined);
        expect(await toldWhere({ rows: ROWS }, [], door, failure, on("chat", 2))).toEqual({ code: "unavailable", message: ALONE });
    });
});
