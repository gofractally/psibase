// From "pay this address this much" to a signed transaction. The wallet
// builds the transaction and computes what must be signed for each input;
// the keys only ever see 32-byte digests and return signatures, each of
// which is checked against the public key it should be from before it is
// put in a witness.
import { schnorr, secp256k1 } from "@noble/curves/secp256k1.js";
import { hex } from "@scure/base";
import { OutScript, SigHash, Transaction } from "@scure/btc-signer";
import { hash160 } from "@scure/btc-signer/utils.js";

import type { SignRequest, WalletKeys } from "../keys";
import type { Account, WalletAddress } from "./accounts";
import type { Recipient } from "./address";
import {
    CHANGE_DUST,
    SpendError,
    ownScriptLength,
    selectCoins,
} from "./coinselect";
import {
    type FeeRate,
    MIN_FEE_RATE,
    estimateVsize,
    feeFor,
    rateOf,
} from "./fees";
import type { LocalPending, WalletTx, WalletUtxo } from "./scan";

/** Opts in to replace-by-fee (BIP125), so a stuck payment can be sped up. */
export const RBF_SEQUENCE = 0xfffffffd;

export interface DraftOutput {
    address: string;
    script: Uint8Array;
    amount: bigint;
    /** Set when the output returns to this wallet, with where. */
    change?: WalletAddress;
}

