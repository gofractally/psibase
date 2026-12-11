// From an unsigned transaction to a signed one. BDK chooses the coins, works
// out the fee and the change, and lays the transaction out as a PSBT
// (coins.ts). Here the wallet computes what must be signed for each input,
// asks the keys for the signatures, and puts them in. The keys only ever see
// 32-byte digests and return signatures, each of which is checked against
// the public key it should be from before it goes into a witness.
import { schnorr, secp256k1 } from "@noble/curves/secp256k1.js";
import { base64 } from "@scure/base";
import { OutScript, SigHash, Transaction } from "@scure/btc-signer";
import { hash160 } from "@scure/btc-signer/utils.js";

import type { SignRequest, WalletKeys } from "../keys";
import type { WalletAddress } from "./accounts";
import { type FeeRate, MIN_FEE_RATE, rateOf, wholeRate } from "./fees";
import type { WalletTx } from "./scan";

/** Opts in to replace-by-fee (BIP125), so a stuck payment can be sped up. */
export const RBF_SEQUENCE = 0xfffffffd;

export type SpendErrorCode =
    | "no-funds"
    | "insufficient"
    | "dust"
    | "zero"
    | "bump-unavailable"
    | "bump-too-low";

/** Why a payment cannot be built, with the figures to explain it. */
export class SpendError extends Error {
    constructor(
        readonly code: SpendErrorCode,
        readonly figures: {
            available?: bigint;
            needed?: bigint;
            fee?: bigint;
            dust?: bigint;
            /** The lowest rate that would do. */
            rate?: FeeRate;
        } = {},
    ) {
        super(code);
    }
}

export interface DraftOutput {
    address: string;
    script: Uint8Array;
    amount: bigint;
    /** Set when the output returns to this wallet, with where. */
    change?: WalletAddress;
}

/** One unsigned transaction, as BDK built it. */
export interface DraftStep {
    /** BIP174, base64. */
    psbt: string;
    /** The wallet's address behind each input, in input order. */
    signers: WalletAddress[];
    fee: bigint;
    /** Estimated; the signed size is at most this. */
    vsize: number;
}

/**
 * A payment decided but not yet signed: exactly what the review shows. It
 * is one transaction, except when it needs coins of both kinds of address:
 * then a first transaction moves one kind's coins to the other, and the
 * second, spending that, is the payment (see coins.ts).
 */
export interface Draft {
    /** In the order they must be broadcast; the last is the payment. */
    steps: DraftStep[];
    /** The payment's outputs. */
    outputs: DraftOutput[];
    /** Of all the steps together. */
    fee: bigint;
    vsize: number;
    /** The pending transaction this one replaces, for a fee bump. */
    replaces?: string;
}

export const draftTotals = (draft: Draft) => {
    const sent = draft.outputs
        .filter((o) => !o.change)
        .reduce((s, o) => s + o.amount, 0n);
    return {
        sent,
        fee: draft.fee,
        /** What leaves the wallet. */
        total: sent + draft.fee,
        feeRate: rateOf(draft.fee, draft.vsize),
    };
};

/**
 * Whether a transaction in the history can have its fee raised by us: it is
 * still waiting, it said it may be replaced, every coin it spends is ours
 * and of one kind (one BDK wallet rebuilds it), and nothing of ours is
 * built on it that a replacement would undo.
 */
export const canBump = (tx: WalletTx) =>
    !tx.confirmed &&
    tx.rbf &&
    tx.feePaidByUs &&
    !tx.spentByPending &&
    tx.inputs.every((i) => i.mine && i.mine.type === tx.inputs[0].mine?.type);

/**
 * The lowest rate worth offering for a replacement: the old rate plus the
 * relay floor, in whole sat/vB. BDK holds the replacement to BIP125 itself.
 */
export const minBumpRate = (tx: WalletTx): FeeRate =>
    wholeRate(
        (tx.fee * 1000n + BigInt(tx.vsize) - 1n) / BigInt(Math.max(1, tx.vsize)) +
            MIN_FEE_RATE,
    );

export interface Unsigned {
    tx: Transaction;
    /** One per input, in input order. */
    requests: SignRequest[];
}

const sameBytes = (a: Uint8Array, b: Uint8Array) =>
    a.length === b.length && a.every((v, i) => v === b[i]);

/**
 * The transaction of a step and what must be signed for each input: the
 * BIP143 digest for P2WPKH (SIGHASH_ALL), and for P2TR the BIP341 key-path
 * signature message (SIGHASH_DEFAULT) with the address's tweak. The coin
 * each input spends is the one the PSBT names, and must be at the address
 * the step says signs for it.
 */
