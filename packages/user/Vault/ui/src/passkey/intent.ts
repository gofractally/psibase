// THE SIGN-IN PAGE'S WORD THAT IT IS SENDING THE VISITOR to the vault's
// passkey page to have a passkey MADE (gofractally/psibase#2390).
//
// An address is anybody's to write: a page of any site can send a visitor
// to `passkey.html?do=create&account=<name>`, and the browser's own dialog
// on this trusted host would be the only question between them and a new
// passkey for that name. So the page makes none on an address alone. The
// vault's frame inside Supervisor's sign-in page, which answers Supervisor's
// origin and nobody else, leaves a note of what is about to be asked
// (`pk/hop-begin` with `intent`); the vault's own page takes it, once, and
// makes a passkey only for the very thing it names, within two minutes. It
// crosses through the node (transit.ts, slot `intent`); it is not secret.
import { fromB64Url, toB64Url } from "../enter/transport";
import { put, take } from "../transit";

const GOOD_FOR_MS = 120_000;
const NAME = /^[a-z][a-z0-9-]{0,17}$/;

export interface Intent {
    do: string;
    account: string;
    at: number;
}

export const noteIntent = async (what: unknown, account: unknown): Promise<void> => {
    if (what !== "create" || typeof account !== "string" || !NAME.test(account)) return;
    await put("intent", toB64Url(new TextEncoder().encode(JSON.stringify({ v: 1, do: what, account, at: Date.now() }))));
};

/** What a note says: nothing if it is not one. */
export const readIntent = (value: string | undefined): Intent | undefined => {
    if (!value) return undefined;
    try {
        const note = JSON.parse(new TextDecoder().decode(fromB64Url(value))) as { v?: unknown; do?: unknown; account?: unknown; at?: unknown };
        if (note.v !== 1 || typeof note.do !== "string" || typeof note.account !== "string" || typeof note.at !== "number") return undefined;
        return { do: note.do, account: note.account, at: note.at };
    } catch {
        return undefined;
    }
};

/** Whether `note` stands for making a passkey for `account` now. */
export const intended = (note: Intent | undefined, what: string, account: string, now = Date.now()): boolean =>
    note !== undefined && note.do === what && note.account === account && now - note.at >= 0 && now - note.at <= GOOD_FOR_MS;

/** Takes the note (it is gone from then on, whatever it said) and says whether it stands. */
export const takeIntent = async (what: string, account: string): Promise<boolean> => intended(readIntent(await take("intent")), what, account);
