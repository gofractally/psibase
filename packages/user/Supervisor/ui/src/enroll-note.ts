// AN ENROLLMENT'S TWO HAND-OVERS IN THIS ORIGIN'S STORAGE.
//
// The sign-up app, in front in the dock, asks the dock to have a passkey and a vault made for a new name. The dock
// asks this origin's frame under its page to begin (host/enroll.ts), and the tab leaves for this origin's sign-in
// page, which sends it on to the vault's page and, when it is back, returns it to the dock. Two things cross between
// the frame and the sign-in page, each one way, both in localStorage, and both rest here:
//
//   THE NOTE     frame -> sign-in page: the round's word, the new name, the app the round was begun for (the dock's
//                word of which app asked), and where in the dock the tab goes back to. The sign-in page has a passkey
//                made for a new name ONLY for a note it takes here: an address names a round, and makes nothing by
//                itself.
//   THE OUTCOME  sign-in page -> frame: what became of the round, under its word; and, where a vault was made, the
//                app the note named and the new account's two PUBLIC keys, as the vault's frame in the sign-in page
//                described them to that page.
//
// WHO WRITES, READS AND REMOVES EACH (nothing else touches either name):
//   the note     written by the frame, asked to begin (`leaveNote`); read and removed by the sign-in page, whatever
//                lies there (`takeNote`); read by the frame when it is asked what became of a round that has no
//                outcome, and removed by it where the note is still that round's (`noteUntaken`).
//   the outcome  written by the sign-in page (`keepOutcome`); read by the frame (`outcomeOf`) and, only for whether
//                one that says a vault was made is kept, by the sign-in page (`madeKept`); removed by the frame, as it
//                says a cancelled one (`endOutcome`), and by the sign-in page, ONE THAT SAYS A VAULT WAS MADE FOR A
//                NAME, once it has taken a new round's note for that name and before it sends the visitor to the
//                vault's page (`endOutcomeFor`). One that says no vault was made is removed by the frame alone.
// ONE OF EACH IS KEPT: what a later round writes takes the place of an earlier round's, whichever tab began it.
//
// A BROWSER KEEPS A FRAMED ORIGIN'S STORAGE IN ONE OF THREE WAYS (signed-mark.ts). What becomes of a round in each:
//   IT SHARES BOTH       (localStorage and the databases, with the origin's pages.) The round goes on.
//   IT SHARES localStorage AND KEEPS THE DATABASES APART
//                        The round goes on just the same: the note, the outcome and the two keys are all in
//                        localStorage, and nothing of a round crosses in a database of this origin.
//   IT KEEPS BOTH APART  Nobody takes the note. The sign-in page finds none: it has nothing made and sends the tab
//                        back. The frame finds the note it left still there (`noteUntaken`) and says so: the round
//                        ends in words, before any passkey is made.
//
// NO PRIVATE KEY, NO TOKEN AND NO SECRET IS IN EITHER: a word of 16 random bytes that names the round, an account's
// name, an app's name, a path of the dock, what became of the round, and two public keys.
import { hexToBytes } from "@noble/hashes/utils";

import { KEY_LENGTHS, bytesExactly } from "../../../Vault/ui/src/keystore-wire";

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
    /** The app the round was begun for: the dock's word of which app asked it to begin. */
    app: string;
}

/**
 * WHY A ROUND MADE NO VAULT, as the sign-in page learns it from the vault's page:
 *   taken      the chain says the name is an account's;
 *   held       this browser already holds the name;
 *   not-read   the chain did not say whether the name is an account's;
 *   no-secret  the device made a passkey that cannot give the secret the keys are made from;
 *   not-made   anything else: the person gave it up, or the making did not finish.
 */
export const CAUSES = ["taken", "held", "not-read", "no-secret", "not-made"] as const;
export type EnrollCause = (typeof CAUSES)[number];

/**
 * WHAT BECAME OF A ROUND. Where a vault was made, the new account's two public keys are with it: AS TEXT in what the
 * sign-in page hands the writer (`EnrollOutcome<string>`: the vault's own text of each, kept as it came), AS BYTES in
 * what the reader hands the frame (each as the chain holds a key, its SubjectPublicKeyInfo bytes). AND THE APP THE
 * ROUND WAS BEGUN FOR, as the note named it (`app`). A round that made no vault keeps no app: nothing reads one of it.
 */
export type EnrollOutcome<Key = Uint8Array> = { word: string; name: string } & ({ is: "made"; app: string; owner: Key; active: Key } | { is: "cancelled"; cause: EnrollCause });

/**
 * A PUBLIC KEY FROM ITS TEXT: two small hex letters a byte, which is how the vault's frame describes a key to the
 * sign-in page and how the outcome keeps one. The key's bytes ONLY WHERE THE TEXT IS A WHOLE KEY, of a length a key
 * has (Vault ui keystore-wire.ts `KEY_LENGTHS`, held by that file's reader of a key's bytes). Nothing for anything
 * else: what is no text, text that is not all such pairs, a length no key has.
 */
export const keyOf = (text: unknown): Uint8Array | undefined => {
    if (typeof text !== "string" || !/^(?:[0-9a-f]{2})+$/.test(text)) return undefined;
    const bytes = hexToBytes(text);
    try {
        return bytesExactly(bytes, KEY_LENGTHS, "a public key");
    } catch {
        // (Whole bytes, of a length no key has.)
        return undefined;
    }
};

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
export const leaveNote = (kept: Kept, note: EnrollNote, now: number): boolean => {
    try {
        kept.setItem(NOTE_KEY, JSON.stringify({ word: note.word, name: note.name, path: note.path, app: note.app, at: now }));
        return true;
    } catch {
        return false;
    }
};

