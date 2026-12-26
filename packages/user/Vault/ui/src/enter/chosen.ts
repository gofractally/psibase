// The note that the visitor CHOSE an account for an app on the sign-in page
// a moment ago (gofractally/psibase#2334, section 2a, point 3).
//
// It is written by the vault's frame inside Supervisor's sign-in page, when
// that page says the visitor pressed an account for the app in this visit
// (passkey/ops.ts `pk/chosen`), and read once by the vault's own page
// before it gives the app's pages their keys without asking (enter/page.ts).
// It crosses through the node (transit.ts, slot `chosen`): no script reads
// it as a cookie. It is not secret; it names the app and the account, is
// good for two minutes by the time inside it as well as by the node's, and
// is gone once taken.
import { accountNamePattern, appNamePattern } from "../../../../../shared-ui/lib/account-form.ts";
import { put, take } from "../transit";
import { fromB64Url, toB64Url } from "./transport";

const GOOD_FOR_MS = 120_000;
const NAME = accountNamePattern;

export const noteChosen = async (app: string, account: string): Promise<void> => {
    if (!appNamePattern.test(app) || !NAME.test(account)) throw new Error("not an app and an account");
    await put("chosen", toB64Url(new TextEncoder().encode(JSON.stringify({ v: 1, app, account, at: Date.now() }))));
};

/** What a note says: nothing if it is not one. */
export const readChosen = (value: string | undefined): { app: string; account: string; at: number } | undefined => {
    if (!value) return undefined;
    try {
        const note = JSON.parse(new TextDecoder().decode(fromB64Url(value))) as { v?: unknown; app?: unknown; account?: unknown; at?: unknown };
        if (note.v !== 1 || typeof note.app !== "string" || typeof note.account !== "string" || typeof note.at !== "number") return undefined;
        return { app: note.app, account: note.account, at: note.at };
    } catch {
        return undefined;
    }
};

/** Whether `note` stands for `app` and `account` now. */
export const stands = (note: ReturnType<typeof readChosen>, app: string, account: string, now = Date.now()): boolean =>
    note !== undefined && note.app === app && note.account === account && now - note.at >= 0 && now - note.at <= GOOD_FOR_MS;

/**
 * Takes the note (it is gone from then on, whatever it said) and says
 * whether the visitor chose `account` for `app` just now. Absent, another
 * app, another account, taken before, or too old: no.
 */
export const takeChosen = async (app: string, account: string): Promise<boolean> => stands(readChosen(await take("chosen")), app, account);

/**
 * The note, for one visit of the vault's own page (enter/page.ts). In a
 * round NOBODY PRESSED FOR (`quiet`: an app's page sent a signed-in browser
 * round by itself) it is NOT ASKED FOR: no press is behind such a round, so
 * no note of one can be there, and the node says "nothing in transit" with
 * a 404, which a browser lists as a failed request (transit.ts, "NOTHING IS
 * ASKED FOR WHERE NOTHING CAN BE"). A note that waits then is left where it
 * is, for the round it was written for. LEAVING A NOTE UNREAD CAN ONLY MAKE
 * THE VAULT ASK MORE, NEVER LESS: the note is what lets the page give
 * without its question, so a round that does not read it is given nothing
 * by it, and the note is good for its two minutes and no longer whoever
 * reads it.
 */
export const chosenFor = async (app: string, account: string, quiet: boolean): Promise<boolean> => (quiet ? false : await takeChosen(app, account));
