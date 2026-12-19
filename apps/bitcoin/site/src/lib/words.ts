// The wallet's wording for amounts, times and failures, in one place so the
// screens say the same thing the same way.
import { AddressError } from "./bitcoin/address";
import {
    EsploraRejected,
    EsploraUnavailable,
    rejectionReason,
} from "./bitcoin/esplora";
import { formatRate } from "./bitcoin/fees";
import { AmountError, formatBtc, formatSats } from "./bitcoin/format";
import type { Network } from "./bitcoin/networks";
import { SignatureError, SpendError } from "./bitcoin/tx";
import type { Unit } from "./prefs";

/** "sats" must not read as real money on a test network either. */
export const unitLabel = (network: Network, unit: Unit) =>
    unit === "btc" ? network.unit : network.isTest ? "test sats" : "sats";

export const amountText = (sats: bigint, network: Network, unit: Unit) =>
    `${unit === "btc" ? formatBtc(sats) : formatSats(sats)} ${unitLabel(network, unit)}`;

/** "3 minutes ago", from a time in seconds. */
export const relativeTime = (seconds: number, nowMs = Date.now()): string => {
    const diff = Math.round(seconds - nowMs / 1000);
    const abs = Math.abs(diff);
    const fmt = new Intl.RelativeTimeFormat("en", { numeric: "auto" });
    if (abs < 45) return "just now";
    if (abs < 3600) return fmt.format(Math.round(diff / 60), "minute");
    if (abs < 86_400) return fmt.format(Math.round(diff / 3600), "hour");
    if (abs < 30 * 86_400) return fmt.format(Math.round(diff / 86_400), "day");
    return new Date(seconds * 1000).toLocaleDateString("en", {
        year: "numeric",
        month: "short",
        day: "numeric",
    });
};

export const dateTime = (seconds: number) =>
    new Date(seconds * 1000).toLocaleString("en", {
        dateStyle: "medium",
        timeStyle: "short",
    });

/** "14 Mar 2027": a day. */
export const dateText = (seconds: number) => new Date(seconds * 1000).toLocaleDateString("en", { dateStyle: "medium" });

/** "14:32": a time of today on this device's clock. */
export const clockTime = (seconds: number) => new Date(seconds * 1000).toLocaleTimeString("en", { hour: "2-digit", minute: "2-digit", hour12: false });

export const confirmationsText = (n: number) =>
    n === 0 ? "Pending" : n === 1 ? "1 confirmation" : `${n > 999 ? "999+" : n} confirmations`;

/**
 * Where the first search of a wallet is: its Standard addresses are looked
 * through first, then its Taproot ones.
 */
export const searchStepText = (step: { done: number; total: number }) =>
    step.done === 0
        ? `Checking your Standard addresses (step 1 of ${step.total})`
        : step.done < step.total
          ? `Standard addresses checked. Checking Taproot (step ${step.done + 1} of ${step.total})`
          : "Finishing";

/** A failure, in words a person can act on. */
export const errorText = (e: unknown, network: Network): string => {
    const amt = (n: bigint | undefined) =>
        n === undefined ? "" : `${formatBtc(n)} ${network.unit}`;
    if (e instanceof SpendError) {
        const f = e.figures;
        switch (e.code) {
            case "no-funds":
                return "This account has nothing to send yet.";
            case "zero":
                return "Enter an amount.";
            case "dust":
                return f.available !== undefined
                    ? "After the network fee, what is left is too small to send."
                    : `This amount is too small to send. The smallest the network relays to this address is ${formatSats(f.dust ?? 546n)} sats.`;
            case "insufficient":
                return f.needed !== undefined
                    ? `Not enough funds. You have ${amt(f.available)}, and this needs ${amt(f.needed)} including the ${amt(f.fee)} network fee.`
                    : `Not enough funds. You have ${amt(f.available)}.`;
            case "bump-too-low":
                return f.rate !== undefined
                    ? `A replacement has to pay at least ${formatRate(f.rate)} sat/vB. Choose a higher rate.`
                    : "A replacement has to pay a higher fee than the payment it replaces. Choose a higher rate.";
            case "bump-unavailable":
                return "This payment cannot be sped up here.";
        }
    }
    if (e instanceof EsploraRejected)
        return `The network did not accept the transaction: ${rejectionReason(e.body) || `error ${e.httpStatus}`}`;
    if (
        e instanceof AddressError ||
        e instanceof AmountError ||
        e instanceof EsploraUnavailable ||
        e instanceof SignatureError
    )
        return e.message;
    if (e instanceof Error && e.message) return e.message;
    return "Something went wrong.";
};
