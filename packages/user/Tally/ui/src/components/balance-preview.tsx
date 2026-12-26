import { QueryError } from "@/components/query-error";

import { useAssetMap } from "@/hooks/use-assets";
import { useTallyContacts } from "@/hooks/use-tally-contacts";
import { useObligations } from "@/hooks/use-tally-data";
import { formatMoney, humanToRaw } from "@/lib/amount";

/** Only for known, bilateral changes. Positive deltas improve the user's position. */
export function BalancePreview({
    account,
    assetId,
    delta,
    afterLabel = "After",
}: {
    account: string;
    assetId: number;
    delta: bigint;
    afterLabel?: string;
}) {
    const { user, label } = useTallyContacts("/accounts");
    const balances = useObligations();
    const currencies = useAssetMap();
    const asset = currencies.byId.get(assetId);
    if (
        balances.isError ||
        currencies.isError ||
        (currencies.isSuccess && !asset)
    ) {
        return (
            <QueryError
                what="your balance"
                onRetry={() => {
                    void balances.refetch();
                    void currencies.refetch();
                }}
            />
        );
    }
    if (!user || !asset || !balances.isSuccess) {
        return (
            <p role="status" className="text-muted-foreground text-sm">
                Checking your balance…
            </p>
        );
    }

    const name = label(account);
    const before = balances.data.reduce((net, item) => {
        if (item.assetId !== assetId) return net;
        if (item.creditor === user && item.debtor === account)
            return net + humanToRaw(item.amount, asset.precision);
        if (item.debtor === user && item.creditor === account)
            return net - humanToRaw(item.amount, asset.precision);
        return net;
    }, 0n);
    const describe = (net: bigint) => {
        if (net === 0n) return `Nothing owed either way in ${asset.symbol}`;
        const amount = formatMoney(
            net < 0n ? -net : net,
            asset.precision,
            asset.symbol,
        );
        return net > 0n
            ? `${name} owes you ${amount}`
            : `You owe ${name} ${amount}`;
    };
    return (
        <dl
            aria-live="polite"
            className="bg-muted/50 grid min-w-0 grid-cols-[auto_1fr] gap-x-3 gap-y-2 rounded-lg border p-3 text-sm tabular-nums [overflow-wrap:anywhere]"
        >
            <dt className="text-muted-foreground">Now</dt>
            <dd className="text-right">{describe(before)}</dd>
            <dt className="font-medium">{afterLabel}</dt>
            <dd className="text-right font-semibold">
                {describe(before + delta)}
            </dd>
        </dl>
    );
}
