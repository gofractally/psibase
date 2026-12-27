// AN ACCOUNT WHOSE KEY THE VAULT DID NOT SAY IT FORGOT WHEN IT SIGNED OUT OF THE DOCK (gofractally/psibase#3400): what
// the sign-in pages do about it.
//
// The dock's sign-out does all the rest whatever the vault's frame answered, and names the account (host/sign-out.ts;
// ../left-list.ts). A sign-in page that starts takes the note up into its record's list (device.ts `markKeyStands`)
// and ASKS THE VAULT AGAIN, by itself, once for a load. The rules of that are here, with what they ask of the page as
// doors, so that they are under test without a page.
//
// WHY THE NAME IS THE ONLY WORD OF IT. The vault's forget deletes every key record that names the account, drops its
// grant and raises its epoch; a key is kept at the epoch as it reads then, and keeping one raises nothing. So the vault
// cannot tell a key kept before a sign-out from one kept after it: a forget that arrives late deletes the key a
// log-in has just put there.
//
//   THE RETRY (`retryAtStart`, `askAll`)   as a load begins, each account named is asked of the vault once, all at
//       once (one bound for all of them: the vault client's own). Each one the vault said it forgot is named no
//       longer. IT NEVER HOLDS THE PAGE'S DRAWING. Two things wait for it and nothing else: what the dock's own
//       "Log out" arrival shows (`arrivalWaits`, `arrivalShows`), and a key of that account stored on this page
//       (`storing`).
//   A KEY IS STORED ONLY THROUGH `storing`   every road of these pages that stores an account's key again (a log-in
//       with the passkey, a recovery, a signing key replaced, a key file) passes one of two doors (device.ts
//       `adoptFromVault`, `adoptFor`), and both store through it: begun only once no forget of that account asked on
//       this page is on its way, and once the key is stored the account is named no longer (the list and the note).
//       Where the store fails the name stays.
//   THE DOCK'S OWN "LOG OUT" ARRIVAL   where the dock is nobody's by this page's record and somebody was named as the
//       load began, it waits for the retry (`arrivalWaits`) and then (`arrivalShows`) goes straight on to the dock's
//       first page if nobody is named any more (the sign-out is done, and there is nothing to ask), or says in one
//       sentence whose key is still here (`keyStandsWords`), with "Try again" (`askAll` once more, for those). The
//       dock still somebody's (a sign-out of which nothing was done), nobody named as the load began, and every other
//       app: the question as it was.
//
// NO GUARD IS HERE. That an account the dock signed out is in again only by its own log-in is device.ts `inHere` and
// enter.ts `refusedReturn` (gofractally/psibase#3409): an account named here was signed out by the dock, and those
// hold for it whether its key stands or not.
// NOT WAITED FOR: a forget asked by ANOTHER page of this browser (another tab's retry). One that arrives after a key
// was stored here deletes that key: the account is signed out once more, and its log-in is the way back.
import { accountNumberFromString } from "../../../../CommonApi/common/packages/common-lib/src/account-number";
import { type Stayed, notSignedOutWords } from "./remove-here";

/** What the rules ask of the page. */
export interface StandsDoors {
    /** The vault forgets the key it keeps for `account` (passkey.ts `forgetVaultKey`). Rejects where it did not say so: it refused, or gave no answer within its bound. */
    forget(account: string): Promise<unknown>;
    /** `account` is named so no longer: the record's list, and this host's note of it (device.ts `markKeyStands`). */
    unmark(account: string): void;
    /** For the console: what the vault said. Nothing of it is shown. */
    warn(...said: unknown[]): void;
}

/** Whether two texts name one account, by its number (a name that is stored hashed is written two ways). What names none equals nothing. */
const same = (a: string, b: string): boolean => {
    const number = accountNumberFromString(a);
    return number !== 0n && number === accountNumberFromString(b);
};

/** `accounts`, each once (by its number), in the order given. */
const once = (accounts: readonly string[]): string[] => accounts.filter((account, at) => !accounts.slice(0, at).some((before) => same(before, account)));

/** The forgets a page asks of the vault, and what waits for them. */
export interface Forgets {
    /**
     * The vault is asked to forget `account`'s key. Resolves where it said it did, and the account is named no longer.
     * REJECTS, with what the vault said, where it did not; nothing changed then. For a caller that says the failure
     * itself ("Sign out of this browser": remove-here.ts `signOutAll`).
     */
    forget(account: string): Promise<void>;
    /** `forget`, for a caller that only needs to know: true where the vault said it forgot the key; false where it did not (to the console). Never rejects. */
    ask(account: string): Promise<boolean>;
    /** Each of `accounts` is asked once, all at once. Answers those the vault did NOT say it forgot, in the order given. */
    askAll(accounts: readonly string[]): Promise<string[]>;
    /** Resolves once no forget of `account` asked here is on its way, however each of them ended. At once where none is. */
    answered(account: string): Promise<void>;
    /**
     * A KEY OF `account` IS STORED (`store`): begun only once no forget of the account is on its way, and once it is
     * stored the account is named no longer. Answers what `store` answered. Where `store` rejects, so does this, and
     * the name stays.
     */
    storing<T>(account: string, store: () => Promise<T>): Promise<T>;
}

