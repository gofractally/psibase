// THE HEAD A TRANSACTION IS SIGNED FOR (doc/consensus/claims.md, section 8).
//
// A signer keeps one order: the person says yes; THEN the chain's head is read (`GET /common/tapos/head`: one packed
// `SigningHead`), once for one signing; the transaction is built for that head (its index, its budget, in hash mode
// its time); the key signs the hash for that head's block; the push. A head out of anything remembered (an answer
// of a moment ago, the round before of a call that is made again) may name a block the chain has since left behind,
// and a second reading in the middle of one signing may name another block than the one that was signed for.
//
// So one signing holds ONE READING (`Signing`): whoever asks for the head while it lasts gets that reading, and the
// node is asked the first time only. A reading that gave no head is a reading too, and nothing is signed after it:
// the chain has no head yet (404), the request failed, or the answer does not hold together (it is no packed head,
// or it contradicts itself: common-lib `readSigningHead`). These are three outcomes with three sentences.
//
// And where the signed transaction leaves, it is held to that reading (`whyNotForHead`): its header names the
// head's block, a transaction with claims states a budget, what the key store signed is the hash for that block and
// this transaction, and in hash mode the signature did not come later than the transaction can live.

import { sha256 } from "@noble/hashes/sha256";

import { transactionBytes } from "@psibase/common-lib";
import { type SigningHead, readSigningHead } from "@psibase/common-lib/tapos";

import type { KeyStoreSignature } from "./consent";
import { transactionOfSigned } from "./transaction";

/** Where every node answers its head. */
export const HEAD_PATH = "/common/tapos/head";

/** What the node answered the request for its head: the status, and the body's bytes if it had any. */
export type HeadAnswer = { status: number; body?: Uint8Array };

/** What one reading of the head came to. */
export type HeadRead =
    | { is: "head"; /** The bytes as the node sent them: what a plugin that asks is handed. */ packed: Uint8Array; head: SigningHead }
    /** The chain has no head block yet (the node's 404). */
    | { is: "no-head" }
    /** The request was not answered, or by a status that is neither 200 nor 404. */
    | { is: "failed"; why: string }
    /** Answered 200 with bytes that are no head, or a head that contradicts itself. */
    | { is: "unsound"; why: string };

const wordsOf = (e: unknown): string => String((e as { message?: unknown })?.message ?? e);

/** What an answer to the request comes to. */
export const headOf = (answer: HeadAnswer): HeadRead => {
    if (answer.status === 404) return { is: "no-head" };
    if (answer.status !== 200) return { is: "failed", why: `the node answered ${answer.status}` };
    const packed = (answer.body ?? new Uint8Array(0)).slice();
    try {
        return { is: "head", packed, head: readSigningHead(packed) };
    } catch (e) {
        return { is: "unsound", why: wordsOf(e) };
    }
};

/**
 * A reading that gave no head, in words for whoever asked. Each says what did not happen for it: that nothing was
 * signed, or, where no key would have signed (a transaction that carries no claim), `ending`.
 */
export const whyNoHead = (read: Exclude<HeadRead, { is: "head" }>, ending = "nothing was signed"): string =>
    read.is === "no-head"
        ? `the chain has no head block yet: ${ending}`
        : read.is === "failed"
          ? `the chain's head could not be read (${read.why}): ${ending}`
          : `the node's answer for the chain's head does not hold together (${read.why}): ${ending}`;

/**
 * ONE SIGNING: its one reading of the head, and the host's clock at the moment that reading came. `ask` is asked the
 * first time the head is wanted and never again; one that throws has failed. `now`: the host's own clock, in ms.
 */
export class Signing {
    private read: HeadRead | undefined;
    private at = 0;

    constructor(
        private readonly ask: () => HeadAnswer,
        private readonly now: () => number,
    ) {}

    /** The signing's reading of the head: read now if it was not read yet. */
    head(): HeadRead {
        if (this.read === undefined) {
            let read: HeadRead;
            try {
                read = headOf(this.ask());
            } catch (e) {
                read = { is: "failed", why: wordsOf(e) };
            }
            this.read = read;
            // (When the ANSWER came: the head's time is not later than that, so what is counted from here is not
            // longer than the chain's own time has moved since the head.)
            this.at = this.now();
        }
        return this.read;
    }

    /** The head this signing read, if it read one, and how long ago on the host's clock; undefined: none was read, or the reading gave none. */
    held(): { head: SigningHead; sinceMs: number } | undefined {
        return this.read?.is === "head" ? { head: this.read.head, sinceMs: this.now() - this.at } : undefined;
    }
}

/** Whether an address is at the origin of the frame that asks. */
const atThisOrigin = (uri: string): boolean => new URL(uri, window.location.href).origin === window.location.origin;

/**
 * The node asked for its head by one synchronous request of the host's own (a plugin's call cannot wait). Throws
 * if the request cannot be made. The body is read through a text that keeps every byte: a synchronous request
 * cannot ask for an array buffer.
 *
 * NEVER OUT OF THE BROWSER'S CACHE: a head kept from before may name a block the chain has left behind. A
 * synchronous request has no cache mode to set, so the request says it itself (`Cache-Control: no-cache`), beside
 * what the node says of its answer. ONLY TO THIS ORIGIN'S OWN NODE: to another host the header would make the
 * browser put a request of its own (a preflight) before every reading of the head, and the reading would then
 * depend on how that host answers it.
 */
