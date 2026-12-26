// WHAT A TERMINAL IS HANDED (cli-login-link.ts `HandOff`), made from what opened the account: its signing key for the
// sequence numbers the chain has now, and P, the account's vault secret.
//
// THE SAME WHICHEVER OPENED THE ACCOUNT: a passkey, or the account's secret key typed in a passkey's place
// (gofractally/psibase#3314). Both give this network's root (../passkey/passkey.ts `unlockWith`), and everything here
// is made of the root and nothing else of what was used.
//
// P IS STILL WRITTEN OUT BY ONE CALLER, the sign-in page: how it is written into the record is the page's to give
// (`written`), and nothing here names it.
import { accountNumber, publicKeyHex, vaultSecretOf } from "../passkey/account-keys";
import { wifEncode } from "../passkey/common-lib";
import { activeKeyOf } from "../passkey/ops";
import type { Unlocked } from "../passkey/passkey";
import type { HandOff } from "./cli-login-link";

/**
 * The record for the terminal, and the public half of the signing key in it (the caller checks that it is the key
 * the chain has). The key's bytes and P are wiped here; the record carries them as text, as it always did.
 */
export const handedOver = (
    unlocked: Unlocked,
    name: string,
    seq: { owner: bigint; active: bigint },
    chain: string,
    expires: number,
    /** P as the record carries it (the page's: terminal-secret.ts). */
    written: (p: Uint8Array) => string,
): { publicKey: string; handOff: HandOff } => {
    const secret = activeKeyOf(unlocked, name, seq.owner, seq.active);
    const p = vaultSecretOf(unlocked.chainId, unlocked.root, accountNumber(name));
    try {
        return { publicKey: publicKeyHex(secret), handOff: { chain, account: name, privateKey: wifEncode(secret), expires, secret: written(p) } };
    } finally {
        secret.fill(0);
        p.fill(0);
    }
};
