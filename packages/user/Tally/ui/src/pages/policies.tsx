import type { ClaimOffer, FxOffer } from "@/lib/graphql";

import { Plus, Vault } from "lucide-react";
import { type ReactNode, useMemo, useState } from "react";
import { Link } from "react-router-dom";

import {
    BuyClaimOfferDialog,
    type BuyClaimPrefill,
} from "@/components/buy-claim-offer-dialog";
import { OfferRepayDialog } from "@/components/currency-deal-dialog";
import { formatExpiresAt } from "@/components/expires-at-picker";
import { PageHeader } from "@/components/page-header";
import { PlaceOrderDialog } from "@/components/place-order-dialog";
import { PoolsSection } from "@/components/pools-section";
import { QueryError } from "@/components/query-error";
import {
    TradeNetworkDialog,
    type TradePair,
} from "@/components/trade-network-dialog";

import { useAssetMap } from "@/hooks/use-assets";
import { useConfirm } from "@/hooks/use-confirm";
import { useTallyContacts } from "@/hooks/use-tally-contacts";
import {
    useCashQuotes,
    useClaimOffers,
    useFxOffers,
} from "@/hooks/use-tally-data";
import {
    useRemoveCashQuote,
    useRemoveClaimOffer,
    useRemoveFxOffer,
    useRemoveFxOffers,
} from "@/hooks/use-tally-mutations";
import { useTokenDisplayMap } from "@/hooks/use-token-display";
import { displayAmount, formatFxToRate } from "@/lib/amount";
import { ppmToPercentInput } from "@/lib/form";
import { groupFxOffers } from "@/lib/orders";

import { useCurrentUser } from "@shared/hooks/use-current-user";
import { Button } from "@shared/shadcn/ui/button";

function OfferRow({
    kind,
    pair,
    price,
    remaining,
    expiresAt,
    onNetwork,
    onEdit,
    onRemove,
    removing,
}: {
    kind: string;
    pair: string;
    price: ReactNode;
    remaining: ReactNode;
    expiresAt: number;
    onNetwork?: () => void;
    onEdit?: () => void;
    onRemove: () => void;
    removing: boolean;
}) {
    return (
        <li className="grid gap-3 p-4 text-sm [overflow-wrap:anywhere] lg:grid-cols-[minmax(0,1fr)_auto] lg:items-center">
            <div className="grid min-w-0 gap-3 sm:grid-cols-[1fr_1.5fr_1fr]">
                <h3 className="font-medium">
                    <span className="text-muted-foreground block font-normal">
                        {kind}
                    </span>
                    {pair}
                </h3>
                <div className="tabular-nums">
                    <p className="text-muted-foreground">Price and fees</p>
                    {price}
                </div>
                <div className="tabular-nums">
                    <p className="text-muted-foreground">Remaining</p>
                    {remaining}
                    <p className="text-muted-foreground">
                        Expires: {formatExpiresAt(expiresAt)}
                    </p>
                </div>
            </div>
            <div
                role="group"
                aria-label={`${kind}: ${pair}`}
                className="flex flex-wrap gap-2 [&_button]:min-h-10 sm:[&_button]:min-h-9"
            >
                {onNetwork ? (
                    <Button
                        type="button"
                        variant="outline"
                        size="sm"
                        onClick={onNetwork}
                    >
                        Who can fill
                    </Button>
                ) : null}
                {onEdit ? (
                    <Button
                        type="button"
                        variant="outline"
                        size="sm"
                        onClick={onEdit}
                    >
                        Edit
                    </Button>
                ) : null}
                <Button
                    type="button"
                    variant="outline"
                    size="sm"
                    disabled={removing}
                    onClick={onRemove}
                >
                    Remove
                </Button>
            </div>
        </li>
    );
}

