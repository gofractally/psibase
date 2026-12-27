import type { Asset, CreditLine } from "@/lib/graphql";

import { useStore } from "@tanstack/react-form";
import { useId } from "react";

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
import { AssetField, amountUnit } from "@/components/form-fields";
import { QueryError } from "@/components/query-error";

import { useConfirm } from "@/hooks/use-confirm";
import { useCreditLines } from "@/hooks/use-tally-data";
import {
    useCreateInvite,
    useDeposit,
    useRemoveCreditLine,
    useSetCreditLine,
} from "@/hooks/use-tally-mutations";
import { displayAmount, humanToRaw } from "@/lib/amount";
import {
    amountFieldValidator,
    existingAccountValidators,
    useAppForm,
} from "@/lib/form";
import { isPositiveAmount, rememberInviteToken } from "@/lib/invite";

import { useCurrentUser } from "@shared/hooks/use-current-user";
import { Button } from "@shared/shadcn/ui/button";

export type EntryMode = "record" | "credit" | "invite";

type EntryDialogProps = {
    open: boolean;
    onOpenChange: (open: boolean) => void;
    mode: EntryMode;
    assets: Asset[];
    precisionOf: (id: number) => number;
    /** In credit mode, edit this line with the account and currency fixed. */
    editing: CreditLine | null;
    prefillDebtor?: string;
    prefillLimit?: string;
    prefillDeplete?: boolean;
    /** The page's selected currency, if any. Otherwise show a picker. */
    assetId?: number;
    /** The link is ready to share by id when this is called. */
    onInviteCreated?: (inviteId: number) => void;
    onSaved?: () => void;
};

const copy = {
    record: {
        title: "Record an expense",
        description:
            "Someone paid you or covered an expense for you outside Tally. This reduces what they owe you or adds to what you owe them.",
        action: "Record expense",
    },
    credit: {
        title: "Offer credit",
        description:
            "Set how much they can owe you. Offering credit doesn’t change your balance with them.",
        action: "Offer credit",
    },
    invite: {
        title: "Invite someone",
        description:
            "Include an expense they covered for you, starting credit, or both. Enter at least one amount greater than zero.",
        action: "Create invite link",
    },
};

export function EntryDialog(props: EntryDialogProps) {
    if (!props.open) return null;
    const line = props.mode === "credit" ? props.editing : null;
    // Start a fresh draft for a new purpose or person, not for a new callback
    // or a refreshed copy of the same line.
    const key = [
        props.mode,
        line ? "edit" : "new",
        props.mode === "invite" ? "" : (line?.debtor ?? props.prefillDebtor),
        line?.assetId ?? props.assetId,
    ].join(":");
    return <EntryForm key={key} {...props} editing={line} />;
}

