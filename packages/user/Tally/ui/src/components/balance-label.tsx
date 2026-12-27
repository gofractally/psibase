import { displayAmount, humanToRaw } from "@/lib/amount";

/**
 * "Balance: 12.50" beside a field. A non-zero balance fills the field when
 * clicked. Renders nothing until the balance is known, so a slow load is not
 * shown as zero.
 */
export function BalanceLabel({
    balance,
    precision,
    onUse,
}: {
    /** Human decimal, or undefined while it loads. */
    balance: string | undefined;
    precision: number | undefined;
    onUse: (balance: string) => void;
}) {
    if (balance === undefined || precision === undefined) return null;
    if (humanToRaw(balance, precision) <= 0n) {
        return <span className="text-muted-foreground text-xs">Balance: 0</span>;
    }
    return (
        <button
            type="button"
            className="text-muted-foreground hover:text-foreground cursor-pointer text-xs hover:underline"
            onClick={() => onUse(balance)}
        >
            Balance: {displayAmount(balance)}
        </button>
    );
}
