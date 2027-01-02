// AN ENROLLMENT'S TWO HAND-OVERS IN THIS ORIGIN'S STORAGE (enroll-note.ts): the note the frame under the dock leaves
// for the sign-in page, and the outcome the sign-in page keeps for the frame. Each over a storage of the test's own.
import { describe, expect, it } from "vitest";

import { type ActivationNote, type EnrollOutcome, type Kept, endOutcome, isWord, keepOutcome, leaveNote, madeKept, noteUntaken, outcomeOf, takeActivationNote, takeNote } from "./enroll-note";

/** Two rounds' words, made up here: 32 characters each. */
const WORD = "a".repeat(32);
const OTHER = "b".repeat(32);
const NOTE = { word: WORD, name: "alice", path: "/@shop/new" };
const NOTE_KEY = "psibase.enroll-note.v1";
const OUTCOME_KEY = "psibase.enroll-outcome.v1";
const NOW = 1_800_000_000_000;

/** A storage, and what lies in it by name. `refuses`: every write fails, as a browser that gives a document no storage has it. */
const storage = (refuses = false) => {
    const rows = new Map<string, string>();
    const kept: Kept = {
        getItem: (key) => rows.get(key) ?? null,
        setItem: (key, value) => {
            if (refuses) throw new Error("the browser refused the write");
            rows.set(key, value);
        },
        removeItem: (key) => void rows.delete(key),
    };
    return { kept, rows };
};

describe("a round's word", () => {
    it("IS 32 CHARACTERS OF 16 BYTES WRITTEN OUT, and nothing else is one: not a shorter or longer text, not capitals, not another alphabet, not a number, not nothing", () => {
        expect([WORD, "0123456789abcdef0123456789abcdef"].map(isWord)).toEqual([true, true]);
        expect(["a".repeat(31), "a".repeat(33), "A".repeat(32), "g".repeat(32), "", 7, null, undefined].map(isWord)).toEqual(Array(8).fill(false));
    });
});

describe("the note (the frame under the dock -> the sign-in page)", () => {
    it("IS TAKEN ONCE: the sign-in page is handed the word, the name and the path as they were left, and whoever takes again finds none", () => {
        const { kept, rows } = storage();
        expect(leaveNote(kept, NOTE, NOW)).toBe(true);
        expect([takeNote(kept, NOW + 1), takeNote(kept, NOW + 2), rows.size]).toEqual([NOTE, undefined, 0]);
    });

    it("ONLY WITHIN A MINUTE OF BEING LEFT: a note taken a minute later is handed to nobody, and is gone all the same", () => {
        const { kept, rows } = storage();
        leaveNote(kept, NOTE, NOW);
        expect([takeNote(kept, NOW + 60_000), rows.size]).toEqual([undefined, 0]);
        leaveNote(kept, NOTE, NOW);
        expect(takeNote(kept, NOW + 59_999)).toEqual(NOTE);
    });

    it.each([
        ["no word", { name: "alice", path: "/", at: NOW }],
        ["a word that is none", { word: "a-word", name: "alice", path: "/", at: NOW }],
        ["no name", { word: WORD, path: "/", at: NOW }],
        ["a path that is no text", { word: WORD, name: "alice", path: 7, at: NOW }],
        ["no time", { word: WORD, name: "alice", path: "/" }],
        ["a time that is text", { word: WORD, name: "alice", path: "/", at: String(NOW) }],
        ["a list", [WORD, "alice", "/"]],
        ["text that is no record", "alice"],
    ])("WHAT LIES UNDER THE NOTE'S NAME AND IS NO WHOLE NOTE (%s) is handed to nobody, and is gone after the take", (_what, lies) => {
        const { kept, rows } = storage();
        rows.set(NOTE_KEY, typeof lies === "string" ? lies : JSON.stringify(lies));
        expect([takeNote(kept, NOW), rows.size]).toEqual([undefined, 0]);
    });

    it("A BROWSER THAT REFUSES THE WRITE: the frame is told that the note was not left", () => {
        expect(leaveNote(storage(true).kept, NOTE, NOW)).toBe(false);
    });

    it("THE FRAME'S LOOK AT ITS OWN NOTE: still there for its word at any age, it was taken by nobody, and is taken back with the look; another round's note is not this round's and stays for its page; and no note is no note", () => {
        const { kept, rows } = storage();
        leaveNote(kept, NOTE, NOW);
        expect([noteUntaken(kept, OTHER), rows.size]).toEqual([false, 1]);
        expect([noteUntaken(kept, WORD), rows.size, noteUntaken(kept, WORD)]).toEqual([true, 0, false]);
        // (A note the sign-in page took is not there for the frame's look.)
        leaveNote(kept, NOTE, NOW);
        takeNote(kept, NOW);
        expect(noteUntaken(kept, WORD)).toBe(false);
    });
});

