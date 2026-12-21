import type { TokenOption } from "@/components/currency-picker";
import type { Asset } from "@/lib/graphql";

import { ArrowDownUp } from "lucide-react";
import { useEffect, useMemo, useRef, useState } from "react";
import { useSearchParams } from "react-router-dom";
import { useLocalStorage } from "usehooks-ts";

import { AmountRow } from "@/components/amount-row";
import { EntryDialog } from "@/components/entry-dialog";
import { PageHeader } from "@/components/page-header";
import { QueryError } from "@/components/query-error";
import { SwapReadinessNote } from "@/components/swap-readiness-note";

import { useAssetMap } from "@/hooks/use-assets";
import {
    useCreditLines,
    useObligations,
    usePendingTokenBalance,
    useTokenSwapPairs,
    useWalletBalance,
} from "@/hooks/use-tally-data";
import {
    useDebitTokens,
    useIouSwap,
    usePathCash,
    useQuoteSwap,
    useTokenSale,
} from "@/hooks/use-tally-mutations";
import { useTokenDisplay } from "@/hooks/use-token-display";
import {
    NO_REACHABLE_POOL,
    SLIPPAGE_PERCENT,
    type TokenSwapPlan,
    type TokenSwapSide,
    useTokenSwapQuote,
} from "@/hooks/use-token-swap-quote";
import {
    amountPlaceholder,
    displayAmount,
    formatRawAmount,
    humanToRaw,
    rawToFixed,
} from "@/lib/amount";
import { amountFieldValidator } from "@/lib/form";
import { swapReadiness } from "@/lib/swap-readiness";
import { NO_ROUTE_MESSAGE, NO_ROUTE_TITLE } from "@/lib/tally-errors";
import { tokenLabel, tokenPrecisionMessage } from "@/lib/token";
import { assetIdBySymbol } from "@/lib/transfer-url";

import { useCurrentUser } from "@shared/hooks/use-current-user";
import { Button } from "@shared/shadcn/ui/button";
import { Card } from "@shared/shadcn/ui/card";
import { Separator } from "@shared/shadcn/ui/separator";

/** A return through one middleman is 2 hops. Eight is search room under the plugin cap of 12. */
const SWAP_MAX_HOPS = 8;

/** `from` / `to` may be a symbol (`AUD`) or a numeric asset id. */
function assetFromQuery(
    raw: string | null,
    assets: Asset[],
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
    return id > 0 && id <= 0xffffffff ? id : undefined;
}

/** Each side of the swap is an IOU or a token, never both. */
type Sides = {
    payAsset: number | null;
    payToken: number | null;
    receiveAsset: number | null;
    receiveToken: number | null;
};

