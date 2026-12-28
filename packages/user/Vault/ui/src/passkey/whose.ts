// WHETHER A PASSKEY IS AN ACCOUNT'S, where this browser keeps no vault of the account to test it against (the vault's
// own page on the way into an app, enter/page.ts; the vault's own unlock, ops.ts `openOwnWith`).
//
// THE TEST IS THE KEY: a passkey is the account's if the active key it derives for the account, at the sequence
// numbers the chain has, is the key the chain names. What the passkey says of itself (its user id, labels.ts
// `accountOfUserId`) is a label and decides nothing where the chain's record was read: a passkey made for one name
// may be given another account's keys (an account handed over to its holder), and it then derives that account's key
// while it still says the name it was made for.
//
// Only where the chain's record could NOT be read is there nothing to compare with, and the label is all there is. IT
// IS THEN TAKEN FOR ONE THING ONLY: a secret that is held from the vault's backup file, at the vault's own unlock
// (`mayTakeHeld`). It makes no vault where nothing is held, and no key is kept by it: a vault is made only with a
// passkey that was found to be the account's by the key (session.ts `openWith`).
import type { ChainRecord } from "../cli-login/chain-record";
import { keyId } from "../cli-login/chain-record";
import { accountNumber, activeSecret, bytesToHex, ownerSecret, publicKeyHex } from "./account-keys";
import { accountOfUserId } from "./labels";

export type Whose =
    /** The account's: by the key it derives (`by: "key"`), or, the chain unread, by what it says (`by: "label"`). */
    | { its: true; by: "key" | "label" }
    /** Not the account's. `says`: the account the passkey says it is for, to describe it with; never the reason where `why` is "key". */
    | { its: false; why: "key" | "label"; says?: string };

/** What of a passkey this needs (passkey.ts `Unlocked`). Nothing here is kept or wiped: the caller's. */
export type Passkey = { chainId: Uint8Array; root: Uint8Array; userId?: Uint8Array | string };

/** The active public key `passkey` derives for `account` at the chain's sequence numbers. */
const derivedActive = (passkey: Passkey, account: string, ownerSeq: bigint, activeSeq: bigint): string => {
    const n = accountNumber(account);
    if (n === 0n) throw new Error(`${account} is not a valid account name.`);
    const owner = ownerSecret(passkey.chainId, passkey.root, n, ownerSeq);
    const active = activeSecret(passkey.chainId, passkey.root, n, ownerSeq, activeSeq);
    try {
        return publicKeyHex(active);
    } finally {
        owner.fill(0);
        active.fill(0);
    }
};

const same = (a: string, b: string): boolean => {
    try {
        return keyId(a) === keyId(b);
    } catch {
        return false;
    }
};

/**
 * `chain`: the account's record as the chain has it, or undefined where it could not be read (the node did not
 * answer, does not know this browser, or names no such account).
 */
export const whoseIs = (passkey: Passkey, account: string, chain: Pick<ChainRecord, "owner" | "active"> | undefined): Whose => {
    const says = accountOfUserId(passkey.userId, bytesToHex(passkey.chainId))?.account;
    if (chain) {
        if (same(derivedActive(passkey, account, chain.owner.seq, chain.active.seq), chain.active.key)) return { its: true, by: "key" };
        return { its: false, why: "key", ...(says ? { says } : {}) };
    }
    if (says === account) return { its: true, by: "label" };
    return { its: false, why: "label", ...(says ? { says } : {}) };
};

/**
 * WHETHER THE VAULT'S OWN UNLOCK TAKES, WITH THIS PASSKEY, A SECRET THAT IS HELD FROM THE VAULT'S BACKUP FILE (ops.ts
 * `openOwnWith`): to open the vault that is kept here with it, or, where none is kept, to make the vault from it.
 * WIDER than `whoseIs`, never narrower: the passkey derives the account's key on the chain, OR it says the account.
 * Whoever brought the file and its password has the vault's secret already, and the test keeps another account's
 * passkey off it. Refused only where neither holds.
 *
 * THAT IS ALL IT DECIDES. Where nothing is held it makes no vault: one is made there only with a passkey that derives
 * the key the chain names (`whoseIs`, by the key).
 */
export const mayTakeHeld = (passkey: Passkey, account: string, chain: Pick<ChainRecord, "owner" | "active"> | undefined): boolean => {
    const whose = whoseIs(passkey, account, chain);
    return whose.its || whose.says === account;
};
