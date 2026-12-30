import { Loader2, QrCode } from "lucide-react";
import { useCallback, useEffect, useId, useRef, useState } from "react";

import {
    Dialog,
    DialogContent,
    DialogDescription,
    DialogFooter,
    DialogHeader,
    DialogTitle,
} from "@/components/ui/dialog";

import { AccountName } from "@/components/account-name";
import { AccountSuggestions } from "@/components/account-suggestions";
import { AmountRow } from "@/components/amount-row";
import { defaultAssetId } from "@/components/asset-select";

import { TransferQrDialog } from "@/components/transfer-qr-dialog";

import { useAssetMap } from "@/hooks/use-assets";
import { useTallyContacts } from "@/hooks/use-tally-contacts";
import {
    type PathQuote,
    type PaymentQuote,
    type PaymentSimulation,
    usePathPay,
    usePayInvoice,
    usePaySplit,
    useQuotePath,
    useQuotePayment,
} from "@/hooks/use-tally-mutations";
import { amountPlaceholder, formatRawAmount, humanToRaw } from "@/lib/amount";
import { amountFieldValidator } from "@/lib/form";
import { groupInvoiceNotice } from "@/lib/group-balances";
import {
    type TransferPrefill,
    assetIdBySymbol,
    transferSuggestUrl,
} from "@/lib/transfer-url";

import { Button } from "@shared/shadcn/ui/button";
import { Input } from "@shared/shadcn/ui/input";
import { Label } from "@shared/shadcn/ui/label";
import { toast } from "@shared/shadcn/ui/sonner";

/** Which amount the user typed last. The other one is filled in from the quote. */
type Side = "send" | "receive";

type TransferQuote = PaymentQuote | PathQuote;

type QuoteResult =
    | { key: string; quote: TransferQuote }
    | { key: string; error: string };

export type { TransferPrefill } from "@/lib/transfer-url";
export { transferPrefillFromSearch } from "@/lib/transfer-url";

const QUOTE_STALE =
    "The payment details changed. Review the new quote before sending.";

function quoteError(message: string, invoice: boolean, lastHop?: string): string {
    if (/expired|stale/i.test(message)) {
        return "This quote expired. Retry to get a new quote before paying.";
    }
    if (/invalid payment (quote|simulation)/i.test(message)) {
        return "Tally couldn’t verify the payment totals or balance changes. Retry for a new quote.";
    }
    if (
        /no (payment )?(paths?|routes?|split)\b|capacity|insufficient|credit line|liquidity/i.test(
            message,
        )
    ) {
        if (invoice && lastHop) {
            return "Tally couldn’t find a route through the required settlement account. Check your available credit or ask the payee about another route.";
        }
        return invoice
            ? "Tally couldn’t find a way to pay this invoice. Check your available credit or try again later."
            : "Tally couldn’t find a way to send this amount. Check the account, try a smaller amount or change the currency.";
    }
    if (/same account/i.test(message)) {
        return invoice
            ? "You can’t pay your own invoice in this currency."
            : "You can’t send this currency to yourself. To get paid, enter the amount in ‘They receive’ and share the QR code.";
    }
    if (/routing key/i.test(message)) {
        return "Payments are unavailable right now. Try again later.";
    }
    if (/sign in|signed in|unauthorized/i.test(message))
        return "Sign in again to get a quote.";
    if (/asset|currency/i.test(message)) {
        return "Tally couldn’t quote these currencies. Check the selected currencies and try again.";
    }
    if (/amount|decimal/i.test(message)) {
        return invoice
            ? "Tally couldn’t use this invoice amount. Ask for an updated invoice link."
            : "Check the amount and decimal places for this currency.";
    }
    if (/account/i.test(message)) {
        return invoice
            ? "Check the recipient’s account with the person who sent the invoice."
            : "Check the recipient’s account name and try again.";
    }
    return "Couldn’t get a quote. Check your connection and try again.";
}

function QuoteRow({ label, value }: { label: string; value: string }) {
    return (
        <div className="flex flex-wrap items-baseline gap-x-3">
            <dt className="text-muted-foreground">{label}</dt>
            <dd className="ml-auto text-right font-medium tabular-nums [overflow-wrap:anywhere]">
                {value}
            </dd>
        </div>
    );
}

