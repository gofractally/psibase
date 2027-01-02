// THE DOCK'S FOUR QUESTIONS OF AN ENROLLMENT, answered by this origin's frame under the dock's page.
//
// (../enroll-note.ts says what an enrollment is, and what crosses between this frame and this origin's sign-in
// page.) The dock's top page is the only one that asks (../host-entry.ts: the conditions under which the frame
// takes a signed transaction from it, and one port for the answer), and it alone decides which app may have it ask.
// Each is answered once, on its port. NOTHING IS READ BUT WHEN ONE IS ASKED: no timer, and nothing is kept here
// between two questions but the note and the outcome.
//
//   dock/sign-up-app   {}                     WHICH APP THIS HOST NAMES AS ITS SIGN-UP APP: the member `invite_service`
//                                             of the sign-up service's `/status`, read with no token, as the sign-in
//                                             page reads that answer (../sign-in/new-here.ts `answerOf`).
//                      -> { asked: true, app }     a name, or null: the host names none (the member is null or absent);
//                      -> { asked: false }         the service could not be asked, or what it says there is no name.
//                                                  That is never "it names none".
//   dock/enroll-begin  { word, name, path, app }   THE ROUND BEGINS: the note is left for the sign-in page. `app`: the
//                                             app the dock begins the round for. The note names it, then the outcome
//                                             of a vault that was made; it is in no answer to the dock, which has its
//                                             own record of it.
//                      -> { ok }                   whether it was left. Nothing else is done, and nothing is asked.
//   dock/activate-begin  { word, name, path, app, method, data }
//                                             THE NEW ACCOUNT'S FIRST TRANSACTION BEGINS (../sign-in/activate-round.ts):
//                                             a note is left for the sign-in page, with THE DIGEST OF WHAT THE APP
//                                             ASKED TO HAVE SENT (../activation-digest.ts): `app`, the app's own
//                                             service; `method`, its action; `data`, that action's packed arguments,
//                                             as bytes. ONLY WHERE THE OUTCOME KEPT FOR THE WORD AND THE NAME SAYS A
//                                             VAULT WAS MADE FOR THAT VERY APP: the sign-in page has a transaction
//                                             signed only for a note it takes, so a note is left for no other app
//                                             than the one the round was begun for, and for no round that made no
//                                             vault.
//                      -> { ok: true }             it was left. Nothing else is done, and nothing is asked.
//                      -> { ok: false }            it was not: a member is not what it is to be, or no such outcome
//                                                  is kept. Nothing was written.
//                      -> { ok: false, unsaved: true }   the members and the outcome are as they are to be, and
//                                                  THE BROWSER REFUSED THE NOTE'S WRITE. Said apart from the other,
//                                                  so that the asker can tell a write that failed from a round no
//                                                  note is left for.
//   dock/enrollment    { word, name, begun? } WHAT BECAME OF THE ROUND, now. `begun`: the dock's word that the first
//                                             transaction was begun for the round (`true`; anything else: it was not).
//                      -> { is: "made", owner, active }   a vault was made for the name; the new account's two public
//                                                  keys, as bytes, from the outcome the sign-in page kept. THE CHAIN
//                                                  IS NOT READ for a round whose first transaction was not begun.
//                      -> { is: "made", owner, active, words }   and its first transaction was not applied: `words`
//                                                  is what that was said in (the sign-in page set them on the
//                                                  outcome). SAID ONCE: they are taken off it with the answer.
//                      -> { is: "sent" | "active", owner, active }   the first transaction was begun, and the chain's
//                                                  record of the name was read, now. `active`: it holds those two
//                                                  keys, each the first of its kind. `sent`: it does not.
//                      -> { is: "cancelled", cause }   no vault was made, and why; or the sign-in page ended the round
//                                                  (`other-keys`). Said once where the sign-in page kept an outcome:
//                                                  the outcome is ended with the answer.
//                      -> { is: "not-read" }       the chain could not be asked (or the question names no round). A
//                                                  read that failed is never "sent", and never "active".
// THE VAULT'S FRAME IS ASKED NOTHING FOR ANY OF THEM: what this frame says of a round it says from this origin's
// storage and from the chain's record of the name.
//
// THE FRAME CANNOT KNOW, WHEN IT IS ASKED TO BEGIN, WHETHER THE SIGN-IN PAGE WILL FIND ITS NOTE. A browser keeps a
// framed origin's storage in one of three ways (../enroll-note.ts), and the one sign this frame has of them
// (../signed-mark.ts `seesOwnPage`: the mark a page of this origin leaves in its localStorage) is absent in a new
// browser that shares storage too, until such a page has left it. So nothing is refused at the beginning. What
// becomes of a round in each of the three:
//   IT SHARES BOTH       (localStorage and the databases.) The sign-in page takes the note; the round goes on, and
//                        its outcome says what became of it.
//   IT SHARES localStorage AND KEEPS THE DATABASES APART
//                        Just the same: the note, the outcome and the two keys are all in localStorage.
//   IT KEEPS BOTH APART  The sign-in page finds no note, and has nothing made. Asked what became of the round, this
//                        frame finds no outcome and ITS OWN NOTE STILL THERE, with no mark: nobody took the note.
//                        Said as a cause of its own (`kept-apart`), and the note is taken back. No passkey was asked
//                        for by then: the sign-in page asks for one only for a note it took.
// THAT IS THE ONE PLACE WHERE `kept-apart` IS SAID, and it is said of those two signs, which are all this frame has:
// a browser that shares storage and has no mark yet, in which the tab never reached the sign-in page's taking of the
// note, shows the same two.
import { appNamePattern, isAccountName } from "../../../../../shared-ui/lib/account-form.ts";
import type { AuthRecord, RecordKey } from "../../../../Vault/ui/src/auth-record";
import { activationDigest } from "../activation-digest";
import { type EnrollCause, type Kept, endOutcome, isWord, keepWords, leaveNote, noteUntaken, outcomeOf } from "../enroll-note";
import type { StatusAnswer } from "../sign-in/new-here";

