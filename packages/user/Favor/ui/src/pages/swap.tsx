import { useEffect, useRef, useState } from "react";
import { useLocation, useSearchParams } from "react-router-dom";
import { useLocalStorage } from "usehooks-ts";

import { ArrowDownUp, Route } from "lucide-react";

import { AmountRow } from "@/components/amount-row";
import { PageHeader } from "@/components/page-header";
import { PoolsSection } from "@/components/pools-section";

import { useAssetMap } from "@/hooks/use-assets";

import {
    usePathPay,
    useQuotePath,
    type PathQuote,
} from "@/hooks/use-favor-mutations";
import { amountPlaceholder, formatRawAmount } from "@/lib/amount";
import { assetIdBySymbol } from "@/lib/transfer-url";
import {
    NO_ROUTE_DETAIL,
    NO_ROUTE_MESSAGE,
    NO_ROUTE_TITLE,
} from "@/lib/favor-errors";
import { amountFieldValidator } from "@/lib/form";

import { useCurrentUser } from "@shared/hooks/use-current-user";
import { Button } from "@shared/shadcn/ui/button";
import { Card } from "@shared/shadcn/ui/card";
import { Separator } from "@shared/shadcn/ui/separator";

/** A return through one middleman is 2 hops. Eight is search room under the plugin cap of 12. */
const SWAP_MAX_HOPS = 8;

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

export function SwapPage() {
    const { data: user } = useCurrentUser();
    const { assets, byId, symbolOf, precisionOf } = useAssetMap();

    const { mutate: quotePath, isPending: quoting } = useQuotePath();
    const pathPay = usePathPay();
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
    const fromParam = searchParams.get("from");
    const toParam = searchParams.get("to");
    const fromQuery = assetFromQuery(fromParam, assets);
    const toQuery = assetFromQuery(toParam, assets);

    useEffect(() => {
        if (fromQuery !== undefined && fromQuery !== payAsset) {
            setPayAsset(fromQuery);
        }
        if (toQuery !== undefined && toQuery !== receiveAsset) {
            setReceiveAsset(toQuery);
        }
    }, [fromQuery, toQuery, payAsset, receiveAsset, setPayAsset, setReceiveAsset]);

    const writePair = (from: number | null, to: number | null) => {
        const next = new URLSearchParams(searchParams);
        const fromSymbol = from != null ? symbolOf(from) : "";
        const toSymbol = to != null ? symbolOf(to) : "";
        if (fromSymbol) next.set("from", fromSymbol);
        else next.delete("from");
        if (toSymbol) next.set("to", toSymbol);
        else next.delete("to");
        setSearchParams(next, { replace: true });
    };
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
    });
    draft.current = {
        amount: payAmount,
        payAsset,
        receiveAsset,
    };
    const paying = pathPay.isPending;

    const payPrecision =
        payAsset != null && byId.has(payAsset)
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

    const paySymbol = payAsset != null ? symbolOf(payAsset) : "";
    const receiveSymbol = receiveAsset != null ? symbolOf(receiveAsset) : "";
    const receiveShown = quote
        ? formatRawAmount(
              quote.amountOut,
              receiveAsset != null ? precisionOf(receiveAsset) : 0,
          )
        : "";
    const canSwap = !!quote && canQuote && !searching && !paying;

    let action = "Swap";
    if (!distinct) action = "Select assets";
    else if (!payAmount.trim() || amountError) action = "Enter an amount";
    else if (searching || quoting) action = "Searching…";
    else if (quoteError) action = "No route";

    return (
        <div>
            <PageHeader
                title="Swap"
                description="Pay in one currency, get another back. Someone else sets the rate. Post a pool below to set one."
            />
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
                        onAsset={(id) => {
                            setPayAsset(id);
                            writePair(id, receiveAsset);
                        }}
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
                                setPayAsset(receiveAsset);
                                setReceiveAsset(payAsset);
                                writePair(receiveAsset, payAsset);
                                if (quote) {
                                    setPayAmount(
                                        formatRawAmount(
                                            quote.amountOut,
                                            payAsset != null
                                                ? precisionOf(payAsset)
                                                : 0,
                                        ),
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
                        placeholder={searching ? "Searching…" : "0.0"}
                        assets={assets}
                        assetId={receiveAsset ?? undefined}
                        onAsset={(id) => {
                            setReceiveAsset(id);
                            writePair(payAsset, id);
                        }}
                    />
                    {payAsset != null && payAsset === receiveAsset ? (
                        <p className="text-destructive text-sm">
                            Pick two different IOUs.
                        </p>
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
                    {quoteError ? (
                        quoteError === NO_ROUTE_MESSAGE ? (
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
                                        {NO_ROUTE_DETAIL}
                                    </p>
                                </div>
                            </div>
                        ) : (
                            <p
                                className="text-destructive text-sm break-words"
                                role="alert"
                            >
                                {quoteError}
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
                        onClick={() => {
                            if (!quote) return;
                            const sent = {
                                amount: payAmount,
                                payAsset,
                                receiveAsset,
                            };
                            pathPay.mutate(
                                {
                                    route: quote.route,
                                    amount: quote.amountIn,
                                    minReturn: quote.minReturn,
                                },
                                {
                                    onSuccess: () => {
                                        const now = draft.current;
                                        if (
                                            now.amount !== sent.amount ||
                                            now.payAsset !== sent.payAsset ||
                                            now.receiveAsset !== sent.receiveAsset
                                        ) {
                                            return;
                                        }
                                        setPayAmount("");
                                        setQuote(null);
                                    },
                                },
                            );
                        }}
                    >
                        {paying ? "Swapping…" : action}
                    </Button>
                </div>
            </Card>
            <Separator className="my-10" />
            <PoolsSection />
        </div>
    );
}