function SimulationPreview({
    simulation: s,
    precision,
    symbol,
}: {
    simulation: PaymentSimulation;
    precision: number;
    symbol: string;
}) {
    const format = (raw: string) => formatRawAmount(raw, precision);
    const rows = [
        ["Claims held", s.claimsBefore, s.claimsAfter],
        ["Debt", s.debtBefore, s.debtAfter],
        ["Available capacity", s.availableBefore, s.availableAfter],
    ];
    return (
        <section className="min-w-0 space-y-2 text-sm">
            <table className="w-full table-fixed text-right tabular-nums [overflow-wrap:anywhere]">
                <caption className="pb-2 text-left font-medium">
                    Your projected balances in {symbol}
                </caption>
                <thead className="text-muted-foreground">
                    <tr>
                        <th scope="col" className="text-left">
                            Balance
                        </th>
                        <th scope="col">Before</th>
                        <th scope="col">After</th>
                    </tr>
                </thead>
                <tbody>
                    {rows.map(([label, before, after]) => (
                        <tr key={label} className="border-t">
                            <th
                                scope="row"
                                className="py-1 text-left font-normal"
                            >
                                {label}
                            </th>
                            <td>{format(before)}</td>
                            <td className="font-medium">{format(after)}</td>
                        </tr>
                    ))}
                </tbody>
            </table>
            <p className="[overflow-wrap:anywhere]">
                Claims used: {format(s.unwound)} {symbol}. New debt:{" "}
                {format(s.newDebt)} {symbol}.
            </p>
            <p className="text-muted-foreground">
                Available capacity includes claims you can draw on. These totals
                cover all your {symbol} positions. Intermediaries stay private.
            </p>
        </section>
    );
}

