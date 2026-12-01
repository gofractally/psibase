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

const SEED = "bitcoin";
const SUITE = "bip39-bip32-k1-v1";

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
    seed: SEED,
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
                    : `${status.page}&return=${encodeURIComponent(returnTo)}`,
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
    `${await vault<string>("requestExport", [SEED])}&return=${encodeURIComponent(returnTo)}`;

/** The vault's own page for this account: lock, back up, restore. */
export const vaultPageUrl = async (returnTo: string) => {
    const status = await vault<VaultStatus>("status");
    return `${status.page}&return=${encodeURIComponent(returnTo)}`;
};
