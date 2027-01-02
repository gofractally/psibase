// THE DOCK'S THREE QUESTIONS OF AN ENROLLMENT, as the frame under the dock's page answers them (enroll.ts), over a
// storage of the test's own and with the three it asks stood in for: the sign-up service's `/status`, the vault's
// frame beside it, and the chain's record of the new name. (That only the dock's top page is answered at all is
// held where the frame listens: ../host-entry-enroll.test.ts.)
import { describe, expect, it } from "vitest";

import type { AuthRecord } from "../../../../Vault/ui/src/auth-record";
import { type EnrollCause, type Kept, keepOutcome, leaveNote, outcomeOf, takeNote, takeWord } from "../enroll-note";
import type { StatusAnswer } from "../sign-in/new-here";
import type { VaultAnswer } from "../vault-client";
import { type EnrollDoors, answerEnroll } from "./enroll";
import { fakeIndexedDb } from "./idb-fake";

/** Two rounds' words, made up here. */
const WORD = "a".repeat(32);
const OTHER = "b".repeat(32);
const NOW = 1_800_000_000_000;
/** The new account's two public keys as the vault's frame gives them: 56 bytes each, made up here (on no curve). */
const OWNER = new Uint8Array(56).fill(0x11);
const ACTIVE = new Uint8Array(56).fill(0x22);
const KEYS: VaultAnswer = { ok: true, value: { owner: OWNER, active: ACTIVE } };
const NO_KEYS: VaultAnswer = { ok: true, value: {} };
const CHECKER = new Uint8Array(32).fill(0x33);
/** A record of the name's keys as the chain holds one: `owner` and `active`, each at the number given. */
const record = (owner: Uint8Array, active: Uint8Array, ownerSeq = 0n, activeSeq = 0n): AuthRecord =>
    ({ owner: { checker: CHECKER, key: owner, seq: ownerSeq }, active: { checker: CHECKER, key: active, seq: activeSeq }, pending: null, priorOwners: [] }) as unknown as AuthRecord;

/** The frame's hands: a storage, a clock, and the three it asks, each answering as the row says. `asked`: what was asked, in order. */
const hands = (over: Partial<EnrollDoors> & { refuses?: boolean } = {}) => {
    const rows = new Map<string, string>();
    const asked: string[] = [];
    const kept: Kept = {
        getItem: (key) => rows.get(key) ?? null,
        setItem: (key, value) => {
            if (over.refuses) throw new Error("the browser refused the write");
            rows.set(key, value);
        },
        removeItem: (key) => void rows.delete(key),
    };
    const { refuses: _refuses, ...own } = over;
    const doors: EnrollDoors = {
        kept,
        idb: fakeIndexedDb().idb,
        now: () => NOW,
        seesOwnPage: () => false,
        status: async () => ({ asked: true, status: {} }),
        madeKeys: async () => NO_KEYS,
        vaultApart: async () => undefined,
        record: async () => null,
        ...own,
    };
    const counted: EnrollDoors = {
        ...doors,
        status: () => (asked.push("status"), doors.status()),
        madeKeys: (name) => (asked.push(`keys ${name}`), doors.madeKeys(name)),
        vaultApart: () => (asked.push("apart"), doors.vaultApart()),
        record: (name) => (asked.push(`record ${name}`), doors.record(name)),
    };
    return { doors: counted, kept, rows, asked };
};
const enrollment = (h: ReturnType<typeof hands>, word = WORD, name = "alice") => answerEnroll({ type: "dock/enrollment", word, name }, h.doors);

describe("dock/sign-up-app: which app the host names as its sign-up app", () => {
    const named = async (status: StatusAnswer) => answerEnroll({ type: "dock/sign-up-app" }, hands({ status: async () => status }).doors);

    it("THE HOST NAMES ONE: its name, as the member `invite_service` of the sign-up service's answer says it", async () => {
        expect(await named({ asked: true, status: { open: true, invite_service: "shop" } })).toEqual({ asked: true, app: "shop" });
    });

    it.each([
        ["the member is null", { open: true, invite_service: null }],
        ["the answer has no such member", { open: true }],
    ])("THE HOST NAMES NONE (%s): asked, and no app", async (_what, status) => {
        expect(await named({ asked: true, status })).toEqual({ asked: true, app: null });
    });

    it("THE SERVICE COULD NOT BE ASKED: that is said, and is not \"it names none\"", async () => {
        expect(await named({ asked: false })).toEqual({ asked: false });
    });

    it.each([
        ["an empty text", ""],
        ["a text that is no app's name", "Shop!"],
        ["a number", 7],
        ["a list", ["shop"]],
    ])("WHAT THE MEMBER SAYS IS NO NAME (%s): not asked, and neither that app nor none", async (_what, invite_service) => {
        expect(await named({ asked: true, status: { invite_service } })).toEqual({ asked: false });
    });
});

