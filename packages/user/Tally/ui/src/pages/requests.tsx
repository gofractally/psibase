import { Plus, QrCode } from "lucide-react";
import { type ReactNode, useEffect, useRef, useState } from "react";
import { Link } from "react-router-dom";
import { useInterval } from "usehooks-ts";

import {
    Dialog,
    DialogContent,
    DialogDescription,
    DialogFooter,
    DialogHeader,
    DialogTitle,
} from "@/components/ui/dialog";

import { BalancePreview } from "@/components/balance-preview";
import { formatExpiresAt } from "@/components/expires-at-picker";
import { InvoiceQrDialog } from "@/components/invoice-qr-dialog";
import { PageHeader } from "@/components/page-header";
import { PayAuthCollectDialog } from "@/components/pay-auth-collect-dialog";
import { QueryError } from "@/components/query-error";
import { RequestDialog } from "@/components/request-dialog";

import { useAssetMap } from "@/hooks/use-assets";
import { useConfirm } from "@/hooks/use-confirm";
import { useTallyContacts } from "@/hooks/use-tally-contacts";
import {
    useObligations,
    usePayAuths,
    useRequests,
} from "@/hooks/use-tally-data";
import {
    useCancelPayAuth,
    useCancelRequest,
    useDeposit,
} from "@/hooks/use-tally-mutations";
import { displayAmount, humanToRaw } from "@/lib/amount";
import { isNamedAccount } from "@/lib/contacts";
import { amountFieldValidator } from "@/lib/form";
import {
    type Asset,
    type PayAuth,
    type PayRequest,
    REQUEST_INVOICE,
    REQUEST_PLEASE_BOOK,
} from "@/lib/graphql";
import { invoicePayPath } from "@/lib/invoice-url";
import { dueCount, formatUnix, periodLabel, seriesEnded } from "@/lib/pay-auth";
import { isOpenRequest } from "@/lib/requests";

import { useCurrentUser } from "@shared/hooks/use-current-user";
import { Button } from "@shared/shadcn/ui/button";

function nowSeconds() {
    return Math.floor(Date.now() / 1000);
}

function amountText(value: string, asset?: Asset) {
    if (
        !asset ||
        !Number.isInteger(asset.precision) ||
        asset.precision < 0 ||
        amountFieldValidator(asset.precision, { allowZero: false })({ value })
    ) {
        return null;
    }
    return `${displayAmount(value)} ${asset.symbol}`;
}

function expiry(r: PayRequest) {
    return r.expiresAt
        ? `Expires ${formatExpiresAt(r.expiresAt)}`
        : "Never expires";
}

function PaymentList({
    title,
    empty,
    children,
}: {
    title: string;
    empty: string;
    children: ReactNode[];
}) {
    return (
        <section className="min-w-0 space-y-3">
            <h2 className="font-semibold">{title}</h2>
            {children.length ? (
                <ul className="space-y-2">{children}</ul>
            ) : (
                <p className="text-muted-foreground text-sm">{empty}</p>
            )}
        </section>
    );
}

function PaymentRow({
    party,
    description,
    memo,
    amount,
    schedule,
    children,
}: {
    party: string;
    description: string;
    memo?: string;
    amount: string | null;
    schedule: ReactNode;
    children: ReactNode;
}) {
    return (
        <li className="bg-card grid min-w-0 grid-cols-1 items-center gap-3 rounded-xl border p-4 text-sm [overflow-wrap:anywhere] sm:grid-cols-2 lg:grid-cols-[minmax(0,1fr)_minmax(0,0.85fr)_12rem] lg:gap-5">
            <div className="min-w-0 space-y-1">
                <h3 className="font-semibold">{party}</h3>
                <p className="text-muted-foreground">{description}</p>
                {memo && <p className="whitespace-pre-wrap">{memo}</p>}
            </div>
            <div className="min-w-0 space-y-1 sm:text-right">
                {amount ? (
                    <p className="text-base font-semibold tabular-nums">
                        {amount}
                    </p>
                ) : (
                    <p className="text-destructive">Amount unavailable</p>
                )}
                <div className="text-muted-foreground text-xs leading-relaxed">
                    {schedule}
                </div>
            </div>
            <div className="flex min-w-0 flex-wrap gap-2 *:min-h-11 *:flex-1 sm:col-span-2 sm:justify-end sm:*:min-h-9 sm:*:flex-none lg:col-span-1">
                {children}
            </div>
        </li>
    );
}

// A partial payment can leave the same id open with a different balance impact.
function stillOpen(r: PayRequest, rows: PayRequest[] | undefined, now: number) {
    const live = rows?.find((row) => row.id === r.id);
    return (
        r.id > 0 &&
        live?.kind === REQUEST_PLEASE_BOOK &&
        live.poster === r.poster &&
        live.counterparty === r.counterparty &&
        live.assetId === r.assetId &&
        live.amount === r.amount &&
        live.remaining === r.remaining &&
        live.memo === r.memo &&
        live.expiresAt === r.expiresAt &&
        isOpenRequest(live, now)
    );
}

