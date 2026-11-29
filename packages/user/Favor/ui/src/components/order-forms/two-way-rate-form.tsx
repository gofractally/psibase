import { useEffect, useRef, useState } from "react";
import { useStore } from "@tanstack/react-form";

import { ChevronDown } from "lucide-react";

import { CanFillHint } from "@/components/can-fill-hint";
import { ForwardingNote } from "@/components/order-forms/forwarding-note";
import {
    AssetField,
    ExpiresField,
    amountUnit,
} from "@/components/form-fields";
import { useFxOffers } from "@/hooks/use-favor-data";
import {
    useSetExchangeQuotes,
    useSetFxOffer,
} from "@/hooks/use-favor-mutations";
import {
    amountPlaceholder,
    convertAtQuotedRate,
    exchangeFxRates,
    formatFxToRate,
    invertQuotedRate,
} from "@/lib/amount";
import {
    MAX_HOP_FEE_PERCENT,
    MAX_HOP_FEE_PPM,
    MIN_PERCENT_STEP,
    amountFieldValidator,
    percentFieldValidator,
    percentStringToPpm,
    useAppForm,
} from "@/lib/form";
import type { Asset } from "@/lib/graphql";

import { cn } from "@shared/lib/utils";
import { Button } from "@shared/shadcn/ui/button";
import { Checkbox } from "@shared/shadcn/ui/checkbox";
import {
    Collapsible,
    CollapsibleContent,
    CollapsibleTrigger,
} from "@shared/shadcn/ui/collapsible";
import { toast } from "@shared/shadcn/ui/sonner";

type Side = "a" | "b";

/**
 * A rate in both directions between two IOUs. Posts one order per direction
 * and per debt side, so anyone connected to you in both can take it.
 *
 * You give one limit, in whichever asset you like, and the other follows at
 * your rate. "Different limit each way" unlinks them.
 *
 * "One way only" posts just the first IOU -> second IOU order instead: you are
 * paid in the first and owe the second. It is not rebook-only, so a buyer does
 * not need to owe you first.
 */
