import { useEffect } from "react";

import { AssetField, amountUnit } from "@/components/form-fields";
import { useForwardOffers } from "@/hooks/use-favor-data";
import {
    useCreateInvite,
    useRemoveCreditLine,
    useSetCreditLine,
    useSetGlobalForwardOffer,
} from "@/hooks/use-favor-mutations";
import { liveGlobalForward } from "@/lib/account-groups";
import { formatRawAmount } from "@/lib/amount";
import {
    amountFieldValidator,
    existingAccountValidators,
    useAppForm,
} from "@/lib/form";
import type { Asset, CreditLine } from "@/lib/graphql";
import { isPositiveAmount, rememberInviteToken } from "@/lib/invite";

import { Button } from "@shared/shadcn/ui/button";
import {
    Dialog,
    DialogContent,
    DialogDescription,
    DialogFooter,
    DialogHeader,
    DialogTitle,
} from "@shared/shadcn/ui/dialog";

export function CreditLineDialog({
    open,
    onOpenChange,
    assets,
    precisionOf,
    editing,
    prefillDebtor,
    prefillLimit,
    prefillDeplete,
    assetId: lockedAssetId,
    onInviteCreated,
    onSaved,
}: {
    open: boolean;
    onOpenChange: (open: boolean) => void;
    assets: Asset[];
    precisionOf: (id: number) => number;
    /** When set, update this line (debtor + asset fixed). */
    editing: CreditLine | null;
    /** Prefill debtor when creating a new line. */
    prefillDebtor?: string;
    /** Prefill the limit (human decimal) when creating a new line. */
    prefillLimit?: string;
    /** Prefill "shrink the limit with each draw" when creating a new line. */
    prefillDeplete?: boolean;
    /** Page currency. Hides the picker on a new line. */
    assetId?: number;
    /**
     * When set, leaving the account empty invites someone new instead of
     * offering a line to an existing account. Called with the new invite's id.
     */
    onInviteCreated?: (inviteId: number) => void;
    /** Called after a line or invite is saved, not when the dialog is cancelled. */
    onSaved?: () => void;
}) {
    const setLine = useSetCreditLine();
    const removeLine = useRemoveCreditLine();
    const setForward = useSetGlobalForwardOffer();
    // TODO: creating an invite costs a network fee (refunded when the invite
    // is revoked or removed). Show the cost in this dialog.
    const createInvite = useCreateInvite();
    const { data: forwardOffers = [] } = useForwardOffers();
    const nowSec = Math.floor(Date.now() / 1000);
    const isEdit = !!editing;
    const allowInvite = !isEdit && !!onInviteCreated;

    const form = useAppForm({
        defaultValues: {
            debtor: "",
            assetId: undefined as number | undefined,
            limit: "100",
            deplete: false,
            allowForward: true,
            deposit: "",
        },
        onSubmit: async ({ value }) => {
            const debtor = isEdit ? editing!.debtor : value.debtor.trim();
            const assetId = isEdit ? editing!.assetId : value.assetId;
            if (assetId === undefined) return;

            if (!debtor) {
                if (!allowInvite) return;
                const created = await createInvite.mutateAsync({
                    assetId,
                    limit: value.limit.trim(),
                    depleteOnDebit: value.deplete,
                    deposit: value.deposit.trim() || "0",
                });
                rememberInviteToken(created.inviteId, created.inviteToken);
                onOpenChange(false);
                onSaved?.();
                onInviteCreated?.(created.inviteId);
                return;
            }

            await setLine.mutateAsync({
                debtor,
                assetId,
                limit: value.limit.trim(),
                depleteOnDebit: value.deplete,
            });
            if (
                value.allowForward &&
                !liveGlobalForward(forwardOffers, assetId, nowSec)
            ) {
                await setForward.mutateAsync({
                    assetId,
                    feeFixed: "0",
                    feePercentPpm: 0,
                    expiresAtSeconds: 0,
                    allowUnknown: false,
                });
            }
            onOpenChange(false);
            onSaved?.();
        },
    });

    useEffect(() => {
        if (!open) return;
        if (editing) {
            form.reset({
                debtor: editing.debtor,
                assetId: editing.assetId,
                limit: formatRawAmount(
                    editing.limit,
                    precisionOf(editing.assetId),
                ).replace(/,/g, ""),
                deplete: editing.depleteOnDebit,
                deposit: "",
                allowForward: !liveGlobalForward(
                    forwardOffers,
                    editing.assetId,
                    nowSec,
                ),
            });
        } else {
            form.reset({
                debtor: prefillDebtor ?? "",
                assetId: lockedAssetId,
                limit: prefillLimit ?? "100",
                deplete: prefillDeplete ?? false,
                allowForward: true,
                deposit: "",
            });
        }
        // eslint-disable-next-line react-hooks/exhaustive-deps
    }, [
        open,
        editing,
        precisionOf,
        prefillDebtor,
        prefillLimit,
        prefillDeplete,
        lockedAssetId,
    ]);

    const lockedSymbol =
        lockedAssetId === undefined
            ? undefined
            : assets.find((a) => a.id === lockedAssetId)?.symbol.toUpperCase();

    const editSymbol =
        isEdit && editing
            ? (assets.find((a) => a.id === editing.assetId)?.symbol.toUpperCase() ??
              `#${editing.assetId}`)
            : null;

    return (
        <Dialog open={open} onOpenChange={onOpenChange}>
            <DialogContent className="sm:max-w-md">
                <DialogHeader>
                    <DialogTitle>
                        {isEdit
                            ? `Edit credit line · ${editing!.debtor} · ${editSymbol}`
                            : "Offer a credit line"}
                    </DialogTitle>
                    <DialogDescription>
                        {isEdit
                            ? `Update limit or revolving terms for ${editing!.debtor} in ${editSymbol}. A zero limit still keeps them as a known counterparty (needed if they may hold a claim on you). Remove the line to drop that.`
                            : `Set how much${lockedSymbol ? ` ${lockedSymbol}` : ""} they may draw against you. A zero limit still keeps the line.`}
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
                    {!isEdit ? (
                        <>
                            <form.AppField
                                name="debtor"
                                validators={existingAccountValidators({
                                    optional: allowInvite,
                                })}
                                children={(field) => (
                                    <field.TextField
                                        label="Who can draw"
                                        placeholder={
                                            allowInvite
                                                ? "account, or leave empty to invite someone new"
                                                : "account"
                                        }
                                        required={!allowInvite}
                                    />
                                )}
                            />
                            {lockedAssetId === undefined ? (
                                <form.Field
                                    name="assetId"
                                    children={(field) => (
                                        <AssetField
                                            assets={assets}
                                            value={field.state.value}
                                            onChange={(id) =>
                                                field.handleChange(id)
                                            }
                                        />
                                    )}
                                />
                            ) : null}
                        </>
                    ) : null}
                    <form.Subscribe
                        selector={(s) => s.values}
                        children={(values) => {
                            const inviting =
                                allowInvite && !values.debtor.trim();
                            const aid = isEdit
                                ? editing!.assetId
                                : values.assetId;
                            const symbol = assets
                                .find((asset) => asset.id === aid)
                                ?.symbol.toUpperCase();
                            // An invite needs a real limit, unless it carries a
                            // deposit. A line may be zero.
                            const validator =
                                aid !== undefined
                                    ? amountFieldValidator(precisionOf(aid), {
                                          allowZero:
                                              !inviting ||
                                              isPositiveAmount(values.deposit),
                                      })
                                    : undefined;
                            const depositValidator =
                                aid !== undefined
                                    ? amountFieldValidator(precisionOf(aid), {
                                          allowEmpty: true,
                                      })
                                    : undefined;
                            return (
                                <>

                                    <form.AppField
                                        name="limit"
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
                                                label="Limit"
                                                inputMode="decimal"
                                                required
                                                endContent={amountUnit(symbol)}
                                            />
                                        )}
                                    />
                                    {inviting ? (
                                        <form.AppField
                                            name="deposit"
                                            validators={
                                                depositValidator
                                                    ? {
                                                          onChange:
                                                              depositValidator,
                                                          onSubmit:
                                                              depositValidator,
                                                      }
                                                    : undefined
                                            }
                                            children={(field) => (
                                                <field.TextField
                                                    label="You owe them (optional)"
                                                    description="Something they gave you. They start with a claim on you, booked when they claim the invite. Leave the limit at 0 for a deposit only."
                                                    inputMode="decimal"
                                                    placeholder="0"
                                                    endContent={amountUnit(symbol)}
                                                />
                                            )}
                                        />
                                    ) : null}
                                </>
                            );
                        }}
                    />
                    <form.AppField
                        name="deplete"
                        children={(field) => (
                            <field.CheckboxField label="Shrink the limit with each draw" />
                        )}
                    />
                    <form.Subscribe
                        selector={(s) => ({
                            assetId: isEdit ? editing!.assetId : s.values.assetId,
                            inviting:
                                allowInvite && !s.values.debtor.trim(),
                        })}
                        children={({ assetId, inviting }) => {
                            // Forwarding needs an account. An invite has none yet.
                            if (inviting) return null;
                            const already = liveGlobalForward(
                                forwardOffers,
                                assetId,
                                nowSec,
                            );
                            if (already) {
                                return (
                                    <p className="text-muted-foreground text-xs">
                                        Forwarding is already on for this
                                        asset.
                                    </p>
                                );
                            }
                            return (
                                <form.AppField
                                    name="allowForward"
                                    children={(field) => (
                                        <field.CheckboxField label="Forward friends' payments" />
                                    )}
                                />
                            );
                        }}
                    />
                    {isEdit && editing ? (
                        <p className="text-muted-foreground text-xs">
                            Current line exposure:{" "}
                            <span className="text-foreground font-mono tabular-nums">
                                {formatRawAmount(
                                    editing.exposure,
                                    precisionOf(editing.assetId),
                                )}
                            </span>
                            {editing.depleteOnDebit ? (
                                <>
                                    . Remaining:{" "}
                                    <span className="text-foreground font-mono tabular-nums">
                                        {formatRawAmount(
                                            editing.remaining,
                                            precisionOf(editing.assetId),
                                        )}
                                    </span>{" "}
                                    (repay does not restore it)
                                </>
                            ) : (
                                ". Limit should stay ≥ exposure for revolving lines."
                            )}
                        </p>
                    ) : null}
                    <DialogFooter>
                        {isEdit ? (
                            <Button
                                type="button"
                                variant="destructive"
                                disabled={removeLine.isPending}
                                onClick={() => {
                                    removeLine.mutate(
                                        {
                                            debtor: editing!.debtor,
                                            assetId: editing!.assetId,
                                        },
                                        {
                                            onSuccess: () =>
                                                onOpenChange(false),
                                        },
                                    );
                                }}
                            >
                                {removeLine.isPending
                                    ? "Removing…"
                                    : "Remove line"}
                            </Button>
                        ) : null}
                        <Button
                            type="button"
                            variant="outline"
                            onClick={() => onOpenChange(false)}
                        >
                            Cancel
                        </Button>
                        <form.Subscribe
                            selector={(s) => s.values}
                            children={(values) => {
                                const assetId = isEdit
                                    ? editing!.assetId
                                    : values.assetId;
                                const inviting =
                                    allowInvite && !values.debtor.trim();
                                const debtorOk = isEdit
                                    ? true
                                    : allowInvite || !!values.debtor.trim();
                                return (
                                    <form.AppForm>
                                        <form.SubmitButton
                                            labels={
                                                isEdit
                                                    ? [
                                                          "Update credit line",
                                                          "Saving…",
                                                      ]
                                                    : inviting
                                                      ? [
                                                            "Create invite",
                                                            "Creating…",
                                                        ]
                                                      : [
                                                            "Save credit line",
                                                            "Saving…",
                                                        ]
                                            }
                                            loading={
                                                setLine.isPending ||
                                                setForward.isPending ||
                                                createInvite.isPending
                                            }
                                            disabled={
                                                assetId === undefined ||
                                                !debtorOk
                                            }
                                        />
                                    </form.AppForm>
                                );
                            }}
                        />
                    </DialogFooter>
                </form>
            </DialogContent>
        </Dialog>
    );
}
