import { useEffect, useRef, useState } from "react";

import { ArrowLeftRight } from "lucide-react";

import { AssetField } from "@/components/form-fields";
import {
    useRebookFx,
    useRemoveFxOffer,
    useSetFxOffer,
} from "@/hooks/use-tally-mutations";
import {
    amountPlaceholder,
    applyQuotedRate,
    displayAmount,
    formatFxToRate,
    formatRawAmount,
    humanToRaw,
    invertQuotedRate,
} from "@/lib/amount";

import { amountFieldValidator, useAppForm } from "@/lib/form";
import type { Asset, FxOffer } from "@/lib/graphql";

import { Button } from "@shared/shadcn/ui/button";
import {
    Dialog,
    DialogContent,
    DialogDescription,
    DialogFooter,
    DialogHeader,
    DialogTitle,
} from "@/components/ui/dialog";

/** Live quotes for one debt direction, with budget left. */
export function liveFromPolicies(
    policies: FxOffer[],
    fromAsset: number,
    fromPrecision: number,
    nowSec: number,
    posterIsCreditor: boolean,
): FxOffer[] {
    return policies.filter(
        (p) =>
            p.fromAsset === fromAsset &&
            p.posterIsCreditor === posterIsCreditor &&
            (p.expiresAt === 0 || p.expiresAt >= nowSec) &&
            humanToRaw(p.remaining || "0", fromPrecision) > 0n,
    );
}

export function quoteSummary(
    policy: FxOffer,
    fromSymbol: string,
    fromPrecision: number,
    toSymbol: string,
    toPrecision: number,
): string {
    const rate = formatFxToRate(policy.fxRate, fromPrecision, toPrecision);
    const left = displayAmount(policy.remaining);
    const fee = humanToRaw(policy.feeFixed || "0", fromPrecision);
    const feeAmount = displayAmount(policy.feeFixed);
    const feeText =
        fee > 0n
            ? policy.posterIsCreditor
                ? `, fee ${feeAmount} ${fromSymbol} added`
                : `, fee ${feeAmount} ${fromSymbol} comes off`
            : "";
    return `${rate} ${toSymbol} per 1 ${fromSymbol}${feeText}, ${left} ${fromSymbol} left`;
}

function policyFor(
    policies: FxOffer[],
    fromAsset: number,
    toAsset: number | undefined,
    posterIsCreditor = false,
): FxOffer | undefined {
    if (toAsset === undefined) return undefined;
    return policies.find(
        (p) =>
            p.fromAsset === fromAsset &&
            p.toAsset === toAsset &&
            p.posterIsCreditor === posterIsCreditor,
    );
}

function takeCapRaw(
    claimRaw: string,
    policy: FxOffer,
    fromPrecision: number,
): bigint {
    const claim = BigInt(claimRaw || "0");
    const left = humanToRaw(policy.remaining || "0", fromPrecision);
    return claim < left ? claim : left;
}

/**
 * Post the from→to quote for one debt direction.
 * `posterIsCreditor` false: you owe the from-asset.
 * `posterIsCreditor` true: they owe you the from-asset.
 * Remaining starts as this claim and is the budget for every taker, not only
 * this counterparty.
 */
