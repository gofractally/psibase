// THE DOCK'S FOUR QUESTIONS OF AN ENROLLMENT, as the frame under the dock's page answers them (enroll.ts), over a
// storage of the test's own and with the two it asks stood in for: the sign-up service's `/status`, and the chain's
// record of the new name. The frame has no door to the vault's frame: `EnrollDoors` names none. (That only the dock's
// top page is answered at all is held where the frame listens: ../host-entry-enroll.test.ts.)
import { describe, expect, it } from "vitest";

import type { AuthRecord } from "../../../../Vault/ui/src/auth-record";
import { activationDigest } from "../activation-digest";
import { type EnrollCause, type EnrollOutcome, type Kept, keepOutcome, keepWords, leaveNote, outcomeOf, takeActivationNote, takeNote } from "../enroll-note";
import type { StatusAnswer } from "../sign-in/new-here";
import { type EnrollDoors, answerEnroll } from "./enroll";

/** Two rounds' words, made up here. */
const WORD = "a".repeat(32);
const OTHER = "b".repeat(32);
const NOW = 1_800_000_000_000;
/** The new account's two public keys: 56 bytes each, made up here (on no curve), and each as the text the sign-in page keeps one in. */
const OWNER = new Uint8Array(56).fill(0x11);
const ACTIVE = new Uint8Array(56).fill(0x22);
const textOf = (bytes: Uint8Array) => Array.from(bytes, (byte) => byte.toString(16).padStart(2, "0")).join("");
/** The outcome the sign-in page keeps where a vault was made for `name` in the round `word`, begun for `app`. */
const madeFor = (word: string, name: string, app = "shop"): EnrollOutcome<string> => ({ word, name, is: "made", app, owner: textOf(OWNER), active: textOf(ACTIVE) });
const OUTCOME_KEY = "psibase.enroll-outcome.v1";
const CHECKER = new Uint8Array(32).fill(0x33);
/** A record of the name's keys as the chain holds one: `owner` and `active`, each at the number given. */
const record = (owner: Uint8Array, active: Uint8Array, ownerSeq = 0n, activeSeq = 0n): AuthRecord =>
    ({ owner: { checker: CHECKER, key: owner, seq: ownerSeq }, active: { checker: CHECKER, key: active, seq: activeSeq }, pending: null, priorOwners: [] }) as unknown as AuthRecord;

/** The frame's hands: a storage, a clock, and the two it asks, each answering as the row says. `asked`: what was asked, in order. */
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
        now: () => NOW,
        seesOwnPage: () => false,
        status: async () => ({ asked: true, status: {} }),
        record: async () => null,
        ...own,
    };
    const counted: EnrollDoors = {
        ...doors,
        status: () => (asked.push("status"), doors.status()),
        record: (name) => (asked.push(`record ${name}`), doors.record(name)),
    };
    return { doors: counted, kept, rows, asked };
};
const enrollment = (h: ReturnType<typeof hands>, word = WORD, name = "alice") => answerEnroll({ type: "dock/enrollment", word, name }, h.doors);
/** The same for alice's round, with what the dock says more (`begun`: its word of whether the new account's first transaction was begun). */
const enrollmentWith = (h: ReturnType<typeof hands>, more: Record<string, unknown>) => answerEnroll({ type: "dock/enrollment", word: WORD, name: "alice", ...more }, h.doors);
/** The same, as the dock asks for a round whose first transaction was begun. */
const enrollmentBegun = (h: ReturnType<typeof hands>) => enrollmentWith(h, { begun: true });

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

