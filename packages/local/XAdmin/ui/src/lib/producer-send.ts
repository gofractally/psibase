// ONE TRANSACTION AS THE PRODUCER'S ACCOUNT, in the order a signer works in
// (doc/consensus/claims.md, section 8; gofractally/psibase#3275):
//
//   1. THE PERSON'S YES: one touch of the admin's passkey. (None on a test
//      node, which has no passkey.)
//   2. The chain's SIGNING HEAD, read once: the block to name, the head's
//      time, and the pair the budget for the signature is counted in. And
//      beside it WHICH CODE CHECKS THE KEY NOW, read once: the node's list
//      of key checkers (`GET /common/checkers`).
//   3. The transaction built for that head and that checker (the page's
//      wasm), what a key signs for it worked out (`signedHash`: its id
//      together with the WHOLE id of the block it names), signed by the
//      node's vault with the touch, pushed, and waited for until it is in a
//      block.
//
// Nothing a person waits on comes after the head is read: a head read
// before the passkey's sheet would be as old as the person was slow.
//
// THE CLAIM NAMES ITS CHECKER BY THE HASH OF ITS CODE, never by an account
// (doc/consensus/claims-build.md, 3.4; gofractally/psibase#3412): the chain
// counts a claim for a key only where its 32 bytes are that hash. The hash
// is the one the node's list holds, AT THIS SENDING, for the default checker
// account of the key's type (the shared library's table and reader:
// common-lib verifier.ts and checkers.ts). NOTHING OF A LIST IS KEPT: the
// code an account holds may be replaced at any block, so every sending
// asks again, and nothing here or in the page remembers a hash. Where the
// hash cannot be had, nothing is built, signed or pushed, and it is said.
//
// After a refusal, whatever it says (one that names another block than was
// signed among them), nothing is signed again by itself: it is told, and
// the person presses again.
//
// Nothing here reads `window`, and the page's wasm, its `fetch` and the
// reader of a head are handed in (src/lib/open-signup.ts), so that the
// order is held by a test (test/producer-send.test.mjs). Of the shared
// library's entry `./tapos` this module takes the types alone: the head's
// reader is the format library's, which the test's plain `node` does not
// load.
import type { SigningHead, readSigningHead } from "@psibase/common-lib/tapos";

import { accountNumber } from "../../../../../user/CommonApi/common/packages/common-lib/src/account-number.ts";
import { type Checker, cannotCheckHere, checkerOf } from "../../../../../user/CommonApi/common/packages/common-lib/src/checkers.ts";
import { whatAKeySigns } from "../../../../../user/CommonApi/common/packages/common-lib/src/transaction-bytes.ts";
import { verifierFor } from "../../../../../user/CommonApi/common/packages/common-lib/src/verifier.ts";

type Fetch = (address: string, init: { method: "GET"; cache: "no-store"; headers: { Accept: string } }) => Promise<Response>;

/** What is said where the chain has no head: the node answers 404 while it holds no block. */
export const NO_HEAD = "This node's chain has no block yet: it has not been booted, or has not joined a network. There is nothing to sign for, and nothing was signed.";

/**
 * The chain's signing head, asked now at `address` (`/common/tapos/head`,
 * packed bytes) and never of a cache, and read by `read`: the one reader
 * of a head (`readSigningHead` of the shared library's entry `./tapos`),
 * which the page hands in. Each way it can fail is said in words of its own.
 */
export const signingHead = async (ask: Fetch, address: string, read: typeof readSigningHead): Promise<SigningHead> => {
    const reply = await ask(address, { method: "GET", cache: "no-store", headers: { Accept: "application/octet-stream" } });
    if (reply.status === 404) throw new Error(NO_HEAD);
    if (!reply.ok) throw new Error(`The chain did not say where its head is (${reply.status}).`);
    const bytes = new Uint8Array(await reply.arrayBuffer());
    try {
        return read(bytes);
    } catch (e) {
        throw new Error(`The chain's answer about its head is not one (${(e as Error).message}). Nothing was signed.`);
    }
};

/**
 * The number of the account whose entry in the node's list gives the hash a claim for this key carries: the default
 * checker account of the key's type (common-lib verifier.ts). `key`: a public key in PEM, as the page has the
 * vault's (src/lib/vault-key.ts). Nothing where it is no PEM public key, or of no kind a chain checks.
 */
