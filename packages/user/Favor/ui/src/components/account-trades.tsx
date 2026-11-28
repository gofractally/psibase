import { useState } from "react";

import { formatExpiresAt } from "@/components/expires-at-picker";
import {
    TakeTradeDialog,
    type TakeTrade,
} from "@/components/take-trade-dialog";
import { useAssetMap } from "@/hooks/use-assets";
import {
    useCashQuotes,
    usePosterFxOffers,
    useTokenPrecisionMap,
} from "@/hooks/use-favor-data";
import { displayAmount, formatFxToRate } from "@/lib/amount";


import { useCurrentUser } from "@shared/hooks/use-current-user";
import { Button } from "@shared/shadcn/ui/button";
import {
    Table,
    TableBody,
    TableCell,
    TableHead,
    TableHeader,
    TableRow,
} from "@shared/shadcn/ui/table";

/**
 * Orders posted by this account, so another person can find them, and the
 * offers you have posted that apply to your debts with them. Renders nothing
 * when there is neither.
 */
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
    const { data: user } = useCurrentUser();
    const taker = user ?? "";
    const canTake =
        taker !== "" && taker.toLowerCase() !== account.trim().toLowerCase();
    const [take, setTake] = useState<TakeTrade | null>(null);
    const { byId, symbolOf, precisionOf } = useAssetMap();
    const {
        data: policies = [],
        isLoading: policiesLoading,
        isError: policiesError,
    } = usePosterFxOffers(account);
    const {
        data: quotes = [],
        isLoading: quotesLoading,
        isError: quotesError,
    } = useCashQuotes(account);
    const tokenPrecisions = useTokenPrecisionMap(quotes.map((q) => q.tokenId));
    const loading = policiesLoading || quotesLoading;
    const error = policiesError || quotesError;
    const empty = policies.length === 0 && quotes.length === 0;

    if (loading) return null;
    if (!error && empty && mine.length === 0) return null;

    return (
        <section className="space-y-3">
            <h2 className="text-sm font-medium">Trades with {display}</h2>
            {mine.length > 0 ? (
                <div className="space-y-1">
                    <p className="text-muted-foreground text-sm">
                        Your offers that apply here.
                    </p>
                    <ul className="divide-y overflow-hidden rounded-md border text-sm">
                        {mine.map((offer) => (
                            <li
                                key={offer.key}
                                className="flex items-center justify-between gap-3 px-3 py-2"
                            >
                                <span>{offer.text}</span>
                                {offer.onEdit ? (
                                    <Button
                                        type="button"
                                        variant="outline"
                                        size="sm"
                                        onClick={offer.onEdit}
                                    >
                                        Edit
                                    </Button>
                                ) : null}
                            </li>
                        ))}
                    </ul>
                </div>
            ) : null}
            {!error && empty ? null : (
                <p className="text-muted-foreground text-sm">
                    {canTake
                        ? `Orders ${display} has posted. Fill one to take it up.`
                        : `Orders ${display} has posted.`}
                </p>
            )}
            {error ? (
                <p className="text-destructive text-sm">
                    Couldn't load trades.
                </p>
            ) : empty ? null : (
                <div className="overflow-x-auto rounded-md border">
                    <Table>
                        <TableHeader>
                            <TableRow>
                                <TableHead>Applies to</TableHead>
                                <TableHead>Pair</TableHead>
                                <TableHead className="text-right">
                                    Price
                                </TableHead>
                                <TableHead className="text-right">
                                    Quantity
                                </TableHead>
                                <TableHead className="text-right">
                                    Fee
                                </TableHead>

                                <TableHead className="text-right">
                                    Expires
                                </TableHead>
                                {canTake ? <TableHead /> : null}
                            </TableRow>
                        </TableHeader>
                        <TableBody>
                            {policies.map((p) => (
                                <TableRow
                                    key={`${p.fromAsset}-${p.toAsset}-${p.posterIsCreditor ? 1 : 0}`}
                                >
                                    <TableCell>
                                        {!p.posterIsCreditor
                                            ? "Settles debts they owe"
                                            : p.rebookOnly
                                              ? "Settles debts owed to them"
                                              : "Debts owed to them, and new trades"}
                                    </TableCell>
                                    <TableCell>
                                        {symbolOf(p.fromAsset)} /{" "}
                                        {symbolOf(p.toAsset)}
                                    </TableCell>
                                    <TableCell className="text-right font-mono">
                                        {formatFxToRate(
                                            p.fxRate,
                                            precisionOf(p.fromAsset),
                                            precisionOf(p.toAsset),
                                        )}{" "}
                                        {symbolOf(p.toAsset)}
                                    </TableCell>
                                    <TableCell className="text-right font-mono">
                                        {displayAmount(p.remaining)}{" "}
                                        {symbolOf(p.fromAsset)}
                                    </TableCell>
                                    <TableCell className="text-right font-mono">
                                        {displayAmount(p.feeFixed)}{" "}
                                        {symbolOf(p.fromAsset)}
                                    </TableCell>

                                    <TableCell className="text-right text-sm">
                                        {formatExpiresAt(p.expiresAt)}
                                    </TableCell>
                                    {canTake ? (
                                        <TableCell className="text-right">
                                            <Button
                                                type="button"
                                                variant="outline"
                                                size="sm"
                                                onClick={() =>
                                                    setTake({
                                                        kind: "policy",
                                                        policy: p,
                                                    })
                                                }
                                            >
                                                Fill
                                            </Button>
                                        </TableCell>
                                    ) : null}
                                </TableRow>
                            ))}
                            {quotes.map((q) => {
                                const favorPrec = byId.has(q.assetId)
                                    ? precisionOf(q.assetId)
                                    : undefined;
                                const tokenPrec =
                                    tokenPrecisions.precision.get(q.tokenId);
                                const tokenLabel = `#${q.tokenId}`;
                                const favorLabel = symbolOf(q.assetId);
                                const price =
                                    favorPrec === undefined ||
                                    tokenPrec === undefined
                                        ? "…"
                                        : q.isOut
                                          ? `${formatFxToRate(q.fxRate, favorPrec, tokenPrec)} ${tokenLabel}`
                                          : `${formatFxToRate(q.fxRate, tokenPrec, favorPrec)} ${favorLabel}`;
                                return (
                                    <TableRow
                                        key={`cash-${q.isOut ? 1 : 0}-${q.assetId}-${q.tokenId}`}
                                    >
                                        <TableCell>
                                            {q.isOut
                                                ? "They buy IOUs with tokens"
                                                : "They sell IOUs for tokens"}
                                        </TableCell>
                                        <TableCell>
                                            {q.isOut
                                                ? `${favorLabel} / ${tokenLabel}`
                                                : `${tokenLabel} / ${favorLabel}`}
                                        </TableCell>
                                        <TableCell className="text-right font-mono">
                                            {price}
                                        </TableCell>
                                        <TableCell className="text-right font-mono">
                                            {displayAmount(q.remaining)}{" "}
                                            {q.isOut ? favorLabel : tokenLabel}
                                        </TableCell>
                                        <TableCell className="text-right font-mono">
                                            {displayAmount(q.feeFixed)}{" "}
                                            {q.isOut ? favorLabel : tokenLabel}
                                        </TableCell>

                                        <TableCell className="text-right text-sm">
                                            {formatExpiresAt(q.expiresAt)}
                                        </TableCell>
                                        {canTake ? (
                                            <TableCell className="text-right">
                                                <Button
                                                    type="button"
                                                    variant="outline"
                                                    size="sm"
                                                    onClick={() =>
                                                        setTake({
                                                            kind: "cash",
                                                            quote: q,
                                                        })
                                                    }
                                                >
                                                    Fill
                                                </Button>
                                            </TableCell>
                                        ) : null}
                                    </TableRow>
                                );
                            })}
                        </TableBody>
                    </Table>
                </div>
            )}
            {canTake ? (
                <TakeTradeDialog
                    trade={take}
                    taker={taker}
                    poster={account}
                    display={display}
                    onOpenChange={(open) => {
                        if (!open) setTake(null);
                    }}
                />
            ) : null}
        </section>
    );
}
