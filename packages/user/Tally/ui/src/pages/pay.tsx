import { Printer } from "lucide-react";
import { useState } from "react";
import { Link, useParams } from "react-router-dom";
import { useInterval } from "usehooks-ts";

import { AccountName } from "@/components/account-name";
import { formatExpiresAt } from "@/components/expires-at-picker";
import { PageHeader } from "@/components/page-header";
import { QueryError } from "@/components/query-error";
import { TransferDialog } from "@/components/transfer-dialog";
import { useAssetMap } from "@/hooks/use-assets";
import { useInvoice } from "@/hooks/use-invoice";
import { displayAmount } from "@/lib/amount";
import { isNamedAccount } from "@/lib/contacts";
import { amountFieldValidator } from "@/lib/form";
import type { PayRequest } from "@/lib/graphql";
import { parseInvoiceId } from "@/lib/invoice-url";
import { isOpenRequest } from "@/lib/requests";

import { useCurrentUser } from "@shared/hooks/use-current-user";
import { Button } from "@shared/shadcn/ui/button";
import { toast } from "@shared/shadcn/ui/sonner";

export function PayPage() {
    const { data: user } = useCurrentUser();
    const id = parseInvoiceId(useParams().id);
    return (
        <div className="mx-auto w-full max-w-lg space-y-5">
            {id && user ? (
                <Invoice key={`${user}:${id}`} user={user} id={id} />
            ) : (
                <p role="alert">Invalid invoice link. Ask for a new link.</p>
            )}
            <Button asChild variant="outline" className="print:hidden">
                <Link to="/requests">View requests</Link>
            </Button>
        </div>
    );
}

function nowSeconds() {
    return Math.floor(Date.now() / 1000);
}