describe("the note of a new account's first transaction (the round's note, and a digest)", () => {
    /** A digest, made up here: 64 characters. */
    const WITH_DIGEST: ActivationNote = { ...NOTE, digest: "d".repeat(64) };

    it("IS TAKEN ONCE BY ITS OWN READER, whole: the word, the name, the path and the digest as they were left; whoever takes again finds none", () => {
        const { kept, rows } = storage();
        leaveNote(kept, WITH_DIGEST, NOW);
        expect([takeActivationNote(kept, NOW + 1), takeActivationNote(kept, NOW + 2), rows.size]).toEqual([WITH_DIGEST, undefined, 0]);
    });

    it("EACH READER IS HANDED ONLY ITS OWN KIND OF NOTE, and the other kind is gone with the take all the same: an enrollment's reader nothing of a note with a digest, this reader nothing of a note without one", () => {
        const { kept, rows } = storage();
        leaveNote(kept, WITH_DIGEST, NOW);
        expect([takeNote(kept, NOW), rows.size]).toEqual([undefined, 0]);
        leaveNote(kept, NOTE, NOW);
        expect([takeActivationNote(kept, NOW), rows.size]).toEqual([undefined, 0]);
    });

    it("A DIGEST THAT IS NO TEXT makes a note of neither kind: handed to nobody", () => {
        const { kept, rows } = storage();
        rows.set(NOTE_KEY, JSON.stringify({ ...NOTE, digest: 7, at: NOW }));
        const first = takeActivationNote(kept, NOW);
        rows.set(NOTE_KEY, JSON.stringify({ ...NOTE, digest: 7, at: NOW }));
        expect([first, takeNote(kept, NOW)]).toEqual([undefined, undefined]);
    });
});

describe("the outcome (the sign-in page -> the frame under the dock)", () => {
    const MADE: EnrollOutcome = { word: WORD, name: "alice", is: "made" };
    const TAKEN: EnrollOutcome = { word: WORD, name: "alice", is: "cancelled", cause: "taken" };

    it("IS READ FOR ITS OWN WORD AND NAME, as it was kept, and stays until it is ended: another word, or another name, reads nothing", () => {
        const { kept } = storage();
        keepOutcome(kept, TAKEN);
        expect([outcomeOf(kept, WORD, "alice"), outcomeOf(kept, WORD, "alice"), outcomeOf(kept, OTHER, "alice"), outcomeOf(kept, WORD, "bob")]).toEqual([TAKEN, TAKEN, undefined, undefined]);
    });

    it("A NEW ROUND'S OUTCOME TAKES THE PLACE OF THE LAST: the earlier round's is read no more", () => {
        const { kept } = storage();
        keepOutcome(kept, MADE);
        keepOutcome(kept, { word: OTHER, name: "bob", is: "cancelled", cause: "not-made" });
        expect([outcomeOf(kept, WORD, "alice"), outcomeOf(kept, OTHER, "bob")]).toEqual([undefined, { word: OTHER, name: "bob", is: "cancelled", cause: "not-made" }]);
    });

    it("IS ENDED BY ITS OWN WORD ONLY: another round's end leaves it, and its own takes it out", () => {
        const { kept, rows } = storage();
        keepOutcome(kept, MADE);
        endOutcome(kept, OTHER);
        expect(outcomeOf(kept, WORD, "alice")).toEqual(MADE);
        endOutcome(kept, WORD);
        expect([outcomeOf(kept, WORD, "alice"), rows.size]).toEqual([undefined, 0]);
    });

    it("MADE, WITH THE WORDS A NEW ACCOUNT'S FIRST TRANSACTION WAS TURNED DOWN IN: kept and read as they were said; words that are no text are read as made with none; and a later `made` without words takes their place", () => {
        const { kept, rows } = storage();
        const SAID: EnrollOutcome = { ...MADE, words: "shop: alice has nothing to confirm" };
        keepOutcome(kept, SAID);
        const read = [outcomeOf(kept, WORD, "alice")];
        keepOutcome(kept, MADE);
        read.push(outcomeOf(kept, WORD, "alice"));
        rows.set(OUTCOME_KEY, JSON.stringify({ ...MADE, words: 7 }));
        read.push(outcomeOf(kept, WORD, "alice"));
        expect(read).toStrictEqual([SAID, MADE, MADE]);
    });

    it("CANCELLED BECAUSE THE CHAIN'S RECORD HOLDS OTHER KEYS (`other-keys`): kept and read as that cause", () => {
        const { kept } = storage();
        const OTHER_KEYS: EnrollOutcome = { word: WORD, name: "alice", is: "cancelled", cause: "other-keys" };
        keepOutcome(kept, OTHER_KEYS);
        expect(outcomeOf(kept, WORD, "alice")).toEqual(OTHER_KEYS);
    });

    it.each([
        ["a cause that is none of the six", { word: WORD, name: "alice", is: "cancelled", cause: "kept-apart" }],
        ["no cause", { word: WORD, name: "alice", is: "cancelled" }],
        ["a state that is neither", { word: WORD, name: "alice", is: "active" }],
        ["text that is no record", "made"],
    ])("WHAT LIES UNDER THE OUTCOME'S NAME AND IS NO OUTCOME (%s) is read as none", (_what, lies) => {
        const { kept, rows } = storage();
        rows.set(OUTCOME_KEY, typeof lies === "string" ? lies : JSON.stringify(lies));
        expect(outcomeOf(kept, WORD, "alice")).toBeUndefined();
    });

    it("WHETHER AN OUTCOME THAT SAYS A VAULT WAS MADE IS KEPT (what the sign-in page spares a guest session for): while one is; not once it is ended, not where the kept outcome says none was made, and not where none is kept", () => {
        const { kept } = storage();
        const said = [madeKept(kept)];
        keepOutcome(kept, MADE);
        said.push(madeKept(kept));
        endOutcome(kept, WORD);
        said.push(madeKept(kept));
        keepOutcome(kept, MADE);
        keepOutcome(kept, { word: OTHER, name: "alice", is: "cancelled", cause: "held" });
        said.push(madeKept(kept));
        expect(said).toEqual([false, true, false, false]);
    });
});