export function TransferDialog({
    open,
    onOpenChange,
    onPaid,
    groupInvoice,
    prefill,
    defaultAsset,
}: {
    open: boolean;
    onOpenChange: (open: boolean) => void;
    onPaid?: () => void;
    groupInvoice?: boolean;
    prefill?: TransferPrefill | null;
    /** Accounts passes the selected currency. That locks the send currency. */
    defaultAsset?: number;
}) {
    const { user, label } = useTallyContacts("/accounts");
    const {
        assets,
        byId,
        isSuccess: assetsReady,
        isError,
        refetch,
    } = useAssetMap();
    const pathPay = usePathPay();
    const payInvoice = usePayInvoice();
    const paySplit = usePaySplit();
    const { mutate: quotePath } = useQuotePath();
    const { mutate: quotePayment } = useQuotePayment();
    const paying =
        pathPay.isPending || payInvoice.isPending || paySplit.isPending;
    const payeeId = useId();

    const requestId = prefill?.requestId ?? 0;
    const invoice = requestId !== 0;
    const prefillPayee = prefill?.payee?.trim() ?? "";
    const prefillAmount = prefill?.amount?.trim() ?? "";
    const prefillTo = prefill?.toAsset;
    const prefillFrom = prefill?.fromAsset;
    const currencyWanted = prefill?.currency?.trim() ?? "";
    const pinnedId = assetIdBySymbol(currencyWanted, assets);
    const unknownId = [prefillTo, prefillFrom].find(
        (id) => id !== undefined && !byId.has(id),
    );
    const unknownCurrency =
        currencyWanted && pinnedId === undefined
            ? currencyWanted.toUpperCase()
            : unknownId !== undefined
              ? `#${unknownId}`
              : null;
    const invalidInvoice =
        invoice &&
        (!Number.isInteger(requestId) ||
            requestId < 1 ||
            requestId > 0xffffffff ||
            !prefillPayee ||
            !prefillAmount ||
            (prefillTo === undefined && !currencyWanted) ||
            (pinnedId !== undefined &&
                prefillTo !== undefined &&
                pinnedId !== prefillTo));
    const linkError = unknownCurrency
        ? `${unknownCurrency} isn’t available in Tally. Ask for a new link with the right currency.`
        : invalidInvoice
          ? "This invoice link is incomplete or invalid. Ask for a new link."
          : null;

    // A suggested currency sets both sides. Otherwise Accounts chooses the
    // spend currency, even when the invoice is in a different currency.
    const lockedFrom =
        defaultAsset !== undefined && byId.has(defaultAsset)
            ? defaultAsset
            : undefined;
    const initialTo = linkError
        ? undefined
        : (pinnedId ?? prefillTo ?? lockedFrom ?? defaultAssetId(assets));
    const initialFrom = linkError
        ? undefined
        : (pinnedId ?? lockedFrom ?? prefillFrom ?? initialTo);

    const [payee, setPayee] = useState("");
    const [amount, setAmount] = useState("");
    const [fromAsset, setFromAsset] = useState<number | undefined>();
    const [toAsset, setToAsset] = useState<number | undefined>();
    const [edited, setEdited] = useState<Side>("receive");
    const [result, setResult] = useState<QuoteResult | null>(null);
    const [review, setReview] = useState<TransferQuote | null>(null);
    const [qrOpen, setQrOpen] = useState(false);
    const quoteSeq = useRef(0);

    // Callers build prefill inline. Only reset when its values change.
    useEffect(() => {
        if (!open || !assetsReady) return;
        setPayee(prefillPayee);
        setAmount(prefillAmount);
        setEdited("receive");
        setToAsset(initialTo);
        setFromAsset(initialFrom);
        setReview(null);
        setQrOpen(false);
    }, [
        open,
        assetsReady,
        prefillPayee,
        prefillAmount,
        initialTo,
        initialFrom,
        requestId,
    ]);

    // Only store the amount the user entered. The other amount belongs to
    // this particular quote and must disappear as soon as the inputs change.
    const account = payee.trim();
    const from = fromAsset === undefined ? undefined : byId.get(fromAsset);
    const to = toAsset === undefined ? undefined : byId.get(toAsset);
    const driverAsset = edited === "send" ? from : to;
    const driverPrecision = driverAsset?.precision;
    const driverAmount = amount.trim();
    const driverError =
        driverAmount && driverAsset
            ? amountFieldValidator(driverAsset.precision, { allowZero: false })(
                  {
                      value: driverAmount,
                  },
              )
            : undefined;
    const canFind =
        open &&
        assetsReady &&
        !linkError &&
        !!user &&
        !!account &&
        !!from &&
        !!to &&
        !!driverAmount &&
        !driverError;
    const lastHop = prefill?.lastHop;
    const key = canFind
        ? [
              user,
              account,
              fromAsset,
              toAsset,
              edited,
              driverAmount,
              requestId,
              lastHop ?? "",
          ].join("|")
        : "";
    const current = result?.key === key ? result : null;
    const quote = current && "quote" in current ? current.quote : null;
    const reviewing = quote !== null && review === quote;
    const failure =
        current && "error" in current
            ? quoteError(current.error, invoice, lastHop)
            : null;

    const runQuote = useCallback(() => {
        if (
            !key ||
            !user ||
            fromAsset === undefined ||
            toAsset === undefined ||
            driverPrecision === undefined
        ) {
            return;
        }
        const id = ++quoteSeq.current;
        setResult(null);
        const params = {
            fromAsset,
            toAsset,
            exactOut: edited === "receive",
            lastHop,
        };
        const callbacks = {
            onSuccess: (quote: TransferQuote) => {
                if (id === quoteSeq.current) setResult({ key, quote });
            },
            onError: (e: Error) => {
                if (id === quoteSeq.current)
                    setResult({ key, error: e.message });
            },
        };
        if (account === user) {
            quotePath(
                {
                    ...params,
                    fromAccount: user,
                    toAccount: account,
                    amount: driverAmount,
                },
                callbacks,
            );
        } else {
            quotePayment(
                {
                    ...params,
                    to: account,
                    amount: humanToRaw(
                        driverAmount,
                        driverPrecision,
                    ).toString(),
                },
                callbacks,
            );
        }
    }, [
        key,
        user,
        account,
        driverAmount,
        fromAsset,
        toAsset,
        edited,
        driverPrecision,
        lastHop,
        quotePath,
        quotePayment,
    ]);

    useEffect(() => {
        // Invalidate late answers, including edits back to the same values.
        const id = ++quoteSeq.current;
        setResult(null);
        setReview(null);
        if (!key) return;
        const timer = window.setTimeout(() => {
            if (id === quoteSeq.current) runQuote();
        }, 450);
        return () => window.clearTimeout(timer);
    }, [key, runQuote]);

    useEffect(() => {
        if (!quote || paying) return;
        const remaining = quote.expiresAt * 1000 - Date.now();
        if (remaining > 0x7fffffff) return;
        const timer = window.setTimeout(
            () => {
                setReview(null);
                setResult({ key, error: "Payment quote expired" });
            },
            Math.max(0, remaining),
        );
        return () => window.clearTimeout(timer);
    }, [key, quote, paying]);

    // Background tabs can delay timers. Never send a replacement without review.
    const fresh = (q: TransferQuote) => {
        if (q.expiresAt > Math.floor(Date.now() / 1000)) return true;
        setReview(null);
        toast("That quote expired. Getting a new one for you to review.");
        runQuote();
        return false;
    };

    const pay = () => {
        if (paying) return;
        if (!reviewing) {
            toast.error(QUOTE_STALE);
            setReview(null);
            return;
        }
        if (!fresh(quote)) return;
        const done = {
            onSuccess: () => {
                setReview(null);
                setResult(null);
                setAmount("");
                onOpenChange(false);
                onPaid?.();
            },
            onError: () => {
                setReview(null);
                // Closing re-enables the live invoice query. Never requote a
                // frozen balance after another payer may have changed it.
                if (invoice) onOpenChange(false);
                else runQuote();
            },
        };
        if ("legs" in quote && quote.legs.length > 1) {
            paySplit.mutate(
                { quote, requestId: invoice ? requestId : undefined },
                done,
            );
            return;
        }
        const leg = "legs" in quote ? quote.legs[0] : quote;
        if (invoice) {
            payInvoice.mutate(
                {
                    route: leg.route,
                    maxSpend: leg.amountIn,
                    requestId,
                },
                done,
            );
        } else {
            pathPay.mutate(
                {
                    route: leg.route,
                    amount: leg.amountIn,
                    minReturn: leg.minReturn,
                },
                done,
            );
        }
    };

    const spend =
        quote && from ? formatRawAmount(quote.amountIn, from.precision) : "";
    const receive =
        quote && to ? formatRawAmount(quote.amountOut, to.precision) : "";
    const receiveAmount = edited === "receive" ? amount : receive;
    const suggestUrl =
        !open || !assetsReady || invoice || linkError || !to || driverError
            ? null
            : transferSuggestUrl(account, receiveAmount, to.symbol);

    const payment = quote && "legs" in quote ? quote : null;
    // A currency conversion has no separate fee in the quote.
    const extra =
        quote && fromAsset === toAsset
            ? BigInt(quote.amountIn) - BigInt(quote.amountOut)
            : null;
    const fee =
        from && extra !== null && extra >= 0n
            ? `${formatRawAmount(extra.toString(), from.precision)} ${from.symbol}`
            : null;
    const name = label(account);
    const recipient = (
        <span className="text-foreground font-medium [overflow-wrap:anywhere]">
            <bdi>{name}</bdi>
            {name !== account && (
                <span className="font-mono"> ({account})</span>
            )}
        </span>
    );

    const problem = isError
        ? "Couldn’t load currencies. Check your connection and try again."
        : assetsReady
          ? linkError
          : null;

    return (
        <Dialog open={open} onOpenChange={onOpenChange}>
            <DialogContent className="grid-cols-1 p-4 sm:max-w-lg sm:p-6">
                <DialogHeader className="pr-6 text-left">
                    <DialogTitle>
                        {invoice
                            ? `Pay invoice #${requestId}`
                            : "Send in Tally"}
                    </DialogTitle>
                    <DialogDescription className="[overflow-wrap:anywhere]">
                        {problem ? (
                            <span role="alert" className="text-destructive">
                                {problem}
                            </span>
                        ) : !assetsReady ? (
                            "Loading currencies…"
                        ) : invoice ? (
                            <>
                                To {recipient}. The invoice sets the amount they
                                receive.
                                {lastHop && (
                                    <>
                                        {" "}Payment must settle via{" "}
                                        <AccountName account={lastHop} />.
                                    </>
                                )}
                            </>
                        ) : (
                            "Enter either amount for a quote. Sending can increase what you owe."
                        )}
                    </DialogDescription>
                </DialogHeader>
                {problem ? (
                    <DialogFooter>
                        <Button
                            type="button"
                            variant="outline"
                            onClick={() => onOpenChange(false)}
                        >
                            Close
                        </Button>
                        {isError && (
                            <Button
                                type="button"
                                onClick={() => void refetch()}
                            >
                                Retry
                            </Button>
                        )}
                    </DialogFooter>
                ) : (
                    assetsReady && (
                        <form
                            className="grid min-w-0 grid-cols-1 gap-4"
                            onSubmit={(e) => {
                                e.preventDefault();
                                e.stopPropagation();
                                if (paying) return;
                                if (!quote) runQuote();
                                else if (fresh(quote)) setReview(quote);
                            }}
                        >
                            {!invoice && (
                                <div className="grid min-w-0 gap-1.5">
                                    <Label htmlFor={payeeId}>Send to</Label>
                                    <Input
                                        id={payeeId}
                                        className="h-11"
                                        value={payee}
                                        placeholder="Account name"
                                        autoComplete="off"
                                        autoCapitalize="none"
                                        autoCorrect="off"
                                        spellCheck={false}
                                        disabled={paying}
                                        list={`${payeeId}-contacts`}
                                        onChange={(e) =>
                                            setPayee(e.target.value)
                                        }
                                    />
                                    <AccountSuggestions
                                        id={`${payeeId}-contacts`}
                                    />
                                    {name !== account && (
                                        <p className="text-muted-foreground text-sm [overflow-wrap:anywhere]">
                                            {name}
                                        </p>
                                    )}
                                </div>
                            )}
                            <AmountRow
                                label="You spend"
                                amount={edited === "send" ? amount : spend}
                                onAmount={(value) => {
                                    setEdited("send");
                                    setAmount(value);
                                }}
                                readOnly={invoice}
                                disabled={paying}
                                assetLocked={lockedFrom !== undefined}
                                error={
                                    edited === "send" ? driverError : undefined
                                }
                                placeholder={amountPlaceholder(
                                    from?.precision ?? 0,
                                )}
                                assets={assets}
                                assetId={fromAsset}
                                onAsset={setFromAsset}
                            />
                            <AmountRow
                                label="They receive"
                                amount={receiveAmount}
                                onAmount={(value) => {
                                    setEdited("receive");
                                    setAmount(value);
                                }}
                                readOnly={invoice}
                                disabled={paying}
                                assetLocked={invoice}
                                error={
                                    edited === "receive"
                                        ? driverError
                                        : undefined
                                }
                                placeholder={amountPlaceholder(
                                    to?.precision ?? 0,
                                )}
                                assets={assets}
                                assetId={toAsset}
                                onAsset={setToAsset}
                            />
                            {failure ? (
                                <div className="bg-destructive/5 flex flex-wrap items-center gap-3 rounded-lg p-3">
                                    <p
                                        role="alert"
                                        className="text-destructive flex-1 basis-44 text-sm"
                                    >
                                        {failure}
                                    </p>
                                    <Button
                                        type="button"
                                        variant="outline"
                                        className="min-h-11 sm:min-h-9"
                                        onClick={runQuote}
                                    >
                                        Retry
                                    </Button>
                                </div>
                            ) : (
                                canFind && (
                                    <p
                                        role="status"
                                        className="text-muted-foreground flex items-center gap-2 text-sm"
                                    >
                                        {!quote ? (
                                            <>
                                                <Loader2 className="size-4 animate-spin" />
                                                Getting a quote…
                                            </>
                                        ) : fee ? (
                                            `Fee included: ${fee}`
                                        ) : (
                                            "Any fees are included in the quote."
                                        )}
                                    </p>
                                )
                            )}
                            <div className="flex flex-wrap gap-2">
                                <Button
                                    type="submit"
                                    className="min-h-11 flex-1 sm:min-h-9"
                                    disabled={!quote || paying}
                                >
                                    Review payment
                                </Button>
                                {!invoice && (
                                    <Button
                                        type="button"
                                        variant="outline"
                                        className="min-h-11 sm:min-h-9"
                                        disabled={!suggestUrl || paying}
                                        onClick={() => setQrOpen(true)}
                                    >
                                        <QrCode className="size-4" />
                                        QR code
                                    </Button>
                                )}
                            </div>
                        </form>
                    )
                )}
                {!invoice && (
                    <TransferQrDialog
                        open={qrOpen && !!suggestUrl}
                        onOpenChange={setQrOpen}
                        url={suggestUrl}
                        payee={account}
                        amount={receiveAmount.trim()}
                        symbol={to?.symbol ?? ""}
                    />
                )}

                <Dialog
                    open={reviewing}
                    onOpenChange={(next) => {
                        if (!next && !paying) setReview(null);
                    }}
                >
                    <DialogContent
                        className="grid-cols-1 p-4 sm:max-w-lg sm:p-6"
                        showCloseButton={!paying}
                    >
                        <DialogHeader className="pr-6 text-left">
                            <DialogTitle>
                                {invoice
                                    ? `Review invoice #${requestId}`
                                    : "Review payment"}
                            </DialogTitle>
                            <DialogDescription>
                                To {recipient}
                            </DialogDescription>
                        </DialogHeader>
                        {quote && from && to && (
                            <>
                                <dl className="bg-muted/50 grid min-w-0 gap-2 rounded-lg p-3 text-sm">
                                    <QuoteRow
                                        label="You spend"
                                        value={`${spend} ${from.symbol}`}
                                    />
                                    <QuoteRow
                                        label={fee ? "Fee included" : "Fees"}
                                        value={fee ?? "Included in quote"}
                                    />
                                    <QuoteRow
                                        label="They receive"
                                        value={`${receive} ${to.symbol}`}
                                    />
                                </dl>
                                {payment && payment.legs.length > 1 && (
                                    <section className="space-y-2 text-sm">
                                        <h3 className="font-medium">
                                            Split across {payment.legs.length}{" "}
                                            paths
                                        </h3>
                                        <dl className="grid gap-1">
                                            {payment.legs.map((leg, index) => (
                                                <QuoteRow
                                                    key={index}
                                                    label={`Path ${index + 1}`}
                                                    value={`${formatRawAmount(leg.amountIn, from.precision)} ${from.symbol} → ${formatRawAmount(leg.amountOut, to.precision)} ${to.symbol}`}
                                                />
                                            ))}
                                        </dl>
                                    </section>
                                )}
                                {payment ? (
                                    <SimulationPreview
                                        simulation={payment.simulation}
                                        precision={from.precision}
                                        symbol={from.symbol}
                                    />
                                ) : (
                                    <p className="text-sm">
                                        This payment can reduce what you’re owed
                                        or increase what you owe.
                                    </p>
                                )}
                                {invoice && groupInvoice && (
                                    <p className="text-sm">{groupInvoiceNotice}</p>
                                )}
                                <div className="space-y-2 text-sm">
                                    <p className="text-muted-foreground">
                                        To record a repayment made outside
                                        Tally, choose{" "}
                                        <span className="text-foreground font-medium">
                                            Request → I already paid
                                        </span>{" "}
                                        instead.
                                    </p>
                                </div>
                            </>
                        )}
                        <DialogFooter>
                            <Button
                                type="button"
                                variant="outline"
                                className="min-h-11 sm:min-h-9"
                                onClick={() => setReview(null)}
                                disabled={paying}
                            >
                                Back
                            </Button>
                            <Button
                                type="button"
                                className="min-h-11 sm:min-h-9"
                                disabled={!reviewing || paying}
                                onClick={pay}
                            >
                                {paying
                                    ? "Sending…"
                                    : invoice
                                      ? "Pay invoice"
                                      : "Send in Tally"}
                            </Button>
                        </DialogFooter>
                    </DialogContent>
                </Dialog>
            </DialogContent>
        </Dialog>
    );
}
