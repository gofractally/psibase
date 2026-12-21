import { useStore } from "@tanstack/react-form";
import { Handshake } from "lucide-react";
import { useEffect } from "react";

import { amountUnit } from "@/components/form-fields";

import { useAssetMap } from "@/hooks/use-assets";
import { useSaveContact } from "@/hooks/use-save-contact";
import { useTallyContacts } from "@/hooks/use-tally-contacts";
import { useSetBookAuth, useSetCreditLine } from "@/hooks/use-tally-mutations";
import { displayAmount } from "@/lib/amount";
import { amountFieldValidator, useAppForm } from "@/lib/form";
import { type PendingReciprocal, isPositiveAmount } from "@/lib/invite";

import { Button } from "@shared/shadcn/ui/button";
import {
    Card,
    CardContent,
    CardDescription,
    CardHeader,
    CardTitle,
} from "@shared/shadcn/ui/card";

export function ReciprocateLineForm({
    terms,
    onDone,
    skipLine = false,
}: {
    terms: PendingReciprocal;
    onDone: () => void;
    /** True when a line back already exists — nickname only. */
    skipLine?: boolean;
}) {
    const { inviter, assetId, limit, depleteOnDebit, deposit } = terms;
    const { symbolOf, precisionOf } = useAssetMap();
    const setLine = useSetCreditLine();
    const setBookAuth = useSetBookAuth();
    const saveContact = useSaveContact("/invite");
    const { isContact, hasReadPermission, isLoading } =
        useTallyContacts("/invite");
    const alreadyContact = hasReadPermission && isContact(inviter);
    const symbol = symbolOf(assetId);
    const hasLine = isPositiveAmount(limit);
    const hasExpense = isPositiveAmount(deposit);
    const validateLimit = amountFieldValidator(precisionOf(assetId), {
        allowZero: false,
    });

    const finish = async (nickname: string) => {
        if (!alreadyContact && nickname.trim()) {
            await saveContact.mutateAsync({ account: inviter, nickname });
        }
        onDone();
    };
    const form = useAppForm({
        defaultValues: {
            nickname: "",
            offerCredit: false,
            limit: hasLine ? limit : "",
            deplete: hasLine && depleteOnDebit,
            allowBook: false,
        },
        onSubmit: async ({ value }) => {
            if (!skipLine && value.offerCredit) {
                const amount = value.limit.trim();
                if (validateLimit({ value: amount })) return;
                await setLine.mutateAsync({
                    debtor: inviter,
                    assetId,
                    limit: amount,
                    depleteOnDebit: value.deplete,
                });
                if (value.allowBook) {
                    await setBookAuth.mutateAsync({
                        creditor: inviter,
                        assetId,
                        remaining: amount,
                        expiresAtSeconds: 0,
                    });
                }
            }
            await finish(value.nickname);
        },
    });
    const values = useStore(form.store, (s) => s.values);
    const submitting = useStore(form.store, (s) => s.isSubmitting);
    const busy =
        submitting ||
        setLine.isPending ||
        setBookAuth.isPending ||
        saveContact.isPending;
    const offering = !skipLine && values.offerCredit;
    const credit = values.limit.trim();
    const validLimit = !validateLimit({ value: credit });
    const permissionLimit = validLimit
        ? `${credit} ${symbol}`
        : "the limit above";
    const submitLabel = !offering
        ? "Continue"
        : values.allowBook
          ? "Offer credit and allow expenses"
          : "Offer credit";

    useEffect(() => {
        form.reset();
    }, [form, inviter, assetId, limit, depleteOnDebit, deposit]);

    useEffect(() => {
        if (skipLine && !isLoading && alreadyContact && !busy) onDone();
    }, [skipLine, isLoading, alreadyContact, busy, onDone]);

    return (
        <Card className="mx-auto mt-4 w-full max-w-md">
            <CardHeader>
                <div className="mx-auto">
                    <Handshake className="h-12 w-12" />
                </div>
                <CardTitle>
                    {skipLine ? `Add ${inviter} to People?` : "Invite claimed"}
                </CardTitle>
                <CardDescription>
                    {hasLine
                        ? `${inviter} offered you up to ${displayAmount(limit)} ${symbol} in credit. `
                        : null}
                    {hasExpense
                        ? `${inviter} recorded that they owe you ${displayAmount(deposit)} ${symbol} for an expense. `
                        : null}
                    {skipLine
                        ? "You already offer them credit."
                        : "You can continue without offering credit in return."}
                </CardDescription>
            </CardHeader>
            <CardContent>
                {skipLine && (isLoading || alreadyContact) ? (
                    <p className="text-muted-foreground text-sm">Loading…</p>
                ) : (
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
                            if (busy || form.state.isSubmitting) return;
                            void form.handleSubmit();
                        }}
                    >
                        {!alreadyContact ? (
                            <form.AppField
                                name="nickname"
                                children={(field) => (
                                    <field.TextField
                                        label={`Nickname for ${inviter} (optional)`}
                                        aria-label={`Nickname for ${inviter}`}
                                        autoComplete="nickname"
                                        description="A nickname saves them to People."
                                        disabled={busy}
                                    />
                                )}
                            />
                        ) : null}
                        {!skipLine ? (
                            <form.AppField
                                name="offerCredit"
                                listeners={{
                                    onChange: ({ value }) => {
                                        if (value) return;
                                        form.resetField("limit");
                                        form.resetField("deplete");
                                        form.resetField("allowBook");
                                    },
                                }}
                                children={(field) => (
                                    <field.CheckboxField
                                        label={
                                            hasLine
                                                ? "Offer credit back"
                                                : "Offer credit"
                                        }
                                        description={`Let ${inviter} owe you up to a limit you choose. This won’t change your balance.`}
                                        disabled={busy}
                                    />
                                )}
                            />
                        ) : null}
                        {offering ? (
                            <div className="grid gap-4 rounded-lg border p-4">
                                <form.AppField
                                    name="limit"
                                    validators={{
                                        onChange: validateLimit,
                                        onSubmit: validateLimit,
                                    }}
                                    listeners={{
                                        onChange: () =>
                                            form.resetField("allowBook"),
                                    }}
                                    children={(field) => (
                                        <field.TextField
                                            label={`Credit limit for ${inviter}`}
                                            aria-label={`Credit limit for ${inviter}`}
                                            inputMode="decimal"
                                            endContent={amountUnit(symbol)}
                                            required
                                            disabled={busy}
                                        />
                                    )}
                                />
                                <form.AppField
                                    name="deplete"
                                    children={(field) => (
                                        <field.CheckboxField
                                            label="Reduce the credit budget with each use"
                                            description="If checked, repayments won’t restore used credit."
                                            disabled={busy}
                                        />
                                    )}
                                />
                                <form.AppField
                                    name="allowBook"
                                    children={(field) => (
                                        <field.CheckboxField
                                            label={`Also let ${inviter} record expenses you owe them`}
                                            description={`This separate permission lets them add up to ${permissionLimit} to what you owe without asking again. It has no expiry.`}
                                            disabled={busy || !validLimit}
                                        />
                                    )}
                                />
                            </div>
                        ) : null}
                        <div className="flex flex-col-reverse gap-2 sm:flex-row sm:justify-end">
                            {skipLine || offering ? (
                                <Button
                                    type="button"
                                    variant="outline"
                                    disabled={busy}
                                    onClick={() => {
                                        if (skipLine) onDone();
                                        else void finish(values.nickname);
                                    }}
                                >
                                    {skipLine ? "Not now" : "Skip credit"}
                                </Button>
                            ) : null}
                            <form.AppForm>
                                <form.SubmitButton
                                    labels={[submitLabel, "Saving…"]}
                                    disabled={busy || (offering && !validLimit)}
                                />
                            </form.AppForm>
                        </div>
                    </form>
                )}
            </CardContent>
        </Card>
    );
}