describe("dock/enroll-begin: the note is left for the sign-in page", () => {
    const begin = (h: ReturnType<typeof hands>, said: Record<string, unknown>) =>
        answerEnroll({ type: "dock/enroll-begin", word: WORD, name: "alice", path: "/@shop/new?i=1", app: "shop", ...said }, h.doors);

    it("THE ROUND BEGINS: the frame answers that the note was left, and the sign-in page takes the word, the name, the path and the app as the dock said them; nothing is asked of anybody", async () => {
        const h = hands();
        expect(await begin(h, {})).toEqual({ ok: true });
        expect([takeNote(h.kept, NOW + 1), h.asked]).toEqual([{ word: WORD, name: "alice", path: "/@shop/new?i=1", app: "shop" }, []]);
    });

    it.each([
        ["a word that is not 32 characters of bytes written out", { word: "a".repeat(31) }],
        ["a word that is no text", { word: 7 }],
        ["a name that is no account's", { name: "Alice!" }],
        ["a name longer than a name is", { name: "a".repeat(25) }],
        ["no app", { app: undefined }],
        ["an app that is no app's name", { app: "Shop!" }],
        ["an app named as an account may be and an app may not (its name begins with a digit)", { app: "7shop" }],
        ["an app that is a list of one name", { app: ["shop"] }],
        ["a path that does not begin at the root", { path: "@shop/new" }],
        ["a path that names another host", { path: "//elsewhere.example/" }],
        ["a path with a backslash", { path: "/\\elsewhere.example" }],
        ["a path with a fragment (an address is sent to the host; the dock keeps the fragment in the tab)", { path: "/@shop/new#i=1" }],
        ["a path longer than 1024 characters", { path: `/${"p".repeat(1024)}` }],
        ["a path that is no text", { path: null }],
    ])("NOT BEGUN for %s: the frame answers that no note was left, and none is", async (_what, said) => {
        const h = hands();
        expect([await begin(h, said), h.rows.size]).toEqual([{ ok: false }, 0]);
    });

    it("A PATH OF 1024 CHARACTERS IS TAKEN: the bound is the last length that passes", async () => {
        const h = hands();
        expect(await begin(h, { path: `/${"p".repeat(1023)}` })).toEqual({ ok: true });
    });

    it("A BROWSER THAT REFUSES THE NOTE'S WRITE: the frame answers that the round did not begin", async () => {
        expect(await begin(hands({ refuses: true }), {})).toEqual({ ok: false });
    });
});

describe("dock/activate-begin: the note of a new account's first transaction is left for the sign-in page", () => {
    /** The packed arguments of the app's action: 16 bytes, made up here. */
    const DATA = new Uint8Array(16).fill(0x5a);
    const ASKED = { word: WORD, name: "alice", path: "/@shop/new?i=1", app: "shop", method: "confirm", data: DATA };
    const begin = (h: ReturnType<typeof hands>, said: Record<string, unknown> = {}) => answerEnroll({ type: "dock/activate-begin", ...ASKED, ...said }, h.doors);
    /** What lies under the outcome's name: what the sign-in page keeps where a vault was made for alice in the round, begun for shop, with `over` in place of its members. Set in the row itself. */
    const lies = (h: ReturnType<typeof hands>, over: Record<string, unknown> = {}) => void h.rows.set(OUTCOME_KEY, JSON.stringify({ ...madeFor(WORD, "alice"), ...over }));

    it.each([
        ["", undefined],
        [" (with the words of an earlier try, which stay)", "the node said no"],
    ])("THE OUTCOME KEPT SAYS A VAULT WAS MADE FOR THE WORD, THE NAME AND THE APP%s: the frame answers that the note was left, and the step of a first transaction takes the word, the name, the path, the app and THE DIGEST OF THE APP, THE ACTION AND ITS ARGUMENTS; the outcome stays as it lay, and nothing is asked of anybody", async (_what, words) => {
        const h = hands();
        keepOutcome(h.kept, madeFor(WORD, "alice"));
        keepWords(h.kept, WORD, "alice", words);
        const lay = h.rows.get(OUTCOME_KEY);
        expect(await begin(h)).toEqual({ ok: true });
        expect([takeActivationNote(h.kept, NOW + 1), h.rows.get(OUTCOME_KEY), h.asked]).toEqual([
            { word: WORD, name: "alice", path: "/@shop/new?i=1", app: "shop", digest: activationDigest({ app: "shop", method: "confirm", data: DATA }) },
            lay,
            [],
        ]);
    });

    it.each([
        ["no outcome is kept", (_h: ReturnType<typeof hands>) => undefined],
        ["the outcome kept is another round's", (h: ReturnType<typeof hands>) => keepOutcome(h.kept, madeFor(OTHER, "alice"))],
        ["the outcome kept for the word is under another name", (h: ReturnType<typeof hands>) => keepOutcome(h.kept, madeFor(WORD, "bob"))],
        ["the outcome kept for the word and the name says the round was begun for another app", (h: ReturnType<typeof hands>) => keepOutcome(h.kept, madeFor(WORD, "alice", "market"))],
        ["the outcome kept for the word and the name says no vault was made", (h: ReturnType<typeof hands>) => keepOutcome(h.kept, { word: WORD, name: "alice", is: "cancelled", cause: "held" })],
    ])("NOT BEGUN WHERE %s: the frame answers as a begin that left nothing, no note is left, and what was kept stays as it lay", async (_what, keep) => {
        const h = hands();
        keep(h);
        const lay = new Map(h.rows);
        expect([await begin(h), h.rows, h.asked]).toEqual([{ ok: false }, lay, []]);
    });

    it.each([
        ["a word that is not 32 characters of bytes written out, though what lies there says a vault was made under it", { word: "a".repeat(31) }, { word: "a".repeat(31) }],
        ["a name that is no account's, though what lies there says a vault was made for it", { name: "Alice!" }, { name: "Alice!" }],
        ["an app that is no app's name, though what lies there says the round was begun for it", { app: "Shop!" }, { app: "Shop!" }],
        ["a path with a fragment", { path: "/@shop/new#i=1" }, {}],
        ["a path that names another host", { path: "//elsewhere.example/" }, {}],
        ["no action", { method: undefined }, {}],
        ["an action that is no text", { method: 7 }, {}],
        ["no arguments", { data: undefined }, {}],
        ["arguments as their hex letters", { data: "5a".repeat(16) }, {}],
        ["arguments as a list of numbers", { data: Array.from(DATA) }, {}],
    ])("NOT BEGUN for %s: the frame answers that no note was left, and none is", async (_what, said, lying) => {
        const h = hands();
        lies(h, lying);
        expect([await begin(h, said), h.rows.size]).toEqual([{ ok: false }, 1]);
    });

    it("A BROWSER THAT REFUSES THE NOTE'S WRITE, where what lies there says a vault was made for the word, the name and the app: the frame answers that it was not begun, AND THAT THE WRITE IS WHAT FAILED", async () => {
        const h = hands({ refuses: true });
        lies(h);
        expect(await begin(h)).toEqual({ ok: false, unsaved: true });
    });

    it.each([
        ["what lies there says the round was begun for another app", {}, { app: "market" }],
        ["what lies there says no vault was made", {}, { is: "cancelled", cause: "held" }],
        ["the path has a fragment", { path: "/@shop/new#i=1" }, {}],
        ["the arguments are no bytes", { data: "5a".repeat(16) }, {}],
    ])("A BROWSER THAT REFUSES WRITES, AND %s: the frame answers as a begin that left nothing, WITH NO WORD OF THE WRITE (none was tried)", async (_what, said, lying) => {
        const h = hands({ refuses: true });
        lies(h, lying);
        expect(await begin(h, said)).toEqual({ ok: false });
    });
});

