import { Money } from "@/components/money";
import type { CounterpartyRow } from "@/lib/account-groups";

import { cn } from "@shared/lib/utils";

/**
 * What is owed between you and one person, in each currency, at a glance.
 * Pairs net out, so a currency is owed one way or not at all.
 */
export function AccountSummary({
    rows,
    display,
    symbolOf,
    precisionOf,
}: {
    rows: CounterpartyRow[];
    display: string;
    symbolOf: (assetId: number) => string;
    precisionOf: (assetId: number) => number;
}) {
    const open = rows.filter((r) => r.net !== 0n);
    if (open.length === 0) {
        return (
            <p className="text-muted-foreground text-sm">
                Nothing owed either way with {display}.
            </p>
        );
    }
    return (
        <ul className="flex flex-wrap gap-2">
            {open.map((r) => {
                const owed = r.net > 0n;
                const amount = owed ? r.net : -r.net;
                return (
                    <li
                        key={r.key}
                        className={cn(
                            "rounded-full border px-3 py-1 text-sm",
                            owed
                                ? "border-emerald-500/30 text-emerald-800 dark:text-emerald-300"
                                : "border-amber-500/35 text-amber-900 dark:text-amber-300",
                        )}
                    >
                        {owed ? `${display} owes you ` : `You owe ${display} `}
                        <span className="font-semibold tabular-nums">
                            <Money
                                raw={amount}
                                precision={precisionOf(r.assetId)}
                                symbol={symbolOf(r.assetId)}
                            />
                        </span>
                    </li>
                );
            })}
        </ul>
    );
}
