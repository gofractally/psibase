// HOW OFTEN THE PLUGINS ARE TOLD OF AN ACCOUNT BEFORE THEIR REFUSAL IS BELIEVED (gofractally/psibase#3208).
//
// Telling the plugins that an account is used here (host:login's `adoptAccountFor` and `adoptVaultAccountFor`) signs
// the account's login, in the vault. Two answers to that can be wrong for about a block and right after it:
//
//   - "Account not found" (and auth-sig's "Key not found"): the plugins look an account up through their own query
//     path, which can trail the node's view by a block. Tried again, whoever asks.
//   - The vault's "No key for this account is kept in this browser": the vault is asked to sign with the key the
//     plugins' query path names for the account. Where THIS PAGE has just put a key of the account's in the vault (a
//     sign-up, a recovery, a key file), that path may still name the key from before it, which the vault rightly does
//     not have; a block later it names the new one. There the refusal is tried again.
//
// Where this page put no key anywhere (an account its plugins had not met, taken up on the way into an app: `loggingIn`
// below), THE VAULT'S REFUSAL IS FINAL AT THE FIRST ANSWER, whether a person pressed for the round or not. No wait can
// bring a key into the vault's frame: under Safari that frame's storage is its own, dropped when Safari ended;
// elsewhere the vault keeps no key for the account at all. What follows is the caller's and needs no second answer: a
// round nobody pressed for goes on to the vault's own page (quiet-entry.ts), a pressed one asks for the passkey
// (main.ts `keyAgain`). Eight tries of it held the page for about eight seconds before either, and each was a red line
// in the console.

/** How often the plugins are told, at most. */
export const TRIES = 8;
/** How long is waited between two tries: most of a block. */
export const APART_MS = 700;

const textOf = (failure: unknown): string => String((failure as Error)?.message ?? failure).toLowerCase();

/**
 * Whether the plugins are told again after `failure`. `keyPutHere`: this page has just put a key of the account's in
 * the vault, so the key the plugins' query path names for the account may still be the one from before it.
 */
export const triedAgain = (failure: unknown, keyPutHere: boolean): boolean => {
    const text = textOf(failure);
    if (text.includes("not found") || text.includes("active key")) return true;
    return keyPutHere && text.includes("no key");
};

const waiting = (ms: number) => new Promise<void>((done) => setTimeout(done, ms));

/**
 * Tells the plugins of an account (`adopt`), again for as long as `triedAgain` says and `TRIES` times at most, with a
 * wait BETWEEN two tries and none after the last. Fails with the last failure.
 */
export const adopting = async (adopt: () => Promise<unknown>, keyPutHere: boolean, wait: (ms: number) => Promise<void> = waiting): Promise<void> => {
    for (let attempt = 1; ; ++attempt) {
        try {
            await adopt();
            return;
        } catch (e) {
            if (attempt >= TRIES || !triedAgain(e, keyPutHere)) throw e;
            await wait(APART_MS);
        }
    }
};

/** What signing an account in with a key the person brought as a key file asks, each for the account and the key the caller has. */
export type BroughtDoors<T> = {
    /** The vault keeps the key under the account's name (passkey.ts `keepBroughtInVault`): the name it keeps the key under. */
    keep: () => Promise<string>;
    /** The plugins are told of the account with its key (`adoptAccountFor`, by `adopting`): they check both and sign the account's login. */
    adopt: () => Promise<T>;
    /** The vault takes the account's name off that key again (passkey.ts `dropBroughtInVault`). */
    drop: (publicKey: string) => Promise<void>;
    /** Told what failed where the name could not be taken off. */
    warn: (failure: unknown) => void;
};

/**
 * SIGNS AN ACCOUNT IN WITH A KEY THE PERSON BROUGHT AS A KEY FILE: THE VAULT FIRST, THE PLUGINS AFTER
 * (gofractally/psibase#3409). The vault is handed the key WITH THE ACCOUNT'S NAME before the plugins see it, so that
 * at no moment the account is signed in with its key kept under no name, which no sign-out would take. Where the
 * vault does not keep it, the plugins are not told and the vault's own words are the failure. Where the plugins then
 * refuse the account, the name comes off the key again and the plugins' failure is the one that is said, whatever
 * became of the taking off (a key that stays is still named: its account's sign-out takes it).
 */
export const bringing = async <T>(doors: BroughtDoors<T>): Promise<T> => {
    const publicKey = await doors.keep();
    try {
        return await doors.adopt();
    } catch (e) {
        await doors.drop(publicKey).catch(doors.warn);
        throw e;
    }
};

/** The two things asked of host:login on the way into an app, each for the app and the account the caller has. */
export type LoginWays = {
    /** `loginFor`: an account the plugins know is logged in. */
    login: () => Promise<unknown>;
    /** `adoptVaultAccountFor`: the plugins are told of the account, and sign its login with the key the vault keeps. */
    adopt: () => Promise<unknown>;
};

/**
 * Logs an account in to an app on this browser. An account this browser lists that the plugins HERE have not met was
 * made on the vault's own page and came by none of these pages (arrived-list.ts), so only the frame under the app it
 * was made for told its plugins. They are told now, as a sign-up on these pages told them; the login is signed in the
 * vault. This page put no key there: where the vault's frame here holds none for the account, that is the answer.
 */
export const loggingIn = async (ways: LoginWays, wait?: (ms: number) => Promise<void>): Promise<unknown> => {
    try {
        return await ways.login();
    } catch (e) {
        if (!/not known to this device/i.test(textOf(e))) throw e;
        return await adopting(ways.adopt, false, wait);
    }
};
