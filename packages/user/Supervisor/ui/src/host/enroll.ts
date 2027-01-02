// THE DOCK'S THREE QUESTIONS OF AN ENROLLMENT, answered by this origin's frame under the dock's page.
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
//   dock/enroll-begin  { word, name, path }   THE ROUND BEGINS: the note is left for the sign-in page.
//                      -> { ok }                   whether it was left. Nothing else is done, and nothing is asked.
//   dock/enrollment    { word, name }         WHAT BECAME OF THE ROUND, now:
//                      -> { is: "made" | "active", owner, active }   a vault was made for the name; the new account's
//                                                  two public keys, as bytes, from the vault's frame beside this one.
//                                                  `active`: the chain's record of the name holds those two keys.
//                      -> { is: "cancelled", cause }   no vault was made, and why. Said once where the sign-in page
//                                                  kept an outcome: the outcome is ended with the answer.
//                      -> { is: "none" }           the vault made for the name is there no more; the outcome is ended.
//                      -> { is: "not-read" }       the vault's frame or the chain could not be asked. A read that
//                                                  failed is never "made" and never "none".
//
// THE FRAME CANNOT KNOW, WHEN IT IS ASKED TO BEGIN, WHETHER THE SIGN-IN PAGE WILL FIND ITS NOTE. Where a browser
// keeps a framed origin's storage apart from its pages, this frame's storage is not theirs; but the one sign of that
// (../signed-mark.ts `seesOwnPage`: the mark a page of this origin leaves) is absent in a new browser that shares
// storage too, until such a page has left it. So nothing is refused at the beginning. The round ends where it is
// known: asked what became of it, the frame finds no outcome and ITS OWN NOTE STILL THERE, with no mark: nobody took
// the note. That is said as a cause of its own (`kept-apart`), and the note is taken back. No passkey was asked for
// by then: the sign-in page asks for one only for a note it took. (The same cause is said of a round whose vault was
// made and whose keys this frame cannot be given: `noKeysCame`, which says what is left then.)
import { appNamePattern, isAccountName } from "../../../../../shared-ui/lib/account-form.ts";
import type { AuthRecord, RecordKey } from "../../../../Vault/ui/src/auth-record";
import { KEY_LENGTHS, bytesExactly } from "../../../../Vault/ui/src/keystore-wire";
import { type EnrollCause, type Kept, endOutcome, isWord, leaveNote, noteUntaken, outcomeOf } from "../enroll-note";
import type { StatusAnswer } from "../sign-in/new-here";
import type { VaultAnswer } from "../vault-client";

/** What the frame answers with: this origin's storage, its clock, and the three it asks. */
export interface EnrollDoors {
    kept: Kept;
    now: () => number;
    /** Whether this frame's storage is this origin's own pages' (../signed-mark.ts `seesOwnPage`). */
    seesOwnPage: () => boolean;
    /** The sign-up service's `/status`, asked with no token. */
    status: () => Promise<StatusAnswer>;
    /** The vault's frame beside this one, asked as this origin's `host` for the two public keys kept with the vault made for `name` (`ks/made-keys`). */
    madeKeys: (name: string) => Promise<VaultAnswer>;
    /**
     * Whether the vault's frame beside this one is kept apart from the vault's own pages, by its own word (`ks/held`
     * -> `partition`): false only where it says plainly that it is not. Undefined: it said neither.
     */
    vaultApart: () => Promise<boolean | undefined>;
    /**
     * The chain's record of `name`'s keys as the auth service holds it now, asked as this browser's guest and read by
     * the pages' one reader of it (Vault ui auth-record.ts). Null: it holds none. It rejects where the service did not
     * answer, or what it answered is no answer: that is never "no record".
     */
    record: (name: string) => Promise<AuthRecord | null>;
}

export type SignUpAppSaid = { asked: false } | { asked: true; app: string | null };
export type BeginSaid = { ok: boolean };
export type EnrollmentSaid =
    | { is: "none" }
    | { is: "not-read" }
    | { is: "cancelled"; cause: EnrollCause | "kept-apart" }
    | { is: "made" | "active"; owner: Uint8Array; active: Uint8Array };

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

