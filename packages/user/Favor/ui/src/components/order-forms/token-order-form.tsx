import { useRef, useState } from "react";
import { Link } from "react-router-dom";
import { useStore } from "@tanstack/react-form";

import { ChevronDown } from "lucide-react";

import { BalanceLabel } from "@/components/balance-label";
import { CanFillHint } from "@/components/can-fill-hint";
import {
    AssetField,
    ExpiresField,
    amountUnit,
} from "@/components/form-fields";
import {
    useTokenPrecisionMap,
    useWalletBalance,
} from "@/hooks/use-favor-data";
import { useSetCashQuote } from "@/hooks/use-favor-mutations";
import {
    amountPlaceholder,
    convertAtQuotedRate,
    displayAmount,
    humanToRaw,
    invertQuotedRate,
} from "@/lib/amount";
import { amountFieldValidator, useAppForm } from "@/lib/form";
import { tokenLabel } from "@/lib/token";
import type { Asset } from "@/lib/graphql";

import { cn } from "@shared/lib/utils";
import { Button } from "@shared/shadcn/ui/button";
import {
    Collapsible,
    CollapsibleContent,
    CollapsibleTrigger,
} from "@shared/shadcn/ui/collapsible";
import { toast } from "@shared/shadcn/ui/sonner";

type Direction = "buy" | "sell";

function parseTokenId(raw: string): number | undefined {
    const n = Number(raw.trim());
    if (!Number.isInteger(n) || n <= 0) return undefined;
    return n;
}

/**
 * Buy or sell an IOU for tokens. Price and quantity are always typed in IOU
 * terms. A sell is stored in token terms, so the form converts it. The
 * person never types an inverted price.
 */