/**
 * THE NOTE'S READER (the sign-in page, at an address that names a round): the note, ONCE. Whatever is kept under the
 * name is gone after this; only a whole note that was left within the last minute is handed on. (WHOLE: with its
 * app too. What lies there without one is no note, and no other form of a note is read.)
 */
export const takeNote = (kept: Kept, now: number): EnrollNote | undefined => {
    const note = read(kept, NOTE_KEY);
    drop(kept, NOTE_KEY);
    if (!note || !isWord(note.word) || typeof note.name !== "string" || typeof note.path !== "string" || typeof note.app !== "string" || typeof note.at !== "number") return undefined;
    return now - note.at < FRESH_MS ? { word: note.word, name: note.name, path: note.path, app: note.app } : undefined;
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

/**
 * THE OUTCOME'S WRITER (the sign-in page: as the tab comes back from the vault's page, or where the visitor could not
 * be sent there): it takes the place of whatever outcome was kept. The two keys of a vault that was made are kept as
 * the text they came in, `owner` under that name and `active` under that, and the round's app beside them.
 */
export const keepOutcome = (kept: Kept, outcome: EnrollOutcome<string>): void => {
    try {
        kept.setItem(
            OUTCOME_KEY,
            JSON.stringify(
                outcome.is === "made"
                    ? { word: outcome.word, name: outcome.name, is: "made", app: outcome.app, owner: outcome.owner, active: outcome.active }
                    : { word: outcome.word, name: outcome.name, is: "cancelled", cause: outcome.cause },
            ),
        );
    } catch {
        // Not kept: the frame finds no outcome for the round, and says that no vault was made for it.
    }
};

/**
 * WHAT LIES UNDER THE OUTCOME'S NAME, AS ONE THAT SAYS A VAULT WAS MADE: its app and its two keys. IT IS ONE ONLY WITH
 * AN APP AND WITH BOTH KEYS, EACH WHOLE (`keyOf`): with no app, one key, a key that is not whole, or none, what lies
 * there is no outcome at all, and no other form of one is read.
 */
const madeIn = (found: Record<string, unknown> | undefined): { app: string; owner: Uint8Array; active: Uint8Array } | undefined => {
    if (found?.is !== "made" || typeof found.app !== "string") return undefined;
    const [owner, active] = [keyOf(found.owner), keyOf(found.active)];
    return owner && active ? { app: found.app, owner, active } : undefined;
};

/** THE OUTCOME'S READER (the frame, asked what became of a round): the outcome kept for this very word and name, or nothing. It stays. */
export const outcomeOf = (kept: Kept, word: string, name: string): EnrollOutcome | undefined => {
    const found = read(kept, OUTCOME_KEY);
    if (!found || found.word !== word || found.name !== name) return undefined;
    const made = madeIn(found);
    if (made) return { word, name, is: "made", app: made.app, owner: made.owner, active: made.active };
    return found.is === "cancelled" && (CAUSES as readonly unknown[]).includes(found.cause) ? { word, name, is: "cancelled", cause: found.cause as EnrollCause } : undefined;
};

/**
 * THE OUTCOME'S END, by the frame that read it: the outcome of `word` is kept no longer. It goes when it was handed
 * out as cancelled, once. (One that says a vault was made stays until a new round's outcome takes its place,
 * `keepOutcome`, or a new round for its name begins on the sign-in page, `endOutcomeFor`.) Another round's outcome
 * is left as it is.
 */
export const endOutcome = (kept: Kept, word: string): void => {
    if (read(kept, OUTCOME_KEY)?.word === word) drop(kept, OUTCOME_KEY);
};

/**
 * THE OUTCOME'S END BY NAME, by the sign-in page that has taken a round's note for `name` and is about to send the
 * visitor to the vault's page: AN OUTCOME THAT SAYS A VAULT WAS MADE FOR THAT NAME GOES, whichever round's it is. The
 * vault's page makes the name's unfinished vault anew, with another passkey and other keys; such an outcome would go
 * on naming the earlier keys to the tab that began that round, for as long as this tab keeps no outcome of its own.
 *
 * ONLY THAT ONE (`madeIn`, the one look by which a key is ever handed on). An outcome that says NO vault was made
 * names no key, and its round has not been told its cause yet: it is left as it lies, for the frame to say. So is
 * what lies there and is no whole outcome, which every reader here reads as none whether it lies there or not. And
 * another name's outcome, whatever it says.
 */
export const endOutcomeFor = (kept: Kept, name: string): void => {
    const found = read(kept, OUTCOME_KEY);
    if (found?.name === name && madeIn(found)) drop(kept, OUTCOME_KEY);
};

/**
 * WHETHER AN OUTCOME THAT SAYS A VAULT WAS MADE IS KEPT, of any round: the sign-in page asks, and spares the guest
 * session of a passkey that has no account yet only while it is (main.ts `begin`). That session is what the frame
 * reads the new account's record with.
 */
export const madeKept = (kept: Kept): boolean => madeIn(read(kept, OUTCOME_KEY)) !== undefined;