const checkerAccountOf = (key: string): bigint | undefined => {
    const body = /^-----BEGIN PUBLIC KEY-----([A-Za-z0-9+/=\s]+)-----END PUBLIC KEY-----$/.exec(key.trim());
    if (!body) return undefined;
    let spki: Uint8Array;
    try {
        spki = Uint8Array.from(atob(body[1].replace(/\s+/g, "")), (c) => c.charCodeAt(0));
    } catch {
        return undefined;
    }
    const account = verifierFor(spki);
    return account === undefined ? undefined : accountNumber(account);
};

/**
 * What is said where the hash of the code that checks the key could not be had (`e`: what the reading threw), one
 * of two kinds (common-lib checkers.ts `cannotCheckHere`), each with the words of whoever failed, as they are:
 * THIS CHAIN CANNOT (the host has no such list, or the list has no entry for the key's checker account), which
 * pressing again does not mend; or THE NODE DID NOT SAY (no answer, another status, an answer that is not the
 * list), which pressing again may.
 */
const notChecked = (what: string, e: unknown): Error => {
    const said = e instanceof Error ? e.message : String(e);
    return new Error(
        cannotCheckHere(e)
            ? `${what}: this chain cannot check the key this node signs with (${said}). Nothing was signed, and pressing again will not change that.`
            : `${what}: the node did not say which code checks the key it signs with (${said}). Nothing was signed: press again.`,
    );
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
    /** The public half of the key that signs for the producer's account, PEM: the key the builders put into the claim. */
    key: string;
    /** The chain's signing head, asked now. */
    head: () => Promise<SigningHead>;
    /** Which code checks a key, asked of the node now and never of a cache (common-lib checkers.ts `fetchCheckers`). */
    checkers: () => Promise<readonly Checker[]>;
    /** The packed transaction for that head, its claim naming the code of the hash `checker` (the page's wasm). */
    build: (at: BuilderHead, checker: Uint8Array) => Uint8Array;
    /** The vault's signatures of `signedHash` by the key of the producer's account, given the touch. */
    sign: (signedHash: Uint8Array, touch: Touch | undefined) => Promise<Uint8Array[]>;
    /** Pushes the transaction with its proofs and waits until it is in a block: the trace's error, if it has one. */
    push: (transaction: Uint8Array, proofs: Uint8Array[]) => Promise<{ error?: string }>;
    /** What is being done now, for the page to say. */
    progress: (words: string) => void;
}

export const sendAsProducer = async (sending: Sending): Promise<void> => {
    const { what } = sending;
    // (Before the person is asked for anything: a key no chain checks signs nothing.)
    const checkerAccount = checkerAccountOf(sending.key);
    if (checkerAccount === undefined) throw new Error(`The key this node holds for ${sending.producer} is of no kind a chain checks: nothing can be signed with it.`);
    sending.progress(sending.touch ? `${what}: touch your passkey to sign as ${sending.producer}.` : `${what}.`);
    // The yes first.
    const touch = sending.touch ? await sending.touch() : undefined;
    // Then the head, once: everything after it is this page's and the node's work.
    const at = await sending.head();
    // And which code checks the key, once, of this same moment: the hash is used for this transaction and dropped.
    let checker: Uint8Array;
    try {
        checker = checkerOf(await sending.checkers(), checkerAccount).codeHash;
    } catch (e) {
        throw notChecked(what, e);
    }
    const transaction = sending.build({ refBlockIndex: at.refBlockIndex, timeSeconds: Number(at.headTime), claimGasLimit: at.claimGasLimit, claimGasSetup: at.claimGasSetup }, checker);
    // (The signing is handed the head the transaction was built for: it refuses a header that names another block.)
    const { signedHash } = await whatAKeySigns(transaction, at);
    const proofs = await sending.sign(signedHash, touch);
    if (proofs.length !== 1 || proofs[0].length !== 64) throw new Error("The node's vault gave no signature.");
    sending.progress(`${what}: sent, waiting for a block.`);
    const trace = await sending.push(transaction, proofs);
    if (trace.error) throw new Error(`${what}: ${trace.error}`);
};