function PaymentReview({
    r,
    sender,
    amount,
    precisionOf,
    requests,
    nowSec,
    onClose,
}: {
    r: PayRequest;
    sender: string;
    amount: string | null;
    precisionOf: (id: number) => number;
    requests: ReturnType<typeof useRequests>;
    nowSec: number;
    onClose: () => void;
}) {
    const balances = useObligations();
    const deposit = useDeposit();
    const confirming = useRef(false);
    const [busy, setBusy] = useState(false);
    const current = stillOpen(r, requests.data, nowSec);
    const ready =
        current &&
        !!amount &&
        requests.isSuccess &&
        requests.fetchStatus === "idle" &&
        balances.isSuccess &&
        balances.fetchStatus === "idle";

    useEffect(() => {
        return () => {
            // Don't submit after a navigation or account change during the check.
            confirming.current = false;
        };
    }, []);

    const confirmPayment = async () => {
        if (!ready || confirming.current || !isOpenRequest(r, nowSeconds())) {
            return;
        }
        confirming.current = true;
        setBusy(true);
        try {
            const fresh = await requests.refetch();
            if (
                !confirming.current ||
                !fresh.isSuccess ||
                fresh.fetchStatus !== "idle" ||
                !stillOpen(r, fresh.data, nowSeconds())
            ) {
                return;
            }

            // The plugin accepts the original human decimal, not the preview's raw units.
            await deposit.mutateAsync({
                depositor: r.poster,
                assetId: r.assetId,
                amount: r.remaining,
                requestId: r.id,
            });
            if (confirming.current) onClose();
        } catch {
            // The mutation reports the error. Leave the review open for a retry.
        } finally {
            confirming.current = false;
            setBusy(false);
        }
    };

    return (
        <Dialog open onOpenChange={(open) => !open && !busy && onClose()}>
            <DialogContent
                className="grid-cols-1 p-4 [overflow-wrap:anywhere] sm:max-w-md sm:p-6"
                showCloseButton={!busy}
            >
                <DialogHeader className="text-left">
                    <DialogTitle className="pr-6">Review payment</DialogTitle>
                    <DialogDescription>
                        Only confirm if they paid you or covered an expense for
                        you outside Tally. Confirming updates your balance with
                        them now. It doesn’t send money.
                    </DialogDescription>
                </DialogHeader>
                <dl className="bg-muted/40 grid min-w-0 grid-cols-[auto_minmax(0,1fr)] gap-x-4 gap-y-2 rounded-lg border p-3 text-sm">
                    <dt className="text-muted-foreground">From</dt>
                    <dd className="font-medium">{sender}</dd>
                    <dt className="text-muted-foreground">Amount</dt>
                    <dd className="font-semibold tabular-nums">
                        {amount ?? "Unavailable"}
                    </dd>
                    <dt className="text-muted-foreground">Memo</dt>
                    <dd className="whitespace-pre-wrap">
                        {r.memo || "No memo"}
                    </dd>
                    <dt className="text-muted-foreground">Expires</dt>
                    <dd>{formatExpiresAt(r.expiresAt)}</dd>
                </dl>
                {requests.isError ? (
                    <QueryError
                        what="this request"
                        onRetry={() => void requests.refetch()}
                    />
                ) : requests.isPending ? (
                    <p role="status" className="text-muted-foreground text-sm">
                        Checking the request…
                    </p>
                ) : !current ? (
                    <p role="alert" className="text-destructive text-sm">
                        {r.expiresAt && r.expiresAt < nowSec
                            ? "This request has expired."
                            : "This request changed or is no longer open. Check your incoming requests."}
                    </p>
                ) : !amount ? (
                    <p role="alert" className="text-destructive text-sm">
                        The amount is unavailable. You can’t confirm this
                        request right now.
                    </p>
                ) : balances.isError ? (
                    <QueryError
                        what="your balance"
                        onRetry={() => void balances.refetch()}
                    />
                ) : (
                    <BalancePreview
                        account={r.poster}
                        assetId={r.assetId}
                        delta={-humanToRaw(r.remaining, precisionOf(r.assetId))}
                    />
                )}
                <DialogFooter className="*:min-h-11 sm:*:min-h-9">
                    <Button
                        type="button"
                        variant="outline"
                        disabled={busy}
                        onClick={onClose}
                    >
                        Cancel
                    </Button>
                    <Button
                        type="button"
                        disabled={!ready || busy}
                        onClick={() => void confirmPayment()}
                    >
                        {busy ? "Confirming…" : "Confirm"}
                    </Button>
                </DialogFooter>
            </DialogContent>
        </Dialog>
    );
}

