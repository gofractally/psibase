// The wallet's keys, held by the vault (gofractally/psibase#2334). Every
// question goes to this app's own client plugin (keys-plugin.ts), as the
// account the page shows; the plugin hands it to the host, which knows
// that it is this app asking and has the vault derive this app's own keys
// and answer with public keys and signatures. Nothing private reaches this
// page, and the page reaches nothing but its own plugin.
//
// The wallet has one hierarchy, the sub-seed it calls "bitcoin": a 24-word
// BIP39 phrase's BIP32 master on secp256k1, so the same words restore it in
// any other wallet.
import { account, siblingUrl } from "@psibase/common-lib";

import { bridgePlugin } from "./bridge-plugin";
import type { KeysStatus, SignRequest, WalletKeys } from "./keys";
import { type PluginCall, TICKET_KIND, VAULT_STATE, pluginKeys } from "./keys-plugin";

/** The wallet every account has: a sub-seed the vault derives. */
export const OWN_WALLET = "bitcoin";
/** Wallets brought in by their recovery phrase have names of this kind. */
const IMPORTED = "imported/";
const SEED_KEY = "btcwallet.wallet";

// Which of the account's wallets is open. A name only; remembered in this
// browser. The vault refuses a name that is not one of this app's.
let seed = (() => {
    try {
        const kept = localStorage.getItem(SEED_KEY);
        return kept && (kept === OWN_WALLET || kept.startsWith(IMPORTED)) ? kept : OWN_WALLET;
    } catch {
        return OWN_WALLET;
    }
})();

export const currentWallet = () => seed;

/** Opens another of the account's wallets; the page is loaded afresh for it. */
export const openWallet = (name: string) => {
    try {
        localStorage.setItem(SEED_KEY, name);
    } catch {
        // Not kept: it is this visit's choice only.
    }
    seed = name;
    window.location.reload();
};

export const walletLabel = (name: string) =>
    name === OWN_WALLET ? "This vault's wallet" : `Imported wallet ${name.slice(IMPORTED.length)}`;

// The plugin is called AS the account the page shows (`status` reads it
// from the library; it is read again whenever the keys may have changed
// hands): a page that shows one account never has another's keys answer.
let shown: string | null = null;
const call: PluginCall = (method, args) =>
    (bridgePlugin().callAs as (account: string | null, method: string, args: Record<string, unknown>) => Promise<unknown>)(shown, method, args);
const keys = pluginKeys(call, () => seed);

/** The vault's own page for an account: where its vault is made, unlocked, backed up. */
const vaultPage = (who: string) => `${siblingUrl(null, "vault", null)}/?${new URLSearchParams({ account: who })}`;

const pathOf = (address: string) => {
    const at = new URL(address);
    return `${at.pathname}${at.search}`;
};

export const vaultKeys: WalletKeys = {
    // WHO IS SIGNED IN is the library's word (common-lib `account`), as in
    // every app. What the vault says is about the keys: whether that
    // account has a vault on this device, and whether it is open.
    async status(): Promise<KeysStatus> {
        // (Asked now: this is called again whenever the keys may have changed hands.)
        const who = await account.refresh();
        shown = who ?? null;
        // (Who is signed in could not be asked: said, and no account's keys are asked for.)
        if (who === undefined) throw new Error("Could not ask who is signed in. Try again in a moment.");
        // Nobody is signed in: the vault has nothing to say, and is not asked.
        if (!who)
            return { account: null, unlocked: false, exists: false, unlockUrl: (returnTo) => account.links.signIn(pathOf(returnTo)) };
        const state = await keys.state();
        // (The vault could not be asked: said, not shown as "no vault", so that nobody is offered to make one over their own.)
        if (state === VAULT_STATE.unavailable) throw new Error("Your vault could not be reached. Try again in a moment.");
        return {
            account: who,
            unlocked: state === VAULT_STATE.unlocked,
            exists: state === VAULT_STATE.locked || state === VAULT_STATE.unlocked,
            // The account's passkey, on the vault's page (by way of the
            // sign-in page, which sends the visitor on), and back.
            unlockUrl: (returnTo: string) =>
                `${siblingUrl(null, "supervisor", null)}/sign-in.html?${new URLSearchParams({
                    step: "vault",
                    account: who,
                    return: returnTo,
                })}`,
        };
    },

    xpub: (path: number[]) => keys.xpub(path),
    sign: (requests: SignRequest[]) => keys.sign(requests),
};

/**
 * The address of the vault's page that shows this wallet's 24 words (after
 * the passkey, on the vault's origin). The words never come here.
 */
export const recoveryPhraseUrl = async (returnTo: string) =>
    `${vaultPage(await signedIn())}&export=${encodeURIComponent(await keys.ticket(TICKET_KIND.show, seed))}&return=${encodeURIComponent(returnTo)}`;

/** The account whose keys these are: the one the page shows. */
const signedIn = async (): Promise<string> => {
    const who = shown ?? (shown = (await account.refresh()) ?? null);
    if (!who) throw new Error("Sign in first.");
    return who;
};

/** The account's wallets: its own, then those brought in. */
export const listWallets = async (): Promise<string[]> => {
    await signedIn();
    const imported = await keys.names();
    // One that was open and is no longer there (another browser's choice)
    // falls back to the account's own.
    if (seed !== OWN_WALLET && !imported.includes(seed)) seed = OWN_WALLET;
    return [OWN_WALLET, ...imported.sort()];
};

/**
 * The address of the vault's page that takes in an existing wallet's
 * recovery phrase, under the next free name. The words are typed there;
 * this app learns only that the wallet now exists.
 */
export const importWalletUrl = async (returnTo: string) => {
    const who = await signedIn();
    const taken = await keys.names();
    let n = 1;
    while (taken.includes(`${IMPORTED}${n}`)) ++n;
    const name = `${IMPORTED}${n}`;
    // Opened on return, if the phrase was taken in.
    try {
        sessionStorage.setItem("btcwallet.importing", name);
    } catch {
        // It can be opened from Settings instead.
    }
    return `${vaultPage(who)}&import=${encodeURIComponent(await keys.ticket(TICKET_KIND.bringIn, name))}&return=${encodeURIComponent(returnTo)}`;
};

/** After coming back from the vault: opens the wallet that was just brought in. */
export const openImportedOnReturn = async () => {
    let name: string | null = null;
    try {
        name = sessionStorage.getItem("btcwallet.importing");
        sessionStorage.removeItem("btcwallet.importing");
    } catch {
        return;
    }
    if (!name || name === seed) return;
    await signedIn();
    if ((await keys.names()).includes(name)) openWallet(name);
};

/** The vault's own page for this account: lock, back up, restore. */
export const vaultPageUrl = async (returnTo: string) => `${vaultPage(await signedIn())}&return=${encodeURIComponent(returnTo)}`;
