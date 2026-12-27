import { useEffect, useState } from "react";

import {
    useQuotePath,
    useRunPayAuth,
    type PathQuote,
} from "@/hooks/use-tally-mutations";
import { displayAmount, formatRawAmount, humanToRaw } from "@/lib/amount";
import type { PayAuth } from "@/lib/graphql";
import { dueCount } from "@/lib/pay-auth";

import { useCurrentUser } from "@shared/hooks/use-current-user";
import { Button } from "@shared/shadcn/ui/button";
import {
    Dialog,
    DialogContent,
    DialogDescription,
    DialogFooter,
    DialogHeader,
    DialogTitle,
} from "@/components/ui/dialog";

function hasAmounts(quote: PathQuote) {
    return [quote.amountIn, quote.amountOut].every(
        (amount) => /^\d+$/.test(amount) && BigInt(amount) > 0n,
    );
}

export function PayAuthCollectDialog({
    row,
    nowSec,
    symbolOf,
    precisionOf,
    label = (account) => account,
    onOpenChange,
}: {
    row: PayAuth | null;
    nowSec: number;
    symbolOf: (id: number) => string;
    precisionOf: (id: number) => number;
    /** Shows a contact's nickname. Defaults to the account name. */
    label?: (account: string) => string;
    onOpenChange: (open: boolean) => void;
}) {
    const open = row !== null;
    const { data: user } = useCurrentUser();
    const quotePath = useQuotePath();
    const run = useRunPayAuth();
    const [quote, setQuote] = useState<PathQuote | null>(null);
    const [error, setError] = useState<string | null>(null);
    const [stoppedAfter, setStoppedAfter] = useState<number | null>(null);
    const [busy, setBusy] = useState(false);

    const unpaid = row ? dueCount(row, nowSec) : 0;
    // The payer's run sends what delivers the amount, fees included, up to
    // max spend, so it needs an exact-out quote. The payee's run sends
    // exactly the amount, and the path's fees come out of what arrives.
    const asPayer = row !== null && user === row.payer;
    const action = asPayer ? "Pay" : "Collect";
    const precision = row ? precisionOf(row.assetId) : 0;
    const symbol = row ? symbolOf(row.assetId) : "";
    const maxSpendRaw = row ? humanToRaw(row.maxSpend, precision) : 0n;
    const maxSpendLabel = row ? `${displayAmount(row.maxSpend)} ${symbol}` : "";
    const sendLabel = (q: PathQuote) =>
        `${formatRawAmount(q.amountIn, precision)} ${symbol}`;
    const overMaxSpend = (q: PathQuote) =>
        asPayer && BigInt(q.amountIn) > maxSpendRaw;
    const overMaxSpendMessage = (q: PathQuote) =>
        `This payment would cost ${sendLabel(q)}, above your ${maxSpendLabel} limit.`;

    useEffect(() => {
        // The quote mode depends on who is signed in.
        if (!row || (user !== row.payer && user !== row.payee)) {
            setQuote(null);
            setError(null);
            setStoppedAfter(null);
            return;
        }
        let cancelled = false;
        setQuote(null);
        setError(null);
        setStoppedAfter(null);
        quotePath.mutate(
            {
                fromAccount: row.payer,
                toAccount: row.payee,
                amount: row.amount,
                fromAsset: row.assetId,
                toAsset: row.assetId,
                exactOut: asPayer,
            },
            {
                onSuccess: (next) => {
                    if (cancelled) return;
                    if (hasAmounts(next)) setQuote(next);
                    else setError("The payment amount is unavailable.");
                },
                onError: (e: Error) => {
                    if (!cancelled) setError(e.message);
                },
            },
        );
        return () => {
            cancelled = true;
        };
        // quotePath.mutate is stable enough for one quote per row
        // eslint-disable-next-line react-hooks/exhaustive-deps
    }, [row?.id, row?.amount, row?.assetId, row?.payer, row?.payee, user]);

    const collect = async () => {
        if (!row || !quote || unpaid < 1 || busy) return;
        setBusy(true);
        setError(null);
        setStoppedAfter(null);
        let paid = 0;
        try {
            for (let i = 0; i < unpaid; i++) {
                const next = await quotePath.mutateAsync({
                    fromAccount: row.payer,
                    toAccount: row.payee,
                    amount: row.amount,
                    fromAsset: row.assetId,
                    toAsset: row.assetId,
                    exactOut: asPayer,
                });
                if (!hasAmounts(next)) {
                    throw new Error("The payment amount is unavailable.");
                }
                if (overMaxSpend(next)) {
                    throw new Error(overMaxSpendMessage(next));
                }
                await run.mutateAsync({ id: row.id, route: next.route });
                paid += 1;
            }
            onOpenChange(false);
        } catch (e) {
            setStoppedAfter(paid);
            setError(e instanceof Error ? e.message : "Payment failed");
        } finally {
            setBusy(false);
        }
    };

    return (
        <Dialog open={open} onOpenChange={(next) => !busy && onOpenChange(next)}>
            <DialogContent
                className="grid-cols-1 p-4 [overflow-wrap:anywhere] sm:max-w-md sm:p-6"
                showCloseButton={!busy}
            >
                <DialogHeader className="text-left">
                    <DialogTitle className="pr-6">Repeating payment</DialogTitle>
                    <DialogDescription>
                        {row && (
                            <>
                                {displayAmount(row.amount)} {symbol}{" "}
                                {asPayer
                                    ? `to ${label(row.payee)}`
                                    : `from ${label(row.payer)}`} per payment.
                            </>
                        )}
                    </DialogDescription>
                </DialogHeader>
                {unpaid > 1 ? (
                    <p className="text-sm">
                        {unpaid} payments are due. They go through one at a time
                        and stop if a payment fails.
                    </p>
                ) : unpaid === 0 ? (
                    <p className="text-sm">Nothing is due now.</p>
                ) : null}
                {quote && row && overMaxSpend(quote) ? (
                    <p className="text-destructive text-sm">
                        {overMaxSpendMessage(quote)}
                    </p>
                ) : quote && row ? (
                    <p className="text-muted-foreground text-sm">
                        {quote.amountOut === quote.amountIn
                            ? "No fees."
                            : asPayer
                              ? `You send ${sendLabel(quote)} including fees. Your limit is ${maxSpendLabel}.`
                              : `You receive ${formatRawAmount(quote.amountOut, precision)} ${symbol} after fees.`}{" "}
                        Fees are checked again before each payment.
                    </p>
                ) : null}
                {quotePath.isPending && !quote && !error ? (
                    <p role="status" className="text-muted-foreground text-sm">
                        Checking fees…
                    </p>
                ) : null}
                {error ? (
                    <p role="alert" className="text-destructive text-sm">
                        {error}
                    </p>
                ) : null}
                {stoppedAfter !== null && stoppedAfter > 0 ? (
                    <p className="text-sm">
                        {stoppedAfter}{" "}
                        {stoppedAfter === 1 ? "payment" : "payments"} already
                        went through.
                    </p>
                ) : null}
                <DialogFooter className="*:min-h-11 sm:*:min-h-9">
                    <Button
                        type="button"
                        variant="outline"
                        disabled={busy}
                        onClick={() => onOpenChange(false)}
                    >
                        Close
                    </Button>
                    <Button
                        type="button"
                        disabled={
                            !quote ||
                            overMaxSpend(quote) ||
                            unpaid < 1 ||
                            busy ||
                            !row
                        }
                        onClick={() => void collect()}
                    >
                        {busy
                            ? "Processing…"
                            : unpaid > 1
                              ? `${action} all ${unpaid}`
                              : action}
                    </Button>
                </DialogFooter>
            </DialogContent>
        </Dialog>
    );
}
