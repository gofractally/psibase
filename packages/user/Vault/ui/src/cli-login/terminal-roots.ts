// The account's key roots, for the terminal that is signed in (cli-login).
//
// An account's key in every app is derived from two roots (key-roots.ts), and the roots from P, the vault secret
// its passkey makes (passkey/account-keys.ts `vaultSecretOf`). In this browser nothing ever leaves the vault but an
// operation's result (session.ts). A terminal has no passkey to make the roots from, so signing a terminal in hands
// it the two ROOT PRIVATE KEYS with the account's signing key: in the same sealed record, to the same one-time key,
// after the same passkey prompt. There they go into the terminal's vault (rust/psibase_vault `roots`) and are never
// given out again; its plugins get operations, as here.
//
// WITH THEM GOES THE APP-KEYS MASTER, M (app-keys.ts `masterFrom`): the 32 bytes every app's own keys and the
// account's first-contact key come from (KeyRoots/APP-KEYS-DESIGN.md, section 3). The older `enc` root opens nothing
// that is sealed to the keys an account publishes now; M does.
//
// WHAT THAT GIVES THE TERMINAL, said plainly because it is more than the signing key: it can open EVERYTHING SEALED
// TO THE ACCOUNT on this network, in every app, including apps the person has not opened yet (first contact), what
// was sealed before and what is sealed later. Replacing the account's signing key ("Sign out other devices") ends
// what the terminal can sign as the account on the chain; it does NOT take the roots or M back, and nothing does yet.
// WHAT IT DOES NOT GIVE: P, the passkey's secret, the owner and active keys' source, any app's wallet seeds or
// settings key (those come from P by other steps, derive.ts; M is one one-way step from P and leads to none of them).
//
// This is the ONE place a root's private key, or M, is written out. It is from P as THIS passkey makes it: the page has
// just checked that the passkey is the account's (page.ts `adopted`).

import { bytesToHex, concatBytes } from "@noble/hashes/utils";

import { masterFrom } from "../app-keys";
import { rootPrivate } from "../key-roots";
import { accountNumber } from "../passkey/account-keys";
import { GENERATION } from "../session";
import { type HandedRoots } from "./cli-login-link";

/** The two roots of `account`, and its app-keys master, from its vault secret `p` (the caller's, and the caller wipes it). */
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
    const m = masterFrom(p, { chainId, account: accountNumber(account) }, GENERATION);
    try {
        return { enc: whole("enc"), sig: whole("sig"), master: bytesToHex(m) };
    } finally {
        m.fill(0);
    }
};
