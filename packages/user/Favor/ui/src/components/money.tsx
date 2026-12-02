import { useEffect, useState, type ComponentProps } from "react";

import NumberFlow from "@number-flow/react";

import { isIsoCurrency, moneyFormatOptions, rawToNumber } from "@/lib/amount";

import { cn } from "@shared/lib/utils";

/**
 * `NumberFlow` only animates when its value changes, never when it first
 * appears, so a figure that mounts with its final value just sits there. This
 * mounts it at 0 and sets the real value on the next frame, so it counts up
 * on first show and rolls on every later change. People who ask their system
 * for reduced motion get no animation, which `NumberFlow` handles itself.
 */
function useRollIn(value: number): number {
    const [shown, setShown] = useState(0);
    useEffect(() => {
        const frame = requestAnimationFrame(() => setShown(value));
        return () => cancelAnimationFrame(frame);
    }, [value]);
    return shown;
}

/** A number that counts up when it appears and rolls when it changes. */
export function RollNumber({
    value,
    format,
    className,
}: {
    value: number;
    format: ComponentProps<typeof NumberFlow>["format"];
    className?: string;
}) {
    const shown = useRollIn(value);
    return (
        <NumberFlow
            value={shown}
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