function EntryForm({
    open,
    onOpenChange,
    mode,
    assets,
    precisionOf,
    editing,
    prefillDebtor,
    prefillLimit,
    prefillDeplete,
    assetId,
    onInviteCreated,
    onSaved,
}: EntryDialogProps) {
    const { data: user } = useCurrentUser();
    const suggestions = useId();
    const credit = useCreditLines();
    const deposit = useDeposit();
    const setLine = useSetCreditLine();
    const removeLine = useRemoveCreditLine();
    const createInvite = useCreateInvite();
    const { confirm, confirmDialog } = useConfirm();
    const pending =
        deposit.isPending ||
        setLine.isPending ||
        removeLine.isPending ||
        createInvite.isPending;
    const recording = mode === "record";
    const inviting = mode === "invite";
    const checkCredit = mode === "credit" && !editing;
    const currency = editing?.assetId ?? assetId;
    const symbolOf = (id: number) =>
        assets.find((a) => a.id === id)?.symbol.toUpperCase() ?? `#${id}`;
    const defaults = {
        account: inviting ? "" : (editing?.debtor ?? prefillDebtor ?? ""),
        assetId: currency,
        amount: "",
        limit: recording ? "" : (editing?.limit ?? prefillLimit ?? ""),
        deplete: editing?.depleteOnDebit ?? prefillDeplete ?? false,
    };

    function hasInputs({ account, amount, limit }: typeof defaults) {
        if (inviting)
            return isPositiveAmount(amount) || isPositiveAmount(limit);
        const name = account.trim();
        if (!name || name === user) return false;
        // A known account can have a zero limit. An expense must be positive.
        return recording ? isPositiveAmount(amount) : limit.trim() !== "";
    }

    const saved = () => {
        onOpenChange(false);
        onSaved?.();
    };
    const form = useAppForm({
        defaultValues: defaults,
        onSubmit: async ({ value }) => {
            const { assetId, deplete } = value;
            if (pending || assetId === undefined || !hasInputs(value)) return;
            const name = value.account.trim();
            const amount = value.amount.trim();
            const limit = value.limit.trim();
            switch (mode) {
                case "record":
                    await deposit.mutateAsync({
                        depositor: name,
                        assetId,
                        amount,
                    });
                    break;
                case "credit":
                    if (checkCredit) {
                        // Offering credit replaces any line in this direction, even a zero limit.
                        const fresh = await credit.refetch();
                        if (!fresh.isSuccess || fresh.fetchStatus !== "idle")
                            return;
                        const current = fresh.data.find(
                            (l) =>
                                l.creditor === user &&
                                l.debtor === name &&
                                l.assetId === assetId,
                        );
                        if (current) {
                            const symbol = symbolOf(assetId);
                            const effect = deplete
                                ? current.depleteOnDebit
                                    ? "Repayments still won’t refill the remaining budget."
                                    : "Repayments will no longer restore used credit."
                                : current.depleteOnDebit
                                  ? "Repayments will now restore used credit."
                                  : "Repayments will still restore used credit.";
                            const ok = await confirm({
                                title: `Update ${name}’s credit?`,
                                description: `This replaces the current limit of ${displayAmount(current.limit)} ${symbol} with ${displayAmount(limit)} ${symbol}. ${effect}`,
                                confirmLabel: "Update credit",
                                cancelLabel: "Keep current terms",
                            });
                            if (!ok) return;
                        }
                    }
                    await setLine.mutateAsync({
                        debtor: name,
                        assetId,
                        limit,
                        depleteOnDebit: deplete,
                    });
                    break;
                case "invite": {
                    const invite = await createInvite.mutateAsync({
                        assetId,
                        limit: limit || "0",
                        depleteOnDebit: isPositiveAmount(limit) && deplete,
                        deposit: amount || "0",
                    }).catch(() => undefined);
                    // The mutation already showed the error. Keep the inputs for retry.
                    if (!invite) return;
                    const { inviteId, inviteToken } = invite;
                    rememberInviteToken(inviteId, inviteToken);
                    saved();
                    onInviteCreated?.(inviteId);
                    return;
                }
            }
            saved();
        },
    });

    const values = useStore(form.store, (s) => s.values);
    const valid = useStore(form.store, (s) => s.isValid && !s.isValidating);
    const submitting = useStore(form.store, (s) => s.isSubmitting);
    const busy = submitting || pending;
    const { assetId: aid, amount, limit } = values;
    const name = values.account.trim();
    const symbol = aid === undefined ? undefined : symbolOf(aid);
    const ready =
        aid !== undefined &&
        hasInputs(values) &&
        valid &&
        (!checkCredit || credit.isSuccess);
    const { title, description, action } = copy[mode];
    const accountLabel = recording ? "Who paid?" : "Who can owe you?";
    const expenseLabel = inviting
        ? "Expense they covered (optional)"
        : "How much did they pay?";
    const limitLabel = inviting
        ? "Starting credit limit (optional)"
        : "Credit limit";
    const showTerms =
        mode === "credit" || (inviting && isPositiveAmount(limit));

    function amountValidators(field: "amount" | "limit") {
        const validate = (input: { value: string }) => {
            const id = form.getFieldValue("assetId");
            if (id === undefined) return;
            return amountFieldValidator(precisionOf(id), {
                allowEmpty: inviting,
                allowZero: field === "limit",
            })(input);
        };
        return {
            onChangeListenTo: ["assetId" as const],
            onChange: validate,
            onSubmit: validate,
        };
    }

    const remove = async () => {
        if (!editing || busy) return;
        const ok = await confirm({
            title: `Remove ${editing.debtor}’s ${symbol} credit line?`,
            description:
                "They won’t be able to use this credit anymore. Your existing balance won’t change.",
            confirmLabel: "Remove line",
            cancelLabel: "Keep line",
            destructive: true,
        });
        if (!ok) return;
        removeLine.mutate(
            { debtor: editing.debtor, assetId: editing.assetId },
            { onSuccess: () => onOpenChange(false) },
        );
    };

    return (
        <Dialog
            open={open}
            onOpenChange={(next) => !busy && onOpenChange(next)}
        >
            <DialogContent className="sm:max-w-md" showCloseButton={!busy}>
                <DialogHeader>
                    <DialogTitle>
                        {editing ? `Edit credit for ${editing.debtor}` : title}
                    </DialogTitle>
                    <DialogDescription>
                        {editing
                            ? "Set the limit to zero to stop new borrowing. Changing or removing this line won’t change your balance."
                            : description}
                    </DialogDescription>
                </DialogHeader>
                <form
                    className="grid gap-4"
                    onKeyDown={(e) => {
                        if (
                            e.key === "Enter" &&
                            e.target instanceof HTMLInputElement &&
                            e.target.form === e.currentTarget
                        ) {
                            e.preventDefault();
                        }
                    }}
                    onSubmit={(e) => {
                        e.preventDefault();
                        e.stopPropagation();
                        if (e.target !== e.currentTarget || !ready || busy)
                            return;
                        if (form.state.isSubmitting) return;
                        void form.handleSubmit();
                    }}
                >
                    <fieldset disabled={busy} className="grid min-w-0 gap-4">
                        {!inviting && !editing ? (
                            <form.AppField
                                name="account"
                                validators={existingAccountValidators()}
                                children={(field) => (
                                    <field.TextField
                                        label={accountLabel}
                                        aria-label={accountLabel}
                                        list={suggestions}
                                        autoComplete="off"
                                        placeholder="Account name"
                                        autoCapitalize="none"
                                        autoCorrect="off"
                                        spellCheck={false}
                                        required
                                    />
                                )}
                            />
                        ) : null}
                        {!inviting && !editing && (
                            <AccountSuggestions id={suggestions} />
                        )}
                        {name && name === user ? (
                            <p
                                role="alert"
                                className="text-destructive text-sm"
                            >
                                Enter someone else’s account.
                            </p>
                        ) : null}
                        {currency === undefined ? (
                            <form.Field
                                name="assetId"
                                children={(field) => (
                                    <AssetField
                                        label="Currency"
                                        assets={assets}
                                        value={field.state.value}
                                        onChange={(id) =>
                                            field.handleChange(id)
                                        }
                                    />
                                )}
                            />
                        ) : null}
                        {recording || inviting ? (
                            <form.AppField
                                name="amount"
                                validators={amountValidators("amount")}
                                children={(field) => (
                                    <field.TextField
                                        label={expenseLabel}
                                        aria-label={expenseLabel}
                                        description={
                                            inviting
                                                ? "You’ll owe them this amount when they claim the link."
                                                : undefined
                                        }
                                        inputMode="decimal"
                                        placeholder="0"
                                        endContent={amountUnit(symbol)}
                                        required={recording}
                                    />
                                )}
                            />
                        ) : null}
                        {!recording ? (
                            <form.AppField
                                name="limit"
                                validators={amountValidators("limit")}
                                children={(field) => (
                                    <field.TextField
                                        label={limitLabel}
                                        aria-label={limitLabel}
                                        description={
                                            inviting
                                                ? "They can owe you up to this much. Claiming the link doesn’t put them in debt."
                                                : undefined
                                        }
                                        inputMode="decimal"
                                        placeholder="0"
                                        endContent={amountUnit(symbol)}
                                        required={!inviting}
                                    />
                                )}
                            />
                        ) : null}
                        {showTerms ? (
                            <form.AppField
                                name="deplete"
                                children={(field) => (
                                    <field.CheckboxField
                                        label="Reduce the credit budget with each use"
                                        description="If checked, repayments won’t restore used credit."
                                    />
                                )}
                            />
                        ) : null}
                    </fieldset>
                    {checkCredit && credit.isError && (
                        <QueryError
                            what="your credit limits"
                            onRetry={() => void credit.refetch()}
                        />
                    )}
                    {recording && ready && aid !== undefined ? (
                        <BalancePreview
                            account={name}
                            assetId={aid}
                            delta={-humanToRaw(amount, precisionOf(aid))}
                        />
                    ) : null}
                    {editing ? (
                        <p className="text-muted-foreground text-sm">
                            {editing.debtor} currently owes you{" "}
                            {displayAmount(editing.exposure)} {symbol}.
                            {editing.depleteOnDebit
                                ? ` ${displayAmount(editing.remaining)} ${symbol} left in their budget. Raising the limit won’t refill it.`
                                : null}
                        </p>
                    ) : null}
                    {inviting ? (
                        <p className="bg-muted rounded-lg p-3 text-sm">
                            Share privately. The first person to claim the link
                            gets these terms. Creating the link costs a network
                            fee.
                        </p>
                    ) : null}
                    <DialogFooter className="*:min-h-11 sm:*:min-h-9">
                        {editing ? (
                            <Button
                                type="button"
                                variant="destructive"
                                disabled={busy}
                                onClick={() => void remove()}
                            >
                                {removeLine.isPending
                                    ? "Removing…"
                                    : "Remove line"}
                            </Button>
                        ) : null}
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
                                labels={[
                                    editing ? "Save changes" : action,
                                    inviting ? "Creating…" : "Saving…",
                                ]}
                                disabled={!ready || busy}
                            />
                        </form.AppForm>
                    </DialogFooter>
                </form>
            </DialogContent>
            {confirmDialog}
        </Dialog>
    );
}