function Invoice({ user, id }: { user: string; id: number }) {
    const assets = useAssetMap();
    const [review, setReview] = useState<PayRequest | null>(null);
    const [receipt, setReceipt] = useState<{
        invoice: PayRequest;
        confirmedAt: Date;
    } | null>(null);
    const paidAt = receipt?.confirmedAt;
    // A successful payment removes the row. Keep the reviewed details for
    // the receipt instead of inferring success from a missing request.
    const invoice = useInvoice(user, id, !review && !receipt);
    const row = receipt?.invoice ?? review ?? invoice.data;
    const [now, setNow] = useState(nowSeconds);
    useInterval(
        () => setNow(nowSeconds()),
        row?.expiresAt && !paidAt ? 1000 : null,
    );

    if (!review && !receipt && invoice.isError) {
        return (
            <QueryError
                what="this invoice"
                onRetry={() => void invoice.refetch()}
            />
        );
    }
    if (!row) {
        return invoice.isPending ? (
            <p role="status">Loading invoice…</p>
        ) : (
            <p role="status">
                Invoice unavailable. It may have been paid or cancelled, or you
                may need to sign in with a different account.
            </p>
        );
    }

    const asset = assets.byId.get(row.assetId);
    const open = isOpenRequest(row, now);
    const own = row.poster === user;
    const status =
        paidAt || Number(row.remaining) === 0
            ? "Paid"
            : !open
              ? "Expired"
              : row.remaining !== row.amount
                ? "Partially paid"
                : "Open";
    const validAmount =
        asset &&
        !amountFieldValidator(asset.precision, {
            allowZero: false,
        })({ value: row.remaining });

    async function startReview(current: PayRequest) {
        const fresh = await invoice.refetch();
        setNow(nowSeconds());
        if (
            !fresh.isSuccess ||
            !fresh.data ||
            !isOpenRequest(fresh.data, nowSeconds())
        )
            return;
        if (
            fresh.data.groupId !== current.groupId ||
            fresh.data.remaining !== current.remaining ||
            fresh.data.assetId !== current.assetId ||
            fresh.data.poster !== current.poster ||
            fresh.data.settleVia !== current.settleVia
        ) {
            toast("Invoice updated. Check the new details before continuing.");
            return;
        }
        setReview(fresh.data);
    }

    return (
        <section
            id="invoice-details"
            className="space-y-5 rounded-xl border p-5"
        >
            {paidAt && (
                <style>{`@media print {
                    body * { visibility: hidden; }
                    #invoice-details, #invoice-details * { visibility: visible; }
                    #invoice-details { position: absolute; inset: 0 auto auto 0; width: 100%; }
                }`}</style>
            )}
            <PageHeader title={paidAt ? "Payment receipt" : `Invoice #${id}`} />
            <div aria-live="polite">
                <p className="text-muted-foreground text-sm">
                    {paidAt ? "Invoice balance at review" : "Amount due"}
                </p>
                <p className="text-3xl font-semibold break-words tabular-nums">
                    {displayAmount(row.remaining)}{" "}
                    {assets.symbolOf(row.assetId)}
                </p>
            </div>
            <dl className="grid grid-cols-[auto_1fr] gap-x-4 gap-y-3 text-sm [&_dd]:text-right [&_dd]:break-words [&_dt]:text-muted-foreground">
                <dt>Status</dt>
                <dd role="status">{status}</dd>
                <dt>Payee</dt>
                <dd>
                    <AccountName account={row.poster} />
                </dd>
                {row.settleVia && (
                    <>
                        <dt>{paidAt ? "Settled via" : "Must settle via"}</dt>
                        <dd>
                            <AccountName account={row.settleVia} />
                        </dd>
                    </>
                )}
                <dt>Reference</dt>
                <dd>Invoice #{id}</dd>
                <dt>Memo</dt>
                <dd className="whitespace-pre-wrap">{row.memo || "—"}</dd>
                {paidAt ? (
                    <>
                        <dt>Payer</dt>
                        <dd>
                            <AccountName account={user} />
                        </dd>
                        <dt>Confirmed</dt>
                        <dd>{paidAt.toLocaleString()}</dd>
                    </>
                ) : (
                    <>
                        <dt>Billed to</dt>
                        <dd>
                            {isNamedAccount(row.counterparty) ? (
                                <AccountName account={row.counterparty} />
                            ) : (
                                "Anyone"
                            )}
                        </dd>
                        <dt>Expires</dt>
                        <dd>{formatExpiresAt(row.expiresAt)}</dd>
                    </>
                )}
                {row.amount !== row.remaining && (
                    <>
                        <dt>Invoice total</dt>
                        <dd>
                            {displayAmount(row.amount)}{" "}
                            {assets.symbolOf(row.assetId)}
                        </dd>
                    </>
                )}
            </dl>
            {paidAt ? (
                <Button className="print:hidden" onClick={() => window.print()}>
                    <Printer className="size-4" /> Print receipt
                </Button>
            ) : own ? (
                <p className="text-muted-foreground text-sm">
                    You issued this invoice.
                </p>
            ) : (
                open &&
                (assets.isError ? (
                    <QueryError
                        what="currencies"
                        onRetry={() => void assets.refetch()}
                    />
                ) : assets.isSuccess && !validAmount ? (
                    <p role="alert">Invoice amount or currency unavailable.</p>
                ) : (
                    <Button
                        className="w-full"
                        aria-haspopup="dialog"
                        disabled={!validAmount || invoice.isFetching}
                        onClick={() => void startReview(row)}
                    >
                        Review payment
                    </Button>
                ))
            )}
            {review && !paidAt && (
                <TransferDialog
                    open={open}
                    groupInvoice={review.groupId !== null}
                    onOpenChange={(next) => {
                        if (!next) setReview(null);
                    }}
                    prefill={{
                        requestId: review.id,
                        payee: review.poster,
                        amount: review.remaining,
                        fromAsset: review.assetId,
                        toAsset: review.assetId,
                        lastHop: review.settleVia ?? undefined,
                    }}
                    onPaid={() => {
                        setReceipt({
                            invoice: review,
                            confirmedAt: new Date(),
                        });
                    }}
                />
            )}
        </section>
    );
}
