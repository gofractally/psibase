// THE WORD THAT THE VISITOR IS BEING SENT to the vault's passkey page, and
// for exactly what (gofractally/psibase#2390).
//
// An address is anybody's to write: a page of any site can send a visitor
// to `passkey.html?do=create&account=<name>`, to `?do=get` or to
// `?do=export&account=<name>`, and the browser's own passkey dialog on this
// trusted host would be the only question between them and a new passkey
// for that name, a handle of what their passkey unlocks on its way to
// another page, or their signing key on the screen. So the page does none
// of these on an address alone. Whoever sends the visitor leaves a note
// first: the vault's frame inside Supervisor's sign-in page, which answers
// Supervisor's origin and nobody else (`pk/hop-begin`, `pk/intend`), or the
// vault's own page (enter/page.ts). The passkey page takes the note, once,
// and goes on only if it was made OF THE VERY ADDRESS IT WAS OPENED WITH,
// within two minutes.
//
// THE WHOLE ADDRESS IS BOUND, not a list of the parameters thought of: the
// note carries a hash of every name and value of the query. An address
// swapped in for the rightful one while its note waits (the same account,
// but `fresh=1` dropped so that the passkey made REPLACES the account's own
// in the password manager; or the same request with a way back that names
// another app) is another address, and the note does not stand for it. A
// parameter added to the page later is bound from the day it is added.
//
// ONE NOTE PER VISIT. Each note waits under a name of its own, made from
// the address it is for (`slotOf`): two tabs on their way to the passkey
// page at once leave two notes, and each visit takes its own. (They once
// shared one place, and the second note took the first one's.)
//
// It crosses through the node (transit.ts, kind `intent`); it is not secret.
import { sha256 } from "@noble/hashes/sha256";
import { bytesToHex, utf8ToBytes } from "@noble/hashes/utils";

import { fromB64Url, toB64Url } from "../enter/transport";
import { putFor, takeFor } from "../transit";

const GOOD_FOR_MS = 120_000;

/** What the passkey page does only on a note: making a passkey, using one for another page, showing the signing key. */
export const NOTED: ReadonlySet<string> = new Set(["create", "get", "export"]);

export interface Intent {
    do: string;
    /** sha256 (hex) of the address's parameters: `binding`. */
    bind: string;
    at: number;
}

/** Every name and value of an address's query, whatever order it lists them in; a name given twice is two entries. */
export const binding = (query: URLSearchParams): string => {
    const entries = [...query.entries()].sort(([a, x], [b, y]) => (a < b ? -1 : a > b ? 1 : x < y ? -1 : x > y ? 1 : 0));
    return bytesToHex(sha256(utf8ToBytes(JSON.stringify(entries))));
};

/** The note for an address with these parameters; nothing if they are not ones a note is made for. */
export const noteOf = (params: Record<string, string>, at = Date.now()): string | undefined => {
    if (typeof params !== "object" || params === null || Array.isArray(params)) return undefined;
    const entries = Object.entries(params);
    if (entries.length > 32 || entries.some(([, value]) => typeof value !== "string")) return undefined;
    if (typeof params.do !== "string" || !NOTED.has(params.do)) return undefined;
    return toB64Url(new TextEncoder().encode(JSON.stringify({ v: 2, do: params.do, bind: binding(new URLSearchParams(params)), at })));
};

/** Where the note for an address waits: a name of that address's own (a letter, then the first of its binding). */
export const slotOf = (query: URLSearchParams): string => `h${binding(query).slice(0, 17)}`;

/** The note was not kept: the visitor is not to be sent to the passkey page, which would refuse them. */
export class NotKept extends Error {}

/**
 * Leaves the note for the address these parameters make, AND SEES THAT IT
 * IS THERE. Throws `NotKept` if it is not.
 *
 * The node's answer to the request that leaves it says only that the node
 * took it; where it is kept is this browser (transit.ts), and a browser may
 * drop it without a word (it was seen to, for a frame under a page it calls
 * another site's). So the note is asked for back, here, by the one who left
 * it: only a note that comes back as it was left is left again and counted
 * on. A visitor sent on without one lands on a page that does nothing.
 */
export const noteIntent = async (params: unknown): Promise<void> => {
    const note = noteOf(params as Record<string, string>);
    if (!note) return;
    const slot = slotOf(new URLSearchParams(params as Record<string, string>));
    if (!(await putFor("intent", slot, note))) throw new NotKept("the note could not be left");
    if ((await takeFor("intent", slot)) !== note) throw new NotKept("the note was not kept by this browser");
    if (!(await putFor("intent", slot, note))) throw new NotKept("the note could not be left");
};

/** What a note says: nothing if it is not one. */
export const readIntent = (value: string | undefined): Intent | undefined => {
    if (!value) return undefined;
    try {
        const note = JSON.parse(new TextDecoder().decode(fromB64Url(value))) as { v?: unknown; do?: unknown; bind?: unknown; at?: unknown };
        if (note.v !== 2 || typeof note.do !== "string" || typeof note.bind !== "string" || typeof note.at !== "number") return undefined;
        return { do: note.do, bind: note.bind, at: note.at };
    } catch {
        return undefined;
    }
};

/** Whether `note` stands for the address whose query is `query`, now. */
export const intended = (note: Intent | undefined, query: URLSearchParams, now = Date.now()): boolean =>
    note !== undefined &&
    NOTED.has(note.do) &&
    note.do === query.get("do") &&
    note.bind === binding(query) &&
    now - note.at >= 0 &&
    now - note.at <= GOOD_FOR_MS;

/** Takes the note (it is gone from then on, whatever it said) and says whether it stands for this address. */
export const takeIntent = async (query: URLSearchParams): Promise<boolean> => intended(readIntent(await takeFor("intent", slotOf(query))), query);