export const forgets = (doors: StandsDoors): Forgets => {
    /** For an account's number: every forget of it asked here that may still be on its way. */
    const onTheWay = new Map<bigint, Promise<unknown>>();
    const forget = (account: string): Promise<void> => {
        const asked = Promise.resolve()
            .then(() => doors.forget(account))
            .then(() => doors.unmark(account));
        const number = accountNumberFromString(account);
        // (After those asked before it: what waits for the account waits for all of them, however each ended.)
        const before = onTheWay.get(number);
        onTheWay.set(
            number,
            asked.then(
                () => before,
                () => before,
            ),
        );
        return asked;
    };
    const ask = (account: string): Promise<boolean> =>
        forget(account).then(
            () => true,
            (e) => {
                doors.warn(e);
                return false;
            },
        );
    const answered = async (account: string): Promise<void> => {
        const number = accountNumberFromString(account);
        for (;;) {
            const waits = onTheWay.get(number);
            if (!waits) return;
            await waits;
            // (One asked while this waited is waited for too: only what was waited for is taken out.)
            if (onTheWay.get(number) === waits) onTheWay.delete(number);
        }
    };
    return {
        forget,
        ask,
        askAll: async (accounts) => {
            const each = once(accounts);
            const forgot = await Promise.all(each.map(ask));
            return each.filter((_, at) => !forgot[at]);
        },
        answered,
        storing: async (account, store) => {
            await answered(account);
            const stored = await store();
            doors.unmark(account);
            return stored;
        },
    };
};

/**
 * THE LOAD'S RETRY IS BEGUN, as a sign-in page starts and after it took the notes up. `top`: the page is a document
 * of its own; a page in a frame asks nothing (the vault's frame answers no such request under a framed page).
 * `named`: who the record names then. Answers who was named as the load began (`began`: nobody, for a page in a
 * frame) and, once the vault answered for all of them, who it did not say it forgot (`left`; never rejects).
 *
 * IT IS TOLD NOTHING ELSE, AND SO NOTHING ELSE DECIDES IT: not the app the page was opened for, not who that app or
 * the dock is entered as, not what the page goes on to show. Each named account is asked whether or not anything
 * waits for the answer.
 */
export const retryAtStart = (asks: Pick<Forgets, "askAll">, top: boolean, named: readonly string[]): { began: string[]; left: Promise<string[]> } => {
    const began = top ? [...named] : [];
    return { began, left: asks.askAll(began) };
};

/**
 * WHETHER THE "LOG OUT" ARRIVAL (`intent=guest`) WAITS FOR THE LOAD'S RETRY BEFORE IT SHOWS ANYTHING: the dock's own
 * (`dock`), WHERE THE DOCK IS NOBODY'S BY THIS PAGE'S RECORD (`who`: who the record says the dock is entered as, after
 * the take-up; nobody where it says none, or the empty name of an app the visitor left), and somebody was named as the
 * load began (`began`). Every other arrival shows its question at once, as it was.
 *
 * WHY THE DOCK MUST BE NOBODY'S. The dock's page sends the tab here for every sign-out the frame under it did not say
 * was all done: also for one of which NOTHING was done (the key store's part failed; no answer in time). Such a
 * sign-out leaves the dock entered, and names nobody. Where it meets a name that stands from an EARLIER sign-out, the
 * arrival must not go by that name: it would send the tab back into the dock as the account that pressed "Sign out"
 * with nothing said, or show a sentence about another account's key with nothing that logs the dock out. Which road
 * the arrival takes follows whether THIS sign-out was done: the dock's sign-out, done but for the key, has written
 * the dock as left (host/sign-out.ts `leftIn`; ../left-list.ts `takeUpLeft`). The retry is asked all the same
 * (`retryAtStart`).
 */
export const arrivalWaits = (dock: boolean, who: string | undefined, began: readonly string[]): boolean => dock && !who && began.length > 0;

/**
 * WHAT THE "LOG OUT" ARRIVAL SHOWS, once the load's retry was answered where it waits for it. `left`: who the vault
 * did not say it forgot.
 *   - `question`: the page's own question, as it was (an arrival that does not wait: `arrivalWaits`).
 *   - `on`: straight on to the dock's first page, with no question and no screen: the sign-out is done now.
 *   - `sentence`: whose key is still in this browser (`keyStandsWords`), with "Try again".
 */
export const arrivalShows = (dock: boolean, who: string | undefined, began: readonly string[], left: readonly string[]): "question" | "on" | "sentence" =>
    !arrivalWaits(dock, who, began) ? "question" : left.length === 0 ? "on" : "sentence";

/**
 * "SIGN OUT OF THIS BROWSER" ASKS THE VAULT FOR MORE ACCOUNTS THAN THE BROWSER LISTS: who of `named` (the record's
 * list of accounts whose key stands) is not among `listed` (the browser's accounts as the press began, each of which
 * the press asks the vault for anyway). Each once, by the account's number, in the order named. An account that left
 * the list with its key standing is still named, and the press must not say "signed out" over its key.
 */
export const namedBesideListed = (named: readonly string[], listed: readonly string[]): string[] => once(named).filter((name) => !listed.some((each) => same(each, name)));

/** Each of `accounts` as one that stayed for its key alone (remove-here.ts `Stayed`): the key is still in this browser, and the page knows nothing else of it. */
export const keyStayed = (accounts: readonly string[]): Stayed[] => once(accounts).map((account) => ({ account, key: true, refused: false, at: [] }));

/** The sentence for accounts whose key is still in this browser: the key's clause of "Sign out of this browser" (remove-here.ts), and no other. */
export const keyStandsWords = (accounts: readonly string[]): string => notSignedOutWords(keyStayed(accounts), (app) => app);
