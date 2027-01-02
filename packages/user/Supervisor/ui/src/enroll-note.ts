// AN ENROLLMENT'S THREE HAND-OVERS IN THIS ORIGIN'S STORAGE.
//
// The sign-up app, in front in the dock, asks the dock to have a passkey and a vault made for a new name. The dock
// asks this origin's frame under its page to begin (host/enroll.ts), and the tab leaves for this origin's sign-in
// page, which sends it on to the vault's page and, when it is back, returns it to the dock. Three things cross
// between the frame and the sign-in page, each one way, and all three rest here:
//
//   THE NOTE     frame -> sign-in page, in localStorage: the round's word, the new name, and where in the dock the
//                tab goes back to. The sign-in page has a passkey made for a new name ONLY for a note it takes here:
//                an address names a round, and makes nothing by itself.
//   THE WORD     frame -> sign-in page, in this origin's IndexedDB: the round's word once more, and nothing else. It
//                tells the page that finds it one thing: that this page's DATABASES are the frame's, as the note it
//                took says that of their localStorage.
//   THE OUTCOME  sign-in page -> frame, in localStorage: what became of the round, under its word.
//
// WHO WRITES, READS AND REMOVES EACH (nothing else touches any of the three names):
//   the note     written by the frame, asked to begin (`leaveNote`); read and removed by the sign-in page, whatever
//                lies there (`takeNote`); read by the frame when it is asked what became of a round that has no
//                outcome, and removed by it where the note is still that round's (`noteUntaken`).
//   the word     written by the frame, asked to begin, before the note (`leaveWord`); read and removed by the sign-in
//                page, whatever lies there, for a note it took (`takeWord`).
//   the outcome  written by the sign-in page (`keepOutcome`); read by the frame (`outcomeOf`) and, only for whether
//                one that says a vault was made is kept, by the sign-in page (`madeKept`); removed by the frame
//                (`endOutcome`).
// ONE OF EACH IS KEPT in the storage it is written to: what a later round writes there takes the place of an earlier
// round's, whichever tab began it.
//
// WHAT CROSSES DEPENDS ON HOW THE BROWSER KEEPS A FRAMED ORIGIN'S STORAGE (signed-mark.ts), and a round goes on only
// where all three cross:
//   SHARED WITH THE ORIGIN'S PAGES   all three cross: the sign-in page takes the note, finds the word, and sends the
//                                    visitor on to the vault's page.
//   KEPT APART FROM THEM             nothing crosses. The sign-in page finds no note: it has nothing made and sends
//                                    the tab back. The frame finds the note it left still there (`noteUntaken`) and
//                                    says so.
//   THE DATABASES KEPT APART         (localStorage shared.) The note and the outcome cross, the word does not. The
//                                    sign-in page takes the note, does not find the word, has nothing made, and
//                                    keeps that as the round's outcome (`kept-apart`), which the frame hands on.
// In the last two the round ends in words, before any passkey is made.
//
// No key, no token and no secret is in either: a word of 16 random bytes that names the round, an account's name, a
// path of the dock, and what became of the round.

/** The storage both sides are handed: this origin's, as the document that asks sees it. */
export type Kept = Pick<Storage, "getItem" | "setItem" | "removeItem">;

const NOTE_KEY = "psibase.enroll-note.v1";
const OUTCOME_KEY = "psibase.enroll-outcome.v1";
/** The word's database: one store, and in it one record. */
const WORD_DB = "psibase-enroll-word";
const WORD_STORE = "word";
const WORD_KEY = "round";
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

/**
 * WHY A ROUND MADE NO VAULT, as the sign-in page learns it from the vault's page:
 *   taken      the chain says the name is an account's;
 *   held       this browser already holds the name;
 *   not-read   the chain did not say whether the name is an account's;
 *   no-secret  the device made a passkey that cannot give the secret the keys are made from;
 *   not-made   anything else: the person gave it up, or the making did not finish.
 * AND ONE THE SIGN-IN PAGE SAYS BY ITS OWN LOOK, before anybody is sent to the vault's page:
 *   kept-apart the page took the round's note and did not find the round's word in its database: this browser keeps
 *              this origin's databases apart from its pages. (The frame says the same cause by itself of a note
 *              nobody took, and of a vault whose keys it cannot be given: host/enroll.ts.)
 */
