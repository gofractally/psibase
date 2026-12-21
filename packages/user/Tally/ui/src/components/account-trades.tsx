import { useQueryClient } from "@tanstack/react-query";
import { ChevronDown } from "lucide-react";
import { useState } from "react";

import { formatExpiresAt } from "@/components/expires-at-picker";
import { QueryError } from "@/components/query-error";
import {
    type TakeTrade,
    TakeTradeDialog,
} from "@/components/take-trade-dialog";

import { useAssetMap } from "@/hooks/use-assets";
import { useCashQuotes, usePosterFxOffers } from "@/hooks/use-tally-data";
import { useTokenDisplayMap } from "@/hooks/use-token-display";
import { displayAmount, formatFxToRate } from "@/lib/amount";
import { QueryKey } from "@/lib/query-keys";

import { useCurrentUser } from "@shared/hooks/use-current-user";
import { Button } from "@shared/shadcn/ui/button";

type Unit = { symbol: string; precision: number | undefined };

function offerLabel(trade: TakeTrade) {
    if (trade.kind === "cash") {
        return trade.quote.isOut
            ? "They buy IOUs with tokens"
            : "They sell IOUs for tokens";
    }
    if (!trade.policy.posterIsCreditor) return "Convert balances they owe";
    return trade.policy.rebookOnly
        ? "Convert balances owed to them"
        : "Public rate: convert balances owed to them or open a new trade";
}

function OfferRow({
    trade,
    from,
    to,
    onFill,
}: {
    trade: TakeTrade;
    from: Unit;
    to: Unit;
    onFill?: (trade: TakeTrade) => void;
}) {
    const offer = trade.kind === "policy" ? trade.policy : trade.quote;
    const label = offerLabel(trade);
    const rate =
        from.precision === undefined || to.precision === undefined
            ? null
            : formatFxToRate(offer.fxRate, from.precision, to.precision);

    return (
        <li className="space-y-1 py-3 tabular-nums">
            <div className="flex items-center justify-between gap-3">
                <div className="min-w-0">
                    <p className="font-medium">
                        {rate === null
                            ? `${from.symbol} → ${to.symbol} · Rate unavailable`
                            : `1 ${from.symbol} → ${rate} ${to.symbol}`}
                    </p>
                    <p>{label}</p>
                </div>
                {onFill && (
                    <Button
                        type="button"
                        variant="outline"
                        size="sm"
                        className="min-h-11 sm:min-h-9"
                        aria-label={`Fill ${from.symbol} to ${to.symbol} offer: ${label}`}
                        onClick={() => onFill(trade)}
                    >
                        Fill
                    </Button>
                )}
            </div>
            <div className="text-muted-foreground flex flex-wrap gap-x-4 gap-y-1 text-xs">
                <span>
                    Remaining: {displayAmount(offer.remaining)} {from.symbol}
                </span>
                <span>
                    Flat fee: {displayAmount(offer.feeFixed)} {from.symbol}
                </span>
                <span>Expires: {formatExpiresAt(offer.expiresAt)}</span>
            </div>
        </li>
    );
}

