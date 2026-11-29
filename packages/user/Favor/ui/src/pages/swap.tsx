import { useEffect, useMemo, useRef, useState } from "react";
import { useLocation, useSearchParams } from "react-router-dom";
import { useLocalStorage } from "usehooks-ts";

import { ArrowDownUp, Route } from "lucide-react";

import { AmountRow } from "@/components/amount-row";
import type { TokenOption } from "@/components/currency-picker";
import { DepositOrCreditLineDialog } from "@/components/deposit-or-credit-line-dialog";
import { PageHeader } from "@/components/page-header";
import { PoolsSection } from "@/components/pools-section";
import { QueryError } from "@/components/query-error";
import { SwapReadinessNote } from "@/components/swap-readiness-note";

import { useAssetMap } from "@/hooks/use-assets";
import {
    useCreditLines,
    useObligations,
    useTokenPrecisionMap,
    useTokenRelays,
    useWalletBalance,
} from "@/hooks/use-favor-data";

import {
    usePathCash,
    usePathPay,
    useQuotePath,
    useTokenRelayIn,
    type PathQuote,
} from "@/hooks/use-favor-mutations";
import {
    useTokenSwapQuote,
    type TokenSwapSide,
} from "@/hooks/use-token-swap-quote";
import {
    amountPlaceholder,
    formatRawAmount,
    humanToRaw,
} from "@/lib/amount";
import { assetIdBySymbol } from "@/lib/transfer-url";
import {
    NO_ROUTE_DETAIL,
    NO_ROUTE_MESSAGE,
    NO_ROUTE_TITLE,
} from "@/lib/favor-errors";
import { amountFieldValidator } from "@/lib/form";
import { swapReadiness } from "@/lib/swap-readiness";

import { useCurrentUser } from "@shared/hooks/use-current-user";
import { Button } from "@shared/shadcn/ui/button";
import { Card } from "@shared/shadcn/ui/card";
import { Separator } from "@shared/shadcn/ui/separator";

/** A return through one middleman is 2 hops. Eight is search room under the plugin cap of 12. */
const SWAP_MAX_HOPS = 8;

const NO_ROUTE_TOKEN_DETAIL =
    "Buying tokens needs a route to a pool's owner: someone on the way must have lined you in the IOU you pay with, with forwarding on. A smaller amount may help.";

/** `from` / `to` may be a symbol (`AUD`) or a numeric asset id. */
function assetFromQuery(
    raw: string | null,
    assets: { id: number; symbol: string }[],
): number | undefined {
    if (!raw?.trim()) return undefined;
    const bySymbol = assetIdBySymbol(raw, assets);
    if (bySymbol !== undefined) return bySymbol;
    const id = Number(raw);
    if (!Number.isInteger(id) || id <= 0) return undefined;
    return assets.some((a) => a.id === id) ? id : undefined;
}

/** `from` / `to` may also name a token: `token:3`. */
function tokenFromQuery(raw: string | null): number | undefined {
    const match = raw?.trim().match(/^token:(\d+)$/i);
    if (!match) return undefined;
    const id = Number(match[1]);
    return id > 0 ? id : undefined;
}

/** Each side of the swap is an IOU or a token, never both. */
type Sides = {
    payAsset: number | null;
    payToken: number | null;
    receiveAsset: number | null;
    receiveToken: number | null;
};