function useSwapPair(assets: Asset[], symbolOf: (id: number) => string) {
    const [searchParams, setSearchParams] = useSearchParams();
    const [payAsset, setPayAsset] = useLocalStorage<number | null>(
        "tally.swap.fromAsset",
        null,
    );
    const [receiveAsset, setReceiveAsset] = useLocalStorage<number | null>(
        "tally.swap.toAsset",
        null,
    );
    const [payToken, setPayToken] = useLocalStorage<number | null>(
        "tally.swap.fromToken",
        null,
    );
    const [receiveToken, setReceiveToken] = useLocalStorage<number | null>(
        "tally.swap.toToken",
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
        token != null ? `token:${token}` : asset != null ? symbolOf(asset) : "";
    const apply = (next: Sides) => {
        setPayAsset(next.payAsset);
        setPayToken(next.payToken);
        setReceiveAsset(next.receiveAsset);
        setReceiveToken(next.receiveToken);
        const params = new URLSearchParams(searchParams);
        const from = sideParam(next.payAsset, next.payToken);
        const to = sideParam(next.receiveAsset, next.receiveToken);
        if (from) params.set("from", from);
        else params.delete("from");
        if (to) params.set("to", to);
        else params.delete("to");
        setSearchParams(params, { replace: true });
    };
    return {
        current: { payAsset, payToken, receiveAsset, receiveToken },
        apply,
    };
}

type Quote =
    | NonNullable<ReturnType<typeof useQuoteSwap>["data"]>
    | TokenSwapPlan;

function outputRaw(quote: Quote): string {
    if (!("side" in quote)) return quote.amountOut;
    return quote.side === "buy" ? quote.tokensOut : quote.tallyOut;
}

/** Price one whole input unit without rounding either ledger amount to a JS number. */
function rateText(
    cost: bigint,
    payPrecision: number,
    received: string,
    receivePrecision: number,
): string {
    const numerator = BigInt(received) * 10n ** BigInt(payPrecision + 8);
    const denominator = cost * 10n ** BigInt(receivePrecision);
    if (numerator < denominator) return "< 0.00000001";
    const rounded = (numerator + denominator / 2n) / denominator;
    const sign = numerator % denominator === 0n ? "=" : "≈";
    return `${sign} ${formatRawAmount(rounded.toString(), 8)}`;
}

function QuoteLine({ label, value }: { label: string; value: string }) {
    return (
        <div className="flex flex-wrap items-baseline justify-between gap-x-2 gap-y-0.5">
            <dt className="text-muted-foreground">{label}</dt>
            <dd className="ml-auto min-w-0 text-right font-medium tabular-nums [overflow-wrap:anywhere]">
                {value}
            </dd>
        </div>
    );
}

function QuoteSummary({
    quote,
    paySymbol,
    receiveSymbol,
    payPrecision,
    receivePrecision,
}: {
    quote: Quote;
    paySymbol: string;
    receiveSymbol: string;
    payPrecision: number;
    receivePrecision: number;
}) {
    const tokenSwap = "side" in quote;
    const buy = tokenSwap && quote.side === "buy";
    const sell = tokenSwap && quote.side === "sell";
    const split = "legs" in quote && quote.legs.length > 1;
    const cost = !tokenSwap
        ? BigInt(quote.amountIn)
        : quote.side === "buy"
          ? BigInt(quote.owed)
          : humanToRaw(quote.amountTokens, payPrecision);
    const rate = rateText(
        cost,
        payPrecision,
        outputRaw(quote),
        receivePrecision,
    );
    const minimum = tokenSwap
        ? displayAmount(quote.side === "buy" ? quote.minTokens : quote.minTally)
        : formatRawAmount(quote.minReturn, receivePrecision);
    // Pool fees are already reflected in the output. Only a direct token
    // purchase itemizes forwarding on top of the input.
    const forwardingFee =
        buy && quote.hopCount === 1 ? cost - BigInt(quote.amountIn) : null;

    return (
        <div className="space-y-3 text-sm">
            <dl
                className="bg-muted/40 space-y-2 rounded-lg p-3"
                aria-live="polite"
                aria-atomic="true"
            >
                <QuoteLine
                    label="Rate"
                    value={`1 ${paySymbol} ${rate} ${receiveSymbol}`}
                />
                <QuoteLine
                    label={
                        forwardingFee === null
                            ? "Pool and forwarding fees"
                            : "Pool fee"
                    }
                    value="Included in return"
                />
                {forwardingFee !== null ? (
                    <>
                        <QuoteLine
                            label="Forwarding fee"
                            value={`${formatRawAmount(forwardingFee.toString(), payPrecision)} ${paySymbol}`}
                        />
                        <QuoteLine
                            label="Maximum cost"
                            value={`${formatRawAmount(cost.toString(), payPrecision)} ${paySymbol}`}
                        />
                    </>
                ) : null}
                <QuoteLine
                    label="Minimum return"
                    value={`${minimum} ${receiveSymbol}`}
                />
            </dl>
            <p className="text-muted-foreground">
                {sell
                    ? "Tokens come from your wallet."
                    : `Paying in ${paySymbol} can reduce what you’re owed or increase what you owe.`}{" "}
                {buy
                    ? "If your tokens are pending, claim them here to use them in your wallet."
                    : `Incoming ${receiveSymbol} pays down matching debt first. The rest is owed to you.`}
            </p>
            <details className="text-muted-foreground">
                <summary className="text-foreground cursor-pointer py-2 font-medium">
                    Swap details
                </summary>
                <div className="space-y-2">
                    <p>
                        {split
                            ? `Tally split this quote across ${quote.legs.length} ${tokenSwap ? "pools" : "routes"}. The minimum is for the combined return.`
                            : tokenSwap &&
                                (buy ? quote.hopCount === 1 : !quote.route)
                              ? "This is a direct swap."
                              : "Tally selected a single route automatically."}
                    </p>
                    <p>
                        Each pool takes its fee from what goes in.{" "}
                        {forwardingFee !== null
                            ? "Any forwarding fee is added to your IOU payment. The rate and maximum cost include it."
                            : buy
                              ? "The route includes any forwarding fees. Token delivery adds no extra forwarding fee."
                              : sell
                                ? "Any forwarding fees come out of the IOU payout."
                                : "Forwarding fees apply to the outgoing IOU."}
                    </p>
                    {tokenSwap ? (
                        <p>
                            The minimum is the quote less{" "}
                            {SLIPPAGE_PERCENT.toString()}%, rounded down to the
                            smallest unit.
                        </p>
                    ) : null}
                    {!buy ? (
                        <p>
                            {sell && !split && !quote.route
                                ? "You’re accepting an IOU even if you haven’t offered a credit line."
                                : `After matching debt is paid down, any remaining ${receiveSymbol} uses credit you’ve offered, including any one-time budget.`}
                        </p>
                    ) : null}
                </div>
            </details>
        </div>
    );
}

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
    const pairs = useTokenSwapPairs();
    const [offerLineOpen, setOfferLineOpen] = useState(false);
    const quoteSwap = useQuoteSwap();
    const { mutate: requestQuote, reset: resetQuote } = quoteSwap;
    const iouSwap = useIouSwap();
    const pathCash = usePathCash();
    const tokenSale = useTokenSale();
    const debitTokens = useDebitTokens();
    const paying =
        iouSwap.isPending || pathCash.isPending || tokenSale.isPending;
    const { current, apply } = useSwapPair(assets, symbolOf);
    const { payAsset, receiveAsset, payToken, receiveToken } = current;
    const [payAmount, setPayAmount] = useState("");
    const draft = useRef({ user, amount: payAmount, ...current });
    draft.current = { user, amount: payAmount, ...current };

    // A route may convert via another IOU. The pair list is not a list of
    // allowed routes, and it tells us nothing about the user's available credit.
    const tokenOptions = useMemo<TokenOption[]>(() => {
        const ids = [...new Set(pairs.data?.map((pair) => pair.tokenId))];
        return ids
            .sort((a, b) => a - b)
            .map((id) => ({ id, label: tokenLabel(id), detail: "" }));
    }, [pairs.data]);
    const tokenDisabledReason = (otherToken: number | null) => {
        if (otherToken != null) {
            return `Choose an IOU to swap with ${tokenLabel(otherToken)}. You can’t swap one token for another.`;
        }
        if (pairs.isLoading) return "Loading token pairs…";
        if (pairs.isError && !tokenOptions.length)
            return "Token pairs couldn’t be loaded. You can still select an IOU.";
        if (pairs.isSuccess && tokenOptions.length === 0)
            return "No token pairs are listed.";
    };
    const twoTokens = payToken != null && receiveToken != null;
    const tokenId = twoTokens
        ? undefined
        : (payToken ?? receiveToken ?? undefined);
    const { precision: tokenPrecision, failed: tokenFailed } =
        useTokenDisplay(tokenId);
    const payIou = payAsset == null ? undefined : byId.get(payAsset);
    const receiveIou =
        receiveAsset == null ? undefined : byId.get(receiveAsset);
    const payPrecision = payToken != null ? tokenPrecision : payIou?.precision;
    const receivePrecision =
        receiveToken != null ? tokenPrecision : receiveIou?.precision;
    const paySymbol =
        payToken != null ? tokenLabel(payToken) : (payIou?.symbol ?? "");
    const receiveSymbol =
        receiveToken != null
            ? tokenLabel(receiveToken)
            : (receiveIou?.symbol ?? "");
    const amountError =
        payAmount.trim() && payPrecision !== undefined
            ? amountFieldValidator(payPrecision, { allowZero: false })({
                  value: payAmount,
              })
            : undefined;
    const distinct = payIou && receiveIou && payIou.id !== receiveIou.id;
    const side: TokenSwapSide | null =
        payIou && receiveToken != null
            ? "buy"
            : payToken != null && receiveIou
              ? "sell"
              : null;
    const swapIou = side === "buy" ? payIou : receiveIou;

    // Match the request by identity so even an edit back to the same amount,
    // or a change of signed-in user, hides the previous quote immediately.
    const quoteRequest = useMemo(
        () =>
            user && distinct && !side && !amountError && payAmount.trim()
                ? {
                      amount: payAmount.trim(),
                      precision: payIou.precision,
                      fromAsset: payIou.id,
                      toAsset: receiveIou.id,
                      maxHops: SWAP_MAX_HOPS,
                  }
                : null,
        [user, distinct, side, amountError, payAmount, payIou, receiveIou],
    );
    const currentRequest = quoteSwap.variables === quoteRequest;
    const quote = currentRequest ? quoteSwap.data : undefined;
    const quoteError = currentRequest ? quoteSwap.error : null;
    const searching =
        !!quoteRequest && (!currentRequest || quoteSwap.isPending);

    useEffect(() => {
        if (!quoteRequest || currentRequest) return;
        const timer = window.setTimeout(() => requestQuote(quoteRequest), 400);
        return () => window.clearTimeout(timer);
    }, [quoteRequest, currentRequest, requestQuote]);

    useEffect(() => {
        if (!quote) return;
        const timer = window.setTimeout(
            resetQuote,
            quote.expiresAt * 1000 - Date.now(),
        );
        return () => window.clearTimeout(timer);
    }, [quote, resetQuote]);

    const tokenSwap = useTokenSwapQuote({
        user,
        side,
        assetId: swapIou?.id ?? null,
        tokenId: tokenId ?? null,
        amount: amountError ? "" : payAmount,
        assetPrecision: swapIou?.precision ?? 0,
        tokenPrecision,
        maxHops: SWAP_MAX_HOPS,
    });
    const plan = tokenSwap.plan;
    const priced = plan ?? quote;
    const receiveShown =
        priced && receivePrecision !== undefined
            ? formatRawAmount(outputRaw(priced), receivePrecision)
            : "";
    const forwardingOnTop =
        plan?.side === "buy" && BigInt(plan.owed) > BigInt(plan.amountIn);

    const wallet = useWalletBalance(tokenId);
    const pending = usePendingTokenBalance(tokenId);
    const walletBalance = wallet.isSuccess ? wallet.data : undefined;
    const pendingBalance = pending.isSuccess ? pending.data : undefined;
    const tokenBalances = {
        balance: walletBalance,
        pendingBalance,
        onDebitPending:
            tokenId !== undefined && pendingBalance
                ? () => debitTokens.mutate({ tokenId, amount: pendingBalance })
                : undefined,
        debitingPending: debitTokens.isPending,
    };
    const walletShort =
        side === "sell" &&
        walletBalance !== undefined &&
        tokenPrecision !== undefined &&
        !amountError &&
        humanToRaw(walletBalance, tokenPrecision) <
            humanToRaw(payAmount, tokenPrecision);
    const searchingAny = side ? tokenSwap.searching : searching;
    const shownError = side ? tokenSwap.error : quoteError?.message;
    const noDirectPair =
        side &&
        pairs.isSuccess &&
        !pairs.data.some(
            (p) => p.assetId === swapIou?.id && p.tokenId === tokenId,
        );
    const retryQuote = !!shownError && !paying && !searchingAny;
    const canSwap =
        !paying &&
        !searchingAny &&
        !!user &&
        !amountError &&
        (side
            ? !!plan && (side !== "sell" || (wallet.isSuccess && !walletShort))
            : !!quote && quote.expiresAt * 1000 > Date.now());
    const readiness =
        user && distinct && !quote && linesReady && obligationsReady
            ? swapReadiness({
                  lines,
                  obligations,
                  user,
                  fromAsset: payIou.id,
                  toAsset: receiveIou.id,
                  precisionOf,
              })
            : null;

    let action = "Swap";
    if (!distinct && !side) action = "Select assets";
    else if (side && tokenPrecision === undefined)
        action = tokenFailed ? "Token unavailable" : "Loading token…";
    else if (!payAmount.trim() || amountError) action = "Enter an amount";
    else if (searchingAny) action = "Getting quote…";
    else if (retryQuote) action = "Retry quote";
    else if (walletShort) action = "Not enough tokens";
    else if (side === "sell" && !wallet.isSuccess)
        action = wallet.isError ? "Balance unavailable" : "Checking balance…";

    const swap = () => {
        if (!canSwap) return;
        const sent = draft.current;
        const clearIfUnchanged = () => {
            const now = draft.current;
            if (
                now.user === sent.user &&
                now.amount === sent.amount &&
                now.payAsset === sent.payAsset &&
                now.receiveAsset === sent.receiveAsset &&
                now.payToken === sent.payToken &&
                now.receiveToken === sent.receiveToken
            ) {
                setPayAmount("");
            }
        };
        if (plan?.side === "buy" && receiveToken != null && user) {
            pathCash.mutate(
                {
                    route: plan.route,
                    amount: plan.amountIn,
                    tokenId: receiveToken,
                    recipient: user,
                    minTokens: plan.minTokens,
                    maxOwed: plan.owed,
                },
                { onSuccess: clearIfUnchanged, onError: tokenSwap.refresh },
            );
        } else if (plan?.side === "sell") {
            tokenSale.mutate(plan, {
                onSuccess: clearIfUnchanged,
                onError: tokenSwap.refresh,
            });
        } else if (quote) {
            iouSwap.mutate(quote, {
                onSuccess: clearIfUnchanged,
                onError: resetQuote,
            });
        }
    };

    return (
        <div className="mx-auto w-full max-w-md">
            <PageHeader
                title="Swap"
                description="Exchange two IOUs, or swap an IOU for tokens."
            />
            {assetsError || pairs.isError ? (
                <div className="mb-4">
                    <QueryError
                        what={
                            assetsError
                                ? "the list of IOUs"
                                : "available token pairs"
                        }
                        onRetry={() => {
                            if (assetsError) void refetchAssets();
                            if (pairs.isError) void pairs.refetch();
                        }}
                    />
                </div>
            ) : null}
            <Card className="gap-0 py-0">
                <div className="flex min-w-0 flex-col gap-3 p-4">
                    <AmountRow
                        label={
                            forwardingOnTop
                                ? "You pay (before forwarding fee)"
                                : "You pay"
                        }
                        amount={payAmount}
                        onAmount={setPayAmount}
                        disabled={paying}
                        error={amountError}
                        placeholder={
                            payPrecision === undefined
                                ? "0.0"
                                : amountPlaceholder(payPrecision)
                        }
                        assets={assets}
                        assetId={payAsset ?? undefined}
                        onAsset={(id) =>
                            apply({ ...current, payAsset: id, payToken: null })
                        }
                        tokenOptions={tokenOptions}
                        tokenDisabledReason={tokenDisabledReason(receiveToken)}
                        tokenId={payToken ?? undefined}
                        onToken={(id) =>
                            apply({ ...current, payToken: id, payAsset: null })
                        }
                        {...(payToken != null ? tokenBalances : {})}
                        onUseBalance={
                            walletBalance !== undefined
                                ? () => setPayAmount(walletBalance)
                                : undefined
                        }
                    />
                    <div className="flex items-center gap-3">
                        <Separator className="flex-1" />
                        <Button
                            type="button"
                            variant="outline"
                            size="icon"
                            className="size-11 rounded-full"
                            aria-label="Switch assets"
                            disabled={paying}
                            onClick={() => {
                                apply({
                                    payAsset: receiveAsset,
                                    payToken: receiveToken,
                                    receiveAsset: payAsset,
                                    receiveToken: payToken,
                                });
                                if (priced && receivePrecision !== undefined) {
                                    setPayAmount(
                                        rawToFixed(
                                            BigInt(outputRaw(priced)),
                                            receivePrecision,
                                        ),
                                    );
                                }
                            }}
                        >
                            <ArrowDownUp aria-hidden />
                        </Button>
                        <Separator className="flex-1" />
                    </div>
                    <AmountRow
                        label="You receive"
                        amount={receiveShown}
                        readOnly
                        disabled={paying}
                        placeholder={searchingAny ? "Quoting…" : "—"}
                        assets={assets}
                        assetId={receiveAsset ?? undefined}
                        onAsset={(id) =>
                            apply({
                                ...current,
                                receiveAsset: id,
                                receiveToken: null,
                            })
                        }
                        tokenOptions={tokenOptions}
                        tokenDisabledReason={tokenDisabledReason(payToken)}
                        tokenId={receiveToken ?? undefined}
                        onToken={(id) =>
                            apply({
                                ...current,
                                receiveToken: id,
                                receiveAsset: null,
                            })
                        }
                        {...(receiveToken != null ? tokenBalances : {})}
                    />
                    {twoTokens ||
                    (payAsset != null && payAsset === receiveAsset) ? (
                        <p className="text-destructive text-sm" role="status">
                            {twoTokens
                                ? "Tokens can only swap with an IOU. Choose an IOU on one side."
                                : "Pick two different IOUs."}
                        </p>
                    ) : null}
                    {tokenId !== undefined && tokenFailed ? (
                        <p className="text-destructive text-sm" role="alert">
                            {tokenPrecisionMessage(tokenId, true)}
                        </p>
                    ) : wallet.isError || pending.isError ? (
                        <QueryError
                            what="your token balances"
                            onRetry={() => {
                                if (wallet.isError) void wallet.refetch();
                                if (pending.isError) void pending.refetch();
                            }}
                        />
                    ) : null}
                    {readiness ? (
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
                            You don’t have enough {paySymbol} in your wallet.
                            {pendingBalance && /[1-9]/.test(pendingBalance)
                                ? " Claim pending tokens before using them."
                                : null}
                        </p>
                    ) : null}
                    {priced &&
                    payPrecision !== undefined &&
                    receivePrecision !== undefined ? (
                        <QuoteSummary
                            quote={priced}
                            paySymbol={paySymbol}
                            receiveSymbol={receiveSymbol}
                            payPrecision={payPrecision}
                            receivePrecision={receivePrecision}
                        />
                    ) : null}
                    {shownError === NO_REACHABLE_POOL ||
                    shownError === NO_ROUTE_MESSAGE ? (
                        <div
                            className="bg-muted/40 space-y-1 rounded-lg p-3 text-sm"
                            role="status"
                        >
                            <p className="font-medium">
                                {side ? NO_REACHABLE_POOL : NO_ROUTE_TITLE}
                            </p>
                            <p className="text-muted-foreground">
                                {noDirectPair ? (
                                    <>
                                        No direct {paySymbol} / {receiveSymbol}{" "}
                                        pair is listed. Tally also checks routes
                                        through other IOUs.{" "}
                                    </>
                                ) : null}
                                {side === "buy"
                                    ? `Check your available ${paySymbol} credit or try a smaller amount.`
                                    : side === "sell"
                                      ? "Try a smaller amount or choose a different IOU to receive."
                                      : "Check your credit in both IOUs or try a smaller amount."}
                            </p>
                        </div>
                    ) : shownError ? (
                        <p
                            className="text-destructive break-words text-sm"
                            role="alert"
                        >
                            {shownError}
                        </p>
                    ) : null}
                </div>
                <div className="border-t px-4 py-3">
                    <Button
                        type="button"
                        size="lg"
                        className="h-11 w-full text-sm font-semibold"
                        disabled={!canSwap && !retryQuote}
                        onClick={
                            retryQuote
                                ? side
                                    ? tokenSwap.refresh
                                    : resetQuote
                                : swap
                        }
                    >
                        {paying ? "Swapping…" : action}
                    </Button>
                </div>
            </Card>
            <EntryDialog
                mode="credit"
                open={offerLineOpen}
                onOpenChange={setOfferLineOpen}
                assets={assets}
                precisionOf={precisionOf}
                editing={null}
                assetId={receiveAsset ?? undefined}
            />
        </div>
    );
}
