// The account's key roots, for the terminal that is signed in (cli-login).
//
// An account's key in every app is derived from two roots (key-roots.ts), and the roots from P, the vault secret
// its passkey makes (passkey/account-keys.ts `vaultSecretOf`). In this browser nothing ever leaves the vault but an
// operation's result (session.ts). A terminal has no passkey to make the roots from, so signing a terminal in hands
// it the two ROOT PRIVATE KEYS with the account's signing key: in the same sealed record, to the same one-time key,
// after the same passkey prompt. There they go into the terminal's vault (rust/psibase_vault `roots`) and are never
// given out again; its plugins get operations, as here.
//
// WHAT THAT GIVES THE TERMINAL, said plainly because it is more than the signing key: the account's key in EVERY
// app on this network, for as long as these roots are the account's. Replacing the account's signing key ("Sign out
// other devices") ends what the terminal can sign as the account on the chain; it does NOT take the roots back.
//
// This is the ONE place a root's private key is written out. It is from P as THIS passkey makes it: the page has
// just checked that the passkey is the account's (page.ts `adopted`).

import { bytesToHex, concatBytes } from "@noble/hashes/utils";

import { rootPrivate } from "../key-roots";
import { type HandedRoots } from "./cli-login-link";

/** The two roots of `account` from its vault secret `p` (the caller's, and the caller wipes it). */
export const rootsForTerminal = (p: Uint8Array, chainId: Uint8Array, account: string): HandedRoots => {
    const whole = (kind: "enc" | "sig") => {
        const root = rootPrivate(p, chainId, account, kind);
        const both = concatBytes(root.key, root.chainCode);
        try {
            return bytesToHex(both);
        } finally {
            both.fill(0);
            root.key.fill(0);
            root.chainCode.fill(0);
        }
    };
    return { enc: whole("enc"), sig: whole("sig") };
};
