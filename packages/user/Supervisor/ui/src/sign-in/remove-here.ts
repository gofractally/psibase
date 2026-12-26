// AN ACCOUNT LEAVES THIS BROWSER'S LIST ONLY WHERE IT WAS FORGOTTEN: "Remove from this browser" (manage.ts) and "Sign
// out of this browser" (main.ts).
//
// The plugins forget an account by signing it out of its apps one by one, and they stop with an error at the first
// app whose session could not be ended (host:login `forget-account`): the account is then still known to them, still
// signed in to that app and to those after it, and they have deleted no key. The vault forgets the key it keeps for
// an account when it is asked to (`pk/forget-account`), and it can refuse, or give no answer.
//
// ONCE BOTH FAILURES WENT TO THE CONSOLE, the account was dropped from the list all the same, and the page said "no
// longer on this browser", or showed its signed-out screen, of an account that was still signed in or whose key was
// still kept.
//
// The two rules are here, with what they ask of the page as doors, so that they are under test without a page; and
// what the page then says. THE PAGE SAYS WHAT IT KNOWS: it does not read the plugins' or the vault's words (they go to
// the console); it asks the plugins where a sign-in of the account is still kept.
import { removedHere } from "./manage-words";

/** What both rules ask of the page. */
export interface RemoveDoors {
    /** The plugins forget `account` (device.ts `forgetAccount`). Rejects where they did not: an app could not be signed out of. */
    forget(account: string): Promise<unknown>;
    /** The apps the page can ask about: those this browser's record has entered as `account`, and this host's own. */
    entered(account: string): readonly string[];
    /** The sign-in of `account` the plugins still keep for `app`, if any (device.ts `tokenFor`). Rejects where they cannot be asked. */
    kept(app: string, account: string): Promise<unknown>;
    /** `account` leaves this browser's list (device.ts `dropFromDevice`). */
    drop(account: string): void;
    /** For the console: what the plugins or the vault said. Nothing of it is shown. */
    warn(...said: unknown[]): void;
}

/** And what signing out of the browser asks beside them. */
export interface SignOutDoors extends RemoveDoors {
    /**
     * The vault forgets the key it keeps for `account`, whichever key that is (passkey.ts `forgetVaultKey`). Rejects
     * where it did not: it refused, or gave no answer within its bound.
     */
    forgetKey(account: string): Promise<unknown>;
}

/** Where a sign-in of `account` is still kept, among the apps the page can ask about. One it cannot ask about is not named. */
const stillAt = async (account: string, doors: RemoveDoors): Promise<string[]> => {
    const at: string[] = [];
    for (const app of [...new Set(doors.entered(account))]) {
        try {
            if (await doors.kept(app, account)) at.push(app);
        } catch (e) {
            doors.warn(e);
        }
    }
    return at;
};

/** The plugins' part. Nothing where they forgot the account; where they did not, the apps it is still signed in to. */
const notForgotten = async (account: string, doors: RemoveDoors): Promise<string[] | undefined> => {
    try {
        await doors.forget(account);
        return undefined;
    } catch (e) {
        doors.warn(e);
        return stillAt(account, doors);
    }
};

/** What became of "Remove from this browser". `at`: the apps the account is still signed in to, as far as the page could find. */
export type Removal = { removed: true } | { removed: false; at: string[] };

/**
 * "REMOVE FROM THIS BROWSER": the account leaves the list where the plugins forgot it, AND ONLY THERE. Where they did
 * not, nothing of the page's is changed, so the same press does it again (the plugins go on from the app they stopped
 * at). No key of the vault's is touched by it.
 */
export const removeHere = async (account: string, doors: RemoveDoors): Promise<Removal> => {
    const at = await notForgotten(account, doors);
    if (at) return { removed: false, at };
    doors.drop(account);
    return { removed: true };
};

/** An account that is still on this browser after "Sign out of this browser". */
export interface Stayed {
    account: string;
    /** The vault did not forget its key: the key is still in this browser. */
    key: boolean;
    /** The plugins did not forget it. */
    refused: boolean;
    /** The apps it is still signed in to, as far as the page could find. */
    at: string[];
}

/**
 * "SIGN OUT OF THIS BROWSER", for every account of the list in turn; the answer is who stayed.
 *
 * THE VAULT'S KEY FIRST, then the plugins, AND BOTH WHATEVER THE OTHER ANSWERED: a key that went is gone also where
 * the sign-outs stopped, and an account whose key the vault did not forget is signed out of its apps all the same. An
 * account leaves the list only where both forgot it. One that stayed does not stop the others.
 *
 * (The same press again asks both again for whoever is still listed. The plugins' part takes no key: it ends
 * sessions at the apps' hosts and retires the sign-ins it kept, each by itself.)
 */
export const signOutAll = async (accounts: readonly string[], doors: SignOutDoors): Promise<Stayed[]> => {
    const stayed: Stayed[] = [];
    for (const account of accounts) {
        const key = await doors.forgetKey(account).then(
            () => false,
            (e) => {
                doors.warn(e);
                return true;
            },
        );
        const at = await notForgotten(account, doors);
        if (!key && !at) doors.drop(account);
        else stayed.push({ account, key, refused: !!at, at: at ?? [] });
    }
    return stayed;
};

// ------------------------------------------------------------------ words

/** "a", "a and b", "a, b and c". */
const listed = (hosts: readonly string[]) => (hosts.length < 3 ? hosts.join(" and ") : `${hosts.slice(0, -1).join(", ")} and ${hosts[hosts.length - 1]}`);

/** "Remove from this browser" was not done. `hosts`: where the account is still signed in, as the page names apps; none where the page found none. */
export const notRemovedWords = (account: string, hosts: readonly string[]) =>
    hosts.length ? `${account} was not removed from this browser: it is still signed in to ${listed(hosts)}.` : `${account} was not removed from this browser.`;

/**
 * What the accounts' screen says after "Remove from this browser": that the account is no longer here and what brings
 * it back (manage-words.ts `removedHere`), or that it was not removed. `host`: how the page names an app.
 */
export const removalSaid = (account: string, fromKeyFile: boolean, removal: Removal, host: (app: string) => string) =>
    removal.removed ? removedHere(account, fromKeyFile) : notRemovedWords(account, removal.at.map(host));

/**
 * "Sign out of this browser" is not done: one sentence, a clause for each thing the page knows of each account that
 * stayed, THE KEY'S FIRST (it is what somebody leaving a shared machine most needs to know). An account the plugins did
 * not forget and no sign-in of which was found is said to be not removed, and no app is guessed.
 */
export const notSignedOutWords = (stayed: readonly Stayed[], host: (app: string) => string) => {
    const clauses = stayed.flatMap((s) => [
        ...(s.key ? [`${s.account}'s key is still in this browser`] : []),
        ...(s.at.length ? [`${s.account} is still signed in to ${listed(s.at.map(host))}`] : s.refused ? [`${s.account} could not be removed`] : []),
    ]);
    return `This browser is not signed out yet: ${clauses.join("; ")}.`;
};