describe("dock/enrollment: what became of the round, where the sign-in page kept no outcome", () => {
    it("THE FRAME'S OWN NOTE IS STILL THERE, AND NO PAGE OF THIS ORIGIN LEFT ITS MARK IN THIS STORAGE: nobody took the note. Said as the cause of its own, the note is taken back, and the chain is asked nothing", async () => {
        const h = hands({ seesOwnPage: () => false });
        leaveNote(h.kept, { word: WORD, name: "alice", path: "/", app: "shop" },NOW - 5_000);
        expect([await enrollment(h), h.rows.size, h.asked]).toEqual([{ is: "cancelled", cause: "kept-apart" }, 0, []]);
    });

    it("THE NOTE IS STILL THERE, AND THE MARK IS: this storage is the sign-in page's, and the tab left before that page took the note. No vault was made; the note is taken back", async () => {
        const h = hands({ seesOwnPage: () => true });
        leaveNote(h.kept, { word: WORD, name: "alice", path: "/", app: "shop" },NOW - 5_000);
        expect([await enrollment(h), h.rows.size]).toEqual([{ is: "cancelled", cause: "not-made" }, 0]);
    });

    it("THE NOTE WAS TAKEN AND NO OUTCOME CAME (the tab is back without one): no vault was made that is known here, mark or none", async () => {
        const said = [];
        for (const mark of [false, true]) {
            const h = hands({ seesOwnPage: () => mark });
            leaveNote(h.kept, { word: WORD, name: "alice", path: "/", app: "shop" },NOW);
            takeNote(h.kept, NOW);
            said.push(await enrollment(h));
        }
        expect(said).toEqual([
            { is: "cancelled", cause: "not-made" },
            { is: "cancelled", cause: "not-made" },
        ]);
    });

    it("ANOTHER ROUND'S NOTE AND ANOTHER ROUND'S OUTCOME ARE NOT THIS ROUND'S: no vault was made for this one and NO KEY IS ANSWERED, and both stay for their own", async () => {
        const h = hands();
        leaveNote(h.kept, { word: OTHER, name: "alice", path: "/", app: "shop" }, NOW);
        keepOutcome(h.kept, madeFor(OTHER, "alice"));
        expect([await enrollment(h), h.rows.size, h.asked]).toStrictEqual([{ is: "cancelled", cause: "not-made" }, 2, []]);
    });

    it("AN OUTCOME KEPT FOR THE WORD UNDER ANOTHER NAME is not this round's either: no key is answered", async () => {
        const h = hands({ seesOwnPage: () => true });
        keepOutcome(h.kept, madeFor(WORD, "bob"));
        expect([await enrollment(h), h.asked]).toStrictEqual([{ is: "cancelled", cause: "not-made" }, []]);
    });

    it.each([
        ["no keys", { app: "shop" }],
        ["one key", { app: "shop", owner: textOf(OWNER) }],
        ["a key that is not whole", { app: "shop", owner: textOf(OWNER), active: textOf(ACTIVE).slice(2) }],
        ["both keys and no app", { owner: textOf(OWNER), active: textOf(ACTIVE) }],
    ])("WHAT LIES THERE SAYS A VAULT WAS MADE AND HAS %s: that is no outcome. No vault was made that is known here, no key is answered, and the chain is not asked", async (_what, members) => {
        const h = hands({ seesOwnPage: () => true });
        h.rows.set(OUTCOME_KEY, JSON.stringify({ word: WORD, name: "alice", is: "made", ...members }));
        expect([await enrollment(h), h.asked]).toStrictEqual([{ is: "cancelled", cause: "not-made" }, []]);
    });
});

