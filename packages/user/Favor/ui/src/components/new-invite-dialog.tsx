import { useEffect } from "react";

import { AssetField, amountUnit } from "@/components/form-fields";
import { useCreateInvite } from "@/hooks/use-favor-mutations";
import { amountFieldValidator, useAppForm } from "@/lib/form";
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

export function NewInviteDialog({
    open,
    onOpenChange,
    assets,
    precisionOf,
    assetId: lockedAssetId,
    onCreated,
}: {
    open: boolean;
    onOpenChange: (open: boolean) => void;
    assets: Asset[];
    precisionOf: (id: number) => number;
    /** Page currency. Hides the picker. */
    assetId?: number;
    onCreated: (inviteId: number) => void;
}) {
    const createInvite = useCreateInvite();

    const form = useAppForm({
        defaultValues: {
            assetId: lockedAssetId as number | undefined,
            limit: "100",
            deplete: false,
        },
        onSubmit: async ({ value }) => {
            if (value.assetId === undefined) return;
            const created = await createInvite.mutateAsync({
                assetId: value.assetId,
                limit: value.limit.trim(),
                depleteOnDebit: value.deplete,
            });
            rememberInviteToken(created.inviteId, created.inviteToken);
            onOpenChange(false);
            onCreated(created.inviteId);
        },
    });

    useEffect(() => {
        if (!open) return;
        form.reset({
            assetId: lockedAssetId,
            limit: "100",
            deplete: false,
        });
        // eslint-disable-next-line react-hooks/exhaustive-deps
    }, [open, lockedAssetId]);

    return (
        <Dialog open={open} onOpenChange={onOpenChange}>
            <DialogContent className="sm:max-w-md">
                <DialogHeader>
                    <DialogTitle>Invite someone new</DialogTitle>
                    <DialogDescription>
                        Anyone with the link can join Favor and create a new
                        account. When they claim it, you extend them this
                        credit line.
                    </DialogDescription>
                </DialogHeader>
                {/* TODO: creating an invite costs a network fee (refunded when
                    the invite is revoked or removed). Show the cost here. */}
                <form
                    className="grid gap-4"
                    onSubmit={(e) => {
                        e.preventDefault();
                        e.stopPropagation();
                        void form.handleSubmit();
                    }}
                >
                    {lockedAssetId === undefined ? (
                        <form.Field
                            name="assetId"
                            children={(field) => (
                                <AssetField
                                    assets={assets}
                                    value={field.state.value}
                                    onChange={(id) => field.handleChange(id)}
                                />
                            )}
                        />
                    ) : null}
                    <form.Subscribe
                        selector={(s) => s.values.assetId}
                        children={(assetId) => {
                            const symbol = assets
                                .find((a) => a.id === assetId)
                                ?.symbol.toUpperCase();
                            const validator =
                                assetId !== undefined
                                    ? amountFieldValidator(
                                          precisionOf(assetId),
                                          { allowZero: false },
                                      )
                                    : undefined;
                            return (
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
                                            label="Credit limit"
                                            inputMode="decimal"
                                            required
                                            endContent={amountUnit(symbol)}
                                        />
                                    )}
                                />
                            );
                        }}
                    />
                    <form.AppField
                        name="deplete"
                        children={(field) => (
                            <field.CheckboxField label="Shrink the limit with each draw" />
                        )}
                    />
                    <DialogFooter>
                        <Button
                            type="button"
                            variant="secondary"
                            onClick={() => onOpenChange(false)}
                        >
                            Cancel
                        </Button>
                        <form.AppForm>
                            <form.SubmitButton
                                labels={["Create invite", "Creating…"]}
                            />
                        </form.AppForm>
                    </DialogFooter>
                </form>
            </DialogContent>
        </Dialog>
    );
}
