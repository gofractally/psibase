import { useStore } from "@tanstack/react-form";
import { useEffect, useId, useState } from "react";

import {
    Dialog,
    DialogContent,
    DialogDescription,
    DialogFooter,
    DialogHeader,
    DialogTitle,
} from "@/components/ui/dialog";

import { AccountSuggestions } from "@/components/account-suggestions";
import { BalancePreview } from "@/components/balance-preview";
import { AssetField, ExpiresField } from "@/components/form-fields";
import { InvoiceQrDialog } from "@/components/invoice-qr-dialog";
import { QueryError } from "@/components/query-error";

import { usePreferredAsset } from "@/hooks/use-preferred-asset";
import { useRequests } from "@/hooks/use-tally-data";
import { useCreateRequest } from "@/hooks/use-tally-mutations";
import { amountPlaceholder, humanToRaw } from "@/lib/amount";
import { isNamedAccount } from "@/lib/contacts";
import {
    amountFieldValidator,
    existingAccountValidators,
    useAppForm,
} from "@/lib/form";
import {
    type Asset,
    type PayRequest,
    REQUEST_INVOICE,
    REQUEST_PLEASE_BOOK,
} from "@/lib/graphql";

import { useCurrentUser } from "@shared/hooks/use-current-user";
import { Button } from "@shared/shadcn/ui/button";

export type RequestPrefill = {
    kind?: number;
    counterparty?: string;
    assetId?: number;
    /** Human decimal. */
    amount?: string;
};

type RequestFields = {
    assets: Asset[];
    precisionOf: (id: number) => number;
    prefill?: RequestPrefill | null;
};

export function RequestDialog({
    open,
    onOpenChange,
    ...fields
}: RequestFields & {
    open: boolean;
    onOpenChange: (open: boolean) => void;
}) {
    const [qrInvoice, setQrInvoice] = useState<PayRequest | null>(null);

    return (
        <>
            {open && (
                <RequestForm
                    {...fields}
                    onDone={(invoice) => {
                        if (invoice) setQrInvoice(invoice);
                        onOpenChange(false);
                    }}
                />
            )}
            <InvoiceQrDialog
                open={qrInvoice !== null}
                onOpenChange={(qrOpen) => {
                    if (!qrOpen) setQrInvoice(null);
                }}
                request={qrInvoice}
                symbol={
                    fields.assets
                        .find((a) => a.id === qrInvoice?.assetId)
                        ?.symbol.toUpperCase() ?? ""
                }
            />
        </>
    );
}

