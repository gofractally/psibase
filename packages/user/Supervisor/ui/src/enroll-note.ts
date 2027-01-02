// AN ENROLLMENT'S TWO HAND-OVERS IN THIS ORIGIN'S STORAGE.
//
// The sign-up app, in front in the dock, asks the dock to have a passkey and a vault made for a new name. The dock
// asks this origin's frame under its page to begin (host/enroll.ts), and the tab leaves for this origin's sign-in
// page, which sends it on to the vault's page and, when it is back, returns it to the dock. Two things cross between
// the frame and the sign-in page, each once and one way, and both rest here:
//
//   THE NOTE     frame -> sign-in page: the round's word, the new name, and where in the dock the tab goes back to.
//                The sign-in page has a passkey made for a new name ONLY for a note it takes here: an address names a
//                round, and makes nothing by itself. Written by `leaveNote`, taken once by `takeNote`.
//   THE OUTCOME  sign-in page -> frame: what became of the round, under its word. Written by `keepOutcome`, read by
//                `outcomeOf`. One is kept: a new round's takes the place of the last.
//
// EACH HAS ONE WRITER AND ONE READER, and nothing else writes or reads either name.
//
// NEITHER CROSSES WHERE A BROWSER KEEPS A FRAMED ORIGIN'S STORAGE APART FROM ITS PAGES (signed-mark.ts). The sign-in
// page then finds no note: it has nothing made and sends the tab back. The frame finds the note it left still there
// (`noteUntaken`) and says so: the round ends in words, before any passkey is made.
//
// No key, no token and no secret is in either: a word of 16 random bytes that names the round, an account's name, a
// path of the dock, and what became of the round.
//
// A NEW ACCOUNT'S FIRST TRANSACTION GOES BY THE SAME TWO (sign-in/activate-round.ts). Its note is the round's note
// with one member more, the digest of what the app asked to have sent (./activation-digest.ts); `takeNote` hands on
// only a note without one and `takeActivationNote` only a note with one, so neither step acts on the other's note.
// Its outcome is the round's, under the round's word: `made` with `words` where the transaction was not applied,
// and `cancelled` with one cause of its own (`other-keys`). A digest is no secret either.

/** The storage both sides are handed: this origin's, as the document that asks sees it. */
export type Kept = Pick<Storage, "getItem" | "setItem" | "removeItem">;

const NOTE_KEY = "psibase.enroll-note.v1";
const OUTCOME_KEY = "psibase.enroll-outcome.v1";
/** How long a note waits to be taken: the tab goes to the sign-in page at once. */
const FRESH_MS = 60_000;

/** A round's word as it is written: 16 random bytes, 32 characters. It names the round to both sides and opens nothing. */
export const isWord = (word: unknown): word is string => typeof word === "string" && /^[0-9a-f]{32}$/.test(word);

export interface EnrollNote {
    word: string;
    /** The new account's name. */
    name: string;
    /** Where in the dock the tab goes back to. */
    path: string;
}

/** The note of a new account's first transaction: the round's note, and the digest of what the app asked to have sent (./activation-digest.ts). */
export interface ActivationNote extends EnrollNote {
    digest: string;
}

/**
 * WHY A ROUND MADE NO VAULT, as the sign-in page learns it from the vault's page:
 *   taken      the chain says the name is an account's;
 *   held       this browser already holds the name;
 *   not-read   the chain did not say whether the name is an account's;
 *   no-secret  the device made a passkey that cannot give the secret the keys are made from;
 *   not-made   anything else: the person gave it up, or the making did not finish.
 * AND WHY A ROUND WHOSE VAULT WAS MADE ENDS ALL THE SAME, as the sign-in page reads it from the chain:
 *   other-keys the chain's record of the name holds keys that are not the two of this passkey, each the first of its kind.
 */
export const CAUSES = ["taken", "held", "not-read", "no-secret", "not-made", "other-keys"] as const;
export type EnrollCause = (typeof CAUSES)[number];

/** (`words`, on `made`: the new account's first transaction was not applied, and these are the words it was said in.) */
export type EnrollOutcome = { word: string; name: string } & ({ is: "made"; words?: string } | { is: "cancelled"; cause: EnrollCause });

const read = (kept: Kept, key: string): Record<string, unknown> | undefined => {
    try {
        const found = JSON.parse(kept.getItem(key) ?? "null") as unknown;
        return typeof found === "object" && found !== null ? (found as Record<string, unknown>) : undefined;
    } catch {
        return undefined;
    }
};
const drop = (kept: Kept, key: string): void => {
    try {
        kept.removeItem(key);
    } catch {
        // No storage: nothing was there to take out.
    }
};

