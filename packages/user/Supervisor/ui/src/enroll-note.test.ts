// AN ENROLLMENT'S TWO HAND-OVERS IN THIS ORIGIN'S STORAGE (enroll-note.ts): the note the frame under the dock leaves
// for the sign-in page, and the outcome the sign-in page keeps for the frame, with the new account's two public keys
// where a vault was made. Each over a storage of the test's own.
import { describe, expect, it } from "vitest";

import { type ActivationNote, type EnrollOutcome, type Kept, endOutcome, endOutcomeFor, isWord, keepOutcome, keepWords, keyOf, leaveNote, madeKept, noteUntaken, outcomeOf, takeActivationNote, takeNote } from "./enroll-note";

/** Two rounds' words, made up here: 32 characters each. */
const WORD = "a".repeat(32);
const OTHER = "b".repeat(32);
const NOTE = { word: WORD, name: "alice", path: "/@shop/new", app: "shop" };
const NOTE_KEY = "psibase.enroll-note.v1";
const OUTCOME_KEY = "psibase.enroll-outcome.v1";
const NOW = 1_800_000_000_000;
/** A new account's two public keys: 56 bytes each, made up here (on no curve), and each as the text the vault's frame gives one in. */
const OWNER = new Uint8Array(56).fill(0x11);
const ACTIVE = new Uint8Array(56).fill(0x22);
const textOf = (bytes: Uint8Array) => Array.from(bytes, (byte) => byte.toString(16).padStart(2, "0")).join("");
const [OWNER_TEXT, ACTIVE_TEXT] = [textOf(OWNER), textOf(ACTIVE)];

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
    it("IS TAKEN ONCE: the sign-in page is handed the word, the name, the path and the app the round was begun for as they were left, and whoever takes again finds none", () => {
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
        ["no word", { name: "alice", path: "/", app: "shop", at: NOW }],
        ["a word that is none", { word: "a-word", name: "alice", path: "/", app: "shop", at: NOW }],
        ["no name", { word: WORD, path: "/", app: "shop", at: NOW }],
        ["a path that is no text", { word: WORD, name: "alice", path: 7, app: "shop", at: NOW }],
        ["no app", { word: WORD, name: "alice", path: "/", at: NOW }],
        ["an app that is no text", { word: WORD, name: "alice", path: "/", app: 7, at: NOW }],
        ["no time", { word: WORD, name: "alice", path: "/", app: "shop" }],
        ["a time that is text", { word: WORD, name: "alice", path: "/", app: "shop", at: String(NOW) }],
        ["a list", [WORD, "alice", "/", "shop"]],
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

describe("a public key from its text", () => {
    it.each([56, 59, 88, 91])("A WHOLE KEY OF %i BYTES, two small hex letters a byte: its bytes, each as the text says it", (length) => {
        const key = Uint8Array.from({ length }, (_, i) => (i * 7 + 3) % 256);
        expect(keyOf(textOf(key))).toStrictEqual(key);
    });

    it.each([
        ["one byte short of a key", "11".repeat(55)],
        ["one byte more than a key", "11".repeat(57)],
        ["a key and one letter", `${"11".repeat(56)}1`],
        ["capitals", "AB".repeat(56)],
        ["a letter that is no hex letter", `${"11".repeat(55)}1g`],
        ["a space inside", `${"11".repeat(55)} 1`],
    ])("WHAT IS NO WHOLE KEY'S TEXT (%s): no key", (_what, text) => {
        expect(keyOf(text)).toBeUndefined();
    });
});

describe("the outcome (the sign-in page -> the frame under the dock)", () => {
    /** A vault was made: as the sign-in page hands it to the writer, and as the reader hands it to the frame. */
    const MADE: EnrollOutcome<string> = { word: WORD, name: "alice", is: "made", app: "shop", owner: OWNER_TEXT, active: ACTIVE_TEXT };
    const MADE_READ: EnrollOutcome = { word: WORD, name: "alice", is: "made", app: "shop", owner: OWNER, active: ACTIVE };
    const TAKEN: EnrollOutcome<string> = { word: WORD, name: "alice", is: "cancelled", cause: "taken" };
    const lies = (rows: Map<string, string>) => JSON.parse(rows.get(OUTCOME_KEY) ?? "null") as unknown;

    it("A VAULT THAT WAS MADE IS KEPT WITH THE APP THE ROUND WAS BEGUN FOR AND THE NEW ACCOUNT'S TWO PUBLIC KEYS AS THE TEXT THEY CAME IN, and read back with that app and the keys' bytes: OWNER AS OWNER AND ACTIVE AS ACTIVE", () => {
        const { kept, rows } = storage();
        keepOutcome(kept, MADE);
        expect(lies(rows)).toEqual({ word: WORD, name: "alice", is: "made", app: "shop", owner: OWNER_TEXT, active: ACTIVE_TEXT });
        expect(outcomeOf(kept, WORD, "alice")).toStrictEqual(MADE_READ);
    });

    it.each([
        ["no keys (an outcome that says only that a vault was made, and for which app)", { app: "shop" }],
        ["the owner key alone", { app: "shop", owner: OWNER_TEXT }],
        ["the signing key alone", { app: "shop", active: ACTIVE_TEXT }],
        ["an owner key one byte short", { app: "shop", owner: OWNER_TEXT.slice(2), active: ACTIVE_TEXT }],
        ["a signing key one byte more than a key", { app: "shop", owner: OWNER_TEXT, active: `${ACTIVE_TEXT}22` }],
        ["a key in capitals", { app: "shop", owner: OWNER_TEXT, active: "AB".repeat(56) }],
        ["a key as a list of its bytes", { app: "shop", owner: Array.from(OWNER), active: ACTIVE_TEXT }],
        ["both keys and no app", { owner: OWNER_TEXT, active: ACTIVE_TEXT }],
        ["both keys and an app that is no text", { app: 7, owner: OWNER_TEXT, active: ACTIVE_TEXT }],
    ])("AN OUTCOME THAT SAYS A VAULT WAS MADE IS ONE ONLY WITH ITS APP AND TWO WHOLE KEYS. With %s it is no outcome at all: read as none, and not \"a vault was made is kept\"", (_what, members) => {
        const { kept, rows } = storage();
        rows.set(OUTCOME_KEY, JSON.stringify({ word: WORD, name: "alice", is: "made", ...members }));
        expect([outcomeOf(kept, WORD, "alice"), madeKept(kept)]).toEqual([undefined, false]);
    });

    it.each(["taken", "held", "not-read", "no-secret", "not-made"] as const)("A ROUND THAT MADE NO VAULT IS KEPT WITH ITS CAUSE (%s), NO KEY AND NO APP, and read as it was kept", (cause) => {
        const { kept, rows } = storage();
        // (Keys and an app handed to the writer beside such an outcome are not written.)
        keepOutcome(kept, { word: WORD, name: "alice", is: "cancelled", cause, app: "shop", owner: OWNER_TEXT, active: ACTIVE_TEXT } as EnrollOutcome<string>);
        expect(lies(rows)).toEqual({ word: WORD, name: "alice", is: "cancelled", cause });
        expect(outcomeOf(kept, WORD, "alice")).toStrictEqual({ word: WORD, name: "alice", is: "cancelled", cause });
    });

    it("KEYS AND AN APP THAT LIE BESIDE AN OUTCOME THAT SAYS NO VAULT WAS MADE ARE HANDED TO NOBODY: it is read with its cause and nothing else", () => {
        const { kept, rows } = storage();
        rows.set(OUTCOME_KEY, JSON.stringify({ ...TAKEN, app: "shop", owner: OWNER_TEXT, active: ACTIVE_TEXT }));
        expect(outcomeOf(kept, WORD, "alice")).toStrictEqual(TAKEN);
    });

    it("IS READ FOR ITS OWN WORD AND NAME, as it was kept, and stays until it is ended: another word, or another name, reads nothing, and so no key", () => {
        const { kept } = storage();
        keepOutcome(kept, MADE);
        expect([outcomeOf(kept, WORD, "alice"), outcomeOf(kept, WORD, "alice"), outcomeOf(kept, OTHER, "alice"), outcomeOf(kept, WORD, "bob")]).toEqual([MADE_READ, MADE_READ, undefined, undefined]);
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
        expect(outcomeOf(kept, WORD, "alice")).toEqual(MADE_READ);
        endOutcome(kept, WORD);
        expect([outcomeOf(kept, WORD, "alice"), rows.size]).toEqual([undefined, 0]);
    });

    it("ONE THAT SAYS A VAULT WAS MADE IS ENDED BY ITS NAME (the sign-in page, for a new round of that name), whichever round's it is: kept under another round's word, it is gone, read by nobody, and no \"a vault was made is kept\"", () => {
        const { kept, rows } = storage();
        keepOutcome(kept, { ...MADE, word: OTHER });
        endOutcomeFor(kept, "alice");
        expect([rows.size, outcomeOf(kept, OTHER, "alice"), madeKept(kept)]).toEqual([0, undefined, false]);
    });

    it("ONE THAT SAYS NO VAULT WAS MADE IS LEFT AS IT LIES BY AN END BY NAME: it names no key, and its round is still read its cause", () => {
        const { kept, rows } = storage();
        keepOutcome(kept, TAKEN);
        const lay = rows.get(OUTCOME_KEY);
        endOutcomeFor(kept, "alice");
        expect([rows.get(OUTCOME_KEY) === lay, outcomeOf(kept, WORD, "alice")]).toEqual([true, TAKEN]);
    });

    it("ANOTHER NAME'S OUTCOME IS LEFT AS IT LIES BY AN END BY NAME: it is read as it was kept, with its two keys", () => {
        const { kept, rows } = storage();
        keepOutcome(kept, MADE);
        const lay = rows.get(OUTCOME_KEY);
        endOutcomeFor(kept, "bob");
        expect([rows.get(OUTCOME_KEY) === lay, outcomeOf(kept, WORD, "alice")]).toEqual([true, MADE_READ]);
    });

    /** The words a new account's first transaction was turned down in, made up here. */
    const SAID = "shop: alice has nothing to confirm";

    it("THE WORDS A NEW ACCOUNT'S FIRST TRANSACTION WAS TURNED DOWN IN ARE SET ON THE OUTCOME THAT SAYS A VAULT WAS MADE FOR THE ROUND, and read back as they were said, WITH ITS APP AND ITS TWO KEYS AS THEY LAY; taken off, it lies and is read as it did before them", () => {
        const { kept, rows } = storage();
        keepOutcome(kept, MADE);
        keepWords(kept, WORD, "alice", SAID);
        const worded = [lies(rows), outcomeOf(kept, WORD, "alice")];
        keepWords(kept, WORD, "alice", undefined);
        expect([worded, lies(rows), outcomeOf(kept, WORD, "alice")]).toStrictEqual([[{ ...MADE, words: SAID }, { ...MADE_READ, words: SAID }], { ...MADE }, MADE_READ]);
    });

    it("ONE THAT SAYS A VAULT WAS MADE AND CARRIES THE WORDS A FIRST TRANSACTION WAS TURNED DOWN IN IS ENDED BY ITS NAME AS ONE WITHOUT WORDS IS: nothing lies under the outcome's name after it, so the words lie nowhere; it is read by nobody, and no \"a vault was made is kept\"", () => {
        const { kept, rows } = storage();
        keepOutcome(kept, MADE);
        keepWords(kept, WORD, "alice", SAID);
        const worded = outcomeOf(kept, WORD, "alice");
        endOutcomeFor(kept, "alice");
        expect([worded, rows.size, outcomeOf(kept, WORD, "alice"), madeKept(kept)]).toEqual([{ ...MADE_READ, words: SAID }, 0, undefined, false]);
    });

    it("WORDS THAT LIE THERE AND ARE NO TEXT are handed to nobody: the outcome is read as made, with none", () => {
        const { kept, rows } = storage();
        rows.set(OUTCOME_KEY, JSON.stringify({ ...MADE, words: 7 }));
        expect(outcomeOf(kept, WORD, "alice")).toStrictEqual(MADE_READ);
    });

    it.each([
        ["none is kept at all", undefined],
        ["the one kept is another round's", { ...MADE, word: OTHER }],
        ["the one kept is another name's", { ...MADE, name: "bob" }],
        ["the one kept says no vault was made", TAKEN],
        ["the one kept says a vault was made, with an owner key one byte short", { ...MADE, owner: OWNER_TEXT.slice(2) }],
        ["the one kept says a vault was made, and names no app", { word: WORD, name: "alice", is: "made", owner: OWNER_TEXT, active: ACTIVE_TEXT }],
    ])("THE WORDS' WRITER WRITES NOTHING WHERE NO OUTCOME SAYS A VAULT WAS MADE FOR THIS WORD AND NAME (%s): what lies there stays as it lay, whether words are given or none", (_what, found) => {
        const { kept, rows } = storage();
        if (found) rows.set(OUTCOME_KEY, JSON.stringify(found));
        const lay = rows.get(OUTCOME_KEY);
        keepWords(kept, WORD, "alice", SAID);
        const afterWords = rows.get(OUTCOME_KEY);
        keepWords(kept, WORD, "alice", undefined);
        expect([afterWords, rows.get(OUTCOME_KEY)]).toEqual([lay, lay]);
    });

    it("A BROWSER THAT REFUSES THE WORDS' WRITE: nothing fails for the page that asked", () => {
        const { kept, rows } = storage(true);
        rows.set(OUTCOME_KEY, JSON.stringify(MADE));
        expect(() => keepWords(kept, WORD, "alice", SAID)).not.toThrow();
    });

    it("CANCELLED BECAUSE THE CHAIN'S RECORD HOLDS OTHER KEYS (`other-keys`): kept and read as that cause", () => {
        const { kept } = storage();
        const OTHER_KEYS: EnrollOutcome<string> = { word: WORD, name: "alice", is: "cancelled", cause: "other-keys" };
        keepOutcome(kept, OTHER_KEYS);
        expect(outcomeOf(kept, WORD, "alice")).toEqual(OTHER_KEYS);
    });

    it.each([
        ["a cause that is none of the six", { word: WORD, name: "alice", is: "cancelled", cause: "elsewhere" }],
        ["the cause the frame says by itself of a note nobody took, which no page keeps", { word: WORD, name: "alice", is: "cancelled", cause: "kept-apart" }],
        ["no cause", { word: WORD, name: "alice", is: "cancelled" }],
        ["a state that is neither", { word: WORD, name: "alice", is: "active", app: "shop", owner: OWNER_TEXT, active: ACTIVE_TEXT }],
        ["text that is no record", "made"],
    ])("WHAT LIES UNDER THE OUTCOME'S NAME AND IS NO OUTCOME (%s) is read as none", (_what, found) => {
        const { kept, rows } = storage();
        rows.set(OUTCOME_KEY, typeof found === "string" ? found : JSON.stringify(found));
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

// WHAT DOES NOT COMPILE. Held by the forced type check, which reads this file (the package's `typecheck`): the marked
// line below is an error, and a marked line that stops being one is itself an error there (an unused
// `@ts-expect-error`). NEVER RUN: a test run checks no types.
const _doesNotCompile = (kept: Kept, made: EnrollOutcome<string> & { is: "made" }): void => {
    // @ts-expect-error THE OUTCOME'S WRITER WRITES NO WORDS, AND IS HANDED NONE. FAULT (`words?: string` in what the writer is handed): the type check is red at this line.
    keepOutcome(kept, { ...made, words: "shop: alice has nothing to confirm" });
};
