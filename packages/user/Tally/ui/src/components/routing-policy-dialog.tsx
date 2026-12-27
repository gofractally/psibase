import type { Asset, ForwardOffer } from "@/lib/graphql";

import { useStore } from "@tanstack/react-form";
import { useState } from "react";

import {
    Dialog,
    DialogContent,
    DialogDescription,
    DialogFooter,
    DialogHeader,
    DialogTitle,
} from "@/components/ui/dialog";

import { ExpiresField, amountUnit } from "@/components/form-fields";
import { PathForwardTrail } from "@/components/path-forward-trail";
import { QueryError } from "@/components/query-error";

import { useForwardOffers } from "@/hooks/use-tally-data";
import {
    useRemoveForwardOffer,
    useSetForwardOffer,
} from "@/hooks/use-tally-mutations";
import {
    MAX_HOP_FEE_PERCENT,
    MAX_HOP_FEE_PPM,
    MIN_PERCENT_STEP,
    amountFieldValidator,
    percentFieldValidator,
    percentStringToPpm,
    ppmToPercentInput,
    useAppForm,
} from "@/lib/form";

import { useCurrentUser } from "@shared/hooks/use-current-user";
import { Button } from "@shared/shadcn/ui/button";
import { Label } from "@shared/shadcn/ui/label";
import { Switch } from "@shared/shadcn/ui/switch";

export function RoutingPolicyDialog({
    asset,
    nextHop = "",
    onClose,
}: {
    asset: Asset;
    nextHop?: string;
    onClose: () => void;
}) {
    const offers = useForwardOffers();
    return (
        <Dialog
            open
            onOpenChange={(open) => {
                if (!open) onClose();
            }}
        >
            <DialogContent className="sm:max-w-lg">
                <DialogHeader>
                    <DialogTitle>Forwarding in {asset.symbol}</DialogTitle>
                    <DialogDescription>
                        {nextHop
                            ? `Set your terms for forwarding payments to ${nextHop}. Without custom terms, your ${asset.symbol} default applies.`
                            : "Let payments pass through you. Individual terms still apply when this default is off."}{" "}
                        Forwarding can change who owes you and who you owe.
                    </DialogDescription>
                </DialogHeader>
                {offers.isError ? (
                    <QueryError
                        what="forwarding terms"
                        onRetry={() => void offers.refetch()}
                    />
                ) : offers.isPending ? (
                    <p role="status">Loading forwarding terms…</p>
                ) : (
                    <ForwardingForm
                        key={`${asset.id}:${nextHop}`}
                        asset={asset}
                        nextHop={nextHop}
                        offers={offers.data}
                        onClose={onClose}
                    />
                )}
            </DialogContent>
        </Dialog>
    );
}