export function SwapPage() {
    const { data: user } = useCurrentUser();
    const {
        assets,
        byId,
        symbolOf,
        precisionOf,
        isError: assetsError,
        refetch: refetchAssets,
    } = useAssetMap();

    const { data: lines, isSuccess: linesReady } = useCreditLines();
    const { data: obligations, isSuccess: obligationsReady } = useObligations();
    const { data: pools = [] } = useTokenRelays();
    const [offerLineOpen, setOfferLineOpen] = useState(false);

    const { mutate: quotePath, isPending: quoting } = useQuotePath();
    const pathPay = usePathPay();
    const pathCash = usePathCash();
    const relayIn = useTokenRelayIn();
    const [searchParams, setSearchParams] = useSearchParams();
    const { hash } = useLocation();
    // /relays redirects to /swap#pools; the router does not scroll to a hash.
    useEffect(() => {
        if (hash === "#pools") {
            document.getElementById("pools")?.scrollIntoView();
        }
    }, [hash]);
    const [payAsset, setPayAsset] = useLocalStorage<number | null>(
        "favor.swap.fromAsset",
        null,
    );
    const [receiveAsset, setReceiveAsset] = useLocalStorage<number | null>(
        "favor.swap.toAsset",
        null,
    );
    const [payToken, setPayToken] = useLocalStorage<number | null>(
        "favor.swap.fromToken",
        null,
    );
    const [receiveToken, setReceiveToken] = useLocalStorage<number | null>(
        "favor.swap.toToken",
        null,
    );
    const fromParam = searchParams.get("from");
    const toParam = searchParams.get("to");
    const fromQuery = assetFromQuery(fromParam, assets);
    const toQuery = assetFromQuery(toParam, assets);
    const fromTokenQuery = tokenFromQuery(fromParam);
    const toTokenQuery = tokenFromQuery(toParam);

    useEffect(() => {
        if (fromTokenQuery !== undefined) {
            if (fromTokenQuery !== payToken) setPayToken(fromTokenQuery);
            if (payAsset !== null) setPayAsset(null);
        } else if (fromQuery !== undefined) {
            if (fromQuery !== payAsset) setPayAsset(fromQuery);
            if (payToken !== null) setPayToken(null);
        }
        if (toTokenQuery !== undefined) {
            if (toTokenQuery !== receiveToken) setReceiveToken(toTokenQuery);
            if (receiveAsset !== null) setReceiveAsset(null);
        } else if (toQuery !== undefined) {
            if (toQuery !== receiveAsset) setReceiveAsset(toQuery);
            if (receiveToken !== null) setReceiveToken(null);
        }
    }, [
        fromQuery,
        toQuery,
        fromTokenQuery,
        toTokenQuery,
        payAsset,
        receiveAsset,
        payToken,
        receiveToken,
        setPayAsset,
        setReceiveAsset,
        setPayToken,
        setReceiveToken,
    ]);

    const sideParam = (asset: number | null, token: number | null) =>
        token != null
            ? `token:${token}`
            : asset != null
              ? symbolOf(asset)
              : "";
    const writePair = (next: Sides) => {
        const params = new URLSearchParams(searchParams);
        const from = sideParam(next.payAsset, next.payToken);
        const to = sideParam(next.receiveAsset, next.receiveToken);
        if (from) params.set("from", from);
        else params.delete("from");
        if (to) params.set("to", to);
        else params.delete("to");
        setSearchParams(params, { replace: true });
    };
    const current: Sides = { payAsset, payToken, receiveAsset, receiveToken };
    const apply = (next: Sides) => {
        setPayAsset(next.payAsset);
        setPayToken(next.payToken);
        setReceiveAsset(next.receiveAsset);
        setReceiveToken(next.receiveToken);
        writePair(next);
    };
    // A token swaps for an IOU. Two tokens have no pool, so picking a token on
    // one side drops the token on the other.
    const choosePayAsset = (id: number) =>
        apply({ ...current, payAsset: id, payToken: null });
    const choosePayToken = (id: number) =>
        apply({
            ...current,
            payToken: id,
            payAsset: null,
            receiveToken: null,
        });
    const chooseReceiveAsset = (id: number) =>
        apply({ ...current, receiveAsset: id, receiveToken: null });
    const chooseReceiveToken = (id: number) =>
        apply({
            ...current,
            receiveToken: id,
            receiveAsset: null,
            payToken: null,
        });

    const tokenOptions = useMemo<TokenOption[]>(() => {
        const counts = new Map<number, number>();
        for (const pool of pools) {
            counts.set(pool.tokenId, (counts.get(pool.tokenId) ?? 0) + 1);
        }
        return [...counts.entries()]
            .sort((a, b) => a[0] - b[0])
            .map(([id, n]) => ({
                id,
                label: `Token #${id}`,
                detail: `${n} pool${n === 1 ? "" : "s"}`,
            }));
    }, [pools]);

    const [payAmount, setPayAmount] = useState("");
    const [quote, setQuote] = useState<PathQuote | null>(null);
    const [quoteError, setQuoteError] = useState<string | null>(null);
    const [searching, setSearching] = useState(false);
    const generation = useRef(0);
    // The payment uses the quote from the click. A later edit is a new draft.
    const draft = useRef({
        amount: "",
        payAsset: null as number | null,
        receiveAsset: null as number | null,
        payToken: null as number | null,
        receiveToken: null as number | null,
    });
    draft.current = {
        amount: payAmount,
        payAsset,
        receiveAsset,
        payToken,
        receiveToken,
    };
    const paying =
        pathPay.isPending || pathCash.isPending || relayIn.isPending;

    // IOU for a token ("buy") or a token for an IOU ("sell").
    const side: TokenSwapSide | null =
        payAsset != null && receiveToken != null
            ? "buy"
            : payToken != null && receiveAsset != null
              ? "sell"
              : null;
    const swapAssetId = side === "buy" ? payAsset : receiveAsset;
    const swapTokenId = side === "buy" ? receiveToken : payToken;
    const shownTokenId = receiveToken ?? payToken;
    const { precision: tokenPrecisions } = useTokenPrecisionMap(
        shownTokenId != null ? [shownTokenId] : [],
    );
    const tokenPrecision =
        shownTokenId != null ? tokenPrecisions.get(shownTokenId) : undefined;

    const payPrecision =
        side === "sell" || (payToken != null && receiveToken == null)
            ? tokenPrecision
            : payAsset != null && byId.has(payAsset)
              ? precisionOf(payAsset)
              : undefined;
    const amountError = payAmount.trim()
        ? amountFieldValidator(payPrecision ?? 0, { allowZero: false })({
              value: payAmount,
          })
        : undefined;
    const distinct =
        payAsset != null &&
        receiveAsset != null &&
        payAsset !== receiveAsset;
    const canQuote =
        !!user &&
        distinct &&
        payPrecision !== undefined &&
        !amountError &&
        payAmount.trim() !== "";

    useEffect(() => {
        const id = ++generation.current;
        setQuote(null);
        setQuoteError(null);
        if (!canQuote || !user || payAsset == null || receiveAsset == null) {
            setSearching(false);
            return;
        }
        setSearching(true);
        const timer = window.setTimeout(() => {
            quotePath(
                {
                    fromAccount: user,
                    toAccount: user,
                    amount: payAmount.trim(),
                    fromAsset: payAsset,
                    toAsset: receiveAsset,
                    maxHops: SWAP_MAX_HOPS,
                },
                {
                    onSuccess: (next) => {
                        if (generation.current !== id) return;
                        setQuote(next);
                        setQuoteError(null);
                        setSearching(false);
                    },
                    onError: (error: Error) => {
                        if (generation.current !== id) return;
                        setQuote(null);
                        setQuoteError(error.message);
                        setSearching(false);
                    },
                },
            );
        }, 400);
        return () => window.clearTimeout(timer);
    }, [canQuote, payAmount, payAsset, quotePath, receiveAsset, user]);

    const tokenSwap = useTokenSwapQuote({
        user,
        side,
        assetId: swapAssetId,
        tokenId: swapTokenId,
        amount: amountError ? "" : payAmount,
        assetPrecision: swapAssetId != null ? precisionOf(swapAssetId) : 0,
        tokenPrecision,
        maxHops: SWAP_MAX_HOPS,
    });
    const plan = tokenSwap.plan;

    const tokenLabel = (id: number | null) => (id != null ? `Token #${id}` : "");
    const paySymbol =
        payToken != null
            ? tokenLabel(payToken)
            : payAsset != null
              ? symbolOf(payAsset)
              : "";
    const receiveSymbol =
        receiveToken != null
            ? tokenLabel(receiveToken)
            : receiveAsset != null
              ? symbolOf(receiveAsset)
              : "";
    const receiveShown = plan
        ? plan.side === "buy"
            ? tokenPrecision !== undefined
                ? formatRawAmount(plan.tokensOut, tokenPrecision)
                : ""
            : receiveAsset != null
              ? formatRawAmount(plan.favorOut, precisionOf(receiveAsset))
              : ""
        : quote
          ? formatRawAmount(
                quote.amountOut,
                receiveAsset != null ? precisionOf(receiveAsset) : 0,
            )
          : "";

    // Tokens you sell come from your wallet: the swap credits them to Favor,
    // and the pool takes that credit. The cash vault is not involved.
    const { data: walletBalance, isSuccess: walletReady } = useWalletBalance(
        payToken ?? undefined,
    );
    const { data: receiveBalance, isSuccess: receiveBalanceReady } =
        useWalletBalance(receiveToken ?? undefined);
    const walletShort =
        side === "sell" &&
        walletReady &&
        tokenPrecision !== undefined &&
        !amountError &&
        payAmount.trim() !== "" &&
        humanToRaw(walletBalance ?? "0", tokenPrecision) <
            humanToRaw(payAmount, tokenPrecision);

    const searchingAny = searching || quoting || tokenSwap.searching;
    const shownError = quoteError ?? tokenSwap.error;
    const iouReady = !!quote && canQuote && !searching && !paying;
    const tokenReady =
        !!plan &&
        !!user &&
        !amountError &&
        !tokenSwap.searching &&
        !paying &&
        !walletShort;
    const canSwap = side ? tokenReady : iouReady;
    // Your own side of the credit a swap needs, checked as soon as both IOUs
    // are chosen. Once a route is found there is nothing to warn about.
    const readiness =
        user &&
        distinct &&
        payAsset != null &&
        receiveAsset != null &&
        byId.has(payAsset) &&
        byId.has(receiveAsset) &&
        linesReady &&
        obligationsReady
            ? swapReadiness({
                  lines: lines ?? [],
                  obligations: obligations ?? [],
                  user,
                  fromAsset: payAsset,
                  toAsset: receiveAsset,
                  precisionOf,
              })
            : null;

    let action = "Swap";
    if (!distinct && side === null) action = "Select assets";
    else if (!payAmount.trim() || amountError) action = "Enter an amount";
    else if (searchingAny) action = "Searching…";
    else if (walletShort) action = "Not enough tokens";
    else if (shownError) action = side === "sell" ? "Can't fill" : "No route";

    /** Clear the amount once a swap goes through, unless you have moved on. */
    const clearIfUnchanged = (sent: typeof draft.current) => {
        const now = draft.current;
        if (
            now.amount !== sent.amount ||
            now.payAsset !== sent.payAsset ||
            now.receiveAsset !== sent.receiveAsset ||
            now.payToken !== sent.payToken ||
            now.receiveToken !== sent.receiveToken
        ) {
            return;
        }
        setPayAmount("");
        setQuote(null);
    };

    const swap = () => {
        const sent = { ...draft.current };
        if (side && plan && user) {
            if (plan.side === "buy" && receiveToken != null) {
                pathCash.mutate(
                    {
                        route: plan.route,
                        amount: plan.amountIn,
                        tokenId: receiveToken,
                        recipient: user,
                        minTokens: plan.minTokens,
                        maxOwed: plan.owed,
                    },
                    { onSuccess: () => clearIfUnchanged(sent) },
                );
            } else if (
                plan.side === "sell" &&
                payToken != null &&
                receiveAsset != null
            ) {
                relayIn.mutate(
                    {
                        owner: plan.owner,
                        assetId: receiveAsset,
                        tokenId: payToken,
                        amountTokens: plan.amountTokens,
                        minFavor: plan.minFavor,
                    },
                    { onSuccess: () => clearIfUnchanged(sent) },
                );
            }
            return;
        }
        if (!quote) return;
        pathPay.mutate(
            {
                route: quote.route,
                amount: quote.amountIn,
                minReturn: quote.minReturn,
            },
            { onSuccess: () => clearIfUnchanged(sent) },
        );
    };

    return (
        <div>
            <PageHeader title="Swap" />
            {assetsError ? (
                <div className="mx-auto mb-4 w-full max-w-md">
                    <QueryError
                        what="the list of IOUs"
                        onRetry={() => void refetchAssets()}
                    />
                </div>
            ) : null}
            <Card className="mx-auto w-full max-w-md gap-0 overflow-hidden py-0">
                <div className="flex flex-col gap-4 p-4">
                    <AmountRow
                        label="From"
                        amount={payAmount}
                        onAmount={setPayAmount}
                        disabled={paying}
                        placeholder={
                            payPrecision === undefined
                                ? "0.0"
                                : amountPlaceholder(payPrecision)
                        }
                        assets={assets}
                        assetId={payAsset ?? undefined}
                        onAsset={choosePayAsset}
                        tokenOptions={tokenOptions}
                        tokenId={payToken ?? undefined}
                        onToken={choosePayToken}
                        balance={
                            payToken != null && walletReady
                                ? (walletBalance ?? "0")
                                : undefined
                        }
                        onUseBalance={() => setPayAmount(walletBalance ?? "")}
                    />
                    {amountError ? (
                        <p className="text-destructive -mt-2 text-xs">
                            {amountError}
                        </p>
                    ) : null}
                    <div className="relative flex justify-center">
                        <div className="absolute inset-0 flex items-center">
                            <Separator />
                        </div>
                        <Button
                            type="button"
                            variant="outline"
                            size="icon-sm"
                            className="bg-background relative z-10 rounded-full [&_svg]:size-4"
                            aria-label="Switch assets"
                            disabled={paying}
                            onClick={() => {
                                apply({
                                    payAsset: receiveAsset,
                                    payToken: receiveToken,
                                    receiveAsset: payAsset,
                                    receiveToken: payToken,
                                });
                                // What you would receive is what you now offer.
                                if (receiveShown) {
                                    setPayAmount(
                                        receiveShown.replace(/,/g, ""),
                                    );
                                }
                            }}
                        >
                            <ArrowDownUp />
                        </Button>
                    </div>
                    <AmountRow
                        label="To"
                        amount={receiveShown}
                        readOnly
                        disabled={paying}
                        placeholder={searchingAny ? "Searching…" : "0.0"}
                        assets={assets}
                        assetId={receiveAsset ?? undefined}
                        onAsset={chooseReceiveAsset}
                        tokenOptions={tokenOptions}
                        tokenId={receiveToken ?? undefined}
                        onToken={chooseReceiveToken}
                        balance={
                            receiveToken != null && receiveBalanceReady
                                ? (receiveBalance ?? "0")
                                : undefined
                        }
                    />
                    {payAsset != null && payAsset === receiveAsset ? (
                        <p className="text-destructive text-sm">
                            Pick two different IOUs.
                        </p>
                    ) : null}
                    {readiness && !quote ? (
                        <SwapReadinessNote
                            readiness={readiness}
                            fromSymbol={paySymbol}
                            toSymbol={receiveSymbol}
                            onOfferLine={() => setOfferLineOpen(true)}
                        />
                    ) : null}
                    {walletShort ? (
                        <p
                            className="text-sm text-amber-800 dark:text-amber-300"
                            role="status"
                        >
                            Your wallet has {walletBalance ?? "0"} of{" "}
                            {paySymbol}, which is less than you are selling.
                        </p>
                    ) : null}
                    {plan && user && side ? (
                        <div className="bg-muted/30 space-y-3 rounded-lg border px-3 py-3">
                            <div className="text-muted-foreground flex justify-between gap-3 text-xs">
                                <span>Rate</span>
                                <span className="text-right font-mono">
                                    {payAmount.trim()} {paySymbol} →{" "}
                                    {receiveShown} {receiveSymbol}
                                </span>
                            </div>
                            <div className="text-muted-foreground flex justify-between gap-3 text-xs">
                                <span>Pool</span>
                                <span className="text-right">
                                    {plan.owner}
                                    {plan.side === "buy" && plan.hopCount > 1
                                        ? ` · ${plan.hopCount} hops`
                                        : ""}
                                </span>
                            </div>
                            <div className="text-muted-foreground flex justify-between gap-3 text-xs">
                                <span>At least</span>
                                <span className="text-right font-mono">
                                    {plan.side === "buy"
                                        ? plan.minTokens
                                        : plan.minFavor}{" "}
                                    {receiveSymbol}
                                </span>
                            </div>
                            {plan.side === "buy" &&
                            plan.hopCount <= 1 &&
                            BigInt(plan.owed) > BigInt(plan.amountIn) &&
                            payAsset != null ? (
                                <div className="text-muted-foreground flex justify-between gap-3 text-xs">
                                    <span>You will owe</span>
                                    <span className="text-right font-mono">
                                        {formatRawAmount(
                                            plan.owed,
                                            precisionOf(payAsset),
                                        )}{" "}
                                        {paySymbol}
                                        <span className="block font-sans">
                                            includes the pool owner's
                                            forwarding fee
                                        </span>
                                    </span>
                                </div>
                            ) : null}
                        </div>
                    ) : null}
                    {quote && user && distinct ? (
                        <div className="bg-muted/30 space-y-3 rounded-lg border px-3 py-3">
                            <div className="text-muted-foreground flex justify-between gap-3 text-xs">
                                <span>Rate</span>
                                <span className="text-right font-mono">
                                    {formatRawAmount(
                                        quote.amountIn,
                                        payAsset != null ? precisionOf(payAsset) : 0,
                                    )}{" "}
                                    {paySymbol} →{" "}
                                    {formatRawAmount(
                                        quote.amountOut,
                                        receiveAsset != null
                                            ? precisionOf(receiveAsset)
                                            : 0,
                                    )}{" "}
                                    {receiveSymbol}
                                </span>
                            </div>

                        </div>
                    ) : null}
                    {shownError ? (
                        shownError === NO_ROUTE_MESSAGE ? (
                            <div
                                className="bg-muted/30 flex items-start gap-3 rounded-lg border px-3 py-3"
                                role="status"
                            >
                                <Route
                                    aria-hidden
                                    className="text-muted-foreground mt-0.5 size-4 shrink-0"
                                />
                                <div className="space-y-0.5 text-sm">
                                    <p className="font-medium">
                                        {NO_ROUTE_TITLE}
                                    </p>
                                    <p className="text-muted-foreground">
                                        {side === "buy"
                                            ? NO_ROUTE_TOKEN_DETAIL
                                            : NO_ROUTE_DETAIL}
                                    </p>
                                </div>
                            </div>
                        ) : (
                            <p
                                className="text-destructive text-sm break-words"
                                role="alert"
                            >
                                {shownError}
                            </p>
                        )
                    ) : null}
                </div>
                <div className="border-t px-4 py-3">
                    <Button
                        type="button"
                        size="lg"
                        className="h-10 w-full text-sm font-semibold"
                        disabled={!canSwap}
                        onClick={swap}
                    >
                        {paying ? "Swapping…" : action}
                    </Button>
                </div>
            </Card>
            <DepositOrCreditLineDialog
                open={offerLineOpen}
                onOpenChange={setOfferLineOpen}
                assets={assets}
                precisionOf={precisionOf}
                editing={null}
                assetId={receiveAsset ?? undefined}
                lineOnly
            />
            <Separator className="my-10" />
            <PoolsSection />
        </div>
    );
}
