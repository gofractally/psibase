import type { CashQuote, FxOffer, Obligation } from "@/lib/graphql";

import { useEffect, useRef } from "react";

import {
    Dialog,
    DialogContent,
    DialogDescription,
    DialogFooter,
    DialogHeader,
    DialogTitle,
} from "@/components/ui/dialog";

import { useAssetMap } from "@/hooks/use-assets";
import { useObligations } from "@/hooks/use-tally-data";
import { useCashIn, useCashOut, useTakeFx } from "@/hooks/use-tally-mutations";
import { useTokenDisplay } from "@/hooks/use-token-display";
import {
    amountPlaceholder,
    applyQuotedRate,
    formatRawAmount,
    humanToRaw,
    rawToFixed,
} from "@/lib/amount";
import { amountFieldValidator, useAppForm } from "@/lib/form";

import { Button } from "@shared/shadcn/ui/button";
import { toast } from "@shared/shadcn/ui/sonner";

export type TakeTrade =
    | { kind: "policy"; policy: FxOffer }
    | { kind: "cash"; quote: CashQuote };

/** Sum of `creditor`'s live claim on `debtor` in one asset. */
export function directedDebt(
    rows: Obligation[],
    creditor: string,
    debtor: string,
    assetId: number,
    precision: number,
): bigint {
    let sum = 0n;
    for (const row of rows) {
        if (
            row.creditor !== creditor ||
            row.debtor !== debtor ||
            row.assetId !== assetId
        ) {
            continue;
        }
        sum += humanToRaw(row.amount || "0", precision);
    }
    return sum;
}

function quotedRaw(
    amount: string,
    fee: string,
    fxRate: string,
    fromPrec: number,
    toPrec: number,
    addFee = false,
): bigint | null {
    const shown = applyQuotedRate(
        amount,
        fee,
        fxRate,
        fromPrec,
        toPrec,
        addFee,
    );
    if (!shown) return null;
    const raw = humanToRaw(shown, toPrec);
    return raw > 0n ? raw : null;
}

type BuySplit = {
    /** From-asset of the click that settles debt already owed. */
    rebook: bigint;
    /** From-asset past that debt, which opens a new trade. */
    open: bigint;
    /** To-asset the taker now owes for the rebooked part. */
    rebookTo: bigint;
    /** To-asset the taker receives for the new trade. */
    openTo: bigint;
};

/**
 * The two slices of a buy. Old debt is rebooked (fee on top, a debt). The
 * rest is a new claim (fee off, a receipt). Null when either slice cannot
 * price.
 */
function buySplit(
    amount: string,
    owedRaw: bigint,
    fee: string,
    fxRate: string,
    fromPrec: number,
    toPrec: number,
): BuySplit | null {
    const clicked = humanToRaw(amount, fromPrec);
    if (clicked <= 0n) return null;
    const rebook = clicked < owedRaw ? clicked : owedRaw;
    const open = clicked - rebook;
    const rebookTo =
        rebook > 0n
            ? quotedRaw(
                  rawToFixed(rebook, fromPrec),
                  fee,
                  fxRate,
                  fromPrec,
                  toPrec,
                  true,
              )
            : 0n;
    const openTo =
        open > 0n
            ? quotedRaw(
                  rawToFixed(open, fromPrec),
                  fee,
                  fxRate,
                  fromPrec,
                  toPrec,
                  false,
              )
            : 0n;
    if (rebookTo === null || openTo === null) return null;
    return { rebook, open, rebookTo, openTo };
}

/**
 * Signed to-asset of a buy: the new trade's receipt minus the rebooked
 * debt. Positive means the taker receives. Negative means they owe.
 */
function buyNetRaw(
    amount: string,
    owedRaw: bigint,
    fee: string,
    fxRate: string,
    fromPrec: number,
    toPrec: number,
): bigint | null {
    const split = buySplit(amount, owedRaw, fee, fxRate, fromPrec, toPrec);
    return split ? split.openTo - split.rebookTo : null;
}

