import { useEffect } from "react";

import { AssetField, amountUnit } from "@/components/form-fields";
import { useCreateInvite, useDeposit } from "@/hooks/use-favor-mutations";
import {
    amountPlaceholder,
    isUnitDefault,
    unitAmount,
} from "@/lib/amount";
import {
    amountFieldValidator,
    existingAccountValidators,
    useAppForm,
} from "@/lib/form";
import type { Asset } from "@/lib/graphql";
import { rememberInviteToken } from "@/lib/invite";

import { Button } from "@shared/shadcn/ui/button";
import {
    Dialog,
    DialogContent,
    DialogDescription,
    DialogFooter,
    DialogHeader,
    DialogTitle,
} from "@shared/shadcn/ui/dialog";

/**
 * Book a deposit (you receive funds as debtor). `initialAccount` is the
 * depositor when the caller already knows them, and the field stays hidden.
 *
 * With `onInviteCreated`, leaving the account empty makes an invite instead:
 * whoever claims it first is owed the amount. Nothing is booked until then.
 */
export function NewDepositLoanDialog({
    open,
    onOpenChange,
    assets,
    precisionOf,
    initialAccount,
    assetId: lockedAssetId,
    onInviteCreated,
}: {
    open: boolean;
    onOpenChange: (open: boolean) => void;
    assets: Asset[];
    precisionOf: (id: number) => number;
    initialAccount?: string;
    /** Page currency. Hides the picker. */
    assetId?: number;
    /**
     * When set, an empty account invites someone new instead. Called with the
     * new invite's id.
     */
    onInviteCreated?: (inviteId: number) => void;
}) {
    const deposit = useDeposit();
    const createInvite = useCreateInvite();
    const allowInvite = !!onInviteCreated;
    const lockedDepositor = initialAccount?.trim() || undefined;
    const lockedSymbol =
        lockedAssetId === undefined
            ? undefined
            : assets.find((a) => a.id === lockedAssetId)?.symbol.toUpperCase();
    const received = lockedSymbol ?? "something";
    const amountFor = (assetId: number | undefined) =>
        assetId === undefined ? "1" : unitAmount(precisionOf(assetId));

    const form = useAppForm({
        defaultValues: {
            depositor: "",
            assetId: lockedAssetId,
            amount: amountFor(lockedAssetId),
            line: "",
        },
        onSubmit: async ({ value }) => {
            const depositor = (lockedDepositor ?? value.depositor).trim();
            if (value.assetId === undefined) return;
            if (!depositor) {
                if (!allowInvite) return;
                const created = await createInvite.mutateAsync({
                    assetId: value.assetId,
                    limit: value.line.trim() || "0",
                    depleteOnDebit: false,
                    deposit: value.amount.trim(),
                });
                rememberInviteToken(created.inviteId, created.inviteToken);
                onOpenChange(false);
                onInviteCreated?.(created.inviteId);
                return;
            }
            await new Promise<void>((resolve, reject) => {
                deposit.mutate(
                    {
                        depositor,
                        assetId: value.assetId!,
                        amount: value.amount.trim(),
                    },
                    {
                        onSuccess: () => {
                            onOpenChange(false);
                            resolve();
                        },
                        onError: (e: Error) => reject(e),
                    },
                );
            });
        },
    });

    useEffect(() => {
        if (!open) return;
        form.reset({
            depositor: initialAccount?.trim() ?? "",
            assetId: lockedAssetId,
            amount: amountFor(lockedAssetId),
            line: "",
        });
        // eslint-disable-next-line react-hooks/exhaustive-deps
    }, [open, initialAccount, lockedAssetId]);

    return (
        <Dialog open={open} onOpenChange={onOpenChange}>
            <DialogContent className="sm:max-w-md">
                <DialogHeader>
                    <DialogTitle>Record a deposit</DialogTitle>
                    <DialogDescription>
                        {lockedDepositor
                            ? `You received ${received} from ${lockedDepositor}, so you owe them. Overlapping claims net on their own.`
                            : allowInvite
                              ? `You received ${received}, so you owe the person who gave it. Leave the account empty if they are not on Favor yet: you get a link, and whoever claims it first is owed this. Nothing is booked until then.`
                              : `You received ${received}, so you owe the person who gave it. Overlapping claims net on their own.`}
                    </DialogDescription>
                </DialogHeader>
                <form
                    className="grid gap-4"
                    onSubmit={(e) => {
                        e.preventDefault();
                        e.stopPropagation();
                        void form.handleSubmit();
                    }}
                >
                    {!lockedDepositor ? (
                        <form.AppField
                            name="depositor"
                            validators={existingAccountValidators({
                                optional: allowInvite,
                            })}
                            children={(field) => (
                                <field.TextField
                                    label="Who holds the asset"
                                    placeholder={
                                        allowInvite
                                            ? "account, or leave empty to invite someone new"
                                            : "account"
                                    }
                                    required={!allowInvite}
                                />
                            )}
                        />
                    ) : null}
                    {lockedAssetId === undefined ? (
                        <form.Field
                            name="assetId"
                            children={(field) => (
                                <AssetField
                                    assets={assets}
                                    value={field.state.value}
                                    onChange={(id) => {
                                        field.handleChange(id);
                                        const current = String(
                                            form.state.values.amount ?? "",
                                        );
                                        if (isUnitDefault(current)) {
                                            form.setFieldValue(
                                                "amount",
                                                amountFor(id),
                                            );
                                        }
                                    }}
                                />
                            )}
                        />
                    ) : null}
                    <div className="grid gap-2">
                        <form.Subscribe
                            selector={(s) => s.values.assetId}
                            children={(assetId) => {
                                const symbol = assets
                                    .find((asset) => asset.id === assetId)
                                    ?.symbol.toUpperCase();
                                return (
                                <form.AppField
                                    name="amount"
                                    validators={
                                        assetId !== undefined
                                            ? {
                                                  onChange:
                                                      amountFieldValidator(
                                                          precisionOf(assetId),
                                                          {
                                                              allowZero: false,
                                                          },
                                                      ),
                                                  onSubmit:
                                                      amountFieldValidator(
                                                          precisionOf(assetId),
                                                          {
                                                              allowZero: false,
                                                          },
                                                      ),
                                              }
                                            : undefined
                                    }
                                    children={(field) => (
                                        <field.TextField
                                            label="Amount"
                                            inputMode="decimal"
                                            required
                                            placeholder={
                                                assetId !== undefined
                                                    ? amountPlaceholder(
                                                          precisionOf(assetId),
                                                      )
                                                    : undefined
                                            }
                                            endContent={amountUnit(symbol)}
                                        />
                                    )}
                                />
                                );
                            }}
                        />

                    </div>
                    <form.Subscribe
                        selector={(s) => ({
                            inviting:
                                allowInvite &&
                                !lockedDepositor &&
                                !s.values.depositor.trim(),
                            assetId: s.values.assetId,
                        })}
                        children={({ inviting, assetId }) => {
                            if (!inviting) return null;
                            const symbol = assets
                                .find((asset) => asset.id === assetId)
                                ?.symbol.toUpperCase();
                            const validator =
                                assetId !== undefined
                                    ? amountFieldValidator(
                                          precisionOf(assetId),
                                          { allowEmpty: true },
                                      )
                                    : undefined;
                            return (
                                <>
                                    <form.AppField
                                        name="line"
                                        validators={
                                            validator
                                                ? {
                                                      onChange: validator,
                                                      onSubmit: validator,
                                                  }
                                                : undefined
                                        }
                                        children={(field) => (
                                            <field.TextField
                                                label="Also offer a credit line (optional)"
                                                description="Let them owe you up to this much, on top of what you owe them."
                                                inputMode="decimal"
                                                placeholder="0"
                                                endContent={amountUnit(symbol)}
                                            />
                                        )}
                                    />
                                    <p className="text-xs text-amber-800 dark:text-amber-300">
                                        Treat the link like cash. Whoever claims
                                        it first is owed this, so hand it over
                                        in person or revoke it if it goes
                                        astray.
                                    </p>
                                </>
                            );
                        }}
                    />
                    <DialogFooter>
                        <Button
                            type="button"
                            variant="outline"
                            onClick={() => onOpenChange(false)}
                        >
                            Cancel
                        </Button>
                        <form.Subscribe
                            selector={(s) => ({
                                assetId: s.values.assetId,
                                inviting:
                                    allowInvite &&
                                    !lockedDepositor &&
                                    !s.values.depositor.trim(),
                            })}
                            children={({ assetId, inviting }) => (
                                <form.AppForm>
                                    <form.SubmitButton
                                        labels={
                                            inviting
                                                ? ["Create invite", "Creating…"]
                                                : ["Book deposit", "Booking…"]
                                        }
                                        loading={
                                            deposit.isPending ||
                                            createInvite.isPending
                                        }
                                        disabled={assetId === undefined}
                                    />
                                </form.AppForm>
                            )}
                        />
                    </DialogFooter>
                </form>
            </DialogContent>
        </Dialog>
    );
}