export function PoliciesPage() {
    const { data: user } = useCurrentUser();
    const { assets, byId, symbolOf, precisionOf } = useAssetMap();
    const { label } = useTallyContacts("/trade");
    const { confirm, confirmDialog } = useConfirm();
    const fx = useFxOffers();
    const claims = useClaimOffers();
    const cash = useCashQuotes(user ?? null);
    const removeClaimOffer = useRemoveClaimOffer();
    const [claimOpen, setClaimOpen] = useState(false);
    const [claimPrefill, setClaimPrefill] = useState<BuyClaimPrefill | null>(
        null,
    );
    const removeOffer = useRemoveFxOffer();
    const removeOffers = useRemoveFxOffers();
    const removeCash = useRemoveCashQuote();
    const [orderOpen, setOrderOpen] = useState(false);
    const [network, setNetwork] = useState<TradePair | null>(null);
    const [editingOffer, setEditingOffer] = useState<FxOffer | null>(null);

    const orders = useMemo(() => groupFxOffers(fx.data ?? []), [fx.data]);
    const cashQuotes = cash.data ?? [];
    const claimOffers = claims.data ?? [];
    const tokens = useTokenDisplayMap(cashQuotes.map((q) => q.tokenId));
    const removing =
        removeOffer.isPending ||
        removeOffers.isPending ||
        removeCash.isPending ||
        removeClaimOffer.isPending;

    const editClaim = (o: ClaimOffer) => {
        setClaimPrefill({
            assetId: o.assetId,
            side: o.isSell ? "sell" : "buy",
            ...(o.isGlobal ? {} : { debtor: o.debtor }),
        });
        setClaimOpen(true);
    };
    const removeClaim = (o: ClaimOffer) => {
        removeClaimOffer.mutate({
            debtor: o.isGlobal ? undefined : o.debtor,
            assetId: o.assetId,
            side: o.isSell ? "sell" : "buy",
        });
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

    const iou = (assetId: number) => ({
        kind: "tally" as const,
        assetId,
        symbol: symbolOf(assetId),
    });
    const rate = (from: number, to: number, fxRate: string) =>
        byId.has(from) && byId.has(to)
            ? `1 ${symbolOf(from)} = ${formatFxToRate(fxRate, precisionOf(from), precisionOf(to))} ${symbolOf(to)}`
            : "Rate unavailable";
    const feeNote = (feeFixed: string, symbol: string) => (
        <p className="text-muted-foreground">
            Flat fee: {displayAmount(feeFixed)} {symbol}
        </p>
    );
    const loading = fx.isLoading || claims.isLoading || cash.isLoading;
    const loadError = fx.isError || claims.isError || cash.isError;
    const empty =
        orders.length === 0 &&
        cashQuotes.length === 0 &&
        claimOffers.length === 0;

    return (
        <div className="mx-auto w-full max-w-5xl space-y-8">
            <PageHeader
                title="Provide liquidity"
                description="Let people swap through a pool or trade with you at a fixed price."
                action={
                    <Button
                        asChild
                        variant="outline"
                        className="min-h-11 sm:min-h-9"
                    >
                        <Link to="/tokens">
                            <Vault aria-hidden /> Trading vault
                        </Link>
                    </Button>
                }
            />
            <PoolsSection />
            <section className="space-y-4 border-t pt-6">
                <div className="flex flex-wrap items-center justify-between gap-3">
                    <div className="min-w-0 flex-1 basis-64">
                        <h2 className="text-lg font-semibold tracking-tight">
                            Fixed offers
                        </h2>
                        <p className="text-muted-foreground text-sm">
                            Set a price and a limit. Tokens move in and out of
                            your trading vault as people fill your offers.
                        </p>
                    </div>
                    <Button
                        type="button"
                        className="min-h-11 sm:min-h-9"
                        onClick={() => setOrderOpen(true)}
                    >
                        <Plus aria-hidden /> Post a fixed offer
                    </Button>
                </div>
                {loadError ? (
                    <QueryError
                        what="your offers"
                        onRetry={() => {
                            if (fx.isError) void fx.refetch();
                            if (claims.isError) void claims.refetch();
                            if (cash.isError) void cash.refetch();
                        }}
                    />
                ) : loading ? (
                    <p className="text-muted-foreground text-sm" role="status">
                        Loading offers…
                    </p>
                ) : empty ? (
                    <p className="text-muted-foreground text-sm">
                        You haven’t posted any fixed offers.
                    </p>
                ) : null}
                {!empty ? (
                    <ul className="divide-y rounded-xl border">
                        {orders.map((order) => {
                            if (order.kind === "two-way") {
                                const { a, b, forward, back } = order;
                                const pair = `${symbolOf(a)} ⇄ ${symbolOf(b)}`;
                                return (
                                    <OfferRow
                                        key={order.key}
                                        kind="Two-way rate"
                                        pair={pair}
                                        price={
                                            <>
                                                <p>
                                                    {rate(a, b, forward.fxRate)}
                                                </p>
                                                <p>{rate(b, a, back.fxRate)}</p>
                                                <p className="text-muted-foreground">
                                                    Flat fees:{" "}
                                                    {displayAmount(
                                                        forward.feeFixed,
                                                    )}{" "}
                                                    {symbolOf(a)} /{" "}
                                                    {displayAmount(
                                                        back.feeFixed,
                                                    )}{" "}
                                                    {symbolOf(b)}. Any spread is
                                                    in the rates.
                                                </p>
                                            </>
                                        }
                                        remaining={
                                            <>
                                                <p>
                                                    {displayAmount(
                                                        forward.remaining,
                                                    )}{" "}
                                                    {symbolOf(a)}
                                                </p>
                                                <p>
                                                    {displayAmount(
                                                        back.remaining,
                                                    )}{" "}
                                                    {symbolOf(b)}
                                                </p>
                                            </>
                                        }
                                        expiresAt={forward.expiresAt}
                                        onNetwork={() =>
                                            setNetwork({
                                                left: iou(a),
                                                right: iou(b),
                                                twoWay: true,
                                            })
                                        }
                                        removing={removing}
                                        onRemove={() =>
                                            askRemove(`the ${pair} rate`, () =>
                                                removeOffers.mutate(
                                                    order.rows.map(
                                                        ({
                                                            fromAsset,
                                                            toAsset,
                                                            posterIsCreditor,
                                                        }) => ({
                                                            fromAsset,
                                                            toAsset,
                                                            side: posterIsCreditor
                                                                ? "buy"
                                                                : "sell",
                                                        }),
                                                    ),
                                                ),
                                            )
                                        }
                                    />
                                );
                            }
                            const p = order.row;
                            const { fromAsset, toAsset, posterIsCreditor } = p;
                            const pair = `${symbolOf(fromAsset)} → ${symbolOf(toAsset)}`;
                            return (
                                <OfferRow
                                    key={order.key}
                                    kind={
                                        !posterIsCreditor
                                            ? "Convert debt you owe"
                                            : p.rebookOnly
                                              ? "Convert debt owed to you"
                                              : "Public rate"
                                    }
                                    pair={pair}
                                    price={
                                        <>
                                            <p>
                                                {rate(
                                                    fromAsset,
                                                    toAsset,
                                                    p.fxRate,
                                                )}
                                            </p>
                                            {feeNote(
                                                p.feeFixed,
                                                symbolOf(fromAsset),
                                            )}
                                        </>
                                    }
                                    remaining={`${displayAmount(p.remaining)} ${symbolOf(fromAsset)}`}
                                    expiresAt={p.expiresAt}
                                    onNetwork={() =>
                                        setNetwork({
                                            left: iou(fromAsset),
                                            right: iou(toAsset),
                                            settle: {
                                                fromAssetId: fromAsset,
                                                posterIsCreditor,
                                                rebookOnly: p.rebookOnly,
                                            },
                                        })
                                    }
                                    onEdit={() => setEditingOffer(p)}
                                    removing={removing}
                                    onRemove={() =>
                                        askRemove(`the ${pair} offer`, () =>
                                            removeOffer.mutate({
                                                fromAsset,
                                                toAsset,
                                                side: posterIsCreditor
                                                    ? "buy"
                                                    : "sell",
                                            }),
                                        )
                                    }
                                />
                            );
                        })}
                        {claimOffers.map((o) => {
                            const sym = symbolOf(o.assetId);
                            const pct = ppmToPercentInput(Math.abs(o.feePpm));
                            const adjustment =
                                o.feePpm < 0
                                    ? o.isSell
                                        ? "discount"
                                        : "premium"
                                    : "fee";
                            return (
                                <OfferRow
                                    key={`claim-${o.isSell ? 2 : 1}-${o.isGlobal ? "*" : o.debtor}-${o.assetId}`}
                                    kind={
                                        o.isSell ? "Sell claims" : "Buy claims"
                                    }
                                    pair={
                                        o.isGlobal
                                            ? `${sym} on anyone`
                                            : `${sym} on ${label(o.debtor)}`
                                    }
                                    price={
                                        <>
                                            <p>
                                                {pct}% {adjustment}
                                            </p>
                                            {feeNote(o.feeFixed, sym)}
                                        </>
                                    }
                                    remaining={`${displayAmount(o.remaining)} ${sym}`}
                                    expiresAt={o.expiresAt}
                                    onEdit={() => editClaim(o)}
                                    removing={removing}
                                    onRemove={() =>
                                        askRemove(
                                            `your offer to ${o.isSell ? "sell" : "buy"} ${sym} claims`,
                                            () => removeClaim(o),
                                        )
                                    }
                                />
                            );
                        })}
                        {cashQuotes.map((q) => {
                            const { assetId, tokenId, isOut } = q;
                            const tallyPrec = byId.get(assetId)?.precision;
                            const tokenPrec = tokens.precisionOf(tokenId);
                            const token = {
                                kind: "token" as const,
                                tokenId,
                                symbol: tokens.labelOf(tokenId),
                            };
                            const from = isOut
                                ? symbolOf(assetId)
                                : token.symbol;
                            const to = isOut ? token.symbol : symbolOf(assetId);
                            const price =
                                tallyPrec === undefined ||
                                tokenPrec === undefined
                                    ? "Rate unavailable"
                                    : isOut
                                      ? `1 ${from} = ${formatFxToRate(q.fxRate, tallyPrec, tokenPrec)} ${to}`
                                      : `1 ${from} = ${formatFxToRate(q.fxRate, tokenPrec, tallyPrec)} ${to}`;
                            return (
                                <OfferRow
                                    key={`cash-${isOut ? 1 : 0}-${assetId}-${tokenId}`}
                                    kind={
                                        isOut
                                            ? "Buy IOUs with tokens"
                                            : "Sell IOUs for tokens"
                                    }
                                    pair={`${from} → ${to}`}
                                    price={
                                        <>
                                            <p>{price}</p>
                                            {feeNote(q.feeFixed, from)}
                                        </>
                                    }
                                    remaining={`${displayAmount(q.remaining)} ${from}`}
                                    expiresAt={q.expiresAt}
                                    onNetwork={() =>
                                        setNetwork(
                                            isOut
                                                ? {
                                                      left: iou(assetId),
                                                      right: token,
                                                      tokenSide: "buy",
                                                  }
                                                : {
                                                      left: token,
                                                      right: iou(assetId),
                                                      tokenSide: "sell",
                                                  },
                                        )
                                    }
                                    removing={removing}
                                    onRemove={() =>
                                        askRemove(
                                            `your ${from} → ${to} offer`,
                                            () =>
                                                removeCash.mutate({
                                                    assetId,
                                                    tokenId,
                                                    direction: isOut
                                                        ? "out"
                                                        : "in",
                                                }),
                                        )
                                    }
                                />
                            );
                        })}
                    </ul>
                ) : null}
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
                fromSymbol={
                    editingOffer ? symbolOf(editingOffer.fromAsset) : ""
                }
                fromPrecision={
                    editingOffer ? precisionOf(editingOffer.fromAsset) : 0
                }
                owedRaw="0"
                assets={assets}
                precisionOf={precisionOf}
                policies={fx.data ?? []}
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