// Mount one draft per opening. Callers can pass a new inline prefill on every
// render without resetting the fields or changing a currency mid-entry.
function RequestForm({
    assets,
    precisionOf,
    prefill,
    onDone,
}: RequestFields & { onDone: (invoice?: PayRequest) => void }) {
    const { data: user } = useCurrentUser();
    const suggestions = useId();
    const requests = useRequests();
    const create = useCreateRequest();
    const preferredId = usePreferredAsset(assets).assetId ?? undefined;
    const [awaitingQrAfterId, setAwaitingQrAfterId] = useState<number | null>(
        null,
    );
    const [initial] = useState(() => ({
        kind: prefill?.kind,
        counterparty: isNamedAccount(prefill?.counterparty)
            ? prefill.counterparty.trim()
            : "",
        assetId: prefill?.assetId ?? preferredId,
        amount: prefill?.amount?.trim() ?? "",
    }));
    const options = [
        {
            kind: REQUEST_INVOICE,
            label: "Ask for a payment",
            description: initial.counterparty
                ? `Send ${initial.counterparty} an invoice to pay in Tally.`
                : "Send an invoice for someone to pay in Tally.",
        },
        {
            kind: REQUEST_PLEASE_BOOK,
            label: "I already paid",
            description: `Ask ${initial.counterparty || "someone"} to confirm a payment or expense you covered outside Tally.`,
        },
    ];
    const locked = options.find((option) => option.kind === initial.kind);
    const precisionFor = (id: number | undefined) => {
        if (id === undefined || !assets.some((a) => a.id === id)) return;
        const precision = precisionOf(id);
        if (Number.isInteger(precision) && precision >= 0) return precision;
    };
    const form = useAppForm({
        defaultValues: {
            kind: locked?.kind ?? REQUEST_INVOICE,
            counterparty: initial.counterparty,
            assetId: initial.assetId,
            amount: initial.amount,
            memo: "",
            expiresAtSeconds: 0,
        },
        onSubmit: async ({ value }) => {
            const account = value.counterparty.trim();
            const assetId = value.assetId ?? preferredId;
            if (assetId === undefined || create.isPending) return;
            if (value.kind === REQUEST_PLEASE_BOOK && !isNamedAccount(account))
                return;

            // createRequest doesn't return an id. Only share a new invoice from
            // the refreshed list, never an older one with the same details.
            const lastId = requests.data?.reduce(
                (max, r) => Math.max(max, r.id),
                0,
            );
            try {
                await create.mutateAsync({
                    kind:
                        value.kind === REQUEST_INVOICE
                            ? "invoice"
                            : "please-book",
                    counterparty: account || undefined,
                    assetId,
                    amount: value.amount.trim(),
                    memo: value.memo.trim(),
                    expiresAtSeconds: value.expiresAtSeconds,
                });
            } catch {
                // The mutation shows the error. Keep the draft for correction.
                return;
            }
            if (value.kind === REQUEST_INVOICE && lastId !== undefined) {
                setAwaitingQrAfterId(lastId);
            } else {
                onDone();
            }
        },
    });

    const values = useStore(form.store, (s) => s.values);
    const submitting = useStore(form.store, (s) => s.isSubmitting);
    const busy = submitting || create.isPending;
    const accountMeta = useStore(form.store, (s) => s.fieldMeta.counterparty);
    const invoice = values.kind === REQUEST_INVOICE;
    const account = values.counterparty.trim();
    const accountReady =
        isNamedAccount(account) &&
        account !== user &&
        !accountMeta?.isValidating &&
        !accountMeta?.errors.length;
    const assetId = values.assetId ?? preferredId;
    const precision = precisionFor(assetId);
    const amount = values.amount.trim();
    const validateAmount =
        precision === undefined
            ? undefined
            : amountFieldValidator(precision, { allowZero: false });
    const ready =
        !!user &&
        (!invoice || !requests.isPending) &&
        (accountReady || (invoice && !account)) &&
        !!validateAmount &&
        !validateAmount({ value: amount });
    const partyLabel = invoice ? "Payer (optional)" : "Who should confirm?";

    useEffect(() => {
        if (awaitingQrAfterId === null || precision === undefined) return;
        const next = requests.data?.find(
            (r) =>
                r.id > awaitingQrAfterId &&
                r.poster === user &&
                r.kind === REQUEST_INVOICE &&
                r.assetId === assetId &&
                (isNamedAccount(r.counterparty) ? r.counterparty : "") ===
                    account &&
                r.memo === values.memo.trim() &&
                humanToRaw(r.amount, precision) ===
                    humanToRaw(amount, precision),
        );
        if (next) onDone(next);
    }, [
        awaitingQrAfterId,
        requests.data,
        user,
        assetId,
        account,
        values.memo,
        amount,
        precision,
        onDone,
    ]);

    const content =
        awaitingQrAfterId !== null ? (
            <>
                <DialogHeader>
                    <DialogTitle>Invoice created</DialogTitle>
                    <DialogDescription>
                        You can also share it from Outgoing in Requests.
                    </DialogDescription>
                </DialogHeader>
                {requests.isError ? (
                    <QueryError
                        what="the invoice link"
                        onRetry={() => void requests.refetch()}
                    />
                ) : (
                    <p role="status" className="text-muted-foreground text-sm">
                        Getting your link and QR code…
                    </p>
                )}
                <DialogFooter>
                    <Button type="button" onClick={() => onDone()}>
                        Close
                    </Button>
                </DialogFooter>
            </>
        ) : (
            <>
                <DialogHeader className="text-left">
                    <DialogTitle className="pr-6">
                        {locked?.label ?? "New request"}
                    </DialogTitle>
                    <DialogDescription>
                        {locked && `${locked.description} `}
                        {invoice
                            ? "No balances change until the invoice is paid."
                            : "No balances change unless they confirm."}
                    </DialogDescription>
                </DialogHeader>
                <form
                    className="grid min-w-0 grid-cols-1 gap-4"
                    onSubmit={(e) => {
                        e.preventDefault();
                        e.stopPropagation();
                        if (!ready || busy || form.state.isSubmitting) return;
                        void form.handleSubmit();
                    }}
                >
                    {!locked && (
                        <fieldset
                            className="grid min-w-0 gap-2"
                            disabled={busy}
                        >
                            <legend className="sr-only">
                                What do you need?
                            </legend>
                            {options.map((option) => (
                                <label
                                    key={option.kind}
                                    className="has-checked:border-primary has-checked:bg-primary/5 flex cursor-pointer items-start gap-3 rounded-lg border p-3 text-sm"
                                >
                                    <input
                                        type="radio"
                                        name="kind"
                                        className="accent-primary mt-0.5 size-4 shrink-0"
                                        aria-label={option.label}
                                        checked={values.kind === option.kind}
                                        onChange={() =>
                                            form.setFieldValue(
                                                "kind",
                                                option.kind,
                                            )
                                        }
                                    />
                                    <span>
                                        <span className="block font-medium">
                                            {option.label}
                                        </span>
                                        <span className="text-muted-foreground block text-xs leading-relaxed">
                                            {option.description}
                                        </span>
                                    </span>
                                </label>
                            ))}
                        </fieldset>
                    )}
                    {!initial.counterparty && (
                        <form.AppField
                            name="counterparty"
                            validators={existingAccountValidators({
                                optional: true,
                            })}
                            children={(field) => (
                                <field.TextField
                                    label={partyLabel}
                                    aria-label={partyLabel}
                                    list={suggestions}
                                    autoComplete="off"
                                    spellCheck={false}
                                    placeholder={
                                        invoice
                                            ? "Anyone with the link"
                                            : "Account name"
                                    }
                                    required={!invoice}
                                    disabled={busy}
                                    autoCapitalize="none"
                                    autoCorrect="off"
                                />
                            )}
                        />
                    )}
                    {!initial.counterparty && (
                        <AccountSuggestions id={suggestions} />
                    )}
                    {account && account === user && (
                        <p role="alert" className="text-destructive text-sm">
                            Choose someone other than yourself.
                        </p>
                    )}
                    <div className="grid min-w-0 grid-cols-[minmax(0,1fr)_7rem] items-start gap-3 sm:grid-cols-[minmax(0,1fr)_9rem]">
                        <form.AppField
                            name="amount"
                            validators={{
                                onChangeListenTo: ["assetId"],
                                onChange: ({ value, fieldApi }) => {
                                    const p = precisionFor(
                                        fieldApi.form.getFieldValue(
                                            "assetId",
                                        ) ?? preferredId,
                                    );
                                    if (!value.trim() || p === undefined)
                                        return;
                                    return amountFieldValidator(p, {
                                        allowZero: false,
                                    })({ value });
                                },
                                onSubmit: validateAmount,
                            }}
                            children={(field) => (
                                <field.TextField
                                    label="Amount"
                                    aria-label="Amount"
                                    inputMode="decimal"
                                    placeholder={
                                        precision === undefined
                                            ? ""
                                            : amountPlaceholder(precision)
                                    }
                                    disabled={busy}
                                    required
                                />
                            )}
                        />
                        <form.Field
                            name="assetId"
                            children={(field) => (
                                <AssetField
                                    label="Currency"
                                    assets={assets}
                                    value={assetId}
                                    disabled={
                                        busy ||
                                        (assetId !== undefined &&
                                            precision === undefined)
                                    }
                                    onChange={(id) => field.handleChange(id)}
                                />
                            )}
                        />
                    </div>
                    {assetId !== undefined && precision === undefined && (
                        <p role="alert" className="text-destructive text-sm">
                            This currency is unavailable.
                        </p>
                    )}
                    <form.AppField
                        name="memo"
                        children={(field) => (
                            <field.TextField
                                label="Memo (optional)"
                                aria-label="Memo (optional)"
                                placeholder="What’s this for?"
                                disabled={busy}
                            />
                        )}
                    />
                    <form.Field
                        name="expiresAtSeconds"
                        children={(field) => (
                            <ExpiresField
                                disabled={busy}
                                value={field.state.value}
                                onChange={(v) => field.handleChange(v)}
                            />
                        )}
                    />
                    {!invoice &&
                        ready &&
                        assetId !== undefined &&
                        precision !== undefined && (
                            <BalancePreview
                                account={account}
                                assetId={assetId}
                                delta={humanToRaw(amount, precision)}
                                afterLabel="If they confirm"
                            />
                        )}
                    <DialogFooter className="*:min-h-11 sm:*:min-h-9">
                        <Button
                            type="button"
                            variant="outline"
                            disabled={busy}
                            onClick={() => onDone()}
                        >
                            Cancel
                        </Button>
                        <form.AppForm>
                            <form.SubmitButton
                                labels={["Send request", "Sending…"]}
                                loading={create.isPending}
                                disabled={!ready}
                            />
                        </form.AppForm>
                    </DialogFooter>
                </form>
            </>
        );

    return (
        <Dialog open onOpenChange={(open) => !open && !busy && onDone()}>
            <DialogContent
                className="grid-cols-1 p-4 [overflow-wrap:anywhere] sm:max-w-md sm:p-6"
                showCloseButton={!busy}
            >
                {content}
            </DialogContent>
        </Dialog>
    );
}