export function AccountTrades({
    account,
    display,
    mine = [],
}: {
    account: string;
    display: string;
    /** Your own offers that apply here. `onEdit` opens them. */
    mine?: { key: string; text: string; onEdit?: () => void }[];
}) {
    const client = useQueryClient();
    const currentUser = useCurrentUser();
    const taker = currentUser.data ?? "";
    const canTake =
        taker !== "" && taker.toLowerCase() !== account.trim().toLowerCase();
    const [take, setTake] = useState<TakeTrade | null>(null);
    const assets = useAssetMap();
    const fx = usePosterFxOffers(account);
    const cash = useCashQuotes(account);
    const policies = fx.data ?? [];
    const quotes = cash.data ?? [];
    const tokens = useTokenDisplayMap(quotes.map((q) => q.tokenId));
    const posted = policies.length + quotes.length;
    const count = mine.length + posted;

    const queries = posted ? [fx, cash, assets, currentUser] : [fx, cash];
    const failed = queries.filter((query) => query.isError);
    const error =
        failed.length > 0 || tokens.failed.size > 0 ? (
            <QueryError
                what={count ? "some trade offer details" : "trade offers"}
                onRetry={() => {
                    for (const query of failed) void query.refetch();
                    for (const id of tokens.failed) {
                        void client.refetchQueries({
                            queryKey: QueryKey.tokenPrecision(id),
                            exact: true,
                        });
                    }
                }}
            />
        ) : null;
    if (count === 0) return error;

    const asset = (id: number): Unit => ({
        symbol: assets.symbolOf(id),
        precision: assets.byId.get(id)?.precision,
    });
    const onFill = canTake ? setTake : undefined;

    return (
        <section className="min-w-0 space-y-2">
            {error}
            <details className="group rounded-xl border text-sm [overflow-wrap:anywhere]">
                <summary className="hover:bg-muted/40 cursor-pointer list-none rounded-xl px-4 py-3 [&::-webkit-details-marker]:hidden">
                    <h2 className="flex items-center gap-2 font-semibold">
                        Trade offers
                        <span className="text-muted-foreground font-normal tabular-nums">
                            ({count})
                        </span>
                        <ChevronDown
                            aria-hidden
                            className="text-muted-foreground ml-auto size-4 transition-transform group-open:rotate-180"
                        />
                    </h2>
                </summary>
                {(mine.length > 0 || policies.length > 0) && (
                    <p className="text-muted-foreground px-4 pb-3">
                        A conversion changes the currency of a balance. It isn’t
                        a payment.
                    </p>
                )}
                {mine.length > 0 && (
                    <div className="border-t px-4 pt-3">
                        <h3 className="text-muted-foreground text-xs font-medium">
                            Your offers
                        </h3>
                        <ul className="divide-y">
                            {mine.map((offer) => (
                                <li
                                    key={offer.key}
                                    className="flex items-center justify-between gap-3 py-3"
                                >
                                    <span className="min-w-0 tabular-nums">
                                        {offer.text}
                                    </span>
                                    {offer.onEdit && (
                                        <Button
                                            type="button"
                                            variant="outline"
                                            size="sm"
                                            className="min-h-11 sm:min-h-9"
                                            aria-label={`Edit offer: ${offer.text}`}
                                            onClick={offer.onEdit}
                                        >
                                            Edit
                                        </Button>
                                    )}
                                </li>
                            ))}
                        </ul>
                    </div>
                )}
                {posted > 0 && (
                    <div className="border-t px-4 pt-3">
                        <h3 className="text-muted-foreground text-xs font-medium">
                            Posted by {display}
                        </h3>
                        <ul className="divide-y">
                            {policies.map((policy) => (
                                <OfferRow
                                    key={`${policy.fromAsset}-${policy.toAsset}-${policy.posterIsCreditor}`}
                                    trade={{ kind: "policy", policy }}
                                    from={asset(policy.fromAsset)}
                                    to={asset(policy.toAsset)}
                                    onFill={onFill}
                                />
                            ))}
                            {quotes.map((quote) => {
                                const tally = asset(quote.assetId);
                                const token = {
                                    symbol: tokens.labelOf(quote.tokenId),
                                    precision: tokens.precisionOf(
                                        quote.tokenId,
                                    ),
                                };
                                return (
                                    <OfferRow
                                        key={`cash-${quote.isOut}-${quote.assetId}-${quote.tokenId}`}
                                        trade={{ kind: "cash", quote }}
                                        from={quote.isOut ? tally : token}
                                        to={quote.isOut ? token : tally}
                                        onFill={onFill}
                                    />
                                );
                            })}
                        </ul>
                    </div>
                )}
            </details>
            {canTake && (
                <TakeTradeDialog
                    trade={take}
                    taker={taker}
                    poster={account}
                    display={display}
                    onOpenChange={(open) => {
                        if (!open) setTake(null);
                    }}
                />
            )}
        </section>
    );
}
