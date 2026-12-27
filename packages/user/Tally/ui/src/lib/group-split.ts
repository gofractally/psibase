export type SplitMode =
    | "equal"
    | "amounts"
    | "percentages"
    | "shares"
    | "adjustment";

type SplitResult =
    | { shares: string[]; error?: never; summary?: string }
    | { error: string; shares?: never };

const maxTotal = (1n << 64n) - 1n;
const ratioPlaces = 8;
const percentScale = 10n ** BigInt(ratioPlaces);
const fullPercent = 100n * percentScale;

function decimal(value: bigint, places: number) {
    const scale = 10n ** BigInt(places);
    const fraction = (value % scale)
        .toString()
        .padStart(places, "0")
        .replace(/0+$/, "");
    return `${value / scale}${fraction ? `.${fraction}` : ""}`;
}

function splitSummary(
    sum: bigint,
    target: bigint,
    format: (value: bigint) => string,
) {
    const difference = target - sum;
    return `Total: ${format(sum)} · ${difference < 0n ? `${format(-difference)} over` : `${format(difference)} left`}`;
}

// Reject excess digits rather than silently truncating a member's share.
function parseDecimal(input: string, places: number): bigint | undefined {
    const text = input.trim();
    if (text.length > 64 || !/^(?:\d+\.?\d*|\.\d+)$/.test(text)) return;
    const [whole, fraction = ""] = text.split(".");
    if (fraction.length > places) return;
    return BigInt((whole || "0") + fraction.padEnd(places, "0"));
}

function allocate(total: bigint, products: bigint[], sum: bigint): string[] {
    const shares = products.map((product) => product / sum);
    const remaining = total - shares.reduce((a, b) => a + b, 0n);
    const ranked = products.map((product, index) => ({
        index,
        remainder: product % sum,
    }));
    ranked.sort((a, b) => {
        if (a.remainder === b.remainder) return a.index - b.index;
        return a.remainder > b.remainder ? -1 : 1;
    });
    // The sum of the discarded fractions is less than the member count.
    for (let i = 0; i < remaining; i++) shares[ranked[i].index] += 1n;
    return shares.map(String);
}

/** Inputs follow member order. Equal mode uses 1 for included and 0 for excluded. */
export function splitExpense(
    totalText: string,
    precision: number,
    mode: SplitMode,
    inputs: string[],
    formatAmount = (value: bigint) => decimal(value, precision),
): SplitResult {
    if (!Number.isInteger(precision) || precision < 0 || precision > 8) {
        return { error: "Unsupported currency precision." };
    }
    if (!inputs.length) return { error: "Add at least one participant." };
    const places =
        mode === "amounts" || mode === "adjustment" ? precision : ratioPlaces;
    const values: bigint[] = [];
    for (const input of inputs) {
        if (mode === "equal") {
            if (input !== "0" && input !== "1")
                return { error: "Invalid selection." };
            values.push(BigInt(input));
            continue;
        }
        const text = input.trim();
        if (!text && mode !== "shares") {
            values.push(0n);
            continue;
        }
        if (mode === "adjustment") {
            const signed = text.replace(/^−/, "-");
            const value = parseDecimal(signed.replace(/^[+-]/, ""), places);
            if (value === undefined || /\s/.test(text)) {
                return {
                    error: `Enter a positive or negative adjustment with at most ${places} decimal places.`,
                };
            }
            values.push(signed.startsWith("-") ? -value : value);
            continue;
        }
        const value = parseDecimal(text, places);
        if (value === undefined) {
            return {
                error: `Use non-negative ${mode} with at most ${places} decimal places. Enter 0 for no share.`,
            };
        }
        values.push(value);
    }
    const sum = values.reduce((a, b) => a + b, 0n);
    const summary =
        mode === "percentages"
            ? splitSummary(
                  sum,
                  fullPercent,
                  (value) => `${decimal(value, ratioPlaces)}%`,
              )
            : undefined;
    if (summary && sum !== fullPercent) return { error: summary };
    const total = parseDecimal(totalText, precision);
    if (total === undefined || total === 0n) {
        return {
            error: `Enter a positive total with at most ${precision} decimal places.`,
        };
    }
    if (total > maxTotal) return { error: "Total exceeds the ledger limit." };
    if (mode === "adjustment") {
        // Keep the equal base fractional until each signed adjustment is applied.
        const count = BigInt(values.length);
        const parts = values.map((value) => total - sum + count * value);
        if (parts.some((part) => part < 0n)) {
            return {
                error: "These adjustments would give someone a negative share.",
            };
        }
        return { shares: allocate(total, parts, count) };
    }
    if (mode === "amounts") {
        const amounts = splitSummary(sum, total, formatAmount);
        return sum === total
            ? { shares: values.map(String), summary: amounts }
            : { error: amounts };
    }

    if (!sum) {
        return {
            error:
                mode === "equal"
                    ? "Select at least one participant."
                    : "Enter at least one positive share.",
        };
    }
    return {
        summary,
        shares: allocate(
            total,
            values.map((value) => total * value),
            sum,
        ),
    };
}