/** A payment decided but not yet signed: exactly what the review shows. */
export interface Draft {
    inputs: WalletUtxo[];
    outputs: DraftOutput[];
    fee: bigint;
    /** Estimated; the signed size is at most this. */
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

export interface PaymentParams {
    account: Account;
    utxos: WalletUtxo[];
    /** The change chain's first unused index. */
    nextChangeIndex: number;
    recipient: Recipient;
    amount: bigint | "max";
    feeRate: FeeRate;
}

/** Choose coins and lay out the outputs. Throws SpendError when it cannot. */
export const draftPayment = (p: PaymentParams): Draft => {
    const sel = selectCoins({
        utxos: p.utxos,
        recipientScript: p.recipient.script,
        amount: p.amount,
        feeRate: p.feeRate,
        changeType: p.account.type,
    });
    const outputs: DraftOutput[] = [
        {
            address: p.recipient.address,
            script: p.recipient.script,
            amount: sel.amount,
        },
    ];
    if (sel.change > 0n) {
        const change = p.account.address(1, p.nextChangeIndex);
        outputs.push({
            address: change.address,
            script: change.script,
            amount: sel.change,
            change,
        });
    }
    return { inputs: sel.inputs, outputs, fee: sel.fee, vsize: sel.vsize };
};

/** Whether a transaction in the history can have its fee raised by us. */
export const canBump = (tx: WalletTx) =>
    !tx.confirmed &&
    tx.rbf &&
    tx.feePaidByUs &&
    tx.inputs.every((i) => i.mine) &&
    tx.outputs.some((o) => o.mine?.chain === 1) &&
    tx.outputs.length > 1;

/** The lowest rate a replacement may pay: the old rate plus the relay floor. */
export const minBumpRate = (tx: WalletTx): FeeRate =>
    (tx.fee * 1000n + BigInt(tx.vsize) - 1n) / BigInt(tx.vsize) + MIN_FEE_RATE;

/**
 * The same payment at a higher fee: the same inputs, the same payees, and
 * the difference taken out of the change. BIP125 requires the replacement to
 * pay more in total, by at least the relay floor for its own size.
 */
export const draftBump = (tx: WalletTx, feeRate: FeeRate): Draft => {
    if (!canBump(tx)) throw new SpendError("bump-no-change");
    const inputs = tx.inputs.map(
        (i): WalletUtxo => ({
            txid: i.txid,
            vout: i.vout,
            value: i.value,
            confirmed: true,
            address: i.mine!,
        }),
    );
    const changeIndex = tx.outputs.findIndex((o) => o.mine?.chain === 1);
    const oldChange = tx.outputs[changeIndex];
    const kept = tx.outputs
        .filter((_, i) => i !== changeIndex)
        .map(
            (o): DraftOutput => ({
                address: o.address ?? "",
                script: hex.decode(o.script),
                amount: o.value,
                // An output to one of our receive addresses stays as it was.
                change: o.mine,
            }),
        );
    const types = inputs.map((i) => i.address.type);
    const keptLengths = kept.map((o) => o.script.length);
    const changeLength = ownScriptLength(oldChange.mine!.type);

    const vsize = estimateVsize(types, [...keptLengths, changeLength]);
    const fee = feeFor(vsize, feeRate);
    const floor = tx.fee + feeFor(vsize, MIN_FEE_RATE);
    if (fee < floor)
        throw new SpendError("bump-too-low", { needed: floor, fee });
    const budget = tx.fee + oldChange.value;
    const change = budget - fee;
    if (change >= CHANGE_DUST)
        return {
            inputs,
            outputs: [
                ...kept,
                {
                    address: oldChange.address ?? "",
                    script: hex.decode(oldChange.script),
                    amount: change,
                    change: oldChange.mine,
                },
            ],
            fee,
            vsize,
            replaces: tx.txid,
        };
    // Too little change would be left to be worth an output: all of it
    // becomes fee, if that is enough for the smaller transaction.
    const vsizeNoChange = estimateVsize(types, keptLengths);
    const needed = feeFor(vsizeNoChange, feeRate);
    if (budget < needed || budget < tx.fee + feeFor(vsizeNoChange, MIN_FEE_RATE))
        throw new SpendError("insufficient", {
            available: budget,
            needed: fee,
            fee,
        });
    return {
        inputs,
        outputs: kept,
        fee: budget,
        vsize: vsizeNoChange,
        replaces: tx.txid,
    };
};

export interface Unsigned {
    tx: Transaction;
    /** One per input, in input order. */
    requests: SignRequest[];
}

/**
 * The unsigned transaction for a draft, and what must be signed for each
 * input: the BIP143 digest for P2WPKH (SIGHASH_ALL), and for P2TR the BIP341
 * key-path signature message (SIGHASH_DEFAULT) with the address's tweak.
 */
export const buildUnsigned = (draft: Draft): Unsigned => {
    if (draft.inputs.length === 0) throw new Error("Nothing to spend.");
    const inTotal = draft.inputs.reduce((s, i) => s + i.value, 0n);
    const outTotal = draft.outputs.reduce((s, o) => s + o.amount, 0n);
    if (inTotal - outTotal !== draft.fee || draft.fee < 0n)
        throw new Error("The payment's amounts do not add up.");

    const tx = new Transaction({ version: 2, lockTime: 0 });
    for (const input of draft.inputs)
        tx.addInput({
            txid: input.txid,
            index: input.vout,
            sequence: RBF_SEQUENCE,
            witnessUtxo: { script: input.address.script, amount: input.value },
            ...(input.address.taproot
                ? { tapInternalKey: input.address.taproot.internalKey }
                : {}),
        });
    for (const output of draft.outputs)
        tx.addOutput({ script: output.script, amount: output.amount });

    // A taproot signature commits to every input's script and amount.
    const scripts = draft.inputs.map((i) => i.address.script);
    const amounts = draft.inputs.map((i) => i.value);
    const requests = draft.inputs.map((input, idx): SignRequest => {
        const a = input.address;
        if (a.taproot)
            return {
                kind: "schnorr",
                path: a.path,
                message: tx.preimageWitnessV1(
                    idx,
                    scripts,
                    SigHash.DEFAULT,
                    amounts,
                ),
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
            digest: tx.preimageWitnessV0(
                idx,
                scriptCode,
                SigHash.ALL,
                input.value,
            ),
        };
    });
    return { tx, requests };
};

export interface SignedTx {
    hex: string;
    txid: string;
    vsize: number;
    fee: bigint;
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

/** Sign a draft through the keys and return the transaction to broadcast. */
export const signDraft = async (
    draft: Draft,
    keys: Pick<WalletKeys, "sign">,
): Promise<SignedTx> => {
    const { tx, requests } = buildUnsigned(draft);
    const signatures = await keys.sign(requests);
    if (!Array.isArray(signatures) || signatures.length !== requests.length)
        throw new SignatureError(
            "The vault returned the wrong number of signatures. Nothing was sent.",
        );
    draft.inputs.forEach((input, idx) => {
        const a = input.address;
        const sig = witnessSignature(requests[idx], signatures[idx], a, idx);
        tx.updateInput(
            idx,
            a.taproot
                ? { tapKeySig: sig }
                : { partialSig: [[a.publicKey, sig]] },
            true,
        );
    });
    tx.finalize();
    if (tx.fee !== draft.fee)
        throw new Error("The signed transaction's fee is not the one reviewed.");
    return { hex: tx.hex, txid: tx.id, vsize: tx.vsize, fee: tx.fee };
};

/**
 * How a just-broadcast draft appears in the wallet until a scan finds it.
 * `now` is the time in seconds.
 */
export const pendingFromDraft = (
    draft: Draft,
    signed: SignedTx,
    now: number,
): LocalPending => {
    const external = draft.outputs.filter((o) => !o.change);
    const toReceive = draft.outputs.filter((o) => o.change?.chain === 0);
    const spent = draft.inputs.reduce((s, i) => s + i.value, 0n);
    const back = draft.outputs
        .filter((o) => o.change)
        .reduce((s, o) => s + o.amount, 0n);
    const sum = (list: DraftOutput[]) => list.reduce((s, o) => s + o.amount, 0n);
    const changeIndex = draft.outputs.findIndex((o) => o.change?.chain === 1);
    const change = draft.outputs[changeIndex];
    return {
        tx: {
            txid: signed.txid,
            direction: external.length > 0 ? "sent" : "self",
            amount: external.length > 0 ? sum(external) : sum(toReceive),
            net: back - spent,
            fee: signed.fee,
            feePaidByUs: true,
            confirmed: false,
            confirmations: 0,
            time: now,
            counterparty: (external[0] ?? toReceive[0])?.address,
            rbf: true,
            vsize: signed.vsize,
            inputs: draft.inputs.map((i) => ({
                txid: i.txid,
                vout: i.vout,
                address: i.address.address,
                script: hex.encode(i.address.script),
                value: i.value,
                mine: i.address,
            })),
            outputs: draft.outputs.map((o) => ({
                address: o.address,
                script: hex.encode(o.script),
                value: o.amount,
                mine: o.change,
            })),
        },
        change: change?.change
            ? {
                  txid: signed.txid,
                  vout: changeIndex,
                  value: change.amount,
                  confirmed: false,
                  address: change.change,
              }
            : undefined,
        replaces: draft.replaces,
    };
};
