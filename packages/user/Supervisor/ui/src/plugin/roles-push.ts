// `push-pre-approved` (supervisor:roles/host): THE BYTES THAT LEAVE.
//
// One action of the calling plugin's own service, from an account whose auth
// service is that service, as a transaction with NO CLAIM AND NO PROOF: the
// node's first check asks that account's auth service, which has the approval
// already recorded. The vault is not asked; no key signs.
//
// The bounds are plugin/roles-host.ts `whyNotPushed`. Bound 3 (no claim, no
// proof) is checked HERE, ON THE BYTES, after they are packed and before they
// leave (`carried`): not on a count somebody states.

import { transactionBytes } from "@psibase/common-lib";
import type { SigningHead } from "@psibase/common-lib/tapos";

import { claimsOf, numbered, packSignedTransaction, packTransaction, sentBy, signedOf, type PackedClaim } from "../host/transaction";

/** The chain's head as the node packs it (`GET /common/tapos/head`), read by common-lib `readSigningHead`. */
export type Head = SigningHead;
/** How far ahead of the chain's head the transaction expires, in seconds: a hash-mode transaction's life. */
export const AHEAD_SECONDS = transactionBytes.HASH_SIGN_AHEAD_SECONDS;

/**
 * The packed signed transaction of the one action, for the head just read: its header names the head's block and
 * expires a few seconds after the head's time; with no claim it states no budget, and nothing signs it, so the
 * head's block id enters nowhere. (`claims`, `proofs`: none. Given only by tests, to show that `carried` sees them.)
 * The action is the plugin's, BY NAME (a legacy plugin's call names them): numbered here, once, where it is packed
 * (../host/transaction.ts `numbered`, `sentBy`).
 */
export const packUnsigned = (
    action: { sender: string; service: string; method: string; data: Uint8Array },
    head: Head,
    claims: PackedClaim[] = [],
    proofs: Uint8Array[] = [],
): Uint8Array =>
    packSignedTransaction(packTransaction(sentBy(action.sender, [numbered(action)]), { expiration: head.headTime + BigInt(AHEAD_SECONDS), flags: 0, refBlockIndex: head.refBlockIndex, claimBudget: 0 }, claims), proofs);

/** How many claims and proofs the packed signed transaction carries, read from its bytes (strictly: throws on bytes that are not one). */
export const carried = (packed: Uint8Array): number => {
    const { transaction, proofs } = signedOf(packed);
    return claimsOf(transaction).length + proofs.length;
};

/** The node's answer to the push: undefined, it is in a block; else the node's words (they name the check that failed, never the service's reason). */
export const whyNotAccepted = (status: number, body: string): string | undefined => {
    let reply: { level?: unknown; outcome?: unknown; error?: unknown } | undefined;
    try {
        reply = JSON.parse(body) as typeof reply;
    } catch {
        reply = undefined;
    }
    if (status === 200 && reply?.outcome === "ok" && (reply.level === "block" || reply.level === "final")) return undefined;
    const words = typeof reply?.error === "string" && reply.error ? reply.error : body && !reply ? body : `the node answered ${status}`;
    return words.replace(/\s+/g, " ").trim().slice(0, 300);
};
