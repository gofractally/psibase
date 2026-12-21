import { useEffect } from "react";
import { useStore } from "@tanstack/react-form";

import { BalancePreview } from "@/components/balance-preview";
import { amountUnit } from "@/components/form-fields";
import { useBook } from "@/hooks/use-tally-mutations";
import { displayAmount, humanToRaw } from "@/lib/amount";
import { amountFieldValidator, useAppForm } from "@/lib/form";
import type { BookAuth } from "@/lib/graphql";

import { Button } from "@shared/shadcn/ui/button";
import {
    Dialog,
    DialogContent,
    DialogDescription,
    DialogFooter,
    DialogHeader,
    DialogTitle,
} from "@/components/ui/dialog";

function validateMemo({ value }: { value: string }) {
    return new TextEncoder().encode(value.trim()).length > 80
        ? "Keep the memo to 80 bytes or fewer"
        : undefined;
}

export function BookExpenseDialog({
    open,
    onOpenChange,
    auth,
    symbol,
    precision,
}: {
    open: boolean;
    onOpenChange: (open: boolean) => void;
    auth: BookAuth | null;
    symbol: string;
    precision: number;
}) {
    const book = useBook();
    const remaining = auth ? displayAmount(auth.remaining) : "0";
    const remainingRaw = humanToRaw(auth?.remaining ?? "0", precision);
    const validateAmount = ({ value }: { value: string }) => {
        const error = amountFieldValidator(precision, { allowZero: false })({
            value,
        });
        if (error) return error;
        if (auth?.expiresAt && auth.expiresAt * 1000 < Date.now()) {
            return "This permission has expired";
        }
        if (humanToRaw(value, precision) > remainingRaw) {
            return `Only ${remaining} ${symbol} is authorized`;
        }
    };

    const form = useAppForm({
        defaultValues: { amount: "", memo: "" },
        onSubmit: async ({ value }) => {
            if (!auth || book.isPending) return;
            await book.mutateAsync({
                debtor: auth.debtor,
                assetId: auth.assetId,
                amount: value.amount.trim(),
                memo: value.memo.trim(),
            });
            onOpenChange(false);
        },
    });
    const amount = useStore(form.store, (s) => s.values.amount);
    const submitting = useStore(form.store, (s) => s.isSubmitting);
    const busy = submitting || book.isPending;
    const ready = !validateAmount({ value: amount });

    useEffect(() => {
        if (open) form.reset();
    }, [form, open, auth?.debtor, auth?.creditor, auth?.assetId]);

    if (!auth) return null;

    return (
        <Dialog open={open} onOpenChange={(next) => !busy && onOpenChange(next)}>
            <DialogContent className="sm:max-w-md" showCloseButton={!busy}>
                <DialogHeader>
                    <DialogTitle>You paid for {auth.debtor}</DialogTitle>
                    <DialogDescription>
                        Record their share of an expense you covered. This adds to
                        what {auth.debtor} owes you right away. They’ve authorized
                        up to {remaining} {symbol} more.
                    </DialogDescription>
                </DialogHeader>
                <form
                    className="grid gap-4"
                    onKeyDown={(e) => {
                        if (
                            e.key === "Enter" &&
                            e.target instanceof HTMLInputElement
                        ) {
                            e.preventDefault();
                        }
                    }}
                    onSubmit={(e) => {
                        e.preventDefault();
                        e.stopPropagation();
                        if (!ready || busy || form.state.isSubmitting) return;
                        void form.handleSubmit();
                    }}
                >
                    <form.AppField
                        name="amount"
                        validators={{
                            onChange: validateAmount,
                            onSubmit: validateAmount,
                        }}
                        children={(field) => (
                            <field.TextField
                                label="Their share"
                                aria-label="Their share"
                                inputMode="decimal"
                                placeholder="0"
                                endContent={amountUnit(symbol)}
                                disabled={busy}
                                required
                            />
                        )}
                    />
                    <form.AppField
                        name="memo"
                        validators={{
                            onChange: validateMemo,
                            onSubmit: validateMemo,
                        }}
                        children={(field) => (
                            <field.TextField
                                label="Memo (optional)"
                                aria-label="Memo (optional)"
                                placeholder="Dinner, tickets…"
                                disabled={busy}
                            />
                        )}
                    />
                    {ready ? (
                        <BalancePreview
                            account={auth.debtor}
                            assetId={auth.assetId}
                            delta={humanToRaw(amount, precision)}
                        />
                    ) : null}
                    <DialogFooter>
                        <Button
                            type="button"
                            variant="outline"
                            disabled={busy}
                            onClick={() => onOpenChange(false)}
                        >
                            Cancel
                        </Button>
                        <form.AppForm>
                            <form.SubmitButton
                                labels={["Record expense", "Recording…"]}
                                disabled={!ready || busy}
                            />
                        </form.AppForm>
                    </DialogFooter>
                </form>
            </DialogContent>
        </Dialog>
    );
}