export const CAUSES = ["taken", "held", "not-read", "no-secret", "not-made", "kept-apart"] as const;
export type EnrollCause = (typeof CAUSES)[number];

export type EnrollOutcome = { word: string; name: string } & ({ is: "made" } | { is: "cancelled"; cause: EnrollCause });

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
        kept.setItem(NOTE_KEY, JSON.stringify({ word: note.word, name: note.name, path: note.path, at: now }));
        return true;
    } catch {
        return false;
    }
};

/**
 * THE NOTE'S READER (the sign-in page, at an address that names a round): the note, ONCE. Whatever is kept under the
 * name is gone after this; only a whole note that was left within the last minute is handed on.
 */
export const takeNote = (kept: Kept, now: number): EnrollNote | undefined => {
    const note = read(kept, NOTE_KEY);
    drop(kept, NOTE_KEY);
    if (!note || !isWord(note.word) || typeof note.name !== "string" || typeof note.path !== "string" || typeof note.at !== "number") return undefined;
    return now - note.at < FRESH_MS ? { word: note.word, name: note.name, path: note.path } : undefined;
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

/** One thing done with the word's one record, in one transaction: the database is opened for it, and closed after. */
const inWords = async <T>(idb: IDBFactory, run: (store: IDBObjectStore) => IDBRequest<T>): Promise<T> => {
    const db = await new Promise<IDBDatabase>((resolve, reject) => {
        const request = idb.open(WORD_DB, 1);
        request.onupgradeneeded = () => request.result.createObjectStore(WORD_STORE);
        request.onerror = () => reject(request.error ?? new Error("the round's word could not be opened"));
        request.onsuccess = () => resolve(request.result);
    });
    try {
        return await new Promise<T>((resolve, reject) => {
            const tx = db.transaction(WORD_STORE, "readwrite");
            const request = run(tx.objectStore(WORD_STORE));
            tx.oncomplete = () => resolve(request.result);
            tx.onerror = tx.onabort = () => reject(tx.error ?? new Error("the round's word could not be used"));
        });
    } finally {
        db.close();
    }
};

/**
 * THE WORD'S WRITER (the frame under the dock's page, asked to begin, BEFORE it leaves the note). Whether it was
 * left: a database that cannot be written says no, and the frame then leaves no note. It takes the place of whatever
 * word lay there.
 */
export const leaveWord = async (idb: IDBFactory, word: string): Promise<boolean> => {
    try {
        await inWords(idb, (store) => store.put(word, WORD_KEY));
        return true;
    } catch {
        return false;
    }
};

/**
 * THE WORD'S READER (the sign-in page, for a round whose note it took): whether the word that lies in this page's
 * database is this round's. ONCE: whatever lies there is gone after the look, and a word an earlier round left is not
 * this round's. A database that cannot be read says no: it never rejects. (The look opens the database, which makes
 * an empty one where there was none.)
 */
export const takeWord = async (idb: IDBFactory, word: string): Promise<boolean> => {
    try {
        const found = await inWords<unknown>(idb, (store) => {
            const lies = store.get(WORD_KEY);
            store.delete(WORD_KEY);
            return lies;
        });
        return found === word;
    } catch {
        return false;
    }
};

/** THE OUTCOME'S WRITER (the sign-in page: as the tab comes back from the vault's page, or where it ends a round before anybody is sent there): it takes the place of whatever outcome was kept. */
export const keepOutcome = (kept: Kept, outcome: EnrollOutcome): void => {
    try {
        kept.setItem(OUTCOME_KEY, JSON.stringify(outcome.is === "made" ? { word: outcome.word, name: outcome.name, is: "made" } : { word: outcome.word, name: outcome.name, is: "cancelled", cause: outcome.cause }));
    } catch {
        // Not kept: the frame finds no outcome for the round, and says that no vault was made for it.
    }
};

/** THE OUTCOME'S READER (the frame, asked what became of a round): the outcome kept for this very word and name, or nothing. It stays. */
export const outcomeOf = (kept: Kept, word: string, name: string): EnrollOutcome | undefined => {
    const found = read(kept, OUTCOME_KEY);
    if (!found || found.word !== word || found.name !== name) return undefined;
    if (found.is === "made") return { word, name, is: "made" };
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
