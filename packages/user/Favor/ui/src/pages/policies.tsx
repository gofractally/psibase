import { useMemo, useState } from "react";

import { Plus } from "lucide-react";

import {
    BuyClaimOfferDialog,
    type BuyClaimPrefill,
} from "@/components/buy-claim-offer-dialog";
import { formatExpiresAt } from "@/components/expires-at-picker";
import { PageHeader } from "@/components/page-header";
import { OfferRepayDialog } from "@/components/currency-deal-dialog";
import { PlaceOrderDialog } from "@/components/place-order-dialog";
import { QueryError } from "@/components/query-error";
import {
    TradeNetworkDialog,
    type TradePair,
} from "@/components/trade-network-dialog";
import { useAssetMap } from "@/hooks/use-assets";
import { useConfirm } from "@/hooks/use-confirm";
import { useFavorContacts } from "@/hooks/use-favor-contacts";
import {
    useCashQuotes,
    useClaimOffers,
    useFxOffers,
    useTokenPrecisionMap,
} from "@/hooks/use-favor-data";
import {
    useRemoveBuyClaimOffer,
    useRemoveCashQuote,
    useRemoveFxOffer,
    useRemoveFxOffers,
    useRemoveGlobalBuyClaimOffer,
    useRemoveGlobalSellClaimOffer,
    useRemoveSellClaimOffer,
} from "@/hooks/use-favor-mutations";
import { ppmToPercentInput } from "@/lib/form";
import type { ClaimOffer, FxOffer } from "@/lib/graphql";
import { displayAmount, formatFxToRate } from "@/lib/amount";
import { groupFxOffers } from "@/lib/orders";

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

