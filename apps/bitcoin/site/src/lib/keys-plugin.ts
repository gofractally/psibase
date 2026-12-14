// The wallet's keys as the app's own client plugin answers them (the plugin's `wallet_*` methods, which hand the
// question to the host: `psibase_client_plugin::host::vault_sign` says what the keys are and who may ask). What
// crosses is a path and 32 bytes to sign; what comes back is public keys and signatures. Between the page and the
// plugin bytes are carried as the library carries them (hex text in JSON); here they are bytes.
//
// `call` is the plugin, as the account the page shows; it is a parameter so that the tests can stand in for it.
import { sha256 } from "@noble/hashes/sha2.js";
import { createBase58check, hex } from "@scure/base";

import type { SignRequest, WalletKeys } from "./keys";

export type PluginCall = (method: string, args: Record<string, unknown>) => Promise<unknown>;

/** `psibase_client_plugin::host::vault_state`. */
export const VAULT_STATE = { none: 0, locked: 1, unlocked: 2, unavailable: 3 } as const;
/** `host::vault_sign_kind`, `host::vault_ticket_kind`. */
const SIGN_KIND = { ecdsa: 0, schnorr: 1 } as const;
export const TICKET_KIND = { show: 1, bringIn: 2 } as const;

/** BIP32's text for an extended key: Base58Check of its 78 bytes. */
const xpubText = createBase58check(sha256);

export interface PluginKeys extends Pick<WalletKeys, "xpub" | "sign"> {
    /** One of `VAULT_STATE`. */
    state(): Promise<number>;
    /** The wallets brought in by their recovery phrase. */
    names(): Promise<string[]>;
    /** A ticket for the vault's own page to show `seed`'s recovery phrase, or to take one in under that name. */
    ticket(kind: (typeof TICKET_KIND)[keyof typeof TICKET_KIND], seed: string): Promise<string>;
}

/** `seed`: which of the account's wallets is open (read at each call). */
export const pluginKeys = (call: PluginCall, seed: () => string): PluginKeys => {
    const key = (path: number[], tweak?: Uint8Array) => ({ seed: seed(), path, tweak: tweak ? hex.encode(tweak) : "" });
    return {
        async state() {
            const state = await call("wallet_status", {});
            return typeof state === "number" ? state : VAULT_STATE.unavailable;
        },
        async xpub(path: number[]) {
            const bytes = await call("wallet_xpub", { key: key(path) });
            if (typeof bytes !== "string" || bytes.length !== 156) throw new Error("The vault's answer is not an extended public key.");
            return xpubText.encode(hex.decode(bytes));
        },
        async sign(requests: SignRequest[]) {
            const signatures = await call("wallet_sign", {
                items: requests.map((r) =>
                    r.kind === "ecdsa"
                        ? { kind: SIGN_KIND.ecdsa, key: key(r.path), digest: hex.encode(r.digest) }
                        : { kind: SIGN_KIND.schnorr, key: key(r.path, r.tweak), digest: hex.encode(r.message) },
                ),
            });
            // One signature a request, each 64 bytes, or nothing is used.
            if (!Array.isArray(signatures) || signatures.length !== requests.length || !signatures.every((s) => typeof s === "string" && s.length === 128))
                throw new Error("The vault's answer is not one signature for each request.");
            return (signatures as string[]).map((s) => hex.decode(s));
        },
        async names() {
            const names = await call("wallet_names", {});
            return Array.isArray(names) ? names.filter((n): n is string => typeof n === "string") : [];
        },
        async ticket(kind, name) {
            const ticket = await call("wallet_ticket", { kind, seed: name });
            if (typeof ticket !== "string" || !ticket) throw new Error("The vault gave no ticket.");
            return ticket;
        },
    };
};
