import { useEffect } from "react";

import { AssetField, amountUnit } from "@/components/form-fields";
import { useForwardOffers } from "@/hooks/use-favor-data";
import {
    useCreateInvite,
    useDeposit,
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

/**
 * Add a deposit, a credit line, or both, for one account. With an account,
 * the line and the deposit are booked directly. With none (and
 * `onInviteCreated`), they ride on an invite for whoever claims it. Editing an
 * existing line is the same dialog, line only. `lineOnly` offers just the
 * credit line, for a caller that only needs one.
 */
export function DepositOrCreditLineDialog({
    open,
    onOpenChange,
    assets,
    precisionOf,
    editing,
    prefillDebtor,
    prefillLimit,
    prefillDeplete,
    assetId: lockedAssetId,
    lineOnly = false,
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
    /** Offer only a credit line: no deposit field, and a limit is required. */
    lineOnly?: boolean;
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
    const bookDeposit = useDeposit();
    const { data: forwardOffers = [] } = useForwardOffers();
    const nowSec = Math.floor(Date.now() / 1000);
    const isEdit = !!editing;
    const allowInvite = !isEdit && !!onInviteCreated;
    const showDeposit = !isEdit && !lineOnly;
    // Editing, or offering only a line, needs a limit. Otherwise it is optional.
    const limitRequired = isEdit || lineOnly;

    const form = useAppForm({
        defaultValues: {
            debtor: "",
            assetId: undefined as number | undefined,
            limit: "",
            deplete: false,
            allowForward: true,
            deposit: "",
        },
        onSubmit: async ({ value }) => {
            const debtor = isEdit ? editing!.debtor : value.debtor.trim();
            const assetId = isEdit ? editing!.assetId : value.assetId;
            if (assetId === undefined) return;
            const limit = value.limit.trim();
            const deposit = value.deposit.trim();
            // A new entry may be a line, a deposit, or both. Editing is a line.
            const wantsLine = isEdit || limit !== "";
            const wantsDeposit = showDeposit && isPositiveAmount(deposit);

            if (!debtor) {
                if (!allowInvite) return;
                const created = await createInvite.mutateAsync({
                    assetId,
                    limit: limit || "0",
                    depleteOnDebit: value.deplete,
                    deposit: deposit || "0",
                });
                rememberInviteToken(created.inviteId, created.inviteToken);
                onOpenChange(false);
                onSaved?.();
                onInviteCreated?.(created.inviteId);
                return;
            }

            if (wantsLine) {
                await setLine.mutateAsync({
                    debtor,
                    assetId,
                    limit,
                    depleteOnDebit: value.deplete,
                });
            }
            // You received something from them, so you owe them. It nets on
            // its own against anything they owed you.
            if (wantsDeposit) {
                await bookDeposit.mutateAsync({
                    depositor: debtor,
                    assetId,
                    amount: deposit,
                });
            }
            if (
                wantsLine &&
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
                limit: prefillLimit ?? "",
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
                            : lineOnly
                              ? "Offer a credit line"
                              : "Deposit or credit line"}
                    </DialogTitle>
                    <DialogDescription>
                        {isEdit
                            ? `Update limit or revolving terms for ${editing!.debtor} in ${editSymbol}. A zero limit still keeps them as a known counterparty (needed if they may hold a claim on you). Remove the line to drop that.`
                            : lineOnly
                              ? `Set how much${lockedSymbol ? ` ${lockedSymbol}` : ""} they may owe you. A zero limit still keeps them as a known counterparty.`
                              : `Record a deposit you owe them, offer a line so they can owe you${lockedSymbol ? ` ${lockedSymbol}` : ""}, or both.${allowInvite ? " Leave the account empty to invite someone new." : ""}`}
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
                                        label="Account"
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
                            // A new entry may leave the limit empty (deposit
                            // only). A line may be zero. Editing needs a limit.
                            const validator =
                                aid !== undefined
                                    ? amountFieldValidator(precisionOf(aid), {
                                          allowEmpty: !limitRequired,
                                      })
                                    : undefined;
                            const depositValidator =
                                aid !== undefined
                                    ? amountFieldValidator(precisionOf(aid), {
                                          allowEmpty: true,
                                          allowZero: false,
                                      })
                                    : undefined;
                            return (
                                <>
                                    {showDeposit ? (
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
                                                    label="Deposit: you owe them (optional)"
                                                    description={
                                                        inviting
                                                            ? "Something they gave you. They start with a claim on you, booked when they claim the invite."
                                                            : "Something they gave you. You owe them this once it is saved, and it nets against anything they owed you."
                                                    }
                                                    inputMode="decimal"
                                                    placeholder="0"
                                                    endContent={amountUnit(symbol)}
                                                />
                                            )}
                                        />
                                    ) : null}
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
                                                label={
                                                    limitRequired
                                                        ? "Limit"
                                                        : "Credit line: they may owe you up to (optional)"
                                                }
                                                description={
                                                    limitRequired
                                                        ? undefined
                                                        : "Leave empty for no line."
                                                }
                                                inputMode="decimal"
                                                required={limitRequired}
                                                placeholder={
                                                    limitRequired ? undefined : "0"
                                                }
                                                endContent={amountUnit(symbol)}
                                            />
                                        )}
                                    />
                                </>
                            );
                        }}
                    />
                    <form.Subscribe
                        selector={(s) => s.values.limit.trim() !== ""}
                        children={(hasLimit) =>
                            isEdit || hasLimit ? (
                                <form.AppField
                                    name="deplete"
                                    children={(field) => (
                                        <field.CheckboxField label="Shrink the limit with each draw" />
                                    )}
                                />
                            ) : null
                        }
                    />
                    <form.Subscribe
                        selector={(s) => ({
                            assetId: isEdit ? editing!.assetId : s.values.assetId,
                            inviting:
                                allowInvite && !s.values.debtor.trim(),
                            hasLimit: isEdit || s.values.limit.trim() !== "",
                        })}
                        children={({ assetId, inviting, hasLimit }) => {
                            // Forwarding needs an account and a line. An invite
                            // has no account yet, and a deposit alone needs none.
                            if (inviting || !hasLimit) return null;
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
                                const limit = values.limit.trim();
                                const depositSet = isPositiveAmount(
                                    values.deposit,
                                );
                                // An invite needs a real line or a deposit. A
                                // known account may also get a zero line.
                                const hasSomething = isEdit
                                    ? true
                                    : lineOnly
                                      ? limit !== ""
                                      : inviting
                                      ? isPositiveAmount(limit) || depositSet
                                      : limit !== "" || depositSet;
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
                                                      : ["Save", "Saving…"]
                                            }
                                            loading={
                                                setLine.isPending ||
                                                setForward.isPending ||
                                                createInvite.isPending ||
                                                bookDeposit.isPending
                                            }
                                            disabled={
                                                assetId === undefined ||
                                                !debtorOk ||
                                                !hasSomething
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