function ForwardingForm({
    asset,
    nextHop,
    offers,
    onClose,
}: {
    asset: Asset;
    nextHop: string;
    offers: ForwardOffer[];
    onClose: () => void;
}) {
    const { data: user } = useCurrentUser();
    const setOffer = useSetForwardOffer();
    const removeOffer = useRemoveForwardOffer();
    const { id: assetId, symbol, precision } = asset;
    // Snapshot the terms once so a background refetch can't overwrite a draft.
    const [initial] = useState(() => {
        const live = offers.filter(
            (p) =>
                p.assetId === assetId &&
                (!p.expiresAt || p.expiresAt * 1000 >= Date.now()),
        );
        const global = live.find((p) => p.isGlobal);
        const existing = nextHop
            ? live.find((p) => !p.isGlobal && p.nextHop === nextHop)
            : global;
        const terms = existing ?? global;
        return {
            enabled: !!existing,
            defaultOn: !!global,
            values: {
                fixed: terms?.feeFixed ?? "0",
                percent: ppmToPercentInput(terms?.feePpm ?? 0),
                expiresAtSeconds: terms?.expiresAt ?? 0,
                allowUnknown: terms?.allowUnknown ?? false,
            },
        };
    });
    const [enabled, setEnabled] = useState(initial.enabled);
    const canSave = enabled || initial.enabled;
    const pending = setOffer.isPending || removeOffer.isPending;
    const form = useAppForm({
        defaultValues: initial.values,
        onSubmit: async ({ value }) => {
            const terms = {
                assetId,
                feeFixed: value.fixed.trim(),
                feePpm: percentStringToPpm(value.percent, MAX_HOP_FEE_PPM),
                expiresAtSeconds: value.expiresAtSeconds,
                allowUnknown: value.allowUnknown,
            };
            setOffer.mutate(
                { nextHop: nextHop || undefined, ...terms },
                { onSuccess: onClose },
            );
        },
    });
    const values = useStore(form.store, (s) => s.values);
    const validateFixed = amountFieldValidator(precision, { allowZero: true });
    const validatePercent = percentFieldValidator(MAX_HOP_FEE_PERCENT);
    return (
        <form
            className="grid gap-4"
            onSubmit={(e) => {
                e.preventDefault();
                e.stopPropagation();
                if (pending || e.target !== e.currentTarget) return;
                if (enabled) void form.handleSubmit();
                else if (initial.enabled) {
                    removeOffer.mutate(
                        { nextHop: nextHop || undefined, assetId },
                        { onSuccess: onClose },
                    );
                }
            }}
        >
            <Label className="justify-between rounded-lg border p-3">
                {nextHop
                    ? `Custom terms for ${nextHop}`
                    : `Forward payments in ${symbol}`}
                <Switch
                    checked={enabled}
                    onCheckedChange={setEnabled}
                    disabled={pending}
                />
            </Label>
            {!enabled && nextHop && (
                <p className="text-muted-foreground text-sm">
                    Using your {symbol} default:{" "}
                    {initial.defaultOn ? "On" : "Off"}.
                </p>
            )}
            {enabled && (
                <fieldset className="grid min-w-0 gap-4" disabled={pending}>
                    <div className="grid gap-3 sm:grid-cols-2">
                        <form.AppField
                            name="fixed"
                            validators={{
                                onChange: validateFixed,
                                onSubmit: validateFixed,
                            }}
                        >
                            {(field) => (
                                <field.TextField
                                    label="Fixed fee"
                                    inputMode="decimal"
                                    endContent={amountUnit(symbol)}
                                />
                            )}
                        </form.AppField>
                        <form.AppField
                            name="percent"
                            validators={{
                                onChange: validatePercent,
                                onSubmit: validatePercent,
                            }}
                        >
                            {(field) => (
                                <field.TextField
                                    label="Percentage fee (%)"
                                    inputMode="decimal"
                                    min={0}
                                    max={MAX_HOP_FEE_PERCENT}
                                    step={MIN_PERCENT_STEP}
                                />
                            )}
                        </form.AppField>
                    </div>
                    <p className="text-muted-foreground text-sm">
                        You keep both fees on each payment you forward. Set both
                        to zero to forward for free.
                    </p>
                    <details>
                        <summary className="mb-2 cursor-pointer text-sm font-medium">
                            See an example
                        </summary>
                        <PathForwardTrail
                            hopFeeFixed={values.fixed}
                            hopFeePct={values.percent}
                            precision={precision}
                            symbol={symbol}
                            intermediate={user ?? "you"}
                            nextHop={nextHop || "bob"}
                        />
                    </details>
                    <form.Field name="expiresAtSeconds">
                        {(field) => (
                            <ExpiresField
                                value={field.state.value}
                                onChange={field.handleChange}
                            />
                        )}
                    </form.Field>
                    <form.AppField name="allowUnknown">
                        {(field) => (
                            <field.SwitchField
                                label="Allow new debts to people you haven’t offered credit"
                                description="If enabled, you could end up owing someone who offered you credit, even if you never offered them any."
                            />
                        )}
                    </form.AppField>
                </fieldset>
            )}
            <DialogFooter className="*:min-h-11 sm:*:min-h-9">
                <Button
                    type="button"
                    variant={canSave ? "outline" : "default"}
                    onClick={onClose}
                    disabled={pending}
                >
                    {canSave ? "Cancel" : "Done"}
                </Button>
                {canSave && (
                    <Button type="submit" disabled={pending}>
                        {pending
                            ? "Saving…"
                            : enabled
                              ? "Save forwarding"
                              : nextHop
                                ? "Use default"
                                : "Turn off forwarding"}
                    </Button>
                )}
            </DialogFooter>
        </form>
    );
}
