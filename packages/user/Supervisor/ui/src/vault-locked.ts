// A transaction needed an account's signature and the account's vault was
// locked (gofractally/psibase#2334, section 8: by its holder; it has no
// lock by time). Supervisor, inside an app's
// page, cannot ask for a passkey there. It leaves a note and asks the app's
// page to send the visitor to the sign-in page, as it does when a session
// is missing; the sign-in page reads the note and sends them on to the
// vault's page, which unlocks the vault with the passkey and returns them
// to where they were.
const KEY = "psibase.vault-locked.v1";
const FRESH_MS = 60_000;

export const noteVaultLocked = (account: string) => {
    if (account) window.localStorage.setItem(KEY, JSON.stringify({ account, at: Date.now() }));
};

/**
 * The account whose vault a transaction just found locked, once. `anyAge`: the note's age is not asked. That is for
 * the dock's round, which says its cause in its address (sign-in/key-again.ts): the note then only names the account.
 */
export const takeVaultLocked = (anyAge = false): string | undefined => {
    const kept = window.localStorage.getItem(KEY);
    window.localStorage.removeItem(KEY);
    try {
        const note = JSON.parse(kept ?? "null") as { account?: unknown; at?: unknown } | null;
        return note && typeof note.account === "string" && typeof note.at === "number" && (anyAge || Date.now() - note.at < FRESH_MS)
            ? note.account
            : undefined;
    } catch {
        return undefined;
    }
};

// The same road for a key that is not there. A transaction needed the
// account's signature and the vault keeps no key for it that the network
// takes: none at all, or the one from before the account's signing key was
// replaced on another device (the plugins ask for the key the chain has
// now, so an old one is simply not the one asked for). The account's
// passkey puts that right: logging in to the account makes the vault take
// its present key. Supervisor leaves this note and asks the app's page to
// send the visitor to the sign-in page, which reads it and asks for the
// passkey (sign-in/main.ts).
const MISSING_KEY = "psibase.key-missing.v1";

export const noteKeyMissing = (account: string) => {
    if (account) window.localStorage.setItem(MISSING_KEY, JSON.stringify({ account, at: Date.now() }));
};

/** The account a transaction just found no key for, once. `anyAge`: as for `takeVaultLocked`. */
export const takeKeyMissing = (anyAge = false): string | undefined => {
    const kept = window.localStorage.getItem(MISSING_KEY);
    window.localStorage.removeItem(MISSING_KEY);
    try {
        const note = JSON.parse(kept ?? "null") as { account?: unknown; at?: unknown } | null;
        return note && typeof note.account === "string" && typeof note.at === "number" && (anyAge || Date.now() - note.at < FRESH_MS)
            ? note.account
            : undefined;
    } catch {
        return undefined;
    }
};