export const askNode = (uri: string): HeadAnswer => {
    const xhr = new XMLHttpRequest();
    xhr.open("GET", uri, false);
    if (atThisOrigin(uri)) xhr.setRequestHeader("Cache-Control", "no-cache");
    xhr.overrideMimeType("text/plain; charset=x-user-defined");
    xhr.send(null);
    return { status: xhr.status, body: Uint8Array.from(xhr.responseText ?? "", (c) => c.charCodeAt(0) & 0xff) };
};

/** What a person reads when a signature came too late. The whole sentence: nothing is put before it but the failure's kind. */
export const TOO_LATE = "the signature came later than this transaction can live; nothing was sent. Try again.";
/** How every other refusal of `whyNotForHead` begins. */
export const NOT_FOR_HEAD = "the transaction about to be sent is not signed for the head that was read";
/** A client plugin's transaction whose signing read no head: its signer never asked for it. Nothing holds it to a block, and it does not leave. */
export const NO_HEAD_READ = "the transaction about to be sent is signed for no head: its signing read none";

const same = (a: Uint8Array, b: Uint8Array): boolean => a.length === b.length && a.every((byte, i) => byte === b[i]);

/**
 * HASH MODE ONLY: whether the signature came later than the transaction can live. A hash-mode transaction expires
 * a few seconds after its head's time (common-lib `HASH_SIGN_AHEAD_SECONDS`), and the chain's time is not behind
 * the head's: once the host's clock has moved by that life since the head was read, the transaction is dead on
 * every fork, whatever the node would say. A sequenced transaction holds its sequence where the time would be, and
 * is never too late by this rule.
 */
const tooLate = (tapos: transactionBytes.Tapos, head: SigningHead, sinceMs: number): boolean =>
    (tapos.flags & transactionBytes.SEQUENCED_FLAG) === 0 && BigInt(Math.floor(sinceMs)) >= (tapos.expiration - head.headTime) * 1000n;

/**
 * A PAGE'S CALL: the one thing its door holds a push to. `TOO_LATE` if the packed signed transaction is a
 * hash-mode one whose signature came later than it can live; undefined otherwise, and for bytes that are no signed
 * transaction of this form (the node answers those, as it always did for a page's call): the reader is the signer's
 * exact one, so a transaction whose claim has a longer fixed part, which a node takes, is not read here, and one that
 * is too late is refused by the node in the node's words, not by `TOO_LATE`.
 */
export const whyTooLate = (packedSigned: Uint8Array, head: SigningHead, sinceMs: number): string | undefined => {
    try {
        return tooLate(transactionBytes.readTransaction(transactionOfSigned(packedSigned)).tapos, head, sinceMs) ? TOO_LATE : undefined;
    } catch {
        return undefined;
    }
};

/**
 * A CLIENT PLUGIN'S TRANSACTION: why the packed signed transaction about to be sent is NOT one signed for the head
 * this signing read; undefined: it is. It is, when ALL of these hold:
 *   - its header names the head's block (`refBlockIndex`);
 *   - if it carries claims it states a budget for their proofs (a budget of 0 with claims is refused by every node);
 *   - EVERY signature the key store made for it (`made`: the frame's own `sign` recorded each digest it handed
 *     over) is over the hash for the head's block and this transaction's id, and over nothing else;
 *   - in hash mode, the signature did not come later than the transaction can live (`TOO_LATE`).
 * `sinceMs`: the host's clock since the head was read. Synchronous: it is called where the bytes leave.
 */
export const whyNotForHead = (packedSigned: Uint8Array, made: readonly KeyStoreSignature[], head: SigningHead, sinceMs: number): string | undefined => {
    let transaction: Uint8Array;
    try {
        transaction = transactionOfSigned(packedSigned);
    } catch (e) {
        return `${NOT_FOR_HEAD}: ${wordsOf(e)}`;
    }
    return whyNotSignedFor(
        transaction,
        made.map((one) => one.digest),
        head,
        sinceMs,
    );
};

/**
 * The same, of the packed TRANSACTION and the 32 bytes a key is, or was, handed for it (`digests`; one that is not
 * known is not the hash). The host that makes a transaction itself asks this BEFORE the vault is asked: nothing is
 * handed to a key that is not the hash, for the head that was read, of the transaction it stands for.
 */
export const whyNotSignedFor = (transaction: Uint8Array, digests: readonly (Uint8Array | undefined)[], head: SigningHead, sinceMs: number): string | undefined => {
    let read: transactionBytes.Transaction;
    try {
        read = transactionBytes.readTransaction(transaction);
    } catch (e) {
        return `${NOT_FOR_HEAD}: ${wordsOf(e)}`;
    }
    if (read.tapos.refBlockIndex !== head.refBlockIndex) return `${NOT_FOR_HEAD}: ${transactionBytes.NOT_THE_HEADS_BLOCK}`;
    if (read.claims.length > 0 && read.tapos.claimBudget === 0) return `${NOT_FOR_HEAD}: it carries claims and states no budget for their proofs`;
    const signs = sha256(transactionBytes.signedPreimage(head.refBlockId, sha256(transaction)));
    if (digests.some((digest) => digest === undefined || !same(digest, signs))) return `${NOT_FOR_HEAD}: what the key store signed is not this transaction for the block its header names`;
    return tooLate(read.tapos, head, sinceMs) ? TOO_LATE : undefined;
};
