// The wallet's keys, held by the vault (gofractally/psibase#2334). Every
// call goes to host:vault through Supervisor, which tells the vault that
// it is this app asking; the vault derives this app's own keys and answers
// with public keys and signatures. Nothing private reaches this page.
//
// The wallet has one hierarchy, the sub-seed it calls "bitcoin": a 24-word
// BIP39 phrase's BIP32 master on secp256k1, so the same words restore it in
// any other wallet.
import { getSupervisor, siblingUrl } from "@psibase/common-lib";

import type { KeysStatus, SignRequest, WalletKeys } from "./keys";

/** The wallet every account has: a sub-seed the vault derives. */
export const OWN_WALLET = "bitcoin";
/** Wallets brought in by their recovery phrase have names of this kind. */
const IMPORTED = "imported/";
const SUITE = "bip39-bip32-k1-v1";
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

const hex = (bytes: Uint8Array) =>
    Array.from(bytes, (b) => b.toString(16).padStart(2, "0")).join("");
const unhex = (text: string) =>
    Uint8Array.from(text.match(/.{2}/g) ?? [], (b) => parseInt(b, 16));

const vault = <T>(method: string, params: unknown[] = []): Promise<T> =>
    getSupervisor().functionCall({
        service: "host",
        plugin: "vault",
        intf: "keys",
        method,
        params,
    }) as Promise<T>;

const ref = (path: number[], tweak?: Uint8Array) => ({
    seed,
    suite: SUITE,
    path,
    tweak: tweak ? hex(tweak) : undefined,
    expected: undefined,
});

interface VaultStatus {
    account?: string | null;
    state: "signed-out" | "none" | "locked" | "unlocked" | "unavailable";
    page: string;
}

/** The network's sign-in, which returns the visitor to this app. */
export const signInUrl = (returnPath = "/") =>
    `${siblingUrl(null, "supervisor", null)}/sign-in.html?${new URLSearchParams({
        app: window.location.hostname.split(".")[0],
        path: returnPath,
    })}`;

export const vaultKeys: WalletKeys = {
    async status(): Promise<KeysStatus> {
        const status = await vault<VaultStatus>("status");
        const signedOut = status.state === "signed-out" || !status.account;
        return {
            account: status.account ?? null,
            unlocked: status.state === "unlocked",
            exists: status.state === "locked" || status.state === "unlocked",
            unlockUrl: (returnTo: string) =>
                signedOut
                    ? signInUrl(new URL(returnTo).pathname)
                    : // The account's passkey, on the network's sign-in page, and back.
                      `${siblingUrl(null, "supervisor", null)}/sign-in.html?${new URLSearchParams({
                          step: "vault",
                          account: status.account!,
                          return: returnTo,
                      })}`,
        };
    },

    xpub: (path: number[]) => vault<string>("extendedPublic", [ref(path)]),

    async sign(requests: SignRequest[]): Promise<Uint8Array[]> {
        const signatures = await vault<string[]>("sign", [
            requests.map((r) => ({
                kind: r.kind,
                key: ref(r.path, r.kind === "schnorr" ? r.tweak : undefined),
                payload: hex(r.kind === "ecdsa" ? r.digest : r.message),
            })),
        ]);
        return signatures.map(unhex);
    },
};

/**
 * The address of the vault's page that shows this wallet's 24 words (after
 * the passkey, on the vault's origin). The words never come here.
 */
export const recoveryPhraseUrl = async (returnTo: string) =>
    `${await vault<string>("requestExport", [seed])}&return=${encodeURIComponent(returnTo)}`;

/** The account's wallets: its own, then those brought in. */
export const listWallets = async (): Promise<string[]> => {
    const imported = await vault<string[]>("listImported");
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
    const taken = await vault<string[]>("listImported");
    let n = 1;
    while (taken.includes(`${IMPORTED}${n}`)) ++n;
    const name = `${IMPORTED}${n}`;
    // Opened on return, if the phrase was taken in.
    try {
        sessionStorage.setItem("btcwallet.importing", name);
    } catch {
        // It can be opened from Settings instead.
    }
    return `${await vault<string>("requestImport", [name])}&return=${encodeURIComponent(returnTo)}`;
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
    if (name && name !== seed && (await vault<string[]>("listImported")).includes(name)) openWallet(name);
};

/** The vault's own page for this account: lock, back up, restore. */
export const vaultPageUrl = async (returnTo: string) => {
    const status = await vault<VaultStatus>("status");
    return `${status.page}&return=${encodeURIComponent(returnTo)}`;
};
