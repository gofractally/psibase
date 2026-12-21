import { ChevronRight } from "lucide-react";
import { useMemo } from "react";

import { QueryError } from "@/components/query-error";

import { useAssetMap } from "@/hooks/use-assets";
import { useTallyContacts } from "@/hooks/use-tally-contacts";
import { useObligations } from "@/hooks/use-tally-data";
import { formatMoney, humanToRaw } from "@/lib/amount";

import { Avatar } from "@shared/components/avatar";

export type Debt = {
    counterparty: string;
    assetId: number;
    /** Raw units. */
    owedRaw: bigint;
    /** True when they owe you. False when you owe them. */
    posterIsCreditor: boolean;
};

/**
 * The debts you are part of, one row per person, asset and direction. Pick
 * one to offer a way to settle it in another asset.
 */
export function SettleDebtPicker({ onPick }: { onPick: (debt: Debt) => void }) {
    const { user, label } = useTallyContacts("/trade");
    const currencies = useAssetMap();
    const { symbolOf, precisionOf } = currencies;
    const balances = useObligations();
    const { data: obligations = [] } = balances;

    const debts = useMemo(() => {
        if (!user) return [];
        const sums = new Map<string, Debt>();
        for (const row of obligations) {
            const mine = row.creditor === user;
            const theirs = row.debtor === user;
            if (mine === theirs) continue;
            const counterparty = mine ? row.debtor : row.creditor;
            const key = `${counterparty}\0${row.assetId}\0${mine ? 1 : 0}`;
            const raw = humanToRaw(row.amount || "0", precisionOf(row.assetId));
            const existing = sums.get(key);
            if (existing) {
                existing.owedRaw += raw;
            } else {
                sums.set(key, {
                    counterparty,
                    assetId: row.assetId,
                    owedRaw: raw,
                    posterIsCreditor: mine,
                });
            }
        }
        return [...sums.values()]
            .filter((d) => d.owedRaw > 0n)
            .sort((a, b) => {
                if (a.posterIsCreditor !== b.posterIsCreditor) {
                    return a.posterIsCreditor ? -1 : 1;
                }
                return label(a.counterparty).localeCompare(
                    label(b.counterparty),
                );
            });
    }, [obligations, user, precisionOf, label]);

    return (
        <div className="grid gap-3">
            <p className="text-muted-foreground text-sm">
                Choose a balance to convert at your rate. This changes the
                currency of the debt, not who owes whom.
            </p>
            {currencies.isError || balances.isError ? (
                <QueryError
                    what="your balances"
                    onRetry={() => {
                        if (currencies.isError) void currencies.refetch();
                        if (balances.isError) void balances.refetch();
                    }}
                />
            ) : currencies.isPending || balances.isPending ? (
                <p className="text-muted-foreground text-sm">
                    Loading balances…
                </p>
            ) : debts.length === 0 ? (
                <p className="text-muted-foreground rounded-xl border border-dashed p-4 text-sm">
                    Nobody owes you anything, and you owe nobody. A debt shows
                    up here once value moves.
                </p>
            ) : (
                <ul className="divide-y overflow-hidden rounded-xl border">
                    {debts.map((debt) => {
                        const symbol = symbolOf(debt.assetId);
                        const amount = formatMoney(
                            debt.owedRaw,
                            precisionOf(debt.assetId),
                            symbol,
                        );
                        const name = label(debt.counterparty);
                        return (
                            <li
                                key={`${debt.counterparty}-${debt.assetId}-${debt.posterIsCreditor}`}
                            >
                                <button
                                    type="button"
                                    className="hover:bg-muted/40 flex w-full items-center gap-3 px-3 py-3 text-left transition-colors"
                                    onClick={() => onPick(debt)}
                                >
                                    <Avatar
                                        account={debt.counterparty}
                                        className="size-9 shrink-0"
                                    />
                                    <span className="min-w-0 flex-1">
                                        <span className="block truncate font-medium">
                                            {debt.posterIsCreditor
                                                ? `${name} owes you`
                                                : `You owe ${name}`}
                                        </span>
                                        <span className="text-muted-foreground block text-sm">
                                            {amount}
                                        </span>
                                    </span>
                                    <ChevronRight
                                        aria-hidden
                                        className="text-muted-foreground size-4 shrink-0"
                                    />
                                </button>
                            </li>
                        );
                    })}
                </ul>
            )}
        </div>
    );
}
