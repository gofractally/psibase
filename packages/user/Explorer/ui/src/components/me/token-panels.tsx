import type { UserTokenBalance } from "@/lib/user-queries";

import { Coins } from "lucide-react";

import { EmptyState } from "@/components/empty-state";

import { cn } from "@shared/lib/utils";
import { Skeleton } from "@shared/shadcn/ui/skeleton";

// ---------------------------------------------------------------------------
// Balances
// ---------------------------------------------------------------------------

export const TokenBalances = ({
    balances,
    billingTokenId,
    isPending,
    isError,
}: {
    balances: UserTokenBalance[] | undefined;
    billingTokenId: string | null;
    isPending?: boolean;
    isError?: boolean;
}) => {
    if (isPending) {
        return (
            <div className="flex flex-col gap-2 p-4">
                <Skeleton className="h-5 w-full" />
                <Skeleton className="h-5 w-3/4" />
            </div>
        );
    }
    if (isError) {
        return (
            <EmptyState className="min-h-28">
                Could not load token balances
            </EmptyState>
        );
    }
    const sorted = [...(balances ?? [])].sort((a, b) => {
        const aSys = String(a.id) === billingTokenId ? 0 : 1;
        const bSys = String(b.id) === billingTokenId ? 0 : 1;
        if (aSys !== bSys) return aSys - bSys;
        return b.balance.amount - a.balance.amount;
    });
    if (sorted.length === 0) {
        return (
            <EmptyState icon={Coins} className="min-h-28">
                You do not hold any tokens yet
            </EmptyState>
        );
    }
    return (
        <ul className="flex flex-col">
            {sorted.map((b) => {
                const isBilling = String(b.id) === billingTokenId;
                return (
                    <li
                        key={b.id}
                        className="hover:bg-accent/40 flex items-center justify-between gap-3 border-b px-4 py-2 last:border-b-0"
                    >
                        <span className="flex min-w-0 items-center gap-2">
                            <span
                                className={cn(
                                    "flex size-7 shrink-0 items-center justify-center rounded-md border font-mono text-[10px]",
                                    isBilling &&
                                        "border-primary/40 bg-primary/10 text-primary",
                                )}
                            >
                                {(b.symbol ?? String(b.id))
                                    .slice(0, 3)
                                    .toUpperCase()}
                            </span>
                            <span className="flex min-w-0 flex-col leading-tight">
                                <span className="truncate text-sm font-medium">
                                    {b.symbol
                                        ? b.symbol.toUpperCase()
                                        : `Token #${b.id}`}
                                </span>
                                <span className="text-muted-foreground font-mono text-[10px]">
                                    id {b.id}
                                    {isBilling && " · billing token"}
                                </span>
                            </span>
                        </span>
                        <span className="font-mono text-sm tabular-nums">
                            {b.balance.format({ includeLabel: false })}
                        </span>
                    </li>
                );
            })}
        </ul>
    );
};