/** WHICH APP THE HOST NAMES, from what its sign-up service answered at `/status`. */
const signUpAppOf = (answer: StatusAnswer): SignUpAppSaid => {
    if (!answer.asked) return { asked: false };
    const named = (answer.status as { invite_service?: unknown }).invite_service;
    if (named === undefined || named === null) return { asked: true, app: null };
    return typeof named === "string" && appNamePattern.test(named) ? { asked: true, app: named } : { asked: false };
};

/** THE ROUND BEGINS: the note, for a word, a name and a path that are each what they are to be. */
const begin = (doors: EnrollDoors, said: { word?: unknown; name?: unknown; path?: unknown }): BeginSaid => {
    const { word, name, path } = said;
    if (!isWord(word) || !isName(name) || !isPath(path)) return { ok: false };
    return { ok: leaveNote(doors.kept, { word, name, path }, doors.now()) };
};

const same = (a: Uint8Array, b: Uint8Array): boolean => a.length === b.length && a.every((byte, i) => byte === b[i]);
/** Whether the record holds `key` as the first of its kind: the key a new account is made with. */
const holds = (held: RecordKey, key: Uint8Array): boolean => held.seq === 0n && same(held.key, key);

/**
 * THE NEW ACCOUNT'S TWO PUBLIC KEYS, AS THIS FRAME CAN HAVE THEM: the one reader of them here, whatever their source.
 * Today the vault's frame beside this one, which gives both where it sees the vault made for the name. `"none"`: it
 * answered, and gave neither. `"not-read"`: it did not answer, or what it gave is not two keys.
 */
const madeKeysOf = async (doors: EnrollDoors, name: string): Promise<{ owner: Uint8Array; active: Uint8Array } | "none" | "not-read"> => {
    const answered = await doors.madeKeys(name).catch(() => undefined);
    if (!answered?.ok) return "not-read";
    const keys = (answered.value ?? {}) as { owner?: unknown; active?: unknown };
    if (keys.owner === undefined && keys.active === undefined) return "none";
    try {
        return { owner: bytesExactly(keys.owner, KEY_LENGTHS, "a public key"), active: bytesExactly(keys.active, KEY_LENGTHS, "a public key") };
    } catch {
        return "not-read";
    }
};

/**
 * A VAULT WAS MADE FOR THE NAME, AND NO KEYS CAME: the one place where that is decided. The outcome ends either way.
 *
 * The vault's frame says plainly that it sees the vault's own pages' storage (`apart` is false): the vault made for
 * the name is there no more as such, and there is no round. ANYTHING ELSE (it says it is kept apart from those pages,
 * it says neither, it does not answer) is a round that cannot go on here: said as `kept-apart`. A passkey and the
 * name's marked vault are left in that browser; a later round for the name starts that vault again. (Why a browser
 * is in that state: ../signed-mark.ts `asksVault`.)
 */
const noKeysCame = async (doors: EnrollDoors, word: string): Promise<EnrollmentSaid> => {
    const apart = await doors.vaultApart().catch(() => undefined);
    endOutcome(doors.kept, word);
    return apart === false ? { is: "none" } : { is: "cancelled", cause: "kept-apart" };
};

/** WHAT BECAME OF THE ROUND. */
const enrollment = async (doors: EnrollDoors, said: { word?: unknown; name?: unknown }): Promise<EnrollmentSaid> => {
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
    const keys = await madeKeysOf(doors, name);
    if (keys === "not-read") return { is: "not-read" };
    if (keys === "none") return noKeysCame(doors, word);
    try {
        const record = await doors.record(name);
        return { is: record !== null && holds(record.owner, keys.owner) && holds(record.active, keys.active) ? "active" : "made", owner: keys.owner, active: keys.active };
    } catch {
        return { is: "not-read" };
    }
};

/** One of the dock's three questions, answered. (What is none of the three is answered nothing.) */
export const answerEnroll = async (ask: unknown, doors: EnrollDoors): Promise<SignUpAppSaid | BeginSaid | EnrollmentSaid | undefined> => {
    const asked = (typeof ask === "object" && ask !== null ? ask : {}) as { type?: unknown; word?: unknown; name?: unknown; path?: unknown };
    if (asked.type === "dock/sign-up-app") return signUpAppOf(await doors.status());
    if (asked.type === "dock/enroll-begin") return begin(doors, asked);
    if (asked.type === "dock/enrollment") return enrollment(doors, asked);
    return undefined;
};