export function TwoWayRateForm({
    assets,
    precisionOf,
    onDone,
}: {
    assets: Asset[];
    precisionOf: (id: number) => number;
    onDone: () => void;
}) {
    const setExchange = useSetExchangeQuotes();
    const setOffer = useSetFxOffer();
    const { data: myOffers = [] } = useFxOffers();
    const [expiryOpen, setExpiryOpen] = useState(false);
    const [limitIn, setLimitIn] = useState<Side>("a");
    const [separate, setSeparate] = useState(false);
    const [oneWay, setOneWay] = useState(false);
    // useAppForm keeps the first onSubmit, so it reads the toggle from a ref.
    const oneWayRef = useRef(false);
    oneWayRef.current = oneWay;
    const symbolOf = (id: number | undefined) =>
        assets.find((a) => a.id === id)?.symbol.toUpperCase();

    const form = useAppForm({
        defaultValues: {
            assetA: undefined as number | undefined,
            assetB: undefined as number | undefined,
            rate: "",
            spreadPct: "",
            remainingA: "",
            remainingB: "",
            expiresAtSeconds: 0,
        },
        onSubmit: async ({ value }) => {
            if (
                value.assetA === undefined ||
                value.assetB === undefined ||
                value.assetA === value.assetB
            ) {
                toast.error("Pick two different assets.");
                return;
            }
            if (oneWayRef.current) {
                const spreadPpm = percentStringToPpm(
                    value.spreadPct.trim() || "0",
                    MAX_HOP_FEE_PPM,
                );
                const precA = precisionOf(value.assetA);
                const precB = precisionOf(value.assetB);
                const quoted = exchangeFxRates(
                    value.rate,
                    spreadPpm,
                    precA,
                    precB,
                );
                if (!quoted) {
                    toast.error("Check the rate and fee.");
                    return;
                }
                await setOffer.mutateAsync({
                    fromAsset: value.assetA,
                    toAsset: value.assetB,
                    posterIsCreditor: true,
                    feeFixed: "0",
                    toRate: formatFxToRate(
                        quoted.forwardFx.toString(),
                        precA,
                        precB,
                    ),
                    remaining: value.remainingA.trim(),
                    expiresAtSeconds: value.expiresAtSeconds,
                    rebookOnly: false,
                });
                onDone();
                return;
            }
            await setExchange.mutateAsync({
                assetA: value.assetA,
                assetB: value.assetB,
                marketRate: value.rate.trim(),
                spreadPpm: percentStringToPpm(
                    value.spreadPct.trim() || "0",
                    MAX_HOP_FEE_PPM,
                ),
                remainingA: value.remainingA.trim(),
                remainingB: value.remainingB.trim(),
                expiresAtSeconds: value.expiresAtSeconds,
            });
            onDone();
        },
    });

    // While the limits are linked, the side you are not typing in follows
    // the one you are, at your rate (B per 1 A).
    const watched = useStore(form.store, (s) => s.values);
    useEffect(() => {
        if (separate) return;
        const { assetA, assetB, rate, remainingA, remainingB } = watched;
        const source = limitIn === "a" ? remainingA : remainingB;
        const target = limitIn === "a" ? "remainingB" : "remainingA";
        const current = limitIn === "a" ? remainingB : remainingA;
        let derived = "";
        if (
            assetA !== undefined &&
            assetB !== undefined &&
            assetA !== assetB &&
            rate.trim() !== "" &&
            source.trim() !== ""
        ) {
            const precA = precisionOf(assetA);
            const precB = precisionOf(assetB);
            if (limitIn === "a") {
                derived = convertAtQuotedRate(source, rate, precA, precB) ?? "";
            } else {
                const perB = invertQuotedRate(rate, precA, precB);
                derived = perB
                    ? (convertAtQuotedRate(source, perB, precB, precA) ?? "")
                    : "";
            }
        }
        if (derived !== current) form.setFieldValue(target, derived);
    }, [watched, limitIn, separate, precisionOf, form]);

    return (
        <form
            className="grid gap-4"
            onSubmit={(e) => {
                e.preventDefault();
                e.stopPropagation();
                void form.handleSubmit();
            }}
        >
            <p className="text-muted-foreground text-sm">
                {oneWay
                    ? "Offer to swap one IOU for another, one way only. Whoever takes it owes you the first and you owe them the second. They do not need to owe you anything first. This is also a public rate for payments you forward."
                    : "Offer to swap between two IOUs, in both directions, at a rate you set. Anyone connected to you in both can take it. This is also a public rate for payments you forward."}
            </p>
            <form.Subscribe
                selector={(s) => s.values}
                children={(values) => {
                    const { assetA, assetB } = values;
                    const symA = symbolOf(assetA);
                    const symB = symbolOf(assetB);
                    const samePair = assetA !== undefined && assetA === assetB;
                    const bothChosen =
                        assetA !== undefined && assetB !== undefined;
                    const precA =
                        assetA !== undefined ? precisionOf(assetA) : undefined;
                    const precB =
                        assetB !== undefined ? precisionOf(assetB) : undefined;
                    const spreadText = values.spreadPct.trim();
                    const spreadNumber =
                        spreadText === "" ? 0 : Number(spreadText);
                    const spreadOk =
                        Number.isFinite(spreadNumber) &&
                        spreadNumber >= 0 &&
                        spreadNumber <= MAX_HOP_FEE_PERCENT;
                    const rates =
                        bothChosen &&
                        !samePair &&
                        precA !== undefined &&
                        precB !== undefined &&
                        values.rate.trim() !== "" &&
                        spreadOk
                            ? exchangeFxRates(
                                  values.rate,
                                  percentStringToPpm(
                                      spreadText || "0",
                                      MAX_HOP_FEE_PPM,
                                  ),
                                  precA,
                                  precB,
                              )
                            : null;
                    const forward =
                        rates && precA !== undefined && precB !== undefined
                            ? formatFxToRate(
                                  rates.forwardFx.toString(),
                                  precA,
                                  precB,
                              )
                            : null;
                    const back =
                        rates && precA !== undefined && precB !== undefined
                            ? formatFxToRate(
                                  rates.backFx.toString(),
                                  precB,
                                  precA,
                              )
                            : null;
                    const ready =
                        bothChosen &&
                        !samePair &&
                        values.rate.trim() !== "" &&
                        values.remainingA.trim() !== "" &&
                        (oneWay || values.remainingB.trim() !== "");
                    const existingOneWay =
                        oneWay && bothChosen && !samePair
                            ? myOffers.find(
                                  (o) =>
                                      o.fromAsset === assetA &&
                                      o.toAsset === assetB &&
                                      o.posterIsCreditor,
                              )
                            : undefined;

                    const limitField = (side: Side, label: string) => {
                        const name = side === "a" ? "remainingA" : "remainingB";
                        const prec = side === "a" ? precA : precB;
                        const sym = side === "a" ? symA : symB;
                        return (
                            <form.AppField
                                name={name}
                                validators={
                                    prec === undefined
                                        ? undefined
                                        : {
                                              onChange: amountFieldValidator(
                                                  prec,
                                                  { allowEmpty: true },
                                              ),
                                              onSubmit: amountFieldValidator(
                                                  prec,
                                                  { allowZero: false },
                                              ),
                                          }
                                }
                                children={(field) => (
                                    <field.TextField
                                        label={label}
                                        inputMode="decimal"
                                        placeholder={
                                            prec !== undefined
                                                ? amountPlaceholder(prec)
                                                : "0"
                                        }
                                        endContent={amountUnit(sym)}
                                    />
                                )}
                            />
                        );
                    };
                    const otherValue =
                        limitIn === "a" ? values.remainingB : values.remainingA;
                    const otherSym = limitIn === "a" ? symB : symA;

                    return (
                        <>
                            <div className="grid gap-4 sm:grid-cols-2">
                                <form.Field
                                    name="assetA"
                                    children={(field) => (
                                        <AssetField
                                            label={
                                                oneWay
                                                    ? "You are paid in"
                                                    : "First IOU"
                                            }
                                            assets={assets}
                                            value={field.state.value}
                                            onChange={(id) =>
                                                field.handleChange(id)
                                            }
                                        />
                                    )}
                                />
                                <form.Field
                                    name="assetB"
                                    children={(field) => (
                                        <AssetField
                                            label={
                                                oneWay
                                                    ? "You owe"
                                                    : "Second IOU"
                                            }
                                            assets={assets}
                                            value={field.state.value}
                                            onChange={(id) =>
                                                field.handleChange(id)
                                            }
                                        />
                                    )}
                                />
                            </div>
                            {samePair ? (
                                <p className="text-destructive text-sm">
                                    Pick two different assets.
                                </p>
                            ) : null}

                            <label
                                htmlFor="one-way-only"
                                className="hover:bg-muted/40 flex cursor-pointer items-start gap-3 rounded-lg border p-3 text-sm leading-snug transition-colors"
                            >
                                <Checkbox
                                    id="one-way-only"
                                    checked={oneWay}
                                    onCheckedChange={(checked) => {
                                        const on = checked === true;
                                        setOneWay(on);
                                        if (on) setSeparate(false);
                                    }}
                                    className="mt-0.5"
                                />
                                <span>
                                    <span className="font-medium">
                                        One way only
                                    </span>
                                    <span className="text-muted-foreground block text-xs">
                                        Only offer the first IOU for the
                                        second, for example selling kWh for
                                        AUD. Nothing is offered back.
                                    </span>
                                </span>
                            </label>

                            <form.AppField
                                name="rate"
                                validators={
                                    precB === undefined
                                        ? undefined
                                        : {
                                              onChange: amountFieldValidator(
                                                  precB,
                                                  { allowEmpty: true },
                                              ),
                                              onSubmit: amountFieldValidator(
                                                  precB,
                                                  { allowZero: false },
                                              ),
                                          }
                                }
                                children={(field) => (
                                    <field.TextField
                                        label={
                                            symA && symB
                                                ? `Rate: 1 ${symA} = ${values.rate.trim() || "?"} ${symB}`
                                                : "Rate"
                                        }
                                        inputMode="decimal"
                                        placeholder="1.20"
                                        endContent={amountUnit(symB)}
                                    />
                                )}
                            />
                            <form.AppField
                                name="spreadPct"
                                validators={{
                                    onChange: percentFieldValidator(
                                        MAX_HOP_FEE_PERCENT,
                                        true,
                                    ),
                                    onSubmit: percentFieldValidator(
                                        MAX_HOP_FEE_PERCENT,
                                        true,
                                    ),
                                }}
                                children={(field) => (
                                    <field.TextField
                                        label="Your fee (percent)"
                                        description="Taken off the rate each way. Leave empty for none."
                                        inputMode="decimal"
                                        placeholder="0"
                                        min={0}
                                        max={MAX_HOP_FEE_PERCENT}
                                        step={MIN_PERCENT_STEP}
                                    />
                                )}
                            />

                            <p
                                className={cn(
                                    "text-sm",
                                    forward && back
                                        ? "text-foreground"
                                        : "text-muted-foreground",
                                )}
                            >
                                {forward && back ? (
                                    <>
                                        1 {symA} becomes{" "}
                                        <span className="font-medium">
                                            {forward} {symB}
                                        </span>
                                        {oneWay ? (
                                            ". Nothing is offered the other way. The fee is already in this price."
                                        ) : (
                                            <>
                                                . 1 {symB} becomes{" "}
                                                <span className="font-medium">
                                                    {back} {symA}
                                                </span>
                                                . The fee is already in these
                                                prices.
                                            </>
                                        )}
                                    </>
                                ) : (
                                    <>
                                        Pick both IOUs and a rate. A 5 percent
                                        fee on 1.20 posts 1.14 each way.
                                    </>
                                )}
                            </p>

                            {separate && !oneWay ? (
                                <div className="grid gap-4 sm:grid-cols-2">
                                    {limitField(
                                        "a",
                                        `Most you'll take (${symA ?? "first IOU"})`,
                                    )}
                                    {limitField(
                                        "b",
                                        `Most you'll take (${symB ?? "second IOU"})`,
                                    )}
                                </div>
                            ) : (
                                <div className="grid gap-2">
                                    <div className="flex items-center justify-between gap-3">
                                        <span className="text-sm font-medium">
                                            Most you'll take, in
                                        </span>
                                        <div className="bg-muted grid grid-cols-2 gap-1 rounded-lg p-0.5">
                                            {(["a", "b"] as const).map(
                                                (side) => (
                                                    <button
                                                        key={side}
                                                        type="button"
                                                        disabled={!bothChosen}
                                                        aria-pressed={
                                                            limitIn === side
                                                        }
                                                        className={cn(
                                                            "rounded-md px-3 py-1 text-xs font-medium transition-colors disabled:opacity-50",
                                                            limitIn === side
                                                                ? "bg-background shadow-sm"
                                                                : "text-muted-foreground hover:text-foreground",
                                                        )}
                                                        onClick={() =>
                                                            setLimitIn(side)
                                                        }
                                                    >
                                                        {(side === "a"
                                                            ? symA
                                                            : symB) ??
                                                            (side === "a"
                                                                ? "First"
                                                                : "Second")}
                                                    </button>
                                                ),
                                            )}
                                        </div>
                                    </div>
                                    {limitField(limitIn, "Limit")}
                                    {otherValue.trim() !== "" && otherSym ? (
                                        <p className="text-muted-foreground text-sm">
                                            {oneWay
                                                ? `About ${otherValue} ${otherSym} at your rate.`
                                                : `About ${otherValue} ${otherSym} the other way.`}
                                        </p>
                                    ) : null}
                                </div>
                            )}

                            {oneWay ? (
                                <>
                                    {bothChosen && !samePair ? (
                                        <p className="text-muted-foreground text-xs">
                                            To take this, someone needs a{" "}
                                            {symB} line to you, and you need a{" "}
                                            {symA} line to them. {symA} they
                                            already owe you settles as debt and
                                            needs no line.
                                        </p>
                                    ) : null}
                                    {existingOneWay ? (
                                        <p className="text-xs text-amber-800 dark:text-amber-300">
                                            You already have an order for {symA}{" "}
                                            → {symB}. Posting replaces it,
                                            including when it is half of a
                                            two-way rate.
                                        </p>
                                    ) : null}
                                </>
                            ) : (
                                <CanFillHint
                                    kind="two-way"
                                    a={assetA}
                                    b={assetB}
                                    symbols={{ a: symA ?? "", b: symB ?? "" }}
                                />
                            )}
                            <ForwardingNote
                                assets={[
                                    { id: assetA, symbol: symA },
                                    { id: assetB, symbol: symB },
                                ]}
                            />

                            <Collapsible
                                open={expiryOpen}
                                onOpenChange={setExpiryOpen}
                            >
                                <CollapsibleTrigger asChild>
                                    <Button
                                        type="button"
                                        variant="ghost"
                                        className="text-muted-foreground h-8 w-full justify-between px-2 text-sm font-medium"
                                    >
                                        More options
                                        <ChevronDown
                                            className={cn(
                                                "size-4 transition-transform duration-200",
                                                expiryOpen && "rotate-180",
                                            )}
                                        />
                                    </Button>
                                </CollapsibleTrigger>
                                <CollapsibleContent className="grid gap-4 pt-2">
                                    {oneWay ? null : (
                                    <label
                                        htmlFor="separate-limits"
                                        className="hover:bg-muted/40 flex cursor-pointer items-start gap-3 rounded-lg border p-3 text-sm leading-snug transition-colors"
                                    >
                                        <Checkbox
                                            id="separate-limits"
                                            checked={separate}
                                            onCheckedChange={(checked) =>
                                                setSeparate(checked === true)
                                            }
                                            className="mt-0.5"
                                        />
                                        <span>
                                            <span className="font-medium">
                                                Different limit each way
                                            </span>
                                            <span className="text-muted-foreground block text-xs">
                                                Set the two limits yourself,
                                                for example to take more of one
                                                asset than the other.
                                            </span>
                                        </span>
                                    </label>
                                    )}
                                    <form.Field
                                        name="expiresAtSeconds"
                                        children={(field) => (
                                            <ExpiresField
                                                value={field.state.value}
                                                onChange={(v) =>
                                                    field.handleChange(v)
                                                }
                                            />
                                        )}
                                    />
                                </CollapsibleContent>
                            </Collapsible>

                            <form.AppForm>
                                <form.SubmitButton
                                    labels={["Post rate", "Posting…"]}
                                    loading={
                                        setExchange.isPending ||
                                        setOffer.isPending
                                    }
                                    disabled={!ready}
                                />
                            </form.AppForm>
                        </>
                    );
                }}
            />
        </form>
    );
}