describe("dock/enroll-begin: the round's word and the note are left for the sign-in page", () => {
    const begin = (h: ReturnType<typeof hands>, said: Record<string, unknown>) => answerEnroll({ type: "dock/enroll-begin", word: WORD, name: "alice", path: "/@shop/new?i=1", ...said }, h.doors);
    /** The word's database and its one store, by name (../enroll-note.ts). */
    const WORD_DB = "psibase-enroll-word";
    const WORD_STORE = "word";

    it("THE ROUND BEGINS: the frame answers that both were left. The sign-in page takes the word, the name and the path as the dock said them, AND FINDS THE ROUND'S WORD IN THE DATABASE; nothing is asked of anybody", async () => {
        const h = hands();
        expect(await begin(h, {})).toEqual({ ok: true });
        expect([takeNote(h.kept, NOW + 1), await takeWord(h.doors.idb, WORD), h.asked]).toEqual([{ word: WORD, name: "alice", path: "/@shop/new?i=1" }, true, []]);
    });

    it("THE DATABASE CANNOT BE WRITTEN (it stands at a later version than the word's own, and an open at the word's fails): the frame answers that nothing was left, AND NO NOTE IS LEFT for the sign-in page to take", async () => {
        const fake = fakeIndexedDb();
        await new Promise<void>((opened) => {
            fake.idb.open(WORD_DB, 2).onsuccess = () => opened();
        });
        const h = hands({ idb: fake.idb });
        expect([await begin(h, {}), h.rows.size]).toEqual([{ ok: false }, 0]);
    });

    it.each([
        ["a word that is not 32 characters of bytes written out", { word: "a".repeat(31) }],
        ["a word that is no text", { word: 7 }],
        ["a name that is no account's", { name: "Alice!" }],
        ["a name longer than a name is", { name: "a".repeat(25) }],
        ["a path that does not begin at the root", { path: "@shop/new" }],
        ["a path that names another host", { path: "//elsewhere.example/" }],
        ["a path with a backslash", { path: "/\\elsewhere.example" }],
        ["a path with a fragment (an address is sent to the host; the dock keeps the fragment in the tab)", { path: "/@shop/new#i=1" }],
        ["a path longer than 1024 characters", { path: `/${"p".repeat(1024)}` }],
        ["a path that is no text", { path: null }],
    ])("NOT BEGUN for %s: the frame answers that nothing was left, and nothing is: no note, and no word in the database", async (_what, said) => {
        const fake = fakeIndexedDb();
        const h = hands({ idb: fake.idb });
        expect([await begin(h, said), h.rows.size, fake.keys(WORD_DB, WORD_STORE)]).toEqual([{ ok: false }, 0, undefined]);
    });

    it("A PATH OF 1024 CHARACTERS IS TAKEN: the bound is the last length that passes", async () => {
        const h = hands();
        expect(await begin(h, { path: `/${"p".repeat(1023)}` })).toEqual({ ok: true });
    });

    it("A BROWSER THAT REFUSES THE NOTE'S WRITE: the frame answers that the round did not begin", async () => {
        expect(await begin(hands({ refuses: true }), {})).toEqual({ ok: false });
    });
});