export function PoliciesPage() {
    const { data: user } = useCurrentUser();
    const { assets, byId, symbolOf, precisionOf } = useAssetMap();
    const { label } = useFavorContacts("/trade");
    const { confirm, confirmDialog } = useConfirm();
    const {
        data: currency = [],
        isError: currencyError,
        refetch: refetchCurrency,
    } = useFxOffers();
    const {
        data: claimOffers = [],
        isError: claimError,
        refetch: refetchClaims,
    } = useClaimOffers();
    const removeBuy = useRemoveBuyClaimOffer();
    const removeSell = useRemoveSellClaimOffer();
    const removeGlobalBuy = useRemoveGlobalBuyClaimOffer();
    const removeGlobalSell = useRemoveGlobalSellClaimOffer();
    const [claimOpen, setClaimOpen] = useState(false);
    const [claimPrefill, setClaimPrefill] = useState<BuyClaimPrefill | null>(
        null,
    );
    const {
        data: cashQuotes = [],
        isError: cashError,
        refetch: refetchCash,
    } = useCashQuotes(user ?? null);
    const loadError = currencyError || claimError || cashError;
    const retryLoad = () => {
        if (currencyError) void refetchCurrency();
        if (claimError) void refetchClaims();
        if (cashError) void refetchCash();
    };
    const removeOffer = useRemoveFxOffer();
    const removeOffers = useRemoveFxOffers();
    const removeCash = useRemoveCashQuote();
    const [orderOpen, setOrderOpen] = useState(false);
    const [network, setNetwork] = useState<TradePair | null>(null);
    const [editingOffer, setEditingOffer] = useState<FxOffer | null>(null);

    const orders = useMemo(() => groupFxOffers(currency), [currency]);
    const tokenPrecisions = useTokenPrecisionMap(
        cashQuotes.map((q) => q.tokenId),
    );
    const removing =
        removeOffer.isPending ||
        removeOffers.isPending ||
        removeCash.isPending ||
        removeBuy.isPending ||
        removeSell.isPending ||
        removeGlobalBuy.isPending ||
        removeGlobalSell.isPending;

    const editClaim = (o: ClaimOffer) => {
        setClaimPrefill({
            assetId: o.assetId,
            side: o.isSell ? "sell" : "buy",
            ...(o.isGlobal ? {} : { debtor: o.debtor }),
        });
        setClaimOpen(true);
    };
    const removeClaim = (o: ClaimOffer) => {
        if (o.isGlobal) {
            (o.isSell ? removeGlobalSell : removeGlobalBuy).mutate({
                assetId: o.assetId,
            });
        } else {
            (o.isSell ? removeSell : removeBuy).mutate({
                debtor: o.debtor,
                assetId: o.assetId,
            });
        }
    };

    const askRemove = (what: string, run: () => void) => {
        void confirm({
            title: `Remove ${what}?`,
            description:
                "People will no longer be able to use it. You can post it again later.",
            confirmLabel: "Remove",
            cancelLabel: "Keep it",
            destructive: true,
        }).then((ok) => {
            if (ok) run();
        });
    };
    const askRemoveOffers = (
        what: string,
        rows: Parameters<typeof removeOffers.mutate>[0],
    ) => askRemove(what, () => removeOffers.mutate(rows));
    const askRemoveOffer = (
        what: string,
        vars: Parameters<typeof removeOffer.mutate>[0],
    ) => askRemove(what, () => removeOffer.mutate(vars));
    const askRemoveCash = (
        what: string,
        vars: Parameters<typeof removeCash.mutate>[0],
    ) => askRemove(what, () => removeCash.mutate(vars));
    const askRemoveClaim = (o: ClaimOffer) =>
        askRemove(
            `your offer to ${o.isSell ? "sell" : "buy"} ${symbolOf(o.assetId)} claims`,
            () => removeClaim(o),
        );

    const iou = (assetId: number) => ({
        kind: "favor" as const,
        assetId,
        symbol: symbolOf(assetId),
    });
    const rate = (from: number, to: number, fxRate: string) =>
        `1 ${symbolOf(from)} = ${formatFxToRate(
            fxRate,
            precisionOf(from),
            precisionOf(to),
        )} ${symbolOf(to)}`;

    const empty =
        !loadError &&
        orders.length === 0 &&
        cashQuotes.length === 0 &&
        claimOffers.length === 0;

    return (
        <div className="space-y-10">
            <PageHeader
                title="Trade"
                description="Offers you have posted."
                action={
                    <Button
                        type="button"
                        size="icon"
                        className="size-11 shrink-0 rounded-full bg-emerald-700 text-white hover:bg-emerald-800 dark:bg-emerald-600 dark:hover:bg-emerald-500 sm:size-9"
                        aria-label="Place an order"
                        onClick={() => setOrderOpen(true)}
                    >
                        <Plus className="size-5" />
                    </Button>
                }
            />

            {loadError ? (
                <QueryError what="your offers" onRetry={retryLoad} />
            ) : null}

            <section>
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
                                <TableHead />
                            </TableRow>
                        </TableHeader>
                        <TableBody>
                            {empty ? (
                                <TableRow>
                                    <TableCell
                                        colSpan={7}
                                        className="text-muted-foreground text-sm"
                                    >
                                        None yet. Place an order to let people
                                        trade with you.
                                    </TableCell>
                                </TableRow>
                            ) : null}
                            {orders.map((order) => {
                                if (order.kind === "two-way") {
                                    return (
                                        <TableRow key={order.key}>
                                            <TableCell>Two-way rate</TableCell>
                                            <TableCell>
                                                {symbolOf(order.a)} ⇄{" "}
                                                {symbolOf(order.b)}
                                            </TableCell>
                                            <TableCell className="text-right font-mono text-sm">
                                                <div>
                                                    {rate(
                                                        order.a,
                                                        order.b,
                                                        order.forward.fxRate,
                                                    )}
                                                </div>
                                                <div>
                                                    {rate(
                                                        order.b,
                                                        order.a,
                                                        order.back.fxRate,
                                                    )}
                                                </div>
                                            </TableCell>
                                            <TableCell className="text-right font-mono text-sm">
                                                <div>
                                                    {displayAmount(
                                                        order.forward.remaining,
                                                    )}{" "}
                                                    {symbolOf(order.a)}
                                                </div>
                                                <div>
                                                    {displayAmount(
                                                        order.back.remaining,
                                                    )}{" "}
                                                    {symbolOf(order.b)}
                                                </div>
                                            </TableCell>
                                            <TableCell className="text-right">
                                                In the rate
                                            </TableCell>
                                            <TableCell className="text-right text-sm">
                                                {formatExpiresAt(
                                                    order.forward.expiresAt,
                                                )}
                                            </TableCell>
                                            <TableCell className="text-right">
                                                <div className="flex flex-wrap justify-end gap-2">
                                                    <Button
                                                        type="button"
                                                        variant="outline"
                                                        size="sm"
                                                        onClick={() =>
                                                            setNetwork({
                                                                left: iou(
                                                                    order.a,
                                                                ),
                                                                right: iou(
                                                                    order.b,
                                                                ),
                                                                twoWay: true,
                                                            })
                                                        }
                                                    >
                                                        Who can fill
                                                    </Button>
                                                    <Button
                                                        type="button"
                                                        variant="outline"
                                                        size="sm"
                                                        disabled={removing}
                                                        onClick={() =>
                                                            askRemoveOffers(
                                                                `the ${symbolOf(order.a)} ⇄ ${symbolOf(order.b)} rate`,
                                                                order.rows.map(
                                                                    (r) => ({
                                                                        fromAsset:
                                                                            r.fromAsset,
                                                                        toAsset:
                                                                            r.toAsset,
                                                                        posterIsCreditor:
                                                                            r.posterIsCreditor,
                                                                    }),
                                                                ),
                                                            )
                                                        }
                                                    >
                                                        Remove
                                                    </Button>
                                                </div>
                                            </TableCell>
                                        </TableRow>
                                    );
                                }
                                const p = order.row;
                                return (
                                    <TableRow key={order.key}>
                                        <TableCell>
                                            {!p.posterIsCreditor
                                                ? "Settles debts you owe"
                                                : p.rebookOnly
                                                  ? "Settles debts owed to you"
                                                  : "Debts owed to you, and new trades"}
                                        </TableCell>
                                        <TableCell>
                                            {symbolOf(p.fromAsset)} →{" "}
                                            {symbolOf(p.toAsset)}
                                        </TableCell>
                                        <TableCell className="text-right font-mono text-sm">
                                            {rate(
                                                p.fromAsset,
                                                p.toAsset,
                                                p.fxRate,
                                            )}
                                        </TableCell>
                                        <TableCell className="text-right font-mono text-sm">
                                            {displayAmount(p.remaining)}{" "}
                                            {symbolOf(p.fromAsset)}
                                        </TableCell>
                                        <TableCell className="text-right font-mono text-sm">
                                            {displayAmount(p.feeFixed)}{" "}
                                            {symbolOf(p.fromAsset)}
                                        </TableCell>
                                        <TableCell className="text-right text-sm">
                                            {formatExpiresAt(p.expiresAt)}
                                        </TableCell>
                                        <TableCell className="text-right">
                                            <div className="flex flex-wrap justify-end gap-2">
                                                <Button
                                                    type="button"
                                                    variant="outline"
                                                    size="sm"
                                                    onClick={() =>
                                                        setNetwork({
                                                            left: iou(
                                                                p.fromAsset,
                                                            ),
                                                            right: iou(
                                                                p.toAsset,
                                                            ),
                                                            settle: {
                                                                fromAssetId:
                                                                    p.fromAsset,
                                                                posterIsCreditor:
                                                                    p.posterIsCreditor,
                                                                rebookOnly:
                                                                    p.rebookOnly,
                                                            },
                                                        })
                                                    }
                                                >
                                                    Who can fill
                                                </Button>
                                                <Button
                                                    type="button"
                                                    variant="outline"
                                                    size="sm"
                                                    onClick={() =>
                                                        setEditingOffer(p)
                                                    }
                                                >
                                                    Edit
                                                </Button>
                                                <Button
                                                    type="button"
                                                    variant="outline"
                                                    size="sm"
                                                    disabled={removing}
                                                    onClick={() =>
                                                        askRemoveOffer(
                                                            `the ${symbolOf(p.fromAsset)} → ${symbolOf(p.toAsset)} order`,
                                                            {
                                                            fromAsset:
                                                                p.fromAsset,
                                                            toAsset: p.toAsset,
                                                            posterIsCreditor:
                                                                p.posterIsCreditor,
                                                        })
                                                    }
                                                >
                                                    Remove
                                                </Button>
                                            </div>
                                        </TableCell>
                                    </TableRow>
                                );
                            })}
                            {claimOffers.map((o) => {
                                const sym = symbolOf(o.assetId);
                                const pct = ppmToPercentInput(o.feePercentPpm);
                                return (
                                    <TableRow
                                        key={`claim-${o.isSell ? 2 : 1}-${o.isGlobal ? "*" : o.debtor}-${o.assetId}`}
                                    >
                                        <TableCell>
                                            {o.isSell
                                                ? "Sells claims"
                                                : "Buys claims"}
                                        </TableCell>
                                        <TableCell>
                                            {o.isGlobal
                                                ? `${sym} on anyone`
                                                : `${sym} on ${label(o.debtor)}`}
                                        </TableCell>
                                        <TableCell className="text-muted-foreground text-right text-sm">
                                            {Number(pct) === 0
                                                ? "Face value"
                                                : Number(pct) > 0
                                                  ? `${pct}% fee`
                                                  : `${pct.replace("-", "")}% discount`}
                                        </TableCell>
                                        <TableCell className="text-right font-mono text-sm">
                                            {displayAmount(o.remaining)} {sym}
                                        </TableCell>
                                        <TableCell className="text-right font-mono text-sm">
                                            {displayAmount(o.feeFixed)} {sym}
                                        </TableCell>
                                        <TableCell className="text-right text-sm">
                                            {formatExpiresAt(o.expiresAt)}
                                        </TableCell>
                                        <TableCell className="text-right">
                                            <div className="flex flex-wrap justify-end gap-2">
                                                <Button
                                                    type="button"
                                                    variant="outline"
                                                    size="sm"
                                                    onClick={() => editClaim(o)}
                                                >
                                                    Edit
                                                </Button>
                                                <Button
                                                    type="button"
                                                    variant="outline"
                                                    size="sm"
                                                    disabled={removing}
                                                    onClick={() => askRemoveClaim(o)}
                                                >
                                                    Remove
                                                </Button>
                                            </div>
                                        </TableCell>
                                    </TableRow>
                                );
                            })}
                            {cashQuotes.map((q) => {
                                const favorPrec = byId.has(q.assetId)
                                    ? precisionOf(q.assetId)
                                    : undefined;
                                const tokenPrec = tokenPrecisions.precision.get(
                                    q.tokenId,
                                );
                                const tokenLabel = `#${q.tokenId}`;
                                const favorLabel = symbolOf(q.assetId);
                                const from = q.isOut ? favorLabel : tokenLabel;
                                const to = q.isOut ? tokenLabel : favorLabel;
                                const price =
                                    favorPrec === undefined ||
                                    tokenPrec === undefined
                                        ? "…"
                                        : q.isOut
                                          ? `1 ${from} = ${formatFxToRate(q.fxRate, favorPrec, tokenPrec)} ${to}`
                                          : `1 ${from} = ${formatFxToRate(q.fxRate, tokenPrec, favorPrec)} ${to}`;
                                return (
                                    <TableRow
                                        key={`cash-${q.isOut ? 1 : 0}-${q.assetId}-${q.tokenId}`}
                                    >
                                        <TableCell>
                                            {q.isOut
                                                ? "Buy IOU with tokens"
                                                : "Sell IOU for tokens"}
                                        </TableCell>
                                        <TableCell>
                                            {from} → {to}
                                        </TableCell>
                                        <TableCell className="text-right font-mono text-sm">
                                            {price}
                                        </TableCell>
                                        <TableCell className="text-right font-mono text-sm">
                                            {displayAmount(q.remaining)} {from}
                                        </TableCell>
                                        <TableCell className="text-right font-mono text-sm">
                                            {displayAmount(q.feeFixed)} {from}
                                        </TableCell>
                                        <TableCell className="text-right text-sm">
                                            {formatExpiresAt(q.expiresAt)}
                                        </TableCell>
                                        <TableCell className="text-right">
                                            <div className="flex flex-wrap justify-end gap-2">
                                                <Button
                                                    type="button"
                                                    variant="outline"
                                                    size="sm"
                                                    onClick={() => {
                                                        const token = {
                                                            kind: "token" as const,
                                                            tokenId: q.tokenId,
                                                            symbol: tokenLabel,
                                                        };
                                                        const tokenSide = q.isOut
                                                            ? ("buy" as const)
                                                            : ("sell" as const);
                                                        setNetwork(
                                                            q.isOut
                                                                ? {
                                                                      left: iou(
                                                                          q.assetId,
                                                                      ),
                                                                      right: token,
                                                                      tokenSide,
                                                                  }
                                                                : {
                                                                      left: token,
                                                                      right: iou(
                                                                          q.assetId,
                                                                      ),
                                                                      tokenSide,
                                                                  },
                                                        );
                                                    }}
                                                >
                                                    Who can fill
                                                </Button>
                                                <Button
                                                    type="button"
                                                    variant="outline"
                                                    size="sm"
                                                    disabled={removing}
                                                    onClick={() =>
                                                        askRemoveCash(
                                                            `your ${from} → ${to} quote`,
                                                            {
                                                            assetId: q.assetId,
                                                            tokenId: q.tokenId,
                                                            isOut: q.isOut,
                                                        })
                                                    }
                                                >
                                                    Remove
                                                </Button>
                                            </div>
                                        </TableCell>
                                    </TableRow>
                                );
                            })}
                        </TableBody>
                    </Table>
                </div>
            </section>

            <PlaceOrderDialog
                open={orderOpen}
                onOpenChange={setOrderOpen}
                onBuyClaims={() => {
                    setClaimPrefill(null);
                    setClaimOpen(true);
                }}
            />
            <BuyClaimOfferDialog
                open={claimOpen}
                onOpenChange={(open) => {
                    setClaimOpen(open);
                    if (!open) setClaimPrefill(null);
                }}
                assets={assets}
                prefill={claimPrefill}
            />
            <OfferRepayDialog
                open={editingOffer !== null}
                onOpenChange={(open) => {
                    if (!open) setEditingOffer(null);
                }}
                counterparty=""
                fromAsset={editingOffer?.fromAsset ?? 0}
                fromSymbol={editingOffer ? symbolOf(editingOffer.fromAsset) : ""}
                fromPrecision={
                    editingOffer ? precisionOf(editingOffer.fromAsset) : 0
                }
                owedRaw="0"
                assets={assets}
                precisionOf={precisionOf}
                policies={currency}
                editPolicy={editingOffer}
                posterIsCreditor={editingOffer?.posterIsCreditor ?? false}
            />
            {confirmDialog}
            <TradeNetworkDialog
                pair={network}
                onOpenChange={(open) => {
                    if (!open) setNetwork(null);
                }}
            />
        </div>
    );
}