export function TakeTradeDialog({
    trade,
    taker,
    poster,
    display,
    onOpenChange,
}: {
    trade: TakeTrade | null;
    taker: string;
    poster: string;
    display: string;
    onOpenChange: (open: boolean) => void;
}) {
    const { byId, symbolOf, precisionOf } = useAssetMap();
    const cashOut = useCashOut();
    const cashIn = useCashIn();
    const takeFx = useTakeFx();
    const policy = trade?.kind === "policy" ? trade.policy : null;
    const quote = trade?.kind === "cash" ? trade.quote : null;
    const buying = policy?.posterIsCreditor === true;
    const selling = policy?.posterIsCreditor === false;
    const {
        data: obligations = [],
        isLoading: obligationsLoading,
        isError: obligationsError,
        refetch: retryObligations,
    } = useObligations();
    const token = useTokenDisplay(quote?.tokenId);
    const tokenPrec = token.precision;
    const tokenFailed = token.failed;
    const nowSec = Math.floor(Date.now() / 1000);
    const assetPrec = (id: number): number | undefined =>
        byId.has(id) ? precisionOf(id) : undefined;

    const fromPrec = policy
        ? assetPrec(policy.fromAsset)
        : quote?.isOut
          ? assetPrec(quote.assetId)
          : tokenPrec;
    const toPrec = policy
        ? assetPrec(policy.toAsset)
        : quote?.isOut
          ? tokenPrec
          : quote
            ? assetPrec(quote.assetId)
            : undefined;

    const remainingRaw =
        policy && fromPrec !== undefined
            ? humanToRaw(policy.remaining || "0", fromPrec)
            : quote && fromPrec !== undefined
              ? humanToRaw(quote.remaining || "0", fromPrec)
              : 0n;
    const claimRaw =
        selling && policy && fromPrec !== undefined
            ? directedDebt(
                  obligations,
                  taker,
                  poster,
                  policy.fromAsset,
                  fromPrec,
              )
            : null;
    // Debt already in this book is rebooked. The rest of the click opens
    // both legs. The cap is the order, not the old bill.
    const owedByTaker =
        buying && policy && fromPrec !== undefined
            ? directedDebt(
                  obligations,
                  poster,
                  taker,
                  policy.fromAsset,
                  fromPrec,
              )
            : 0n;
    const owedHuman =
        fromPrec === undefined
            ? ""
            : formatRawAmount(owedByTaker.toString(), fromPrec).replace(
                  /,/g,
                  "",
              );
    const debtReady = !obligationsLoading && !obligationsError;
    const immediate = buying && debtReady && owedByTaker > 0n;
    // A rebook-only order settles debt and nothing else, so the debt is the cap.
    const rebookOnly = buying && policy?.rebookOnly === true;
    const directCap = selling
        ? claimRaw
        : rebookOnly && debtReady
          ? owedByTaker
          : null;
    const capRaw =
        directCap === null
            ? remainingRaw
            : directCap < remainingRaw
              ? directCap
              : remainingRaw;

    const expired =
        (!!policy && policy.expiresAt !== 0 && policy.expiresAt < nowSec) ||
        (!!quote && quote.expiresAt !== 0 && quote.expiresAt < nowSec);

    const fromSymbol = policy
        ? symbolOf(policy.fromAsset)
        : quote?.isOut
          ? symbolOf(quote.assetId)
          : quote
            ? token.label
            : "";
    const toSymbol = policy
        ? symbolOf(policy.toAsset)
        : quote?.isOut
          ? token.label
          : quote
            ? symbolOf(quote.assetId)
            : "";

    const missingPrecision = fromPrec === undefined || toPrec === undefined;
    let description = "Fill this order.";
    if (missingPrecision) {
        description = tokenFailed
            ? "Couldn't load this token's precision."
            : "Loading this order.";
    } else if (expired) {
        description = "This order has expired.";
    } else if (policy && buying && obligationsError) {
        description = "Couldn't load what you already owe them.";
    } else if (policy && buying && obligationsLoading) {
        description = "Checking what you already owe them.";
    } else if (policy && rebookOnly && immediate) {
        description = `Convert some or all of the ${owedHuman} ${fromSymbol} you owe ${display} into ${toSymbol} at their rate. You still owe them.`;
    } else if (policy && buying && immediate) {
        description = `Convert the ${owedHuman} ${fromSymbol} you owe ${display} into ${toSymbol} at their rate. Filling more opens a new trade.`;
    } else if (policy && buying) {
        description = `You'll owe ${display} the ${fromSymbol} you take, and they'll owe you ${toSymbol}, at their rate.`;
    } else if (policy && selling && obligationsError) {
        description = "Couldn't load what they owe you.";
    } else if (policy && selling && obligationsLoading) {
        description = "Checking what they already owe you.";
    } else if (policy && selling && claimRaw === 0n) {
        description = `${display} doesn't owe you any ${fromSymbol}, so there is nothing to sell.`;
    } else if (policy && selling) {
        description = `Convert the ${fromSymbol} that ${display} owes you into ${toSymbol} at their rate. They still owe you.`;
    } else if (quote?.isOut) {
        description = `You owe ${display} ${fromSymbol} and receive ${toSymbol} from their vault. Check your wallet for a pending transfer.`;
    } else if (quote) {
        description = `Sell ${fromSymbol} from your wallet in one transaction; ${display} will owe you ${toSymbol}.`;
    }

    const submitRef = useRef<() => Promise<void>>(async () => {});
    const form = useAppForm({
        defaultValues: { amount: "" },
        onSubmit: async () => {
            await submitRef.current();
        },
    });

    const tradeKey = policy
        ? `p-${policy.fromAsset}-${policy.toAsset}-${policy.posterIsCreditor ? 1 : 0}`
        : quote
          ? `c-${quote.isOut ? 1 : 0}-${quote.assetId}-${quote.tokenId}`
          : "";
    useEffect(() => {
        form.reset({ amount: "" });
        // A new order should not keep the previous amount.
        // eslint-disable-next-line react-hooks/exhaustive-deps
    }, [tradeKey]);

    submitRef.current = async () => {
        const amount = String(form.state.values.amount ?? "").trim();
        if (!amount || fromPrec === undefined || toPrec === undefined) return;
        if (policy) {
            // Existing from-debt adds the fee onto what the debtor will owe.
            // A new book and a sell subtract it from what the taker receives.
            // A buy that does both is bounded by the net of the two.
            const net = buying
                ? buyNetRaw(
                      amount,
                      owedByTaker,
                      policy.feeFixed,
                      policy.fxRate,
                      fromPrec,
                      toPrec,
                  )
                : quotedRaw(
                      amount,
                      policy.feeFixed,
                      policy.fxRate,
                      fromPrec,
                      toPrec,
                      false,
                  );
            if (net === null) {
                toast.error("That amount is too small at their rate.");
                return;
            }
            await new Promise<void>((resolve, reject) => {
                takeFx.mutate(
                    {
                        poster,
                        fromAsset: policy.fromAsset,
                        toAsset: policy.toAsset,
                        side: policy.posterIsCreditor ? "buy" : "sell",
                        amountFrom: amount,
                        bound: {
                            tag: net < 0n ? "max-debt" : "min-receive",
                            val: rawToFixed(net < 0n ? -net : net, toPrec),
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
            return;
        }
        if (quote && fromPrec !== undefined && toPrec !== undefined) {
            const received = quotedRaw(
                amount,
                quote.feeFixed,
                quote.fxRate,
                fromPrec,
                toPrec,
            );
            if (!received) {
                toast.error("That amount is too small at their rate.");
                return;
            }
            const minOut = rawToFixed(received, toPrec);
            await new Promise<void>((resolve, reject) => {
                const done = {
                    onSuccess: () => {
                        onOpenChange(false);
                        resolve();
                    },
                    onError: (e: Error) => reject(e),
                };
                if (quote.isOut) {
                    cashOut.mutate(
                        {
                            cashier: poster,
                            assetId: quote.assetId,
                            tokenId: quote.tokenId,
                            amountTally: amount,
                            minTokens: minOut,
                        },
                        done,
                    );
                } else {
                    cashIn.mutate(
                        {
                            cashier: poster,
                            assetId: quote.assetId,
                            tokenId: quote.tokenId,
                            amountTokens: amount,
                            minTally: minOut,
                        },
                        done,
                    );
                }
            });
        }
    };

    const nothingLeft =
        !missingPrecision &&
        !expired &&
        capRaw === 0n &&
        !(
            selling &&
            (obligationsLoading || obligationsError || claimRaw === 0n)
        ) &&
        !(buying && (obligationsLoading || obligationsError));
    const blocked =
        (buying && (obligationsLoading || obligationsError)) ||
        expired ||
        nothingLeft ||
        (selling &&
            (obligationsLoading || obligationsError || claimRaw === 0n)) ||
        missingPrecision;
    if (nothingLeft) {
        description =
            rebookOnly && debtReady && owedByTaker === 0n
                ? `You don’t owe ${display} any ${fromSymbol}. This offer only converts an existing debt.`
                : "Nothing is left on this order.";
    }
    const capHuman =
        fromPrec === undefined
            ? ""
            : formatRawAmount(capRaw.toString(), fromPrec);
    // The usual fill is settling the whole debt, so start there.
    const settleRaw = immediate
        ? owedByTaker < capRaw
            ? owedByTaker
            : capRaw
        : 0n;
    const settleHuman =
        fromPrec === undefined
            ? ""
            : formatRawAmount(settleRaw.toString(), fromPrec).replace(/,/g, "");
    useEffect(() => {
        if (!immediate || settleRaw <= 0n || !settleHuman) return;
        form.setFieldValue("amount", settleHuman);
        // Only when this order opens or the debt first loads.
        // eslint-disable-next-line react-hooks/exhaustive-deps
    }, [tradeKey, immediate]);
    const pending = cashOut.isPending || cashIn.isPending || takeFx.isPending;

    return (
        <Dialog open={trade !== null} onOpenChange={onOpenChange}>
            <DialogContent className="sm:max-w-md">
                <DialogHeader>
                    <DialogTitle>Fill order</DialogTitle>
                    <DialogDescription>{description}</DialogDescription>
                </DialogHeader>
                {blocked || fromPrec === undefined || toPrec === undefined ? (
                    <DialogFooter>
                        {policy && obligationsError && (
                            <Button
                                type="button"
                                onClick={() => void retryObligations()}
                            >
                                Retry
                            </Button>
                        )}
                        <Button
                            type="button"
                            variant="outline"
                            onClick={() => onOpenChange(false)}
                        >
                            Close
                        </Button>
                    </DialogFooter>
                ) : (
                    <form
                        className="grid gap-4"
                        onSubmit={(e) => {
                            e.preventDefault();
                            e.stopPropagation();
                            void form.handleSubmit();
                        }}
                    >
                        <form.AppField
                            name="amount"
                            validators={{
                                onChange: ({ value }) => {
                                    const base = amountFieldValidator(
                                        fromPrec,
                                        { allowZero: false },
                                    )({ value });
                                    if (base) return base;
                                    if (
                                        humanToRaw(String(value), fromPrec) >
                                        capRaw
                                    ) {
                                        return `Cannot exceed ${capHuman} ${fromSymbol}`;
                                    }
                                    return undefined;
                                },
                                onSubmit: ({ value }) => {
                                    const base = amountFieldValidator(
                                        fromPrec,
                                        { allowZero: false },
                                    )({ value });
                                    if (base) return base;
                                    if (
                                        humanToRaw(String(value), fromPrec) >
                                        capRaw
                                    ) {
                                        return `Cannot exceed ${capHuman} ${fromSymbol}`;
                                    }
                                    return undefined;
                                },
                            }}
                            children={(field) => (
                                <field.TextField
                                    label={`Amount (${fromSymbol})`}
                                    description={
                                        policy && rebookOnly
                                            ? `Convert up to ${capHuman} ${fromSymbol}. It becomes ${toSymbol} debt.`
                                            : policy && immediate
                                              ? `Up to ${owedHuman} ${fromSymbol} converts existing debt. More opens a new trade, up to ${capHuman} in all.`
                                              : policy && selling
                                                ? `Up to ${capHuman} ${fromSymbol}. This becomes ${toSymbol} debt, same direction.`
                                                : policy
                                                  ? `Up to ${capHuman} ${fromSymbol}. You will owe them that, and they will owe you ${toSymbol}.`
                                                  : `Up to ${capHuman} ${fromSymbol}.`
                                    }
                                    inputMode="decimal"
                                    required
                                    placeholder={amountPlaceholder(fromPrec)}
                                />
                            )}
                        />
                        <form.Subscribe
                            selector={(s) => s.values.amount}
                            children={(amount) => {
                                const net = policy
                                    ? buying
                                        ? buyNetRaw(
                                              String(amount ?? ""),
                                              owedByTaker,
                                              policy.feeFixed,
                                              policy.fxRate,
                                              fromPrec,
                                              toPrec,
                                          )
                                        : quotedRaw(
                                              String(amount ?? ""),
                                              policy.feeFixed,
                                              policy.fxRate,
                                              fromPrec,
                                              toPrec,
                                              false,
                                          )
                                    : quote
                                      ? quotedRaw(
                                            String(amount ?? ""),
                                            quote.feeFixed,
                                            quote.fxRate,
                                            fromPrec,
                                            toPrec,
                                        )
                                      : null;
                                const shown =
                                    net === null
                                        ? "—"
                                        : formatRawAmount(
                                              (net < 0n
                                                  ? -net
                                                  : net
                                              ).toString(),
                                              toPrec,
                                          );
                                const oweNet = net !== null && net < 0n;
                                const split =
                                    policy && buying && immediate
                                        ? buySplit(
                                              String(amount ?? ""),
                                              owedByTaker,
                                              policy.feeFixed,
                                              policy.fxRate,
                                              fromPrec,
                                              toPrec,
                                          )
                                        : null;
                                const money = (raw: bigint, prec: number) =>
                                    formatRawAmount(raw.toString(), prec);
                                const line =
                                    net === null
                                        ? shown
                                        : oweNet
                                          ? `You will owe ${shown} ${toSymbol}.`
                                          : selling
                                            ? `You will be owed ${shown} ${toSymbol}.`
                                            : `You receive ${shown} ${toSymbol}.`;
                                if (split && split.open > 0n && net !== null) {
                                    const netAbs = net < 0n ? -net : net;
                                    return (
                                        <div className="space-y-2 text-sm">
                                            <dl className="text-muted-foreground grid grid-cols-[1fr_auto] gap-x-4 gap-y-1">
                                                <dt>
                                                    Converts{" "}
                                                    {money(
                                                        split.rebook,
                                                        fromPrec,
                                                    )}{" "}
                                                    {fromSymbol} you owe
                                                </dt>
                                                <dd className="text-foreground text-right font-mono">
                                                    you owe{" "}
                                                    {money(
                                                        split.rebookTo,
                                                        toPrec,
                                                    )}{" "}
                                                    {toSymbol}
                                                </dd>
                                                <dt>
                                                    New trade for{" "}
                                                    {money(
                                                        split.open,
                                                        fromPrec,
                                                    )}{" "}
                                                    {fromSymbol}
                                                </dt>
                                                <dd className="text-foreground text-right font-mono">
                                                    you receive{" "}
                                                    {money(
                                                        split.openTo,
                                                        toPrec,
                                                    )}{" "}
                                                    {toSymbol}
                                                </dd>
                                                <dt className="text-foreground font-medium">
                                                    Net
                                                </dt>
                                                <dd className="text-foreground text-right font-mono font-medium">
                                                    {oweNet
                                                        ? "you owe"
                                                        : "you receive"}{" "}
                                                    {money(netAbs, toPrec)}{" "}
                                                    {toSymbol}
                                                </dd>
                                            </dl>
                                            <p className="text-amber-800 dark:text-amber-300">
                                                {money(split.open, fromPrec)}{" "}
                                                {fromSymbol} is past what you
                                                owe. It opens a new trade: you
                                                will owe {display}{" "}
                                                {money(split.open, fromPrec)}{" "}
                                                {fromSymbol} more.
                                            </p>
                                            <Button
                                                type="button"
                                                variant="ghost"
                                                size="sm"
                                                onClick={() =>
                                                    form.setFieldValue(
                                                        "amount",
                                                        settleHuman,
                                                    )
                                                }
                                            >
                                                Convert {settleHuman}{" "}
                                                {fromSymbol} only
                                            </Button>
                                        </div>
                                    );
                                }
                                return (
                                    <div className="flex flex-wrap items-center justify-between gap-2">
                                        <p className="text-muted-foreground text-sm">
                                            {line}
                                        </p>
                                        {policy &&
                                        immediate &&
                                        settleRaw > 0n ? (
                                            <Button
                                                type="button"
                                                variant="ghost"
                                                size="sm"
                                                onClick={() =>
                                                    form.setFieldValue(
                                                        "amount",
                                                        settleHuman,
                                                    )
                                                }
                                            >
                                                Convert {settleHuman}{" "}
                                                {fromSymbol}
                                            </Button>
                                        ) : null}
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
                            <form.AppForm>
                                <form.SubmitButton
                                    labels={["Fill order", "Filling…"]}
                                    loading={pending}
                                />
                            </form.AppForm>
                        </DialogFooter>
                    </form>
                )}
            </DialogContent>
        </Dialog>
    );
}
