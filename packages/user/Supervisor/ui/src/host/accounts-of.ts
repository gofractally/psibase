// THE ACCOUNTS AN APP HAS BEEN ENTERED AS IN THIS BROWSER, for the app's own
// page to list ("Switch to bob"; common-lib `account.accounts`,
// gofractally/psibase#2390).
//
// WHAT MAY BE SAID. Only accounts THIS app has been entered as here. Never
// the accounts the browser knows: a page that learnt those would learn
// which accounts a visitor has from an app they only ever opened as one.
// The app is the caller's to establish (the frame reads it from the origin
// of the window that posted); nothing here takes a name from a page.
//
// TWO SOURCES, and which one applies is this browser's doing:
//   - A browser that shares storage: this origin's own sealed record of the
//     accounts connected to the app (./session-reader.ts,
//     `connected_accounts`[app]), in the order they were connected. An
//     account is put there when the app is entered as it, by the sign-in
//     page and by nothing else.
//   - A browser that keeps a framed origin's storage apart under each site
//     (Safari): this frame does not see that record. The vault's frame
//     under the same app's pages holds a standing grant for each account
//     that entered this app, placed by the vault's own page after the
//     visitor chose the account, and says for which accounts (`ks/held`,
//     Vault keystore.ts: `partition: true`, the one placed last first).
//     That is asked only by a frame that is kept apart (`held` answers
//     undefined otherwise).
// Neither answers: no accounts. The page's chooser (`account.switchTo()`
// with no name) is then the way to another account.
//
// Names only. Nothing is written, and nothing is kept between calls.
import type { SessionRead } from "./session-reader";
import { ACCOUNT_FORM } from "./token-reader";

/** More names than this are not listed (a bound on what a malformed answer can make a page draw). */
const MOST_ACCOUNTS = 64;

export type AccountSources = {
    /**
     * What the vault's frame beside this one answers to `ks/held` for the
     * app, as it came; undefined: this frame is not kept apart from the
     * sign-in pages, or the vault's frame did not answer.
     */
    held(app: string): Promise<unknown>;
    /** The app's session as this origin's own records have it now. */
    session(app: string): Promise<SessionRead>;
};

/** The names an answer to `ks/held` lists, if it is one of a frame that keeps grants (`partition: true`); undefined: it is not. */
export const heldAccounts = (answer: unknown): string[] | undefined => {
    if (typeof answer !== "object" || answer === null) return undefined;
    const said = answer as { partition?: unknown; accounts?: unknown };
    if (said.partition !== true || !Array.isArray(said.accounts)) return undefined;
    return named(said.accounts);
};

/** Account names, each once, in the order given; anything else in the list is left out. */
const named = (list: readonly unknown[]): string[] => {
    const names: string[] = [];
    for (const each of list) {
        if (typeof each !== "string" || !ACCOUNT_FORM.test(each) || names.includes(each)) continue;
        names.push(each);
        if (names.length === MOST_ACCOUNTS) break;
    }
    return names;
};

/** The accounts `app` has been entered as in this browser, from whichever source applies; none where neither answers. */
export const accountsOf = async (app: string, sources: AccountSources): Promise<string[]> => {
    if (!app) return [];
    try {
        const held = heldAccounts(await sources.held(app));
        if (held) return held;
        const read = await sources.session(app);
        return read.ok ? named(read.session.accounts) : [];
    } catch {
        return [];
    }
};
