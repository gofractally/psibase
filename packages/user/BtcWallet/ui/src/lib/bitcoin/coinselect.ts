// Choosing which coins pay for a payment. Largest first, confirmed coins
// before unconfirmed ones: few inputs keeps the fee low, and the result is
// easy to predict and to explain on the review screen.
import type { AccountType } from "./accounts";
import { type FeeRate, estimateVsize, feeFor } from "./fees";
import type { WalletUtxo } from "./scan";

/**
 * The smallest output nodes relay. 546 sats for the legacy script types and
 * 330 for witness programs (the P2TR/P2WSH figure, used for P2WPKH too, which
 * would allow 294: slightly conservative, never rejected).
 */
export const dustLimit = (script: Uint8Array): bigint => {
    const witnessProgram =
        script.length >= 4 &&
        script.length <= 42 &&
        (script[0] === 0x00 || (script[0] >= 0x51 && script[0] <= 0x60)) &&
        script[1] === script.length - 2;
    return witnessProgram ? 330n : 546n;
};

/** The smallest change output worth making. */
export const CHANGE_DUST = 330n;

/** The scriptPubKey length of the wallet's own output types. */
export const ownScriptLength = (type: AccountType) =>
    type === "segwit" ? 22 : 34;

export type SpendErrorCode =
    | "no-funds"
    | "insufficient"
    | "dust"
    | "zero"
    | "bump-no-change"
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
        } = {},
    ) {
        super(code);
    }
}

export interface CoinSelection {
    inputs: WalletUtxo[];
    /** What the recipient gets. */
    amount: bigint;
    fee: bigint;
    /** What comes back to the wallet; 0 when there is no change output. */
    change: bigint;
    /** The estimated size the fee was computed for. */
    vsize: number;
}

export interface SelectParams {
    utxos: WalletUtxo[];
    recipientScript: Uint8Array;
    /** Satoshis to send, or "max" to send everything and have no change. */
    amount: bigint | "max";
    feeRate: FeeRate;
    /** The account's type, which is the type of the change output. */
    changeType: AccountType;
}

const sum = (utxos: WalletUtxo[]) => utxos.reduce((s, u) => s + u.value, 0n);

const largestFirst = (utxos: WalletUtxo[]) =>
    [...utxos].sort((a, b) =>
        a.confirmed !== b.confirmed
            ? a.confirmed
                ? -1
                : 1
            : a.value === b.value
              ? a.txid.localeCompare(b.txid) || a.vout - b.vout
              : a.value > b.value
                ? -1
                : 1,
    );

export const selectCoins = ({
    utxos,
    recipientScript,
    amount,
    feeRate,
    changeType,
}: SelectParams): CoinSelection => {
    const available = sum(utxos);
    if (utxos.length === 0 || available === 0n) throw new SpendError("no-funds");
    const dust = dustLimit(recipientScript);
    // Change is always one of the wallet's own witness outputs.
    const changeDust = CHANGE_DUST;
    const size = (inputs: WalletUtxo[], withChange: boolean) =>
        estimateVsize(
            inputs.map((u) => u.address.type),
            withChange
                ? [recipientScript.length, ownScriptLength(changeType)]
                : [recipientScript.length],
        );

    if (amount === "max") {
        const vsize = size(utxos, false);
        const fee = feeFor(vsize, feeRate);
        const send = available - fee;
        if (send < dust)
            throw new SpendError(send <= 0n ? "insufficient" : "dust", {
                available,
                needed: fee + dust,
                fee,
                dust,
            });
        return { inputs: largestFirst(utxos), amount: send, fee, change: 0n, vsize };
    }

    if (amount <= 0n) throw new SpendError("zero");
    if (amount < dust) throw new SpendError("dust", { dust });

    const inputs: WalletUtxo[] = [];
    let total = 0n;
    let lastFee = 0n;
    for (const utxo of largestFirst(utxos)) {
        inputs.push(utxo);
        total += utxo.value;

        const vsizeChange = size(inputs, true);
        const feeChange = feeFor(vsizeChange, feeRate);
        if (total >= amount + feeChange + changeDust)
            return {
                inputs,
                amount,
                fee: feeChange,
                change: total - amount - feeChange,
                vsize: vsizeChange,
            };

        const vsize = size(inputs, false);
        lastFee = feeFor(vsize, feeRate);
        // Enough to pay, but what is left over is too small to be an output
        // of its own: it goes to the fee instead of becoming unspendable dust.
        if (total >= amount + lastFee)
            return { inputs, amount, fee: total - amount, change: 0n, vsize };
    }
    throw new SpendError("insufficient", {
        available,
        needed: amount + lastFee,
        fee: lastFee,
    });
};
