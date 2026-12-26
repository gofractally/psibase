import { Money } from "@/components/money";

/** Credit limits are permissions, not money owed. Keep them out of the totals. */
export function PositionSummary({
    held,
    owed,
    precision,
    symbol,
}: {
    held: bigint;
    owed: bigint;
    precision: number;
    symbol: string;
}) {
    return (
        <dl
            aria-label={`${symbol} balances`}
            className="bg-card grid grid-cols-2 divide-x rounded-xl border py-4"
        >
            <div className="min-w-0 px-3 sm:px-5">
                <dt className="text-muted-foreground text-sm">Owed to you</dt>
                <dd className="mt-1 text-lg font-semibold tracking-tight text-emerald-800 sm:text-2xl dark:text-emerald-300">
                    <Money raw={held} precision={precision} symbol={symbol} />
                </dd>
            </div>
            <div className="min-w-0 px-3 sm:px-5">
                <dt className="text-muted-foreground text-sm">You owe</dt>
                <dd className="mt-1 text-lg font-semibold tracking-tight text-amber-900 sm:text-2xl dark:text-amber-300">
                    <Money raw={owed} precision={precision} symbol={symbol} />
                </dd>
            </div>
        </dl>
    );
}
