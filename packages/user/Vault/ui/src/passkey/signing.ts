// WHAT THIS PAGE'S OWN SIGNING IS GIVEN OF THE CHAIN (doc/consensus/claims.md, section 8; gofractally/psibase#3275).
//
// The page signs two things by itself: the sign-in of a new account (signup.ts) and that account's first
// transaction (invite.ts). Each packs its transaction with the shared library's module (common-lib
// transaction-bytes.ts), which asks no node; the one thing asked of the node is THE SIGNING HEAD, and it is asked
// by the signing function itself, once, when everything else is in hand: the passkey was used long before, and
// nothing a person waits on comes after the head is read. So the head is HANDED IN AS A FUNCTION (`AskHead`),
// never as a value read earlier.
import { type SigningHead, readSigningHead, signatureBudget } from "../../../../CommonApi/common/packages/common-lib/src/transaction-bytes";
import { accountNumber } from "./account-keys";

export type { SigningHead };

/** Asks the node for its signing head, now. */
export type AskHead = () => Promise<SigningHead>;

/** The node's signing head, asked of this page's own host and never answered from a cache: packed bytes, 67 today. */
export const askHead: AskHead = async () => {
    const reply = await fetch("/common/tapos/head", { cache: "no-store" });
    if (!reply.ok) throw new Error(`the network did not say where its chain is (${reply.status})`);
    return readSigningHead(new Uint8Array(await reply.arrayBuffer()));
};

/**
 * The 8 bytes by which a claim names its checker: the verify service's account number, least significant byte
 * first. (A claim names code by its id from a later step on: doc/consensus/claims-build.md, step 3.)
 */
export const verifierOf = (service: bigint): Uint8Array => {
    const out = new Uint8Array(8);
    new DataView(out.buffer).setBigUint64(0, service, true);
    return out;
};

/** What is said where the budget's function gives nothing: nothing is signed then, and never with a budget of 0. */
export const LIMIT_TOO_SMALL = "the chain's limit for proofs does not cover one signature";

/** The budget of a transaction with one claim, a signature, under the head's pair; throws `LIMIT_TOO_SMALL` where the chain's limit does not cover it. */
export const oneSignatureBudget = (head: Pick<SigningHead, "claimGasLimit" | "claimGasSetup">): number => {
    const budget = signatureBudget(head.claimGasLimit, head.claimGasSetup, 1);
    if (budget === null) throw new Error(LIMIT_TOO_SMALL);
    return budget;
};

/** `name` as an account's number; throws for a name that is none: nothing is signed then. */
export const accountOf = (name: string): bigint => {
    const account = accountNumber(name);
    if (account === 0n) throw new Error(`${name} is not an account's name`);
    return account;
};
