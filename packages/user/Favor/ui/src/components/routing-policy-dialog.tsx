import { useEffect, useLayoutEffect, useMemo, useState } from "react";

import {
    AssetField,
    ExpiresField,
    UsingGlobalSettingsOverlay,
    amountUnit,
} from "@/components/form-fields";
import { PathForwardTrail } from "@/components/path-forward-trail";
import { useForwardOffers } from "@/hooks/use-favor-data";
import {
    useRemoveForwardOffer,
    useRemoveGlobalForwardOffer,
    useSetForwardOffer,
    useSetGlobalForwardOffer,
} from "@/hooks/use-favor-mutations";
import { amountPlaceholder, displayAmount } from "@/lib/amount";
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
import type { Asset, ForwardOffer } from "@/lib/graphql";

import { useCurrentUser } from "@shared/hooks/use-current-user";
import { cn } from "@shared/lib/utils";
import { Button } from "@shared/shadcn/ui/button";
import {
    Dialog,
    DialogContent,
    DialogDescription,
    DialogFooter,
    DialogHeader,
    DialogTitle,
} from "@shared/shadcn/ui/dialog";

export type RoutingPolicyPrefill = {
    /** Next-hop creditor → open **specific** dialog. Omit for **global**. */
    creditor?: string;
    assetId?: number;
};

type FeeFields = {
    assetId: number | undefined;
    hopFeeFixed: string;
    hopFeePct: string;

    expiresAtSeconds: number;
    allowUnknown: boolean;
};

const defaultFees = (assetId?: number): FeeFields => ({
    assetId,
    hopFeeFixed: "0",
    hopFeePct: "0",

    expiresAtSeconds: 0,
    // Off unless the user opts in: by default only people you already know
    // (a line to them, or a debt to them) can be your next hop.
    allowUnknown: false,
});

function offerLive(p: ForwardOffer, nowSec: number): boolean {
    return p.expiresAt === 0 || p.expiresAt >= nowSec;
}

function feesFromOffer(p: ForwardOffer): FeeFields {
    return {
        assetId: p.assetId,
        hopFeeFixed: displayAmount(p.feeFixed),
        hopFeePct: ppmToPercentInput(p.feePercentPpm),

        expiresAtSeconds: p.expiresAt,
        allowUnknown: p.allowUnknown,
    };
}

function feePayload(value: FeeFields) {
    return {
        assetId: value.assetId!,
        feeFixed: value.hopFeeFixed.trim(),
        feePercentPpm: percentStringToPpm(value.hopFeePct, MAX_HOP_FEE_PPM),

        expiresAtSeconds: value.expiresAtSeconds,
        allowUnknown: value.allowUnknown,
    };
}

const hopFeeValidators = {
    onChange: percentFieldValidator(MAX_HOP_FEE_PERCENT),
    onSubmit: percentFieldValidator(MAX_HOP_FEE_PERCENT),
};




/**
 * Path-forward offer. Global (header) or specific next hop (account row).
 */