describe("dock/enrollment: what became of the round, where the sign-in page kept no outcome", () => {
    it("THE FRAME'S OWN NOTE IS STILL THERE, AND NO PAGE OF THIS ORIGIN LEFT ITS MARK IN THIS STORAGE: nobody took the note. Said as the cause of its own, the note is taken back, and nothing is asked of the vault or the chain", async () => {
        const h = hands({ seesOwnPage: () => false });
        leaveNote(h.kept, { word: WORD, name: "alice", path: "/" }, NOW - 5_000);
        expect([await enrollment(h), h.rows.size, h.asked]).toEqual([{ is: "cancelled", cause: "kept-apart" }, 0, []]);
    });

    it("THE NOTE IS STILL THERE, AND THE MARK IS: this storage is the sign-in page's, and the tab left before that page took the note. No vault was made; the note is taken back", async () => {
        const h = hands({ seesOwnPage: () => true });
        leaveNote(h.kept, { word: WORD, name: "alice", path: "/" }, NOW - 5_000);
        expect([await enrollment(h), h.rows.size]).toEqual([{ is: "cancelled", cause: "not-made" }, 0]);
    });

    it("THE NOTE WAS TAKEN AND NO OUTCOME CAME (the tab is back without one): no vault was made that is known here, mark or none", async () => {
        const said = [];
        for (const mark of [false, true]) {
            const h = hands({ seesOwnPage: () => mark });
            leaveNote(h.kept, { word: WORD, name: "alice", path: "/" }, NOW);
            takeNote(h.kept, NOW);
            said.push(await enrollment(h));
        }
        expect(said).toEqual([
            { is: "cancelled", cause: "not-made" },
            { is: "cancelled", cause: "not-made" },
        ]);
    });

    it("ANOTHER ROUND'S NOTE AND ANOTHER ROUND'S OUTCOME ARE NOT THIS ROUND'S: no vault was made for this one, and both stay for their own", async () => {
        const h = hands();
        leaveNote(h.kept, { word: OTHER, name: "alice", path: "/" }, NOW);
        keepOutcome(h.kept, { word: OTHER, name: "alice", is: "made" });
        expect([await enrollment(h), h.rows.size, h.asked]).toEqual([{ is: "cancelled", cause: "not-made" }, 2, []]);
    });

    it("AN OUTCOME KEPT FOR THE WORD UNDER ANOTHER NAME is not this round's either", async () => {
        const h = hands({ seesOwnPage: () => true });
        keepOutcome(h.kept, { word: WORD, name: "bob", is: "made" });
        expect([await enrollment(h), h.asked]).toEqual([{ is: "cancelled", cause: "not-made" }, []]);
    });
});

describe("dock/enrollment: an outcome that says no vault was made", () => {
    it.each(["taken", "held", "not-read", "no-secret", "not-made"] as EnrollCause[])("IS HANDED OUT ONCE, with its cause (%s), and ended with the answer: the vault and the chain are asked nothing", async (cause) => {
        const h = hands({ seesOwnPage: () => true });
        keepOutcome(h.kept, { word: WORD, name: "alice", is: "cancelled", cause });
        expect([await enrollment(h), outcomeOf(h.kept, WORD, "alice"), h.asked]).toEqual([{ is: "cancelled", cause }, undefined, []]);
    });
});