export function TokenOrderForm({
    assets,
    precisionOf,
    onDone,
}: {
    assets: Asset[];
    precisionOf: (id: number) => number;
    onDone: () => void;
}) {
    const setCash = useSetCashQuote();
    const [moreOpen, setMoreOpen] = useState(false);
    // useAppForm keeps the first onSubmit, so it reads these through refs.
    const tokenPrecisionRef = useRef(new Map<number, number>());
    const precisionRef = useRef(precisionOf);
    precisionRef.current = precisionOf;

    const form = useAppForm({
        defaultValues: {
            direction: "sell" as Direction,
            assetId: undefined as number | undefined,
            tokenId: "",
            price: "",
            quantity: "",
            fee: "",
            fundTokens: "",
            expiresAtSeconds: 0,
        },
        onSubmit: async ({ value }) => {
            const token = parseTokenId(value.tokenId);
            if (value.assetId === undefined || token === undefined) {
                toast.error("Pick an IOU and a token number.");
                return;
            }
            const tokenPrec = tokenPrecisionRef.current.get(token);
            if (tokenPrec === undefined) {
                toast.error("That token's precision isn't loaded yet.");
                return;
            }
            const favorPrec = precisionRef.current(value.assetId);
            const fee = value.fee.trim() || "0";
            if (value.direction === "buy") {
                await setCash.mutateAsync({
                    assetId: value.assetId,
                    tokenId: token,
                    isOut: true,
                    feeFixed: fee,
                    toRate: value.price.trim(),
                    remaining: value.quantity.trim(),
                    expiresAtSeconds: value.expiresAtSeconds,
                    fundTokens: value.fundTokens.trim() || "0",
                });
                onDone();
                return;
            }
            const rate = invertQuotedRate(value.price, favorPrec, tokenPrec);
            const remaining = convertAtQuotedRate(
                value.quantity,
                value.price,
                favorPrec,
                tokenPrec,
            );
            const feeTokens = convertAtQuotedRate(
                fee,
                value.price,
                favorPrec,
                tokenPrec,
            );
            if (!rate || !remaining || !feeTokens) {
                toast.error("That amount is too small to convert at this price.");
                return;
            }
            await setCash.mutateAsync({
                assetId: value.assetId,
                tokenId: token,
                isOut: false,
                feeFixed: feeTokens,
                toRate: rate,
                remaining,
                expiresAtSeconds: value.expiresAtSeconds,
                // A rate that buys tokens pays none out, so nothing to put up.
                fundTokens: "0",
            });
            onDone();
        },
    });

    const tokenRaw = useStore(form.store, (s) => s.values.tokenId);
    const tokenId = parseTokenId(tokenRaw);
    const { precision: tokenPrecisions } = useTokenPrecisionMap([tokenId ?? 0]);
    tokenPrecisionRef.current = tokenPrecisions;
    const { data: walletBalance, isSuccess: walletReady } =
        useWalletBalance(tokenId);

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
                Trade an IOU for tokens at a price you set. Tokens you pay out
                come from your cash vault, which you can add to when you post.
                Tokens you receive go into it, and you can take them out on the{" "}
                <Link to="/tokens" className="underline underline-offset-4">
                    Tokens page
                </Link>
                .
            </p>
            <form.Subscribe
                selector={(s) => s.values}
                children={(values) => {
                    const asset = assets.find((a) => a.id === values.assetId);
                    const sym = asset?.symbol.toUpperCase();
                    const tokenName = tokenId ? tokenLabel(tokenId) : "token";
                    const favorPrec =
                        values.assetId !== undefined
                            ? precisionOf(values.assetId)
                            : undefined;
                    const tokenPrec =
                        tokenId !== undefined
                            ? tokenPrecisions.get(tokenId)
                            : undefined;
                    const selling = values.direction === "sell";
                    const fundTokensError = (value: string) => {
                        if (tokenPrec === undefined) return undefined;
                        const invalid = amountFieldValidator(tokenPrec, {
                            allowEmpty: true,
                        })({ value });
                        if (invalid) return invalid;
                        if (
                            value.trim() &&
                            walletReady &&
                            humanToRaw(value, tokenPrec) >
                                humanToRaw(walletBalance ?? "0", tokenPrec)
                        ) {
                            return `More than your balance (${displayAmount(walletBalance ?? "0")}).`;
                        }
                        return undefined;
                    };
                    const ready =
                        values.assetId !== undefined &&
                        tokenId !== undefined &&
                        values.price.trim() !== "" &&
                        values.quantity.trim() !== "";

                    return (
                        <>
                            <div className="grid grid-cols-2 gap-2">
                                {(["sell", "buy"] as const).map((next) => (
                                    <Button
                                        key={next}
                                        type="button"
                                        variant={
                                            values.direction === next
                                                ? "default"
                                                : "outline"
                                        }
                                        aria-pressed={values.direction === next}
                                        onClick={() =>
                                            form.setFieldValue(
                                                "direction",
                                                next,
                                            )
                                        }
                                    >
                                        {next === "sell"
                                            ? "Sell an IOU for tokens"
                                            : "Buy an IOU with tokens"}
                                    </Button>
                                ))}
                            </div>
                            <p className="text-muted-foreground text-sm">
                                {selling
                                    ? "Someone pays you tokens and you owe them the IOU. The tokens go into your vault."
                                    : "Someone owes you the IOU and you pay them tokens from your vault."}
                            </p>

                            <div className="grid gap-4 sm:grid-cols-2">
                                <form.Field
                                    name="assetId"
                                    children={(field) => (
                                        <AssetField
                                            label="IOU"
                                            assets={assets}
                                            value={field.state.value}
                                            onChange={(id) =>
                                                field.handleChange(id)
                                            }
                                        />
                                    )}
                                />
                                <form.AppField
                                    name="tokenId"
                                    children={(field) => (
                                        <field.TextField
                                            label="Token"
                                            inputMode="numeric"
                                            placeholder="Token number"
                                        />
                                    )}
                                />
                            </div>

                            <form.AppField
                                name="price"
                                validators={
                                    tokenPrec === undefined
                                        ? undefined
                                        : {
                                              onChange: amountFieldValidator(
                                                  tokenPrec,
                                                  { allowEmpty: true },
                                              ),
                                              onSubmit: amountFieldValidator(
                                                  tokenPrec,
                                                  { allowZero: false },
                                              ),
                                          }
                                }
                                children={(field) => (
                                    <field.TextField
                                        label={
                                            sym
                                                ? `Price: 1 ${sym} = ? ${tokenName}`
                                                : "Price"
                                        }
                                        inputMode="decimal"
                                        placeholder="0.45"
                                        endContent={amountUnit(tokenName)}
                                    />
                                )}
                            />
                            <form.AppField
                                name="quantity"
                                validators={
                                    favorPrec === undefined
                                        ? undefined
                                        : {
                                              onChange: amountFieldValidator(
                                                  favorPrec,
                                                  { allowEmpty: true },
                                              ),
                                              onSubmit: amountFieldValidator(
                                                  favorPrec,
                                                  { allowZero: false },
                                              ),
                                          }
                                }
                                children={(field) => (
                                    <field.TextField
                                        label={`Quantity (${sym ?? "IOU"})`}
                                        description="The most you'll trade. It is used up as people fill it."
                                        inputMode="decimal"
                                        placeholder={
                                            favorPrec !== undefined
                                                ? amountPlaceholder(favorPrec)
                                                : "0"
                                        }
                                    />
                                )}
                            />

                            {selling ? null : (
                                <form.AppField
                                    name="fundTokens"
                                    validators={{
                                        onChange: ({ value }) =>
                                            fundTokensError(value),
                                        onSubmit: ({ value }) =>
                                            fundTokensError(value),
                                    }}
                                    children={(field) => (
                                        <field.TextField
                                            label={`Tokens to put up (${tokenName})`}
                                            description="Added to your vault from your wallet when you post, and paid out as people fill this. Optional: post again to add more."
                                            inputMode="decimal"
                                            placeholder={
                                                tokenPrec !== undefined
                                                    ? amountPlaceholder(
                                                          tokenPrec,
                                                      )
                                                    : "0"
                                            }
                                            rightLabel={
                                                tokenId === undefined ||
                                                !walletReady ? null : (
                                                    <BalanceLabel
                                                        balance={
                                                            walletBalance
                                                        }
                                                        precision={tokenPrec}
                                                        onUse={(b) =>
                                                            field.handleChange(
                                                                b,
                                                            )
                                                        }
                                                    />
                                                )
                                            }
                                        />
                                    )}
                                />
                            )}

                            {selling ? (
                                <CanFillHint kind="token-sell" />
                            ) : (
                                <CanFillHint
                                    kind="token-buy"
                                    asset={values.assetId}
                                    symbol={sym ?? "IOU"}
                                />
                            )}

                            <Collapsible
                                open={moreOpen}
                                onOpenChange={setMoreOpen}
                            >
                                <CollapsibleTrigger asChild>
                                    <Button
                                        type="button"
                                        variant="ghost"
                                        className="text-muted-foreground h-8 w-full justify-between px-2 text-sm font-medium"
                                    >
                                        Fee and expiry (none by default)
                                        <ChevronDown
                                            className={cn(
                                                "size-4 transition-transform duration-200",
                                                moreOpen && "rotate-180",
                                            )}
                                        />
                                    </Button>
                                </CollapsibleTrigger>
                                <CollapsibleContent className="grid gap-4 pt-2">
                                    <form.AppField
                                        name="fee"
                                        validators={
                                            favorPrec === undefined
                                                ? undefined
                                                : {
                                                      onChange:
                                                          amountFieldValidator(
                                                              favorPrec,
                                                              {
                                                                  allowEmpty:
                                                                      true,
                                                              },
                                                          ),
                                                      onSubmit:
                                                          amountFieldValidator(
                                                              favorPrec,
                                                              {
                                                                  allowEmpty:
                                                                      true,
                                                              },
                                                          ),
                                                  }
                                        }
                                        children={(field) => (
                                            <field.TextField
                                                label={`Flat fee (${sym ?? "IOU"})`}
                                                description="Taken off what the other person pays, before the price."
                                                inputMode="decimal"
                                                placeholder={
                                                    favorPrec !== undefined
                                                        ? amountPlaceholder(
                                                              favorPrec,
                                                          )
                                                        : "0"
                                                }
                                            />
                                        )}
                                    />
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
                                    labels={["Post order", "Posting…"]}
                                    loading={setCash.isPending}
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