describe("dock/enrollment: an outcome that says no vault was made", () => {
    it.each(["taken", "held", "not-read", "no-secret", "not-made"] as EnrollCause[])("IS HANDED OUT ONCE, with its cause (%s) and no key, and ended with the answer: the chain is asked nothing", async (cause) => {
        const h = hands({ seesOwnPage: () => true });
        keepOutcome(h.kept, { word: WORD, name: "alice", is: "cancelled", cause });
        expect([await enrollment(h), outcomeOf(h.kept, WORD, "alice"), h.asked]).toStrictEqual([{ is: "cancelled", cause }, undefined, []]);
    });

    it("THE ROUND WAS ENDED AT THE NEW ACCOUNT'S FIRST TRANSACTION (`other-keys`), and the dock says that it was begun: handed out once with that cause and no key, and ended with the answer. The chain is asked nothing, though the transaction was begun", async () => {
        const h = hands({ seesOwnPage: () => true });
        keepOutcome(h.kept, { word: WORD, name: "alice", is: "cancelled", cause: "other-keys" });
        expect([await enrollmentBegun(h), outcomeOf(h.kept, WORD, "alice"), h.asked]).toStrictEqual([{ is: "cancelled", cause: "other-keys" }, undefined, []]);
    });
});

describe("dock/enrollment: an outcome that says a vault was made, with the new account's two public keys", () => {
    const made = (over: Parameters<typeof hands>[0]) => {
        const h = hands(over);
        keepOutcome(h.kept, madeFor(WORD, "alice"));
        return h;
    };
    const stays = (h: ReturnType<typeof hands>) => outcomeOf(h.kept, WORD, "alice")?.is;

    it("THE DOCK DOES NOT SAY THAT THE FIRST TRANSACTION WAS BEGUN: made, with the two keys as the bytes the outcome's text says, OWNER AS OWNER AND ACTIVE AS ACTIVE, and nothing else (the app the outcome names is not answered); the outcome stays, it is answered the same when asked again, and THE CHAIN IS ASKED NOTHING, though it holds the name under both keys", async () => {
        const h = made({ record: async () => record(OWNER, ACTIVE) });
        const [first, again] = [await enrollment(h), await enrollment(h)];
        expect([first, again]).toStrictEqual([
            { is: "made", owner: OWNER, active: ACTIVE },
            { is: "made", owner: OWNER, active: ACTIVE },
        ]);
        expect([stays(h), h.asked]).toEqual(["made", []]);
    });

    it.each([
        ["false", false],
        ["the text of true", "true"],
        ["the number one", 1],
        ["a time", NOW],
    ])("`begun` AS %s IS NOT THE DOCK'S WORD THAT IT WAS BEGUN: made, and the chain is asked nothing", async (_what, begun) => {
        const h = made({ record: async () => record(OWNER, ACTIVE) });
        expect([await enrollmentWith(h, { begun }), h.asked]).toStrictEqual([{ is: "made", owner: OWNER, active: ACTIVE }, []]);
    });

    it("BEGUN, AND THE CHAIN HOLDS NO RECORD OF THE NAME: sent, with the two keys; the outcome stays, the chain is asked again each time the dock asks, and only the chain was asked, for the name", async () => {
        const h = made({ record: async () => null });
        const [first, again] = [await enrollmentBegun(h), await enrollmentBegun(h)];
        expect([first, again]).toStrictEqual([
            { is: "sent", owner: OWNER, active: ACTIVE },
            { is: "sent", owner: OWNER, active: ACTIVE },
        ]);
        expect([stays(h), h.asked]).toEqual(["made", ["record alice", "record alice"]]);
    });

    it("BEGUN, AND THE CHAIN'S RECORD HOLDS BOTH KEYS, each as the first of its kind: active, with the same two keys", async () => {
        const h = made({ record: async () => record(OWNER, ACTIVE) });
        expect(await enrollmentBegun(h)).toStrictEqual({ is: "active", owner: OWNER, active: ACTIVE });
    });

    it.each([
        ["another owner key", record(new Uint8Array(56).fill(0x44), ACTIVE)],
        ["another signing key", record(OWNER, new Uint8Array(56).fill(0x44))],
        ["the two keys in each other's place", record(ACTIVE, OWNER)],
        ["the owner key as a later one of its kind", record(OWNER, ACTIVE, 1n, 0n)],
        ["the signing key as a later one of its kind", record(OWNER, ACTIVE, 0n, 1n)],
        ["a key one byte short of the outcome's", record(OWNER.subarray(0, 55), ACTIVE)],
    ])("BEGUN, AND THE CHAIN'S RECORD HOLDS %s: not active. Sent", async (_what, held) => {
        const h = made({ record: async () => held });
        expect(((await enrollmentBegun(h)) as { is?: string }).is).toBe("sent");
    });

    it("BEGUN, AND THE CHAIN COULD NOT BE ASKED FOR THE RECORD: not read. That is neither \"sent\" nor \"made\", and the outcome stays for the next question", async () => {
        const h = made({
            record: async () => {
                throw new Error("the account's record was not answered");
            },
        });
        expect([await enrollmentBegun(h), stays(h)]).toEqual([{ is: "not-read" }, "made"]);
    });

    it.each([
        ["the dock does not say that it was begun", {}],
        ["the dock says that it was begun", { begun: true }],
    ])("THE OUTCOME CARRIES WORDS (the first transaction was not applied), and %s: made, with the two keys and the words. THEY ARE TAKEN OFF THE OUTCOME WITH THE ANSWER, and it stays as made with its app and its two keys; the chain is asked nothing for that answer", async (_what, more) => {
        const h = made({ record: async () => record(OWNER, ACTIVE) });
        keepWords(h.kept, WORD, "alice", "the node said no");
        expect(await enrollmentWith(h, more)).toStrictEqual({ is: "made", owner: OWNER, active: ACTIVE, words: "the node said no" });
        expect([outcomeOf(h.kept, WORD, "alice"), h.asked]).toStrictEqual([{ word: WORD, name: "alice", is: "made", app: "shop", owner: OWNER, active: ACTIVE }, []]);
    });

    it("ASKED AGAIN AFTER THE WORDS WERE SAID: they are said no more. Made with no words where the dock does not say that it was begun; where it does, what the chain's record says", async () => {
        const h = made({ record: async () => null });
        keepWords(h.kept, WORD, "alice", "the node said no");
        await enrollment(h);
        expect([await enrollment(h), await enrollmentBegun(h), h.asked]).toStrictEqual([{ is: "made", owner: OWNER, active: ACTIVE }, { is: "sent", owner: OWNER, active: ACTIVE }, ["record alice"]]);
    });
});

describe("what is none of the dock's four questions, or names no round", () => {
    it.each([
        ["a word that is none", { type: "dock/enrollment", word: "a-word", name: "alice" }],
        ["a name that is no account's", { type: "dock/enrollment", word: WORD, name: "Alice!" }],
    ])("dock/enrollment with %s: not read, and nothing is looked at or asked", async (_what, ask) => {
        const h = hands();
        leaveNote(h.kept, { word: WORD, name: "alice", path: "/", app: "shop" },NOW);
        expect([await answerEnroll(ask, h.doors), h.rows.size, h.asked]).toEqual([{ is: "not-read" }, 1, []]);
    });

    it.each([["another type", { type: "dock/submit-proved" }], ["no type", {}], ["text", "dock/enrollment"], ["nothing", null]])("%s: answered nothing", async (_what, ask) => {
        const h = hands();
        expect([await answerEnroll(ask, h.doors), h.asked]).toEqual([undefined, []]);
    });
});
