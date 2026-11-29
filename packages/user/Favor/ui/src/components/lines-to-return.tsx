import { Undo2, X } from "lucide-react";

import { formatMoney, humanToRaw } from "@/lib/amount";
import type { CreditLine } from "@/lib/graphql";

import { Avatar } from "@shared/components/avatar";
import { Button } from "@shared/shadcn/ui/button";

export type ReturnableLine = {
    /** Stable id for dismissing: who lined you, and in what. */
    key: string;
    counterparty: string;
    title: string;
    symbol: string;
    precision: number;
    /** Their line to you. */
    line: CreditLine;
};

/**
 * Lines other people have extended to you that you have not returned. A line
 * with no balance is folded away on the Accounts list, so without this you
 * would only ever see it as a passing notification.
 */
export function LinesToReturn({
    items,
    onReturn,
    onDismiss,
}: {
    items: ReturnableLine[];
    onReturn: (item: ReturnableLine) => void;
    onDismiss: (item: ReturnableLine) => void;
}) {
    if (items.length === 0) return null;
    return (
        <section className="space-y-2">
            <div>
                <h2 className="text-base font-semibold tracking-tight sm:text-lg">
                    Lines to return
                </h2>
                <p className="text-muted-foreground text-sm">
                    These people have given you a credit line. Offer one back so
                    they can owe you too.
                </p>
            </div>
            <ul className="divide-y overflow-hidden rounded-xl border">
                {items.map((item) => (
                    <li
                        key={item.key}
                        className="flex items-center gap-3 px-3 py-3 sm:px-4"
                    >
                        <Avatar
                            account={item.counterparty}
                            className="size-9 shrink-0"
                        />
                        <div className="min-w-0 flex-1">
                            <p className="truncate font-medium">{item.title}</p>
                            <p className="text-muted-foreground text-xs sm:text-sm">
                                Lined you up to{" "}
                                <span className="text-foreground tabular-nums">
                                    {formatMoney(
                                        humanToRaw(
                                            item.line.limit || "0",
                                            item.precision,
                                        ),
                                        item.precision,
                                        item.symbol,
                                    )}
                                </span>
                            </p>
                        </div>
                        <Button
                            type="button"
                            variant="outline"
                            size="sm"
                            className="h-9 shrink-0 gap-1.5 sm:h-8"
                            onClick={() => onReturn(item)}
                        >
                            <Undo2 className="size-3.5" />
                            Return line
                        </Button>
                        <Button
                            type="button"
                            variant="ghost"
                            size="icon"
                            className="text-muted-foreground size-8 shrink-0"
                            aria-label={`Not now for ${item.title}`}
                            title="Not now"
                            onClick={() => onDismiss(item)}
                        >
                            <X className="size-4" />
                        </Button>
                    </li>
                ))}
            </ul>
        </section>
    );
}