/** THE NOTE'S WRITER (the frame under the dock's page, asked to begin). Whether it was left. */
export const leaveNote = (kept: Kept, note: EnrollNote | ActivationNote, now: number): boolean => {
    try {
        kept.setItem(NOTE_KEY, JSON.stringify({ word: note.word, name: note.name, path: note.path, ...("digest" in note ? { digest: note.digest } : {}), at: now }));
        return true;
    } catch {
        return false;
    }
};

/**
 * THE NOTE'S READER (the sign-in page, at an address that names a round): the note, ONCE. Whatever is kept under the
 * name is gone after this; only a whole note that was left within the last minute is handed on.
 */
const taken = (kept: Kept, now: number): (EnrollNote & { digest?: unknown }) | undefined => {
    const note = read(kept, NOTE_KEY);
    drop(kept, NOTE_KEY);
    if (!note || !isWord(note.word) || typeof note.name !== "string" || typeof note.path !== "string" || typeof note.at !== "number") return undefined;
    return now - note.at < FRESH_MS ? { word: note.word, name: note.name, path: note.path, digest: note.digest } : undefined;
};

/** AN ENROLLMENT'S NOTE, for its step (sign-in/enroll-round.ts): the note taken, where it carries no digest. One that carries a digest is gone with the take, and is handed to nobody. */
export const takeNote = (kept: Kept, now: number): EnrollNote | undefined => {
    const note = taken(kept, now);
    return note && note.digest === undefined ? { word: note.word, name: note.name, path: note.path } : undefined;
};

/** THE NOTE OF A NEW ACCOUNT'S FIRST TRANSACTION, for its step (sign-in/activate-round.ts): the note taken, where it carries a digest. One that carries none is gone with the take, and is handed to nobody. */
export const takeActivationNote = (kept: Kept, now: number): ActivationNote | undefined => {
    const note = taken(kept, now);
    return note && typeof note.digest === "string" ? { word: note.word, name: note.name, path: note.path, digest: note.digest } : undefined;
};

/**
 * THE FRAME'S LOOK AT THE NOTE IT LEFT FOR `word`: whether it is still there, which is that no sign-in page took it.
 * The note is taken back with the look. (The note's age is not asked: a note nobody took is untaken at any age.)
 */
export const noteUntaken = (kept: Kept, word: string): boolean => {
    if (read(kept, NOTE_KEY)?.word !== word) return false;
    drop(kept, NOTE_KEY);
    return true;
};

/** THE OUTCOME'S WRITER (the sign-in page, as the tab comes back from the vault's page): it takes the place of whatever outcome was kept. */
export const keepOutcome = (kept: Kept, outcome: EnrollOutcome): void => {
    try {
        kept.setItem(OUTCOME_KEY, JSON.stringify(outcome.is === "made" ? { word: outcome.word, name: outcome.name, is: "made", ...(outcome.words !== undefined ? { words: outcome.words } : {}) } : { word: outcome.word, name: outcome.name, is: "cancelled", cause: outcome.cause }));
    } catch {
        // Not kept: the frame finds no outcome for the round, and says that no vault was made for it.
    }
};

/** THE OUTCOME'S READER (the frame, asked what became of a round): the outcome kept for this very word and name, or nothing. It stays. */
export const outcomeOf = (kept: Kept, word: string, name: string): EnrollOutcome | undefined => {
    const found = read(kept, OUTCOME_KEY);
    if (!found || found.word !== word || found.name !== name) return undefined;
    if (found.is === "made") return { word, name, is: "made", ...(typeof found.words === "string" ? { words: found.words } : {}) };
    return found.is === "cancelled" && (CAUSES as readonly unknown[]).includes(found.cause) ? { word, name, is: "cancelled", cause: found.cause as EnrollCause } : undefined;
};

/**
 * THE OUTCOME'S END, by the frame that read it: the outcome of `word` is kept no longer. It goes when it was handed
 * out as cancelled, once; and when the vault's frame gives neither of the new account's two keys for a vault that
 * was made (host/enroll.ts `noKeysCame`). (And a new round's outcome takes its place: `keepOutcome`.) Another
 * round's outcome is left as it is.
 */
export const endOutcome = (kept: Kept, word: string): void => {
    if (read(kept, OUTCOME_KEY)?.word === word) drop(kept, OUTCOME_KEY);
};

/**
 * WHETHER AN OUTCOME THAT SAYS A VAULT WAS MADE IS KEPT, of any round: the sign-in page asks, and spares the guest
 * session of a passkey that has no account yet only while it is (main.ts `begin`). That session is what the frame
 * reads the new account's record with.
 */
export const madeKept = (kept: Kept): boolean => read(kept, OUTCOME_KEY)?.is === "made";
