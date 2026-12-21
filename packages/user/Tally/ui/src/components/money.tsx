import type { ComponentProps } from "react";

import NumberFlow from "@number-flow/react";

import {
    formatMoney,
    isIsoCurrency,
    moneyFormatOptions,
    rawToNumber,
} from "@/lib/amount";

import { cn } from "@shared/lib/utils";

/** Animate changes, never display a fictitious zero on first render. */
export function RollNumber({
    value,
    format,
    className,
}: {
    value: number;
    format: ComponentProps<typeof NumberFlow>["format"];
    className?: string;
}) {
    return (
        <NumberFlow
            value={value}
            locales="en"
            format={format}
            className={className}
        />
    );
}

/**
 * An amount in the same format as `formatMoney`: an ISO code gets its symbol,
 * any other asset gets its ticker after the number. The large figures that
 * style their own ticker use `RollNumber` directly.
 */
export function Money({
    raw,
    precision,
    symbol,
    className,
}: {
    raw: bigint;
    precision: number;
    symbol: string;
    className?: string;
}) {
    const text = formatMoney(raw, precision, symbol);
    if (text.length > 11) {
        return (
            <span
                className={cn(
                    "text-sm tabular-nums [overflow-wrap:anywhere]",
                    className,
                )}
            >
                {text}
            </span>
        );
    }
    return (
        <>
            <RollNumber
                value={rawToNumber(raw, precision)}
                format={moneyFormatOptions(symbol, precision)}
                className={cn("whitespace-nowrap", className)}
            />
            {symbol && !isIsoCurrency(symbol) ? (
                <span className="ml-1">{symbol}</span>
            ) : null}
        </>
    );
}
