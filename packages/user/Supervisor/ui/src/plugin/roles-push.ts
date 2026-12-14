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

import { claimsOf, packSignedTransaction, packTransaction, signedOf, type PackedClaim } from "../host/transaction";

export type Head = { refBlockIndex: number; refBlockSuffix: number; time: string };
/** How far ahead of the chain's head the transaction expires, in seconds. */
export const AHEAD_SECONDS = 8;

/** The packed signed transaction of the one action. (`claims`, `proofs`: none. Given only by tests, to show that `carried` sees them.) */
export const packUnsigned = (
    action: { sender: string; service: string; method: string; data: Uint8Array },
    head: Head,
    claims: PackedClaim[] = [],
    proofs: Uint8Array[] = [],
): Uint8Array => {
    const seconds = Math.floor(Date.parse(head.time) / 1000);
    if (!Number.isSafeInteger(seconds) || !Number.isInteger(head.refBlockIndex) || !Number.isInteger(head.refBlockSuffix)) throw new Error("the chain's head could not be read");
    return packSignedTransaction(packTransaction([action], { expiration: BigInt(seconds + AHEAD_SECONDS), refBlockSuffix: head.refBlockSuffix, flags: 0, refBlockIndex: head.refBlockIndex }, claims), proofs);
};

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