export function OfferRepayDialog({
    open,
    onOpenChange,
    counterparty,
    fromAsset,
    fromSymbol,
    fromPrecision,
    owedRaw,
    assets,
    precisionOf,
    policies,
    editPolicy,
    posterIsCreditor = false,
}: {
    open: boolean;
    onOpenChange: (open: boolean) => void;
    counterparty: string;
    fromAsset: number;
    fromSymbol: string;
    fromPrecision: number;
    /** Raw units of the from-asset claim this offer starts from. */
    owedRaw: string;
    assets: Asset[];
    precisionOf: (id: number) => number;
    /** Quotes you have already posted. */
    policies: FxOffer[];
    /** Existing pair to change. The to-asset stays put. */
    editPolicy?: FxOffer | null;
    /** True when they owe you the from-asset. */
    posterIsCreditor?: boolean;
}) {
    const post = useSetFxOffer();
    const remove = useRemoveFxOffer();
    const owedHuman = formatRawAmount(owedRaw, fromPrecision);
    // A public order can open new trades, so it is not about one debt. Editing
    // from the Trade page has no debt at hand either.
    const isPublicEdit =
        !!editPolicy && editPolicy.posterIsCreditor && !editPolicy.rebookOnly;
    const showDebtNote = BigInt(owedRaw || "0") > 0n && !isPublicEdit;
    const otherAssets = assets.filter((a) => a.id !== fromAsset);
    // The chain takes "to per 1 from". Flipped, the rate field holds the
    // inverse, "from per 1 to", and is converted back on submit. The trade
    // itself does not change.
    const [rateFlipped, setRateFlipped] = useState(false);
    // useAppForm keeps the first onSubmit. The open offer changes after that.
    const submitRef = useRef({
        fromAsset,
        posterIsCreditor,
        editPolicy,
        rateFlipped,
    });
    submitRef.current = { fromAsset, posterIsCreditor, editPolicy, rateFlipped };

    const form = useAppForm({
        defaultValues: {
            toAsset: undefined as number | undefined,
            toRate: "",
            remaining: owedHuman,
        },
        onSubmit: async ({ value }) => {
            if (value.toAsset === undefined) return;
            const current = submitRef.current;
            const typedRate = value.toRate.trim();
            const toRate = current.rateFlipped
                ? invertQuotedRate(
                      typedRate,
                      precisionOf(value.toAsset),
                      fromPrecision,
                  )
                : typedRate;
            if (!toRate) {
                throw new Error("That rate is too small to post.");
            }
            await new Promise<void>((resolve, reject) => {
                post.mutate(
                    {
                        fromAsset: current.fromAsset,
                        toAsset: value.toAsset!,
                        side: current.posterIsCreditor ? "buy" : "sell",
                        feeFixed: current.editPolicy?.feeFixed ?? "0",
                        toRate,
                        remaining: value.remaining.trim(),
                        expiresAtSeconds: current.editPolicy?.expiresAt ?? 0,
                        // Settling a debt never opens a trade or prices a path.
                        // Editing keeps what the order already was: a public
                        // order must not turn into a settle-only one.
                        rebookOnly: current.editPolicy
                            ? current.editPolicy.rebookOnly
                            : current.posterIsCreditor,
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
        setRateFlipped(false);
        if (editPolicy && editPolicy.fromAsset === fromAsset) {
            form.reset({
                toAsset: editPolicy.toAsset,
                toRate: formatFxToRate(
                    editPolicy.fxRate,
                    fromPrecision,
                    precisionOf(editPolicy.toAsset),
                ),
                remaining: editPolicy.remaining,
            });
            return;
        }
        form.reset({
            toAsset: undefined,
            toRate: "",
            remaining: owedHuman,
        });
        // eslint-disable-next-line react-hooks/exhaustive-deps
    }, [
        open,
        fromAsset,
        owedHuman,
        counterparty,
        editPolicy?.toAsset,
        editPolicy?.fxRate,
        editPolicy?.remaining,
    ]);

    return (
        <Dialog open={open} onOpenChange={onOpenChange}>
            <DialogContent className="sm:max-w-md">
                <DialogHeader>
                    <DialogTitle>
                        {editPolicy
                            ? isPublicEdit
                                ? "Edit order"
                                : "Edit conversion offer"
                            : "Offer a conversion"}
                    </DialogTitle>
                    <DialogDescription>
                        {editPolicy
                            ? isPublicEdit
                              ? `Change the rate or budget of this public order.`
                              : posterIsCreditor
                                ? `Change the rate or budget for converting ${fromSymbol} owed to you.`
                                : `Change the rate or budget for converting ${fromSymbol} you owe.`
                            : posterIsCreditor
                              ? `${counterparty} can turn the ${fromSymbol} they owe you into the asset you pick, at your rate.`
                              : `${counterparty} can turn what you owe them in ${fromSymbol} into the asset you pick, at your rate.`}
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
                    {showDebtNote ? (
                        <>
                            <p className="text-muted-foreground text-sm">
                                {posterIsCreditor
                                    ? "They owe you "
                                    : "You owe "}
                                <span className="text-foreground font-mono tabular-nums">
                                    {owedHuman} {fromSymbol}
                                </span>
                            </p>
                            <p className="text-muted-foreground text-xs">
                                If accepted, the debt changes currency. This
                                doesn’t pay it off or require a new credit line.
                                Other people with eligible debts can also use this rate and budget.
                            </p>
                        </>
                    ) : null}
                    <form.Field
                        name="toAsset"
                        children={(field) => (
                            <AssetField
                                label={
                                    isPublicEdit
                                        ? "You owe"
                                        : posterIsCreditor
                                          ? "They will owe"
                                          : "They receive"
                                }
                                assets={otherAssets}
                                value={field.state.value}
                                disabled={!!editPolicy}
                                onChange={(id) => {
                                    field.handleChange(id);
                                    const current = String(
                                        form.state.values.toRate ?? "",
                                    ).trim();
                                    if (current) return;
                                    const existing = policyFor(
                                        policies,
                                        fromAsset,
                                        id,
                                        posterIsCreditor,
                                    );
                                    if (!existing) return;
                                    const forward = formatFxToRate(
                                        existing.fxRate,
                                        fromPrecision,
                                        precisionOf(id),
                                    );
                                    form.setFieldValue(
                                        "toRate",
                                        rateFlipped
                                            ? (invertQuotedRate(
                                                  forward,
                                                  fromPrecision,
                                                  precisionOf(id),
                                              ) ?? "")
                                            : forward,
                                    );
                                }}
                            />
                        )}
                    />
                    <form.Subscribe
                        selector={(s) => s.values.toAsset}
                        children={(toAsset) => {
                            if (toAsset === undefined) return null;
                            const toSymbol =
                                assets.find((a) => a.id === toAsset)?.symbol ??
                                "to";
                            const toPrecision = precisionOf(toAsset);
                            const existing = policyFor(
                                policies,
                                fromAsset,
                                toAsset,
                                posterIsCreditor,
                            );
                            // The rate field is in whichever asset is on top.
                            const ratePrecision = rateFlipped
                                ? fromPrecision
                                : toPrecision;
                            const amountValidator = amountFieldValidator(
                                ratePrecision,
                                { allowZero: false },
                            );
                            const postedRate = (typed: string) =>
                                rateFlipped
                                    ? invertQuotedRate(
                                          typed,
                                          toPrecision,
                                          fromPrecision,
                                      )
                                    : typed;
                            const rateValidator = ({
                                value,
                            }: {
                                value: string;
                            }) =>
                                amountValidator({ value }) ??
                                (postedRate(String(value).trim())
                                    ? undefined
                                    : `Too small to post as ${toSymbol} per 1 ${fromSymbol}`);
                            const flipRate = () => {
                                const typed = String(
                                    form.state.values.toRate ?? "",
                                ).trim();
                                const next =
                                    typed && !amountValidator({ value: typed })
                                        ? rateFlipped
                                            ? invertQuotedRate(
                                                  typed,
                                                  toPrecision,
                                                  fromPrecision,
                                              )
                                            : invertQuotedRate(
                                                  typed,
                                                  fromPrecision,
                                                  toPrecision,
                                              )
                                        : null;
                                setRateFlipped(!rateFlipped);
                                form.setFieldValue("toRate", next ?? "");
                            };
                            return (
                                <>
                                    <form.AppField
                                        name="toRate"
                                        validators={{
                                            onChange: rateValidator,
                                            onSubmit: rateValidator,
                                        }}
                                        children={(field) => {
                                            const typed = String(
                                                field.state.value ?? "",
                                            ).trim();
                                            // What is actually posted,
                                            // after rounding to the
                                            // to-asset's precision.
                                            const posted =
                                                rateFlipped &&
                                                typed &&
                                                !rateValidator({ value: typed })
                                                    ? postedRate(typed)
                                                    : null;
                                            return (
                                                <field.TextField
                                                    label={
                                                        rateFlipped
                                                            ? `${fromSymbol} per 1 ${toSymbol}`
                                                            : `${toSymbol} per 1 ${fromSymbol}`
                                                    }
                                                    rightLabel={
                                                        <Button
                                                            type="button"
                                                            variant="ghost"
                                                            size="sm"
                                                            className="text-muted-foreground h-6 gap-1 px-1.5 text-xs"
                                                            aria-pressed={
                                                                rateFlipped
                                                            }
                                                            title="Quote the rate the other way round. The trade stays the same."
                                                            onClick={flipRate}
                                                        >
                                                            <ArrowLeftRight className="size-3.5" />
                                                            {rateFlipped
                                                                ? `${toSymbol} per ${fromSymbol}`
                                                                : `${fromSymbol} per ${toSymbol}`}
                                                        </Button>
                                                    }
                                                    description={
                                                        posted
                                                            ? `Posted as ${posted} ${toSymbol} per 1 ${fromSymbol}.`
                                                            : undefined
                                                    }
                                                    inputMode="decimal"
                                                    required
                                                    placeholder={amountPlaceholder(
                                                        ratePrecision,
                                                    )}
                                                />
                                            );
                                        }}
                                    />
                                    {existing ? (
                                        <p className="text-muted-foreground text-xs">
                                            You already accept{" "}
                                            {displayAmount(existing.remaining)}{" "}
                                            {fromSymbol}{" "}
                                            {posterIsCreditor
                                                ? "of debt owed to you. Posting replaces that budget."
                                                : "of debt you owe. Posting replaces that budget."}
                                        </p>
                                    ) : null}
                                    {existing &&
                                    !editPolicy &&
                                    posterIsCreditor &&
                                    !existing.rebookOnly ? (
                                        <p className="text-amber-800 text-xs dark:text-amber-300">
                                            That offer is public: it can open new
                                            trades and price payments you forward,
                                            and it may be part of a two-way rate.
                                            Posting this replaces it with one that
                                            only converts existing debt.
                                        </p>
                                    ) : null}
                                </>
                            );
                        }}
                    />
                    <form.AppField
                        name="remaining"
                        validators={{
                            onChange: amountFieldValidator(fromPrecision, {
                                allowZero: false,
                            }),
                            onSubmit: amountFieldValidator(fromPrecision, {
                                allowZero: false,
                            }),
                        }}
                        children={(field) => (
                            <field.TextField
                                label={`Budget (${fromSymbol})`}
                                inputMode="decimal"
                                required
                                placeholder={amountPlaceholder(fromPrecision)}
                            />
                        )}
                    />
                    <DialogFooter>
                        {editPolicy ? (
                            <Button
                                type="button"
                                variant="destructive"
                                disabled={remove.isPending || post.isPending}
                                onClick={() =>
                                    remove.mutate(
                                        {
                                            fromAsset,
                                            toAsset: editPolicy.toAsset,
                                            side: editPolicy.posterIsCreditor
                                                ? "buy"
                                                : "sell",
                                        },
                                        {
                                            onSuccess: () =>
                                                onOpenChange(false),
                                        },
                                    )
                                }
                            >
                                {remove.isPending
                                    ? "Deleting…"
                                    : "Delete offer"}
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
                            selector={(s) => s.values.toAsset}
                            children={(toAsset) => (
                                <form.AppForm>
                                    <form.SubmitButton
                                        labels={
                                            editPolicy
                                                ? ["Save offer", "Saving…"]
                                                : ["Post offer", "Posting…"]
                                        }
                                        loading={post.isPending}
                                        disabled={
                                            toAsset === undefined ||
                                            toAsset === fromAsset ||
                                            remove.isPending
                                        }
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

/**
 * Rebook leftover from-asset debt at the poster's quote. Amount is capped
 * at the smaller of the claim and their remaining budget.
 * `posterIsCreditor` false: they owe you, and you are taking their sell.
 * `posterIsCreditor` true: you owe them, and you are taking their buy.
 */
export function TakeConvertDialog({
    open,
    onOpenChange,
    counterparty,
    counterpartyLabel,
    fromAsset,
    fromSymbol,
    fromPrecision,
    claimRaw,
    policies,
    assets,
    precisionOf,
    posterIsCreditor = false,
}: {
    open: boolean;
    onOpenChange: (open: boolean) => void;
    /** Chain account that posted the quote. */
    counterparty: string;
    /** Shown name. Falls back to `counterparty`. */
    counterpartyLabel?: string;
    fromAsset: number;
    fromSymbol: string;
    fromPrecision: number;
    /** Raw units of the leftover from-asset claim. */
    claimRaw: string;
    policies: FxOffer[];
    assets: Asset[];
    precisionOf: (id: number) => number;
    /** True when the quote is the side where they are owed the from-asset. */
    posterIsCreditor?: boolean;
}) {
    const rebookFx = useRebookFx();
    const toChoices = assets.filter((a) =>
        policies.some((p) => p.toAsset === a.id),
    );
    const firstTo = policies[0]?.toAsset;
    // useAppForm keeps the first onSubmit. The open claim changes after that.
    const submitRef = useRef({
        policies,
        fromAsset,
        fromPrecision,
        counterparty,
        posterIsCreditor,
        precisionOf,
    });
    submitRef.current = {
        policies,
        fromAsset,
        fromPrecision,
        counterparty,
        posterIsCreditor,
        precisionOf,
    };

    const form = useAppForm({
        defaultValues: {
            toAsset: undefined as number | undefined,
            amount: "",
        },
        onSubmit: async ({ value }) => {
            const current = submitRef.current;
            const policy = policyFor(
                current.policies,
                current.fromAsset,
                value.toAsset,
                current.posterIsCreditor,
            );
            if (!policy || value.toAsset === undefined) return;
            const expected = applyQuotedRate(
                value.amount.trim(),
                policy.feeFixed,
                policy.fxRate,
                current.fromPrecision,
                current.precisionOf(policy.toAsset),
                policy.posterIsCreditor,
            );
            if (!expected) return;
            await new Promise<void>((resolve, reject) => {
                rebookFx.mutate(
                    {
                        poster: current.counterparty,
                        fromAsset: current.fromAsset,
                        toAsset: value.toAsset!,
                        amountFrom: value.amount.trim(),
                        bound: {
                            tag: policy.posterIsCreditor
                                ? "max-debt"
                                : "min-receive",
                            val: expected,
                        },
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
        if (!open || firstTo === undefined) return;
        const policy = policyFor(
            policies,
            fromAsset,
            firstTo,
            posterIsCreditor,
        );
        if (!policy) return;
        form.reset({
            toAsset: firstTo,
            amount: formatRawAmount(
                takeCapRaw(claimRaw, policy, fromPrecision).toString(),
                fromPrecision,
            ),
        });
        // eslint-disable-next-line react-hooks/exhaustive-deps
    }, [open, fromAsset, claimRaw, firstTo, counterparty, posterIsCreditor]);

    return (
        <Dialog open={open} onOpenChange={onOpenChange}>
            <DialogContent className="sm:max-w-md">
                <DialogHeader>
                    <DialogTitle>Convert this balance</DialogTitle>
                    <DialogDescription>
                        Turn the {fromSymbol}{" "}
                        {posterIsCreditor ? "you owe" : "owed to you by"}{" "}
                        {counterpartyLabel ?? counterparty} into the asset they
                        priced, at their rate. This changes the currency, not who owes whom.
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
                    {toChoices.length > 1 ? (
                        <form.Field
                            name="toAsset"
                            children={(field) => (
                                <AssetField
                                    label={
                                        posterIsCreditor
                                            ? "You will owe"
                                            : "You receive"
                                    }
                                    assets={toChoices}
                                    value={field.state.value}
                                    onChange={(id) => {
                                        field.handleChange(id);
                                        const policy = policyFor(
                                            policies,
                                            fromAsset,
                                            id,
                                            posterIsCreditor,
                                        );
                                        if (!policy) return;
                                        const current = String(
                                            form.state.values.amount ?? "",
                                        );
                                        const previous = policyFor(
                                            policies,
                                            fromAsset,
                                            field.state.value,
                                            posterIsCreditor,
                                        );
                                        const previousDefault = previous
                                            ? formatRawAmount(
                                                  takeCapRaw(
                                                      claimRaw,
                                                      previous,
                                                      fromPrecision,
                                                  ).toString(),
                                                  fromPrecision,
                                              )
                                            : "";
                                        if (
                                            current.trim() &&
                                            current.trim() !== previousDefault
                                        ) {
                                            return;
                                        }
                                        form.setFieldValue(
                                            "amount",
                                            formatRawAmount(
                                                takeCapRaw(
                                                    claimRaw,
                                                    policy,
                                                    fromPrecision,
                                                ).toString(),
                                                fromPrecision,
                                            ),
                                        );
                                    }}
                                />
                            )}
                        />
                    ) : null}
                    <form.Subscribe
                        selector={(s) => ({
                            toAsset: s.values.toAsset,
                            amount: s.values.amount,
                        })}
                        children={({ toAsset, amount }) => {
                            const policy = policyFor(
                                policies,
                                fromAsset,
                                toAsset,
                                posterIsCreditor,
                            );
                            if (!policy) return null;
                            const toSymbol =
                                assets.find((a) => a.id === policy.toAsset)
                                    ?.symbol ?? "to";
                            const toPrecision = precisionOf(policy.toAsset);
                            const cap = takeCapRaw(
                                claimRaw,
                                policy,
                                fromPrecision,
                            );
                            const capHuman = formatRawAmount(
                                cap.toString(),
                                fromPrecision,
                            );
                            const expected = applyQuotedRate(
                                String(amount ?? ""),
                                policy.feeFixed,
                                policy.fxRate,
                                fromPrecision,
                                toPrecision,
                                policy.posterIsCreditor,
                            );
                            return (
                                <>
                                    <p className="text-muted-foreground text-sm">
                                        {quoteSummary(
                                            policy,
                                            fromSymbol,
                                            fromPrecision,
                                            toSymbol,
                                            toPrecision,
                                        )}
                                        .
                                    </p>
                                    <form.AppField
                                        name="amount"
                                        validators={{
                                            onChange: ({ value }) => {
                                                const base =
                                                    amountFieldValidator(
                                                        fromPrecision,
                                                        { allowZero: false },
                                                    )({ value });
                                                if (base) return base;
                                                const raw = humanToRaw(
                                                    String(value),
                                                    fromPrecision,
                                                );
                                                if (raw > cap) {
                                                    return `Cannot exceed ${capHuman} ${fromSymbol}`;
                                                }
                                                return undefined;
                                            },
                                            onSubmit: ({ value }) => {
                                                const base =
                                                    amountFieldValidator(
                                                        fromPrecision,
                                                        { allowZero: false },
                                                    )({ value });
                                                if (base) return base;
                                                const raw = humanToRaw(
                                                    String(value),
                                                    fromPrecision,
                                                );
                                                if (raw > cap) {
                                                    return `Cannot exceed ${capHuman} ${fromSymbol}`;
                                                }
                                                if (
                                                    !applyQuotedRate(
                                                        String(value),
                                                        policy.feeFixed,
                                                        policy.fxRate,
                                                        fromPrecision,
                                                        toPrecision,
                                                        policy.posterIsCreditor,
                                                    )
                                                ) {
                                                    return "That amount is too small at their rate";
                                                }
                                                return undefined;
                                            },
                                        }}
                                        children={(field) => (
                                            <field.TextField
                                                label={`Amount (${fromSymbol})`}
                                                inputMode="decimal"
                                                required
                                                placeholder={amountPlaceholder(
                                                    fromPrecision,
                                                )}
                                            />
                                        )}
                                    />
                                    <p className="text-muted-foreground text-sm">
                                        {posterIsCreditor
                                            ? "You will owe "
                                            : "You will be owed "}
                                        <span className="text-foreground font-mono tabular-nums">
                                            {expected ?? "—"} {toSymbol}
                                        </span>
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
                            selector={(s) => s.values.toAsset}
                            children={(toAsset) => (
                                <form.AppForm>
                                    <form.SubmitButton
                                        labels={["Convert", "Converting…"]}
                                        loading={rebookFx.isPending}
                                        disabled={toAsset === undefined}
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