export function RoutingPolicyDialog({
    open,
    onOpenChange,
    assets,
    prefill,
}: {
    open: boolean;
    onOpenChange: (open: boolean) => void;
    assets: Asset[];
    prefill?: RoutingPolicyPrefill | null;
}) {
    const nextHop = prefill?.creditor?.trim() ?? "";
    const isSpecific = !!nextHop;

    const { data: user } = useCurrentUser();
    const intermediate = user?.trim() || "you";

    const { data: offers = [], isSuccess: offersReady } = useForwardOffers();
    const setGlobal = useSetGlobalForwardOffer();
    const setSpecific = useSetForwardOffer();
    const removeGlobal = useRemoveGlobalForwardOffer();
    const removeSpecific = useRemoveForwardOffer();

    const precisionOf = (id: number) =>
        assets.find((a) => a.id === id)?.precision ?? 0;

    const [nowSec, setNowSec] = useState(() => Math.floor(Date.now() / 1000));
    useEffect(() => {
        if (open) setNowSec(Math.floor(Date.now() / 1000));
    }, [open]);

    const existingSpecific = useMemo(() => {
        if (!nextHop) return undefined;
        const matches = offers.filter(
            (p) =>
                !p.isGlobal &&
                p.nextHop === nextHop &&
                offerLive(p, nowSec) &&
                (prefill?.assetId === undefined ||
                    p.assetId === prefill.assetId),
        );
        if (prefill?.assetId !== undefined) {
            return matches.find((p) => p.assetId === prefill.assetId);
        }
        return matches[0];
    }, [offers, nextHop, prefill?.assetId, nowSec]);

    const liveGlobalByAsset = useMemo(() => {
        const map = new Map<number, ForwardOffer>();
        for (const p of offers) {
            if (p.isGlobal && offerLive(p, nowSec)) {
                map.set(p.assetId, p);
            }
        }
        return map;
    }, [offers, nowSec]);

    const existingGlobal = useMemo(() => {
        if (isSpecific) return undefined;
        if (prefill?.assetId !== undefined) {
            return liveGlobalByAsset.get(prefill.assetId);
        }
        return liveGlobalByAsset.values().next().value;
    }, [isSpecific, prefill?.assetId, liveGlobalByAsset]);

    const globalForm = useAppForm({
        defaultValues: {
            enabled: false,
            ...defaultFees(prefill?.assetId),
        },
        onSubmit: async ({ value }) => {
            const assetId = value.assetId ?? prefill?.assetId;
            if (assetId === undefined) return;

            if (!value.enabled) {
                await new Promise<void>((resolve, reject) => {
                    removeGlobal.mutate(
                        { assetId },
                        {
                            onSuccess: () => {
                                onOpenChange(false);
                                resolve();
                            },
                            onError: (e: Error) => reject(e),
                        },
                    );
                });
                return;
            }

            await new Promise<void>((resolve, reject) => {
                setGlobal.mutate(feePayload({ ...value, assetId }), {
                    onSuccess: () => {
                        onOpenChange(false);
                        resolve();
                    },
                    onError: (e: Error) => reject(e),
                });
            });
        },
    });

    const specificForm = useAppForm({
        defaultValues: {
            enabled: false,
            ...defaultFees(prefill?.assetId),
        },
        onSubmit: async ({ value }) => {
            const assetId = prefill?.assetId;
            if (assetId === undefined) return;

            if (!value.enabled) {
                await new Promise<void>((resolve, reject) => {
                    removeSpecific.mutate(
                        { nextHop, assetId },
                        {
                            onSuccess: () => {
                                onOpenChange(false);
                                resolve();
                            },
                            onError: (e: Error) => reject(e),
                        },
                    );
                });
                return;
            }

            await new Promise<void>((resolve, reject) => {
                setSpecific.mutate(
                    { nextHop, ...feePayload({ ...value, assetId }) },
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

    // Load on open, not on every offer refetch, so a background refresh does
    // not wipe an edit. keepDefaultValues: FormApi.update reapplies hook
    // defaultValues when they differ and the form is untouched, and reset()
    // clears touched. Without the flag, the next update turns Enabled off.
    useLayoutEffect(() => {
        if (!open || !offersReady) return;
        const keep = { keepDefaultValues: true } as const;
        if (isSpecific) {
            if (existingSpecific) {
                specificForm.reset(
                    {
                        enabled: true,
                        ...feesFromOffer(existingSpecific),
                    },
                    keep,
                );
            } else {
                const globalOffer =
                    prefill?.assetId !== undefined
                        ? liveGlobalByAsset.get(prefill.assetId)
                        : undefined;
                specificForm.reset(
                    {
                        enabled: false,
                        ...(globalOffer
                            ? feesFromOffer(globalOffer)
                            : defaultFees(prefill?.assetId)),
                    },
                    keep,
                );
            }
        } else if (existingGlobal) {
            globalForm.reset(
                {
                    enabled: true,
                    ...feesFromOffer(existingGlobal),
                },
                keep,
            );
        } else {
            globalForm.reset(
                {
                    enabled: false,
                    ...defaultFees(prefill?.assetId),
                },
                keep,
            );
        }
        // eslint-disable-next-line react-hooks/exhaustive-deps
    }, [open, offersReady]);

    if (isSpecific) {
        const pending = setSpecific.isPending || removeSpecific.isPending;
        return (
            <Dialog open={open} onOpenChange={onOpenChange}>
                <DialogContent className="sm:max-w-lg">
                    <DialogHeader>
                        <DialogTitle>Forwarding</DialogTitle>
                        <DialogDescription>
                            Forward payments to{" "}
                            <strong>{nextHop}</strong>
                            {prefill?.assetId !== undefined ? (
                                <>
                                    {" "}
                                    in{" "}
                                    <strong>
                                        {assets
                                            .find(
                                                (a) =>
                                                    a.id === prefill.assetId,
                                            )
                                            ?.symbol.toUpperCase() ??
                                            `#${prefill.assetId}`}
                                    </strong>
                                </>
                            ) : null}
                            . You can set this up before they give you a credit
                            line, but a forwarded payment still needs one, or a
                            debt they owe you. Your forwarding fee applies.
                        </DialogDescription>
                    </DialogHeader>
                    <form
                        className="grid gap-4"
                        onSubmit={(e) => {
                            e.preventDefault();
                            e.stopPropagation();
                            if (!specificForm.state.values.enabled) {
                                const assetId = prefill?.assetId;
                                if (assetId === undefined || !nextHop) return;
                                removeSpecific.mutate(
                                    { nextHop, assetId },
                                    {
                                        onSuccess: () => onOpenChange(false),
                                    },
                                );
                                return;
                            }
                            void specificForm.handleSubmit();
                        }}
                    >
                        <specificForm.AppField
                            name="enabled"
                            children={(field) => (
                                <field.SwitchField
                                    label={`Offer for ${nextHop}`}
                                />
                            )}
                        />

                        <specificForm.Subscribe
                            selector={(s) => s.values.enabled}
                            children={(enabled) => {
                                const assetId = prefill?.assetId;
                                const precision =
                                    assetId !== undefined
                                        ? precisionOf(assetId)
                                        : 0;
                                const symbol =
                                    assetId !== undefined
                                        ? assets
                                              .find((a) => a.id === assetId)
                                              ?.symbol.toUpperCase()
                                        : undefined;
                                const locked = !enabled;
                                const globalOffer =
                                    assetId !== undefined
                                        ? liveGlobalByAsset.get(assetId)
                                        : undefined;
                                const usingGlobal =
                                    locked &&
                                    !!globalOffer &&
                                    !existingSpecific;
                                return (
                                    <UsingGlobalSettingsOverlay
                                        active={usingGlobal}
                                    >
                                    <div className="grid gap-5">
                                        <div
                                            className={cn(
                                                "grid gap-2 transition-opacity duration-200 sm:grid-cols-2 sm:gap-3",
                                                locked && "opacity-40",
                                            )}
                                        >
                                            <specificForm.AppField
                                                name="hopFeeFixed"
                                                validators={{
                                                    onChange:
                                                        amountFieldValidator(
                                                            precision,
                                                            { allowZero: true },
                                                        ),
                                                    onSubmit:
                                                        amountFieldValidator(
                                                            precision,
                                                            { allowZero: true },
                                                        ),
                                                }}
                                                children={(field) => (
                                                    <field.TextField
                                                        label="Fee fixed"
                                                        inputMode="decimal"
                                                        placeholder={amountPlaceholder(
                                                            precision,
                                                        )}
                                                        disabled={locked}
                                                    />
                                                )}
                                            />
                                            <specificForm.AppField
                                                name="hopFeePct"
                                                validators={hopFeeValidators}
                                                children={(field) => (
                                                    <field.TextField
                                                        label="Fee %"
                                                        inputMode="decimal"
                                                        description="Kept when you forward a payment to this person."
                                                        min={0}
                                                        max={
                                                            MAX_HOP_FEE_PERCENT
                                                        }
                                                        step={MIN_PERCENT_STEP}
                                                        disabled={locked}
                                                    />
                                                )}
                                            />
                                        </div>
                                        <specificForm.Subscribe
                                            selector={(s) => ({
                                                hopFeeFixed:
                                                    s.values.hopFeeFixed,
                                                hopFeePct: s.values.hopFeePct,
                                            })}
                                            children={({
                                                hopFeeFixed,
                                                hopFeePct,
                                            }) => (
                                                <PathForwardTrail
                                                    hopFeeFixed={hopFeeFixed}
                                                    hopFeePct={hopFeePct}
                                                    precision={precision}
                                                    symbol={symbol}
                                                    intermediate={intermediate}
                                                    nextHop={nextHop}
                                                />
                                            )}
                                        />
                                        <div
                                            className={cn(
                                                "grid gap-5 transition-opacity duration-200",
                                                locked && "opacity-40",
                                            )}
                                        >
                                        <specificForm.Field
                                            name="expiresAtSeconds"
                                            children={(field) => (
                                                <ExpiresField
                                                    value={field.state.value}
                                                    onChange={(v) =>
                                                        field.handleChange(v)
                                                    }
                                                    disabled={locked}
                                                />
                                            )}
                                        />

                                        <specificForm.AppField
                                            name="allowUnknown"
                                            children={(field) => (
                                                <field.SwitchField
                                                    label="Allow unknown next hop"
                                                    description="If off, you must already have a credit line to them in any currency (limit 0 is enough), or owe them in this one. If on, they can become your creditor without that."
                                                    disabled={locked}
                                                />
                                            )}
                                        />
                                        </div>
                                    </div>
                                    </UsingGlobalSettingsOverlay>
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
                            <specificForm.Subscribe
                                selector={(s) => s.values}
                                children={(values) => {
                                    const assetId = prefill?.assetId;
                                    const nothingToDo =
                                        !values.enabled && !existingSpecific;
                                    const blocked =
                                        assetId === undefined || nothingToDo;
                                    if (!values.enabled) {
                                        return (
                                            <Button
                                                type="submit"
                                                disabled={blocked || pending}
                                            >
                                                {pending ? "Saving…" : "Save"}
                                            </Button>
                                        );
                                    }
                                    return (
                                        <specificForm.AppForm>
                                            <specificForm.SubmitButton
                                                labels={["Save", "Saving…"]}
                                                loading={pending}
                                                disabled={blocked}
                                            />
                                        </specificForm.AppForm>
                                    );
                                }}
                            />
                        </DialogFooter>
                    </form>
                </DialogContent>
            </Dialog>
        );
    }

    const globalPending = setGlobal.isPending || removeGlobal.isPending;

    const lockedSymbol =
        prefill?.assetId !== undefined
            ? assets
                  .find((asset) => asset.id === prefill.assetId)
                  ?.symbol.toUpperCase()
            : undefined;

    const loadGlobalForAsset = (assetId: number) => {
        const existing = liveGlobalByAsset.get(assetId);
        if (existing) {
            const fees = feesFromOffer(existing);
            globalForm.setFieldValue("enabled", true);
            globalForm.setFieldValue("hopFeeFixed", fees.hopFeeFixed);
            globalForm.setFieldValue("hopFeePct", fees.hopFeePct);

            globalForm.setFieldValue(
                "expiresAtSeconds",
                fees.expiresAtSeconds,
            );
            globalForm.setFieldValue("allowUnknown", fees.allowUnknown);
        } else {
            globalForm.setFieldValue("enabled", false);
            globalForm.setFieldValue("hopFeeFixed", "0");
            globalForm.setFieldValue("hopFeePct", "0");

            globalForm.setFieldValue("expiresAtSeconds", 0);
            globalForm.setFieldValue("allowUnknown", false);
        }
    };

    return (
        <Dialog open={open} onOpenChange={onOpenChange}>
            <DialogContent className="sm:max-w-lg">
                <DialogHeader>
                    <DialogTitle>Forwarding</DialogTitle>
                    <DialogDescription>
                        Forward payments
                        {lockedSymbol ? (
                            <>
                                {" "}
                                for <strong>{lockedSymbol}</strong>
                            </>
                        ) : (
                            " for this asset"
                        )}
                        . You can set this up anytime. When a payment is
                        forwarded, the next person still needs a credit line
                        to you.
                    </DialogDescription>
                </DialogHeader>
                <form
                    className="grid gap-4"
                    onSubmit={(e) => {
                        e.preventDefault();
                        e.stopPropagation();
                        if (!globalForm.state.values.enabled) {
                            const assetId =
                                globalForm.state.values.assetId ??
                                prefill?.assetId;
                            if (assetId === undefined) return;
                            removeGlobal.mutate(
                                { assetId },
                                { onSuccess: () => onOpenChange(false) },
                            );
                            return;
                        }
                        void globalForm.handleSubmit();
                    }}
                >
                    {prefill?.assetId === undefined ? (
                        <globalForm.Field
                            name="assetId"
                            listeners={{
                                onChange: ({ value }) => {
                                    if (value === undefined) return;
                                    loadGlobalForAsset(value);
                                },
                            }}
                            children={(field) => (
                                <AssetField
                                    label="Asset"
                                    assets={assets}
                                    value={field.state.value}
                                    onChange={(id) => field.handleChange(id)}
                                />
                            )}
                        />
                    ) : null}

                    <globalForm.AppField
                        name="enabled"
                        children={(field) => (
                            <globalForm.Subscribe
                                selector={(s) => s.values.assetId}
                                children={(assetId) => (
                                    <field.SwitchField
                                        label="Enabled"
                                        disabled={
                                            (assetId ?? prefill?.assetId) ===
                                            undefined
                                        }
                                    />
                                )}
                            />
                        )}
                    />

                    <globalForm.Subscribe
                        selector={(s) => ({
                            enabled: s.values.enabled,
                            assetId: s.values.assetId,
                        })}
                        children={({ enabled, assetId: formAssetId }) => {
                            const assetId = formAssetId ?? prefill?.assetId;
                            const precision =
                                assetId !== undefined
                                    ? precisionOf(assetId)
                                    : 0;
                            const symbol =
                                assetId !== undefined
                                    ? assets
                                          .find((a) => a.id === assetId)
                                          ?.symbol.toUpperCase()
                                    : undefined;
                            const locked = !enabled || assetId === undefined;
                            return (
                                <div className="grid gap-5">
                                    <div
                                        className={cn(
                                            "grid gap-2 transition-opacity duration-200 sm:grid-cols-2 sm:gap-3",
                                            locked && "opacity-40",
                                        )}
                                    >
                                        <globalForm.AppField
                                            name="hopFeeFixed"
                                            validators={{
                                                onChange: amountFieldValidator(
                                                    precision,
                                                    { allowZero: true },
                                                ),
                                                onSubmit: amountFieldValidator(
                                                    precision,
                                                    { allowZero: true },
                                                ),
                                            }}
                                            children={(field) => (
                                                <field.TextField
                                                    label="Fee fixed"
                                                    inputMode="decimal"
                                                    placeholder={amountPlaceholder(
                                                        precision,
                                                    )}
                                                    disabled={locked}
                                                    endContent={amountUnit(
                                                        symbol,
                                                    )}
                                                />
                                            )}
                                        />
                                        <globalForm.AppField
                                            name="hopFeePct"
                                            validators={hopFeeValidators}
                                            children={(field) => (
                                                <field.TextField
                                                    label="Fee %"
                                                    inputMode="decimal"
                                                    description="Kept when you forward a payment, and on a direct swap with your token pool."
                                                    min={0}
                                                    max={MAX_HOP_FEE_PERCENT}
                                                    step={MIN_PERCENT_STEP}
                                                    disabled={locked}
                                                />
                                            )}
                                        />
                                    </div>
                                    <globalForm.Subscribe
                                        selector={(s) => ({
                                            hopFeeFixed: s.values.hopFeeFixed,
                                            hopFeePct: s.values.hopFeePct,
                                        })}
                                        children={({
                                            hopFeeFixed,
                                            hopFeePct,
                                        }) => (
                                            <PathForwardTrail
                                                hopFeeFixed={hopFeeFixed}
                                                hopFeePct={hopFeePct}
                                                precision={precision}
                                                symbol={symbol}
                                                intermediate={intermediate}
                                                nextHop="bob"
                                            />
                                        )}
                                    />
                                    <div
                                        className={cn(
                                            "grid gap-5 transition-opacity duration-200",
                                            locked && "opacity-40",
                                        )}
                                    >
                                    <globalForm.Field
                                        name="expiresAtSeconds"
                                        children={(field) => (
                                            <ExpiresField
                                                value={field.state.value}
                                                onChange={(v) =>
                                                    field.handleChange(v)
                                                }
                                                disabled={locked}
                                            />
                                        )}
                                    />

                                    <globalForm.AppField
                                        name="allowUnknown"
                                        children={(field) => (
                                            <field.SwitchField
                                                label="Allow unknown next hop"
                                                description="If off, you must already have a credit line to the next person (limit 0 is enough). If on, anyone who lined you can become your creditor."
                                                disabled={locked}
                                            />
                                        )}
                                    />
                                    </div>
                                </div>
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
                        <globalForm.Subscribe
                            selector={(s) => s.values}
                            children={(values) => {
                                const assetId =
                                    values.assetId ?? prefill?.assetId;
                                const hasLive =
                                    assetId !== undefined &&
                                    liveGlobalByAsset.has(assetId);
                                const nothingToDo =
                                    !values.enabled && !hasLive;
                                const blocked =
                                    assetId === undefined || nothingToDo;
                                if (!values.enabled) {
                                    return (
                                        <Button
                                            type="submit"
                                            disabled={
                                                blocked || globalPending
                                            }
                                        >
                                            {globalPending
                                                ? "Saving…"
                                                : "Save"}
                                        </Button>
                                    );
                                }
                                return (
                                    <globalForm.AppForm>
                                        <globalForm.SubmitButton
                                            labels={["Save", "Saving…"]}
                                            loading={globalPending}
                                            disabled={blocked}
                                        />
                                    </globalForm.AppForm>
                                );
                            }}
                        />
                    </DialogFooter>
                </form>
            </DialogContent>
        </Dialog>
    );
}
