import { useEffect, useId, useRef, useState } from "react";

import { Loader2, QrCode, XCircle } from "lucide-react";

import { AmountRow } from "@/components/amount-row";
import { defaultAssetId } from "@/components/asset-select";
import { TransferQrDialog } from "@/components/transfer-qr-dialog";
import { useAssetMap } from "@/hooks/use-assets";
import {
    usePathPay,
    usePayInvoice,
    useQuotePath,
} from "@/hooks/use-favor-mutations";
import { amountPlaceholder, formatRawAmount } from "@/lib/amount";
import { amountFieldValidator } from "@/lib/form";
import {
    assetIdBySymbol,
    transferSuggestUrl,
    type TransferPrefill,
} from "@/lib/transfer-url";

import { useCurrentUser } from "@shared/hooks/use-current-user";
import { Button } from "@shared/shadcn/ui/button";
import {
    Dialog,
    DialogContent,
    DialogDescription,
    DialogFooter,
    DialogHeader,
    DialogTitle,
} from "@shared/shadcn/ui/dialog";
import { Input } from "@shared/shadcn/ui/input";
import { Label } from "@shared/shadcn/ui/label";
import { toast } from "@shared/shadcn/ui/sonner";

/** Which amount the user typed last. The other one is filled in from the quote. */
type Side = "send" | "receive";

/** A quote for exactly what the form said when `key` was made. Amounts are raw ledger units. */
type QuoteSummary = {
    key: string;
    route: string;
    amountIn: string;
    amountOut: string;
    minReturn: string;
    hopCount: number;
    expiresAt: number;
};

/** Extra paid on top of what the payee receives, when both sides use one currency. */
function feeNote(
    quote: QuoteSummary,
    fromAsset: number | undefined,
    toAsset: number | undefined,
    symbolOf: (id: number) => string,
    precisionOf: (id: number) => number,
): string | null {
    if (fromAsset === undefined || fromAsset !== toAsset) return null;
    const extra = BigInt(quote.amountIn) - BigInt(quote.amountOut);
    if (extra <= 0n) return null;
    return `Fee ${formatRawAmount(extra.toString(), precisionOf(fromAsset))} ${symbolOf(fromAsset)}`;
}

export type { TransferPrefill } from "@/lib/transfer-url";
export { transferPrefillFromSearch } from "@/lib/transfer-url";

function parseAssetId(
    id: number | undefined,
    assets: { id: number }[],
): number | undefined {
    if (id === undefined || !Number.isFinite(id) || id <= 0) return undefined;
    return assets.some((a) => a.id === id) ? id : undefined;
}

const QUOTE_STALE =
    "The path changed since it was quoted. Search again before sending.";

function PathStatus({
    pending,
    failed,
    error,
    onRetry,
}: {
    pending: boolean;
    failed: boolean;
    error?: string | null;
    onRetry?: () => void;
}) {
    if (pending) {
        return (
            <span className="text-muted-foreground inline-flex items-center gap-1.5 text-sm">
                <Loader2 className="size-4 animate-spin" />
                Loading
            </span>
        );
    }
    if (failed) {
        return (
            <button
                type="button"
                className="text-destructive inline-flex items-center gap-1.5 text-sm"
                title={error || "Path failure"}
                onClick={onRetry}
            >
                <XCircle className="size-4" />
                Path failure
            </button>
        );
    }
    return null;
}

