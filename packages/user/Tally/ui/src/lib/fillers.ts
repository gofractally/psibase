import type { CreditLine, Obligation } from "@/lib/graphql";

/** `creditor` has extended `debtor` a line in this asset (a zero limit counts). */
export function hasLine(
    lines: CreditLine[],
    creditor: string,
    debtor: string,
    assetId: number,
): boolean {
    return lines.some(
        (l) =>
            l.creditor === creditor &&
            l.debtor === debtor &&
            l.assetId === assetId,
    );
}

/** Whether `creditor` is owed something by `debtor` in this asset. */
function owes(
    obligations: Obligation[],
    creditor: string,
    debtor: string,
    assetId: number,
): boolean {
    return obligations.some(
        (o) =>
            o.creditor === creditor &&
            o.debtor === debtor &&
            o.assetId === assetId &&
            Number(o.amount || "0") > 0,
    );
}

export type TwoWayFiller = {
    account: string;
    /** Assets where this account already owes you, or you owe them. */
    debtAssets: number[];
    /** Directions where a new trade could open, as [from, to] asset ids. */
    opens: [number, number][];
};

/**
 * Who can fill a two-way rate between assets `a` and `b`.
 *
 * A debt in either asset, in either direction, can be rebooked at your rate.
 * That needs no credit line. A new trade from X to Y needs your line to them
 * in X and their line to you in Y, so the direction of each line matters.
 */
export function twoWayFillers(
    lines: CreditLine[],
    obligations: Obligation[],
    user: string,
    a: number,
    b: number,
): TwoWayFiller[] {
    const others = new Set<string>();
    for (const l of lines) {
        if (l.assetId !== a && l.assetId !== b) continue;
        if (l.creditor === user && l.debtor !== user) others.add(l.debtor);
        if (l.debtor === user && l.creditor !== user) others.add(l.creditor);
    }
    for (const o of obligations) {
        if (o.assetId !== a && o.assetId !== b) continue;
        if (o.creditor === user && o.debtor !== user) others.add(o.debtor);
        if (o.debtor === user && o.creditor !== user) others.add(o.creditor);
    }

    const result: TwoWayFiller[] = [];
    for (const account of others) {
        const debtAssets = [a, b].filter(
            (asset) =>
                owes(obligations, user, account, asset) ||
                owes(obligations, account, user, asset),
        );
        const opens: [number, number][] = [];
        for (const [from, to] of [
            [a, b],
            [b, a],
        ] as const) {
            if (
                hasLine(lines, user, account, from) &&
                hasLine(lines, account, user, to)
            ) {
                opens.push([from, to]);
            }
        }
        if (debtAssets.length > 0 || opens.length > 0) {
            result.push({ account, debtAssets, opens });
        }
    }
    return result;
}

/**
 * Who can fill an order that buys your IOU with tokens. The taker draws on
 * your line to them, or unwinds an IOU you already owe them.
 */
export function tokenBuyFillers(
    lines: CreditLine[],
    obligations: Obligation[],
    user: string,
    assetId: number,
): string[] {
    const accounts = new Set<string>();
    for (const l of lines) {
        if (l.assetId === assetId && l.creditor === user && l.debtor !== user) {
            accounts.add(l.debtor);
        }
    }
    for (const o of obligations) {
        if (
            o.assetId === assetId &&
            o.debtor === user &&
            o.creditor !== user &&
            Number(o.amount || "0") > 0
        ) {
            accounts.add(o.creditor);
        }
    }
    return [...accounts];
}
