import { drawableRaw } from "@/lib/account-groups";
import { humanToRaw } from "@/lib/amount";
import type { CreditLine, Obligation } from "@/lib/graphql";

export type SwapReadiness = {
    /**
     * You can pay in the asset you give: someone has lined you in it, or
     * someone owes you it.
     */
    canSend: boolean;
    /**
     * You can be paid in the asset you get: you have lined someone in it
     * (with room left), or you already owe someone it.
     */
    canReceive: boolean;
};

/** Room left on a line, in raw units. */
function headroom(line: CreditLine, precision: number): bigint {
    return (
        drawableRaw(
            line,
            humanToRaw(line.exposure || "0", precision),
            precision,
        ) ?? 0n
    );
}

/**
 * Whether you have the credit a swap needs on your own side. Swapping A for B
 * through someone who hosts the exchange draws on their line to you in A, then
 * has them pay you back in B, which draws on your line to them in B. This only
 * looks at your own lines and balances, the only ones you can see. The host
 * needs forwarding on and has to know you too, which this cannot check.
 */
export function swapReadiness({
    lines,
    obligations,
    user,
    fromAsset,
    toAsset,
    precisionOf,
}: {
    lines: CreditLine[];
    obligations: Obligation[];
    user: string;
    fromAsset: number;
    toAsset: number;
    precisionOf: (assetId: number) => number;
}): SwapReadiness {
    const fromPrecision = precisionOf(fromAsset);
    const toPrecision = precisionOf(toAsset);

    const canSend =
        lines.some(
            (l) =>
                l.debtor === user &&
                l.assetId === fromAsset &&
                headroom(l, fromPrecision) > 0n,
        ) ||
        obligations.some(
            (o) =>
                o.creditor === user &&
                o.assetId === fromAsset &&
                humanToRaw(o.amount || "0", fromPrecision) > 0n,
        );

    const canReceive =
        lines.some(
            (l) =>
                l.creditor === user &&
                l.assetId === toAsset &&
                headroom(l, toPrecision) > 0n,
        ) ||
        obligations.some(
            (o) =>
                o.debtor === user &&
                o.assetId === toAsset &&
                humanToRaw(o.amount || "0", toPrecision) > 0n,
        );

    return { canSend, canReceive };
}