/** What the frame answers with: this origin's storage as this frame sees it, its clock, and the two it asks. */
export interface EnrollDoors {
    kept: Kept;
    now: () => number;
    /** Whether this frame's storage is this origin's own pages' (../signed-mark.ts `seesOwnPage`). */
    seesOwnPage: () => boolean;
    /** The sign-up service's `/status`, asked with no token. */
    status: () => Promise<StatusAnswer>;
    /**
     * The chain's record of `name`'s keys as the auth service holds it now, asked as this browser's guest and read by
     * the pages' one reader of it (Vault ui auth-record.ts). Null: it holds none. It rejects where the service did not
     * answer, or what it answered is no answer: that is never "no record".
     */
    record: (name: string) => Promise<AuthRecord | null>;
}

export type SignUpAppSaid = { asked: false } | { asked: true; app: string | null };
export type BeginSaid = { ok: boolean };
/** `unsaved`: nothing stood against leaving the note but its write, which the browser refused. */
export type ActivateBeginSaid = { ok: true } | { ok: false; unsaved?: true };
export type EnrollmentSaid =
    | { is: "not-read" }
    | { is: "cancelled"; cause: EnrollCause | "kept-apart" }
    | { is: "made"; owner: Uint8Array; active: Uint8Array; words?: string }
    | { is: "sent" | "active"; owner: Uint8Array; active: Uint8Array };

/** The longest path of the dock a round goes back to. */
const MOST_PATH = 1024;
/**
 * A path as the sign-in page takes one (sign-in/destination.ts `readDestination`): the note's path is compared with
 * what that page read. WITHOUT A FRAGMENT: the path goes into that page's address, and an address is sent to the
 * host; the dock keeps a place's fragment in the tab and gives the place without it.
 */
const isPath = (path: unknown): path is string =>
    typeof path === "string" && path.length <= MOST_PATH && path.startsWith("/") && !path.startsWith("//") && !path.includes("\\") && !path.includes("#");
const isName = (name: unknown): name is string => typeof name === "string" && isAccountName(name);
/** An app's name, by the tree's one pattern for one. */
const isAppName = (app: unknown): app is string => typeof app === "string" && appNamePattern.test(app);

/** WHICH APP THE HOST NAMES, from what its sign-up service answered at `/status`. */
const signUpAppOf = (answer: StatusAnswer): SignUpAppSaid => {
    if (!answer.asked) return { asked: false };
    const named = (answer.status as { invite_service?: unknown }).invite_service;
    if (named === undefined || named === null) return { asked: true, app: null };
    return isAppName(named) ? { asked: true, app: named } : { asked: false };
};

/**
 * THE ROUND BEGINS: the note, for a word, a name, a path and an app that are each what they are to be. THE APP is the
 * one the dock begins the round for: it is the dock's word, held here only to be an app's name, and the note carries
 * it. A begin without one, or with one that is no app's name, leaves nothing.
 */
const begin = (doors: EnrollDoors, said: { word?: unknown; name?: unknown; path?: unknown; app?: unknown }): BeginSaid => {
    const { word, name, path, app } = said;
    if (!isWord(word) || !isName(name) || !isPath(path) || !isAppName(app)) return { ok: false };
    return { ok: leaveNote(doors.kept, { word, name, path, app }, doors.now()) };
};