export const unsignedStep = (step: DraftStep): Unsigned => {
    const tx = Transaction.fromPSBT(base64.decode(step.psbt));
    if (tx.inputsLength === 0) throw new Error("Nothing to spend.");
    if (tx.inputsLength !== step.signers.length)
        throw new Error("The payment's inputs are not all this wallet's.");
    const coins = step.signers.map((address, idx) => {
        const input = tx.getInput(idx);
        const coin = input.witnessUtxo;
        if (!coin || !sameBytes(coin.script, address.script))
            throw new Error("The payment's inputs are not all this wallet's.");
        if (input.sequence !== RBF_SEQUENCE)
            throw new Error("The payment does not signal that it can be replaced.");
        return coin;
    });
    // A taproot signature commits to every input's script and amount.
    const scripts = coins.map((c) => c.script);
    const amounts = coins.map((c) => c.amount);
    const requests = step.signers.map((a, idx): SignRequest => {
        if (a.taproot)
            return {
                kind: "schnorr",
                path: a.path,
                message: tx.preimageWitnessV1(idx, scripts, SigHash.DEFAULT, amounts),
                tweak: a.taproot.tweak,
            };
        // BIP143: a P2WPKH input signs as if its script were the P2PKH
        // script of the same key hash.
        const scriptCode = OutScript.encode({
            type: "pkh",
            hash: hash160(a.publicKey),
        });
        return {
            kind: "ecdsa",
            path: a.path,
            digest: tx.preimageWitnessV0(idx, scriptCode, SigHash.ALL, amounts[idx]),
        };
    });
    return { tx, requests };
};

export interface SignedTx {
    /** The payment itself. */
    hex: string;
    txid: string;
    /** Of everything signed. */
    vsize: number;
    fee: bigint;
    /** Every transaction to broadcast, in order; the payment is the last. */
    txs: { hex: string; txid: string }[];
}

/** The keys returned something that is not a valid signature for an input. */
export class SignatureError extends Error {}

/**
 * Check one signature against the key the input is locked to, and return the
 * witness element for it. A signature that does not verify would only make
 * an invalid transaction, but refusing it here says so plainly instead of
 * leaving a node's rejection to explain it.
 */
const witnessSignature = (
    request: SignRequest,
    signature: Uint8Array,
    address: WalletAddress,
    idx: number,
): Uint8Array => {
    const bad = () =>
        new SignatureError(
            `The vault returned a signature that does not match input ${idx + 1}. Nothing was sent.`,
        );
    if (!(signature instanceof Uint8Array) || signature.length !== 64)
        throw bad();
    if (request.kind === "schnorr") {
        if (!address.taproot) throw bad();
        let ok = false;
        try {
            ok = schnorr.verify(
                signature,
                request.message,
                address.taproot.outputKey,
            );
        } catch {
            ok = false;
        }
        if (!ok) throw bad();
        // SIGHASH_DEFAULT: the 64 bytes alone, no sighash byte.
        return signature;
    }
    let der: Uint8Array;
    try {
        const sig = secp256k1.Signature.fromBytes(signature, "compact");
        // High-S signatures are non-standard and would not relay.
        if (
            sig.hasHighS() ||
            !secp256k1.verify(signature, request.digest, address.publicKey, {
                lowS: true,
                prehash: false,
                format: "compact",
            })
        )
            throw bad();
        der = sig.toBytes("der");
    } catch {
        throw bad();
    }
    const out = new Uint8Array(der.length + 1);
    out.set(der);
    out[der.length] = SigHash.ALL;
    return out;
};

/**
 * Sign a draft through the keys and return what to broadcast. Every step's
 * digests go to the keys in one request.
 */
export const signDraft = async (
    draft: Draft,
    keys: Pick<WalletKeys, "sign">,
): Promise<SignedTx> => {
    if (draft.steps.length === 0) throw new Error("Nothing to sign.");
    const unsigned = draft.steps.map(unsignedStep);
    const requests = unsigned.flatMap((u) => u.requests);
    const signatures = await keys.sign(requests);
    if (!Array.isArray(signatures) || signatures.length !== requests.length)
        throw new SignatureError(
            "The vault returned the wrong number of signatures. Nothing was sent.",
        );
    let at = 0;
    let vsize = 0;
    let fee = 0n;
    const txs = draft.steps.map((step, s) => {
        const { tx, requests: asked } = unsigned[s];
        step.signers.forEach((a, idx) => {
            const sig = witnessSignature(asked[idx], signatures[at++], a, idx);
            tx.updateInput(
                idx,
                a.taproot
                    ? { tapKeySig: sig }
                    : { partialSig: [[a.publicKey, sig]] },
                true,
            );
        });
        tx.finalize();
        if (tx.fee !== step.fee)
            throw new Error("The signed transaction's fee is not the one reviewed.");
        vsize += tx.vsize;
        fee += tx.fee;
        return { hex: tx.hex, txid: tx.id };
    });
    const payment = txs[txs.length - 1];
    return { hex: payment.hex, txid: payment.txid, vsize, fee, txs };
};
