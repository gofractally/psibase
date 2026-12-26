// ONE TRANSACTION AS THE PRODUCER'S ACCOUNT, in the order a signer works in
// (doc/consensus/claims.md, section 8; gofractally/psibase#3275):
//
//   1. THE PERSON'S YES: one touch of the admin's passkey. (None on a test
//      node, which has no passkey.)
//   2. The chain's SIGNING HEAD, read once: the block to name, the head's
//      time, and the pair the budget for the signature is counted in.
//   3. The transaction built for that head (the page's wasm), what a key
//      signs for it worked out (`signedHash`: its id together with the
//      WHOLE id of the block it names), signed by the node's vault with the
//      touch, pushed, and waited for until it is in a block.
//
// Nothing a person waits on comes after the head is read: a head read
// before the passkey's sheet would be as old as the person was slow.
//
// After a refusal, whatever it says (one that names another block than was
// signed among them), nothing is signed again by itself: it is told, and
// the person presses again.
//
// Nothing here reads `window`, and the page's wasm and its `fetch` are
// handed in (src/lib/open-signup.ts), so that the order is held by a test
// (test/producer-send.test.mjs).
import { type SigningHead, readSigningHead, whatAKeySigns } from "../../../../../user/CommonApi/common/packages/common-lib/src/transaction-bytes.ts";

type Fetch = (address: string, init: { method: "GET"; cache: "no-store"; headers: { Accept: string } }) => Promise<Response>;

/** What is said where the chain has no head: the node answers 404 while it holds no block. */
export const NO_HEAD = "This node's chain has no block yet: it has not been booted, or has not joined a network. There is nothing to sign for, and nothing was signed.";

/**
 * The chain's signing head, asked now at `address` (`/common/tapos/head`,
 * packed bytes) and never of a cache. Each way it can fail is said in
 * words of its own.
 */
export const signingHead = async (ask: Fetch, address: string): Promise<SigningHead> => {
    const reply = await ask(address, { method: "GET", cache: "no-store", headers: { Accept: "application/octet-stream" } });
    if (reply.status === 404) throw new Error(NO_HEAD);
    if (!reply.ok) throw new Error(`The chain did not say where its head is (${reply.status}).`);
    const bytes = new Uint8Array(await reply.arrayBuffer());
    try {
        return readSigningHead(bytes);
    } catch (e) {
        throw new Error(`The chain's answer about its head is not one (${(e as Error).message}). Nothing was signed.`);
    }
};

/** One touch of the admin's passkey, as the vault takes it (src/lib/vault-admin.ts `touch`). */
export type Touch = { nonce: string; box: string };

/** The head as the wasm's builders take it (wasm/wit/world.wit, `head`). */
export type BuilderHead = { refBlockIndex: number; timeSeconds: number; claimGasLimit: bigint; claimGasSetup: bigint };

export interface Sending {
    /** What is being done, for the page to say. */
    what: string;
    /** The producer's account: the node's configured producer name. */
    producer: string;
    /** One touch of the admin's passkey. Left out on a test node: no passkey is asked for. */
    touch?: () => Promise<Touch>;
    /** The chain's signing head, asked now. */
    head: () => Promise<SigningHead>;
    /** The packed transaction for that head (the page's wasm). */
    build: (at: BuilderHead) => Uint8Array;
    /** The vault's signatures of `signedHash` by the key of the producer's account, given the touch. */
    sign: (signedHash: Uint8Array, touch: Touch | undefined) => Promise<Uint8Array[]>;
    /** Pushes the transaction with its proofs and waits until it is in a block: the trace's error, if it has one. */
    push: (transaction: Uint8Array, proofs: Uint8Array[]) => Promise<{ error?: string }>;
    /** What is being done now, for the page to say. */
    progress: (words: string) => void;
}

export const sendAsProducer = async (sending: Sending): Promise<void> => {
    const { what } = sending;
    sending.progress(sending.touch ? `${what}: touch your passkey to sign as ${sending.producer}.` : `${what}.`);
    // The yes first.
    const touch = sending.touch ? await sending.touch() : undefined;
    // Then the head, once: everything after it is this page's and the node's work.
    const at = await sending.head();
    const transaction = sending.build({ refBlockIndex: at.refBlockIndex, timeSeconds: Number(at.headTime), claimGasLimit: at.claimGasLimit, claimGasSetup: at.claimGasSetup });
    // (The signing is handed the head the transaction was built for: it refuses a header that names another block.)
    const { signedHash } = await whatAKeySigns(transaction, at);
    const proofs = await sending.sign(signedHash, touch);
    if (proofs.length !== 1 || proofs[0].length !== 64) throw new Error("The node's vault gave no signature.");
    sending.progress(`${what}: sent, waiting for a block.`);
    const trace = await sending.push(transaction, proofs);
    if (trace.error) throw new Error(`${what}: ${trace.error}`);
};