/**
 * THE NEW ACCOUNT'S FIRST TRANSACTION BEGINS: the note, with the digest of the app's service, its action and that
 * action's arguments, for a word, a name, a path and an app that are each what they are to be, an action that is text
 * and arguments that are bytes. (Whether the text names an action is the sender's to say, by the format library's
 * rule: ../sign-in/activation-tx.ts.) THE NOTE IS LEFT ONLY WHERE THE OUTCOME KEPT FOR THE WORD AND THE NAME SAYS A
 * VAULT WAS MADE FOR THIS VERY APP (../enroll-note.ts `outcomeOf`: the app the enrollment's round was begun for).
 * With no outcome, another round's, another name's, another app's, or one that says no vault was made: nothing is
 * left, and the answer is that of a begin that left nothing. WHERE NONE OF THAT STANDS AGAINST IT AND THE NOTE'S WRITE
 * FAILS, the answer says so by one member more (`unsaved`), and in no other answer.
 */
const activateBegin = (doors: EnrollDoors, said: { word?: unknown; name?: unknown; path?: unknown; app?: unknown; method?: unknown; data?: unknown }): ActivateBeginSaid => {
    const { word, name, path, app, method, data } = said;
    if (!isWord(word) || !isName(name) || !isPath(path) || !isAppName(app) || typeof method !== "string" || !(data instanceof Uint8Array)) return { ok: false };
    const outcome = outcomeOf(doors.kept, word, name);
    if (outcome?.is !== "made" || outcome.app !== app) return { ok: false };
    if (!leaveNote(doors.kept, { word, name, path, app, digest: activationDigest({ app, method, data }) }, doors.now())) return { ok: false, unsaved: true };
    return { ok: true };
};

const same = (a: Uint8Array, b: Uint8Array): boolean => a.length === b.length && a.every((byte, i) => byte === b[i]);
/** Whether the record holds `key` as the first of its kind: the key a new account is made with. */
const holds = (held: RecordKey, key: Uint8Array): boolean => held.seq === 0n && same(held.key, key);

/**
 * WHAT BECAME OF THE ROUND. WHERE A VAULT WAS MADE, THE NEW ACCOUNT'S TWO PUBLIC KEYS ARE THE OUTCOME'S OWN: the
 * sign-in page kept them with it, as the vault's frame in that page described them, and the reader hands them on
 * only as two whole keys (../enroll-note.ts `outcomeOf`). Nothing else gives this frame a key. An outcome that says a
 * vault was made is ended by nothing here, and is answered as often as it is asked.
 *
 * THE CHAIN IS ASKED FOR THE NAME'S RECORD ONLY FOR A ROUND WHOSE FIRST TRANSACTION WAS BEGUN (`begun`, the dock's
 * word), and then each time it is asked. Before that the answer is `made`, from the outcome alone, and the chain is
 * asked nothing. AND NOT WHERE THE OUTCOME CARRIES WORDS: the sign-in page set them because the transaction was not
 * applied. They are answered with `made`, and taken off the outcome with the answer, so that they are said once.
 */
const enrollment = async (doors: EnrollDoors, said: { word?: unknown; name?: unknown; begun?: unknown }): Promise<EnrollmentSaid> => {
    const { word, name } = said;
    if (!isWord(word) || !isName(name)) return { is: "not-read" };
    const outcome = outcomeOf(doors.kept, word, name);
    if (!outcome) {
        // NO OUTCOME WAS KEPT FOR THE ROUND. Where this frame's own note is still there and no page of this origin
        // left its mark in this storage, nobody took the note (see above): said as that. Any other round without
        // an outcome made no vault that is known here: the tab came back without one.
        const untaken = noteUntaken(doors.kept, word);
        return { is: "cancelled", cause: untaken && !doors.seesOwnPage() ? "kept-apart" : "not-made" };
    }
    if (outcome.is === "cancelled") {
        endOutcome(doors.kept, word);
        return { is: "cancelled", cause: outcome.cause };
    }
    const keys = { owner: outcome.owner, active: outcome.active };
    if (outcome.words !== undefined) {
        keepWords(doors.kept, word, name, undefined);
        return { is: "made", ...keys, words: outcome.words };
    }
    if (said.begun !== true) return { is: "made", ...keys };
    try {
        const record = await doors.record(name);
        return { is: record !== null && holds(record.owner, outcome.owner) && holds(record.active, outcome.active) ? "active" : "sent", ...keys };
    } catch {
        return { is: "not-read" };
    }
};

/** One of the dock's four questions, answered. (What is none of the four is answered nothing.) */
export const answerEnroll = async (ask: unknown, doors: EnrollDoors): Promise<SignUpAppSaid | BeginSaid | ActivateBeginSaid | EnrollmentSaid | undefined> => {
    const asked = (typeof ask === "object" && ask !== null ? ask : {}) as { type?: unknown; word?: unknown; name?: unknown; path?: unknown; app?: unknown; method?: unknown; data?: unknown; begun?: unknown };
    if (asked.type === "dock/sign-up-app") return signUpAppOf(await doors.status());
    if (asked.type === "dock/enroll-begin") return begin(doors, asked);
    if (asked.type === "dock/activate-begin") return activateBegin(doors, asked);
    if (asked.type === "dock/enrollment") return enrollment(doors, asked);
    return undefined;
};