export function TransferDialog({
    open,
    onOpenChange,
    prefill,
    defaultAsset,
}: {
    open: boolean;
    onOpenChange: (open: boolean) => void;
    prefill?: TransferPrefill | null;
    /** Accounts passes the selected currency. That locks the send currency. */
    defaultAsset?: number;
}) {
    const { data: user } = useCurrentUser();
    const { assets, byId, precisionOf, symbolOf, isSuccess: assetsReady } =
        useAssetMap();
    // Present only on the accounts page, where the header already chose the currency.
    const lockedFrom = parseAssetId(defaultAsset, assets);
    const currencyWanted = prefill?.currency?.trim() ?? "";
    const pinnedId = assetIdBySymbol(currencyWanted || undefined, assets);
    const currencyUnresolved =
        assetsReady &&
        assets.length > 0 &&
        currencyWanted !== "" &&
        pinnedId === undefined;
    const pathPay = usePathPay();
    const payInvoice = usePayInvoice();
    const quotePath = useQuotePath();
    const requestId =
        prefill?.requestId && prefill.requestId > 0 ? prefill.requestId : 0;
    const payeeId = useId();

    const [payee, setPayee] = useState("");
    const [sendAmount, setSendAmount] = useState("");
    const [receiveAmount, setReceiveAmount] = useState("");
    const [fromAsset, setFromAsset] = useState<number | undefined>();
    const [toAsset, setToAsset] = useState<number | undefined>();
    const [edited, setEdited] = useState<Side>("receive");
    const [quote, setQuote] = useState<QuoteSummary | null>(null);
    const [failure, setFailure] = useState<{
        key: string;
        message: string;
    } | null>(null);
    const [confirmOpen, setConfirmOpen] = useState(false);
    const [qrOpen, setQrOpen] = useState(false);
    // Bumped whenever the form changes, so a late quote answer is ignored.
    const quoteSeq = useRef(0);

    // The amount the user typed decides the quote. The other box is the answer.
    const driverAsset = edited === "send" ? fromAsset : toAsset;
    const driverAmount = (edited === "send" ? sendAmount : receiveAmount).trim();
    const driverKnown = driverAsset !== undefined && byId.has(driverAsset);
    const driverError =
        driverAmount !== "" && driverKnown
            ? amountFieldValidator(precisionOf(driverAsset), {
                  allowEmpty: true,
                  allowZero: false,
              })({ value: driverAmount })
            : undefined;
    const canFind =
        !!user &&
        !currencyUnresolved &&
        payee.trim() !== "" &&
        fromAsset !== undefined &&
        toAsset !== undefined &&
        byId.has(fromAsset) &&
        byId.has(toAsset) &&
        driverAmount !== "" &&
        !driverError &&
        Number(driverAmount) > 0;
    const key = canFind
        ? [user, payee.trim(), fromAsset, toAsset, edited, driverAmount].join(
              "|",
          )
        : "";
    const ready = !!quote && key !== "" && quote.key === key;
    const failed = failure !== null && failure.key === key;
    const paying = pathPay.isPending || payInvoice.isPending;

    const runQuote = () => {
        if (!canFind || !user || fromAsset === undefined || toAsset === undefined) {
            return;
        }
        const id = ++quoteSeq.current;
        const side = edited;
        const fromPrecision = precisionOf(fromAsset);
        const toPrecision = precisionOf(toAsset);
        setFailure(null);
        quotePath.mutate(
            {
                fromAccount: user,
                toAccount: payee.trim(),
                amount: driverAmount,
                fromAsset,
                toAsset,
                exactOut: side === "receive",
            },
            {
                onSuccess: (q) => {
                    if (id !== quoteSeq.current) return;
                    setQuote({
                        key,
                        route: q.route,
                        amountIn: q.amountIn,
                        amountOut: q.amountOut,
                        minReturn: q.minReturn,
                        hopCount: q.hopCount ?? 0,
                        expiresAt: q.expiresAt,
                    });
                    if (side === "send") {
                        setReceiveAmount(formatRawAmount(q.amountOut, toPrecision));
                    } else {
                        setSendAmount(formatRawAmount(q.amountIn, fromPrecision));
                    }
                },
                onError: (e: Error) => {
                    if (id !== quoteSeq.current) return;
                    setQuote(null);
                    setFailure({ key, message: e.message });
                },
            },
        );
    };
    const runQuoteRef = useRef(runQuote);
    runQuoteRef.current = runQuote;

    // Quote shortly after the user stops typing.
    useEffect(() => {
        if (!open || !canFind) return;
        const timer = window.setTimeout(() => runQuoteRef.current(), 450);
        return () => window.clearTimeout(timer);
    }, [open, canFind, key]);

    // The quote is only good for a minute. Ask again instead of failing on the chain.
    const expired = (q: QuoteSummary) => q.expiresAt <= Math.floor(Date.now() / 1000);
    const refreshExpired = () => {
        setQuote(null);
        setConfirmOpen(false);
        toast("That quote expired. Getting a fresh one.");
        runQuote();
    };

    // Changing anything the quote depends on drops the quote and the box it filled.
    const clearDerived = (typed: Side) => {
        quoteSeq.current += 1;
        setQuote(null);
        setFailure(null);
        if (typed === "send") setReceiveAmount("");
        else setSendAmount("");
    };
    const onSend = (value: string) => {
        setSendAmount(value);
        setEdited("send");
        clearDerived("send");
    };
    const onReceive = (value: string) => {
        setReceiveAmount(value);
        setEdited("receive");
        clearDerived("receive");
    };
    const onPayee = (value: string) => {
        setPayee(value);
        clearDerived(edited);
    };
    const onFromAsset = (id: number) => {
        setFromAsset(id);
        clearDerived(edited);
    };
    const onToAsset = (id: number) => {
        setToAsset(id);
        clearDerived(edited);
    };

    // Depend on the values, not the object: callers build `prefill` inline, and
    // a new object on every parent render must not wipe what was typed.
    const prefillPayee = prefill?.payee;
    const prefillAmount = prefill?.amount;
    const prefillCurrency = prefill?.currency;
    const prefillTo = prefill?.toAsset;
    const prefillFrom = prefill?.fromAsset;

    useEffect(() => {
        if (!open || !assetsReady || assets.length === 0) return;
        // `currency=usd` is a suggested transfer: both sides use it.
        // Otherwise a set page currency wins over an invoice's from-asset.
        // An unknown symbol does not use either fallback.
        const wanted = prefillCurrency?.trim() ?? "";
        const pinned = assetIdBySymbol(wanted || undefined, assets);
        const unresolved = wanted !== "" && pinned === undefined;
        const to = unresolved
            ? undefined
            : (pinned ??
              parseAssetId(prefillTo, assets) ??
              lockedFrom ??
              defaultAssetId(assets));
        const from = unresolved
            ? undefined
            : (pinned ??
              lockedFrom ??
              parseAssetId(prefillFrom, assets) ??
              to);
        quoteSeq.current += 1;
        setPayee(prefillPayee?.trim() ?? "");
        // A prefilled amount is what the payee should receive.
        setReceiveAmount(prefillAmount?.trim() ?? "");
        setSendAmount("");
        setEdited("receive");
        setToAsset(to);
        setFromAsset(from);
        setQuote(null);
        setFailure(null);
        setConfirmOpen(false);
    }, [
        open,
        prefillPayee,
        prefillAmount,
        prefillCurrency,
        prefillTo,
        prefillFrom,
        assetsReady,
        assets,
        requestId,
        lockedFrom,
    ]);

    const clearAfterPay = () => {
        quoteSeq.current += 1;
        setConfirmOpen(false);
        setQuote(null);
        setFailure(null);
        setSendAmount("");
        setReceiveAmount("");
        onOpenChange(false);
    };

    const openConfirm = () => {
        if (currencyUnresolved) {
            toast.error("This link's currency is not available.");
            return;
        }
        if (!ready || !quote) {
            toast.error(QUOTE_STALE);
            return;
        }
        if (expired(quote)) {
            refreshExpired();
            return;
        }
        setConfirmOpen(true);
    };

    const pay = () => {
        if (!ready || !quote) {
            toast.error(QUOTE_STALE);
            setConfirmOpen(false);
            return;
        }
        if (expired(quote)) {
            refreshExpired();
            return;
        }
        const done = { onSuccess: clearAfterPay };
        if (requestId) {
            payInvoice.mutate(
                {
                    route: quote.route,
                    maxSpend: quote.amountIn,
                    requestId,
                },
                done,
            );
        } else {
            pathPay.mutate(
                {
                    route: quote.route,
                    amount: quote.amountIn,
                    minReturn: quote.minReturn,
                },
                done,
            );
        }
    };

    const pinnedSymbol =
        pinnedId !== undefined ? symbolOf(pinnedId) : undefined;
    const sendPrecision =
        fromAsset !== undefined && byId.has(fromAsset) ? precisionOf(fromAsset) : 0;
    const receivePrecision =
        toAsset !== undefined && byId.has(toAsset) ? precisionOf(toAsset) : 0;
    const note =
        ready && quote
            ? feeNote(quote, fromAsset, toAsset, symbolOf, precisionOf)
            : null;
    const suggestAsset = toAsset ?? fromAsset;
    const suggestSymbol =
        suggestAsset !== undefined && byId.has(suggestAsset)
            ? symbolOf(suggestAsset)
            : "";
    const suggestUrl = requestId
        ? null
        : transferSuggestUrl(payee, receiveAmount, suggestSymbol);

    return (
        <Dialog open={open} onOpenChange={onOpenChange}>
            <DialogContent className="flex max-h-[90dvh] w-[calc(100vw-1.5rem)] flex-col sm:max-w-xl">
                <DialogHeader>
                    <DialogTitle>
                        {requestId ? `Pay invoice #${requestId}` : "Transfer"}
                    </DialogTitle>
                    <DialogDescription
                        className={
                            currencyUnresolved ? "text-destructive" : undefined
                        }
                    >
                        {currencyUnresolved
                            ? `No currency named ${currencyWanted.toUpperCase()}. This transfer will not use another currency.`
                            : requestId
                              ? "A path is quoted as you fill this in."
                              : pinnedSymbol
                                ? `Send along a path of credit in ${pinnedSymbol}. Type either amount and the other is filled in.`
                                : "Send along a path of credit. Type either amount and the other is filled in."}
                    </DialogDescription>
                </DialogHeader>
                <div className="min-h-0 flex-1 space-y-4 overflow-y-auto pr-1">
                    <form
                        className="grid gap-4"
                        onSubmit={(e) => {
                            e.preventDefault();
                            e.stopPropagation();
                            if (ready) openConfirm();
                            else runQuote();
                        }}
                    >
                        <div className="flex flex-col gap-1.5">
                            <Label
                                htmlFor={payeeId}
                                className="text-muted-foreground text-[11px] font-medium tracking-wider uppercase"
                            >
                                Payee
                            </Label>
                            <Input
                                id={payeeId}
                                value={payee}
                                placeholder="account"
                                autoComplete="off"
                                onChange={(e) => onPayee(e.target.value)}
                            />
                        </div>
                        <AmountRow
                            label="Amount to send"
                            amount={sendAmount}
                            onAmount={onSend}
                            readOnly={requestId > 0}
                            disabled={paying}
                            assetLocked={lockedFrom !== undefined}
                            error={edited === "send" ? driverError : undefined}
                            placeholder={amountPlaceholder(sendPrecision)}
                            assets={assets}
                            assetId={fromAsset}
                            onAsset={onFromAsset}
                        />
                        <AmountRow
                            label="Amount to receive"
                            amount={receiveAmount}
                            onAmount={onReceive}
                            readOnly={requestId > 0}
                            disabled={paying}
                            assetLocked={requestId > 0}
                            error={edited === "receive" ? driverError : undefined}
                            placeholder={amountPlaceholder(receivePrecision)}
                            assets={assets}
                            assetId={toAsset}
                            onAsset={onToAsset}
                        />
                        <div className="flex flex-wrap items-center gap-3">
                            <Button
                                type="button"
                                disabled={
                                    !ready || currencyUnresolved || paying
                                }
                                onClick={openConfirm}
                            >
                                {requestId ? "Pay invoice" : "Transfer"}
                            </Button>
                            {requestId ? null : (
                                <Button
                                    type="button"
                                    variant="outline"
                                    className="gap-2"
                                    disabled={!suggestUrl}
                                    onClick={() => setQrOpen(true)}
                                >
                                    <QrCode className="size-4" />
                                    QR
                                </Button>
                            )}
                            <TransferQrDialog
                                open={qrOpen && !requestId}
                                onOpenChange={setQrOpen}
                                url={suggestUrl}
                                payee={payee.trim()}
                                amount={receiveAmount.trim()}
                                symbol={suggestSymbol}
                            />
                            <PathStatus
                                pending={quotePath.isPending}
                                failed={failed}
                                error={failure?.message}
                                onRetry={() => runQuote()}
                            />
                            {ready && quote ? (
                                <p className="text-muted-foreground basis-full text-sm">
                                    Path of {quote.hopCount}{" "}
                                    {quote.hopCount === 1 ? "hop" : "hops"}.
                                    Intermediaries are not listed here.
                                    {note ? ` ${note}.` : ""}
                                </p>
                            ) : null}
                        </div>
                    </form>

                    <Dialog open={confirmOpen} onOpenChange={setConfirmOpen}>
                        <DialogContent className="sm:max-w-xl">
                            <DialogHeader>
                                <DialogTitle>
                                    {requestId
                                        ? "Confirm invoice payment"
                                        : "Confirm transfer"}
                                </DialogTitle>
                                <DialogDescription>
                                    {!ready || !quote ? (
                                        QUOTE_STALE
                                    ) : (
                                        <>
                                            You send{" "}
                                            <span className="text-foreground font-medium">
                                                {formatRawAmount(
                                                    quote.amountIn,
                                                    sendPrecision,
                                                )}
                                            </span>
                                            {fromAsset !== undefined
                                                ? ` ${symbolOf(fromAsset)}`
                                                : ""}
                                            . Payee gets{" "}
                                            <span className="text-foreground font-medium">
                                                {formatRawAmount(
                                                    quote.amountOut,
                                                    receivePrecision,
                                                )}
                                            </span>
                                            {toAsset !== undefined
                                                ? ` ${symbolOf(toAsset)}`
                                                : ""}
                                            .{note ? ` ${note}.` : ""}
                                        </>
                                    )}
                                </DialogDescription>
                            </DialogHeader>
                            {ready && quote ? (
                                <p className="text-muted-foreground text-sm">
                                    Path of {quote.hopCount}{" "}
                                    {quote.hopCount === 1 ? "hop" : "hops"}.
                                </p>
                            ) : null}
                            <DialogFooter>
                                <Button
                                    type="button"
                                    variant="outline"
                                    onClick={() => setConfirmOpen(false)}
                                    disabled={paying}
                                >
                                    Cancel
                                </Button>
                                <Button
                                    type="button"
                                    disabled={
                                        !ready || currencyUnresolved || paying
                                    }
                                    onClick={pay}
                                >
                                    {paying
                                        ? requestId
                                            ? "Paying…"
                                            : "Submitting…"
                                        : requestId
                                          ? "Pay invoice"
                                          : "Transfer"}
                                </Button>
                            </DialogFooter>
                        </DialogContent>
                    </Dialog>
                </div>
            </DialogContent>
        </Dialog>
    );
}