describe("dock/enrollment: an outcome that says a vault was made", () => {
    const made = (over: Parameters<typeof hands>[0]) => {
        const h = hands(over);
        keepOutcome(h.kept, { word: WORD, name: "alice", is: "made" });
        return h;
    };
    const stays = (h: ReturnType<typeof hands>) => outcomeOf(h.kept, WORD, "alice")?.is;

    it("THE CHAIN HOLDS NO RECORD OF THE NAME YET: made, with the new account's two public keys as the bytes the vault's frame gave; the outcome stays, and each of the two was asked once for the name", async () => {
        const h = made({ madeKeys: async () => KEYS, record: async () => null });
        const said = await enrollment(h);
        expect(said).toStrictEqual({ is: "made", owner: OWNER, active: ACTIVE });
        expect([stays(h), h.asked]).toEqual(["made", ["keys alice", "record alice"]]);
    });

    it("THE CHAIN'S RECORD HOLDS BOTH KEYS, each as the first of its kind: active, with the same two keys", async () => {
        const h = made({ madeKeys: async () => KEYS, record: async () => record(OWNER, ACTIVE) });
        expect(await enrollment(h)).toStrictEqual({ is: "active", owner: OWNER, active: ACTIVE });
    });

    it.each([
        ["another owner key", record(new Uint8Array(56).fill(0x44), ACTIVE)],
        ["another signing key", record(OWNER, new Uint8Array(56).fill(0x44))],
        ["the two keys in each other's place", record(ACTIVE, OWNER)],
        ["the owner key as a later one of its kind", record(OWNER, ACTIVE, 1n, 0n)],
        ["the signing key as a later one of its kind", record(OWNER, ACTIVE, 0n, 1n)],
        ["a key one byte short of the vault's", record(OWNER.subarray(0, 55), ACTIVE)],
    ])("THE CHAIN'S RECORD HOLDS %s: not active. Made, as before the name was an account's", async (_what, held) => {
        const h = made({ madeKeys: async () => KEYS, record: async () => held });
        expect(((await enrollment(h)) as { is?: string }).is).toBe("made");
    });

    it("THE CHAIN COULD NOT BE ASKED FOR THE RECORD: not read. That is not \"made\", and the outcome stays for the next question", async () => {
        const h = made({
            madeKeys: async () => KEYS,
            record: async () => {
                throw new Error("the account's record was not answered");
            },
        });
        expect([await enrollment(h), stays(h)]).toEqual([{ is: "not-read" }, "made"]);
    });

    it.each([
        ["it does not answer", async (): Promise<VaultAnswer> => ({ ok: false, code: "unavailable" })],
        [
            "asking it fails",
            async (): Promise<VaultAnswer> => {
                throw new Error("no frame");
            },
        ],
        ["it gives the owner key alone", async (): Promise<VaultAnswer> => ({ ok: true, value: { owner: OWNER } })],
        ["it gives a key as text", async (): Promise<VaultAnswer> => ({ ok: true, value: { owner: "11".repeat(56), active: ACTIVE } })],
        ["it gives a key of no key's size", async (): Promise<VaultAnswer> => ({ ok: true, value: { owner: OWNER, active: new Uint8Array(57) } })],
    ])("THE VAULT'S FRAME GIVES NO TWO KEYS (%s): not read. The chain is not asked, the vault's frame is not asked whether it is kept apart, and the outcome stays", async (_what, madeKeys) => {
        const h = made({ madeKeys });
        expect([await enrollment(h), stays(h), h.asked]).toEqual([{ is: "not-read" }, "made", ["keys alice"]]);
    });

    it("NO KEYS CAME, AND THE VAULT'S FRAME SAYS PLAINLY THAT IT SEES THE VAULT'S OWN PAGES' STORAGE: the vault made for the name is there no more. No round; the outcome is ended, and the chain is not asked", async () => {
        const h = made({ madeKeys: async () => NO_KEYS, vaultApart: async () => false });
        expect([await enrollment(h), stays(h), h.asked]).toEqual([{ is: "none" }, undefined, ["keys alice", "apart"]]);
    });

    it("NO KEYS CAME, AND THE VAULT'S FRAME SAYS IT IS KEPT APART FROM THE VAULT'S OWN PAGES: the round cannot go on here. Said as the cause of its own; the outcome is ended", async () => {
        const h = made({ madeKeys: async () => NO_KEYS, vaultApart: async () => true });
        expect([await enrollment(h), stays(h), h.asked]).toEqual([{ is: "cancelled", cause: "kept-apart" }, undefined, ["keys alice", "apart"]]);
    });

    it.each([
        ["says neither", async (): Promise<boolean | undefined> => undefined],
        [
            "does not answer",
            async (): Promise<boolean | undefined> => {
                throw new Error("no frame");
            },
        ],
    ])("NO KEYS CAME, AND THE VAULT'S FRAME %s WHETHER IT IS KEPT APART: taken as kept apart (closed, not \"no round\"). The outcome is ended", async (_what, vaultApart) => {
        const h = made({ madeKeys: async () => NO_KEYS, vaultApart });
        expect([await enrollment(h), stays(h)]).toEqual([{ is: "cancelled", cause: "kept-apart" }, undefined]);
    });
});

describe("what is none of the dock's three questions, or names no round", () => {
    it.each([
        ["a word that is none", { type: "dock/enrollment", word: "a-word", name: "alice" }],
        ["a name that is no account's", { type: "dock/enrollment", word: WORD, name: "Alice!" }],
    ])("dock/enrollment with %s: not read, and nothing is looked at or asked", async (_what, ask) => {
        const h = hands();
        leaveNote(h.kept, { word: WORD, name: "alice", path: "/" }, NOW);
        expect([await answerEnroll(ask, h.doors), h.rows.size, h.asked]).toEqual([{ is: "not-read" }, 1, []]);
    });

    it.each([["another type", { type: "dock/submit-proved" }], ["no type", {}], ["text", "dock/enrollment"], ["nothing", null]])("%s: answered nothing", async (_what, ask) => {
        const h = hands();
        expect([await answerEnroll(ask, h.doors), h.asked]).toEqual([undefined, []]);
    });
});