export function RequestsPage() {
    const { data: user } = useCurrentUser();
    const currencies = useAssetMap();
    const { assets, byId, symbolOf, precisionOf } = currencies;
    const { label } = useTallyContacts("/requests");
    const { confirm, confirmDialog } = useConfirm();
    const requests = useRequests();
    const payAuths = usePayAuths();
    const cancel = useCancelRequest();
    const cancelPayAuth = useCancelPayAuth();
    const [createOpen, setCreateOpen] = useState(false);
    const [review, setReview] = useState<PayRequest | null>(null);
    const [qrId, setQrId] = useState<number | null>(null);
    const [collectingId, setCollectingId] = useState<number | null>(null);
    const [nowSec, setNowSec] = useState(nowSeconds);
    useInterval(
        () => setNowSec(nowSeconds()),
        review?.expiresAt ? 1000 : 30_000,
    );

    const name = (account: string) => {
        const nickname = label(account);
        return nickname === account ? account : `${nickname} (${account})`;
    };
    const amountOf = (value: string, assetId: number) =>
        currencies.isSuccess ? amountText(value, byId.get(assetId)) : null;
    const active = (requests.data ?? []).filter((r) =>
        isOpenRequest(r, nowSec),
    );
    const incoming = active.filter((r) => r.counterparty === user);
    const outgoing = active.filter((r) => r.poster === user);
    const qrInvoice = requests.isSuccess
        ? outgoing.find(
              (r) => r.id === qrId && amountOf(r.remaining, r.assetId),
          )
        : null;
    const canCollect = (row: PayAuth) =>
        !!amountOf(row.amount, row.assetId) &&
        !!amountOf(row.maxSpend, row.assetId);
    const collecting = payAuths.isSuccess
        ? payAuths.data.find(
              (row) => row.id === collectingId && canCollect(row),
          )
        : null;

    const cancelRequest = async (r: PayRequest) => {
        const invoice = r.kind === REQUEST_INVOICE;
        const ok = await confirm({
            title: invoice ? "Cancel this invoice?" : "Cancel this request?",
            description: invoice
                ? "No one will be able to pay this invoice. Past payments won’t be reversed."
                : `${r.counterparty} will no longer be able to confirm it. Balances won’t change.`,
            confirmLabel: "Cancel request",
            cancelLabel: "Keep it",
            destructive: true,
        });
        if (ok) cancel.mutate(r.id);
    };

    const cancelSeries = async (row: PayAuth, other: string) => {
        const unpaid = dueCount(row, nowSeconds());
        const due = unpaid === 1 ? "One payment is" : `${unpaid} payments are`;
        const ok = await confirm({
            title: "Cancel this repeating payment?",
            description: unpaid
                ? `${due} already due. Cancelling stops the series with ${other} without paying the amount due.`
                : `This stops future payments with ${other}. Past payments won’t change.`,
            confirmLabel: unpaid ? "Cancel without paying" : "Cancel payment",
            cancelLabel: "Keep it",
            destructive: true,
        });
        if (ok) cancelPayAuth.mutate({ id: row.id, forceCancel: unpaid > 0 });
    };

    const requestRow = (r: PayRequest) => {
        const received = r.counterparty === user;
        const invoice = r.kind === REQUEST_INVOICE;
        const account = received ? r.poster : r.counterparty;
        const other = isNamedAccount(account)
            ? name(account)
            : "anyone with the link";
        const amount = amountOf(r.remaining, r.assetId);
        return (
            <PaymentRow
                key={r.id}
                party={`${received ? "From" : "To"} ${other}`}
                description={
                    received
                        ? invoice
                            ? "Asks you to pay an invoice"
                            : "Asks you to confirm a payment outside Tally"
                        : invoice
                          ? "Waiting for payment"
                          : "Waiting for confirmation"
                }
                memo={r.memo}
                amount={
                    amount && r.remaining !== r.amount
                        ? `${amount} left`
                        : amount
                }
                schedule={expiry(r)}
            >
                {received && invoice && amount && (
                    <Button asChild>
                        <Link to={invoicePayPath(r.id)}>Pay</Link>
                    </Button>
                )}
                {received && r.kind === REQUEST_PLEASE_BOOK && (
                    <Button
                        type="button"
                        aria-haspopup="dialog"
                        disabled={
                            !amount ||
                            !isNamedAccount(r.poster) ||
                            requests.isFetching
                        }
                        onClick={() => {
                            setNowSec(nowSeconds());
                            setReview({ ...r });
                        }}
                    >
                        Review
                    </Button>
                )}
                {!received && invoice && (
                    <Button
                        type="button"
                        variant="outline"
                        aria-haspopup="dialog"
                        disabled={!amount}
                        onClick={() => setQrId(r.id)}
                    >
                        <QrCode aria-hidden className="size-4" />
                        Link & QR
                    </Button>
                )}
                {!received && (
                    <Button
                        type="button"
                        variant="outline"
                        disabled={cancel.isPending}
                        onClick={() => void cancelRequest(r)}
                    >
                        Cancel
                    </Button>
                )}
            </PaymentRow>
        );
    };

    const repeatingRow = (row: PayAuth) => {
        const paying = row.payer === user;
        const other = paying ? row.payee : row.payer;
        const unpaid = dueCount(row, nowSec);
        const amount = amountOf(row.amount, row.assetId);
        return (
            <PaymentRow
                key={row.id}
                party={`${paying ? "To" : "From"} ${name(other)}`}
                description={`Every ${periodLabel(row.periodSeconds)}`}
                amount={amount}
                schedule={
                    seriesEnded(row) ? (
                        "Ended"
                    ) : (
                        <>
                            {unpaid > 0 && (
                                <p className="text-foreground font-medium">
                                    {unpaid}{" "}
                                    {unpaid === 1 ? "payment" : "payments"} due
                                </p>
                            )}
                            <p>
                                {unpaid ? "Due" : "Next due"}{" "}
                                {formatUnix(row.nextDue)}
                            </p>
                            {row.endsAt > 0 && (
                                <p>Ends {formatUnix(row.endsAt)}</p>
                            )}
                        </>
                    )
                }
            >
                {unpaid > 0 && (
                    <Button
                        type="button"
                        aria-haspopup="dialog"
                        disabled={!canCollect(row)}
                        onClick={() => setCollectingId(row.id)}
                    >
                        {paying ? "Pay" : "Collect"}
                    </Button>
                )}
                <Button
                    type="button"
                    variant="outline"
                    disabled={cancelPayAuth.isPending}
                    onClick={() => void cancelSeries(row, other)}
                >
                    Cancel
                </Button>
            </PaymentRow>
        );
    };

    return (
        <div className="min-w-0 space-y-8">
            <PageHeader
                title="Requests"
                action={
                    <Button
                        type="button"
                        className="min-h-11 sm:min-h-9"
                        aria-haspopup="dialog"
                        disabled={!currencies.isSuccess}
                        onClick={() => setCreateOpen(true)}
                    >
                        <Plus aria-hidden className="size-4" />
                        New request
                    </Button>
                }
            />
            {currencies.isError && (
                <QueryError
                    what="currencies"
                    onRetry={() => void currencies.refetch()}
                />
            )}
            {requests.isPending || currencies.isPending ? (
                <p role="status" className="text-muted-foreground text-sm">
                    Loading requests…
                </p>
            ) : requests.isError ? (
                <QueryError
                    what="your requests"
                    onRetry={() => void requests.refetch()}
                />
            ) : (
                <>
                    <PaymentList title="Incoming" empty="No incoming requests.">
                        {incoming.map(requestRow)}
                    </PaymentList>
                    <PaymentList title="Outgoing" empty="No outgoing requests.">
                        {outgoing.map(requestRow)}
                    </PaymentList>
                </>
            )}
            {payAuths.isPending || currencies.isPending ? (
                <p role="status" className="text-muted-foreground text-sm">
                    Loading repeating payments…
                </p>
            ) : payAuths.isError ? (
                <QueryError
                    what="your repeating payments"
                    onRetry={() => void payAuths.refetch()}
                />
            ) : (
                <PaymentList
                    title="Repeating payments"
                    empty="No repeating payments."
                >
                    {payAuths.data.map(repeatingRow)}
                </PaymentList>
            )}

            <RequestDialog
                open={createOpen}
                onOpenChange={setCreateOpen}
                assets={currencies.isSuccess ? assets : []}
                precisionOf={precisionOf}
            />
            {review && review.counterparty === user && (
                <PaymentReview
                    r={review}
                    sender={name(review.poster)}
                    amount={amountOf(review.remaining, review.assetId)}
                    precisionOf={precisionOf}
                    requests={requests}
                    nowSec={nowSec}
                    onClose={() => setReview(null)}
                />
            )}
            <InvoiceQrDialog
                open={!!qrInvoice}
                onOpenChange={(open) => {
                    if (!open) setQrId(null);
                }}
                request={qrInvoice ?? null}
                symbol={qrInvoice ? symbolOf(qrInvoice.assetId) : ""}
            />
            <PayAuthCollectDialog
                row={collecting ?? null}
                nowSec={nowSec}
                symbolOf={symbolOf}
                precisionOf={precisionOf}
                label={name}
                onOpenChange={(open) => {
                    if (!open) setCollectingId(null);
                }}
            />
            {confirmDialog}
        </div>
    );
}
