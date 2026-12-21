import type { Asset } from "@/lib/graphql";

import { useStore } from "@tanstack/react-form";
import { ChevronDown } from "lucide-react";
import { useRef, useState } from "react";
import { Link } from "react-router-dom";

import { ClaimToWallet } from "@/components/amount-row";
import { BalanceLabel } from "@/components/balance-label";
import { CanFillHint } from "@/components/can-fill-hint";
import { AssetField, ExpiresField, amountUnit } from "@/components/form-fields";
import { QueryError } from "@/components/query-error";

import {
    useCashVault,
    usePendingTokenBalance,
    useTokenPrecisionMap,
    useWalletBalance,
} from "@/hooks/use-tally-data";
import { useDebitTokens, useSetCashQuote } from "@/hooks/use-tally-mutations";
import {
    amountPlaceholder,
    convertAtQuotedRate,
    displayAmount,
    humanToRaw,
    invertQuotedRate,
} from "@/lib/amount";
import { amountFieldValidator, useAppForm } from "@/lib/form";
import { tokenLabel, tokenPrecisionMessage } from "@/lib/token";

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
    if (!/^\d+$/.test(raw.trim()) || n <= 0 || n > 0xffffffff) return undefined;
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
            const tallyPrec = precisionRef.current(value.assetId);
            const fee = value.fee.trim() || "0";
            if (value.direction === "buy") {
                await setCash.mutateAsync({
                    assetId: value.assetId,
                    tokenId: token,
                    direction: "out",
                    feeFixed: fee,
                    toRate: value.price.trim(),
                    remaining: value.quantity.trim(),
                    expiresAtSeconds: value.expiresAtSeconds,
                    fundTokens: value.fundTokens.trim() || "0",
                });
                onDone();
                return;
            }
            const rate = invertQuotedRate(value.price, tallyPrec, tokenPrec);
            const remaining = convertAtQuotedRate(
                value.quantity,
                value.price,
                tallyPrec,
                tokenPrec,
            );
            const feeTokens = convertAtQuotedRate(
                fee,
                value.price,
                tallyPrec,
                tokenPrec,
            );
            if (!rate || !remaining || !feeTokens) {
                toast.error(
                    "That amount is too small to convert at this price.",
                );
                return;
            }
            await setCash.mutateAsync({
                assetId: value.assetId,
                tokenId: token,
                direction: "in",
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
    const { precision: tokenPrecisions, failed } = useTokenPrecisionMap([
        tokenId ?? 0,
    ]);
    tokenPrecisionRef.current = tokenPrecisions;
    const buying = useStore(form.store, (s) => s.values.direction === "buy");
    const wallet = useWalletBalance(buying ? tokenId : undefined);
    const vault = useCashVault();
    const { data: pendingBalance } = usePendingTokenBalance(
        buying ? tokenId : undefined,
    );
    const claim = useDebitTokens();

    return (
        <form
            className="grid min-w-0 grid-cols-1 gap-4 [&_button[type=submit]]:min-h-11"
            onSubmit={(e) => {
                e.preventDefault();
                e.stopPropagation();
                void form.handleSubmit();
            }}
        >
            <p className="text-muted-foreground text-sm">
                This fixed offer uses your{" "}
                <Link to="/tokens" className="underline underline-offset-4">
                    Trading vault
                </Link>
                , not a swap pool. Posting again for the same pair and direction
                replaces your offer.
            </p>
            <form.Subscribe
                selector={(s) => s.values}
                children={(values) => {
                    const asset = assets.find((a) => a.id === values.assetId);
                    const sym = asset?.symbol.toUpperCase();
                    const tokenName = tokenId ? tokenLabel(tokenId) : "token";
                    const tallyPrec =
                        values.assetId !== undefined
                            ? precisionOf(values.assetId)
                            : undefined;
                    const tokenPrec =
                        tokenId !== undefined
                            ? tokenPrecisions.get(tokenId)
                            : undefined;
                    const selling = values.direction === "sell";
                    const fee = values.fee.trim() || "0";
                    const feeValid =
                        tallyPrec !== undefined &&
                        !amountFieldValidator(tallyPrec)({ value: fee });
                    const priceValid =
                        tokenPrec !== undefined &&
                        !amountFieldValidator(tokenPrec, { allowZero: false })({
                            value: values.price,
                        });
                    // The stored fee is in the taker's input, not always the IOU.
                    const feeFixed = !feeValid
                        ? null
                        : !selling || !/[1-9]/.test(fee)
                          ? fee
                          : priceValid
                            ? convertAtQuotedRate(
                                  fee,
                                  values.price,
                                  tallyPrec,
                                  tokenPrec,
                              )
                            : null;
                    const validateFunding =
                        tokenPrec === undefined
                            ? undefined
                            : amountFieldValidator(tokenPrec, {
                                  allowEmpty: true,
                              });
                    const funding = !selling && /[1-9]/.test(values.fundTokens);
                    const walletShort =
                        funding &&
                        wallet.isSuccess &&
                        tokenPrec !== undefined &&
                        humanToRaw(values.fundTokens, tokenPrec) >
                            humanToRaw(wallet.data, tokenPrec);
                    const ready =
                        values.assetId !== undefined &&
                        tokenId !== undefined &&
                        priceValid &&
                        feeFixed !== null &&
                        !claim.isPending &&
                        (!funding || (wallet.isSuccess && !walletShort)) &&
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
                                        className="min-h-10"
                                        aria-pressed={values.direction === next}
                                        onClick={() =>
                                            form.setFieldValue(
                                                "direction",
                                                next,
                                            )
                                        }
                                    >
                                        {next === "sell"
                                            ? "Sell IOUs"
                                            : "Buy IOUs"}
                                    </Button>
                                ))}
                            </div>
                            <p className="text-muted-foreground text-sm">
                                {selling
                                    ? "Tokens go into your vault. The IOU reduces what the buyer owes you first, then you owe them the rest."
                                    : "You pay tokens from your vault. The IOU reduces what you owe the seller first, then they owe you the rest."}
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

                            {tokenId !== undefined &&
                            tokenPrec === undefined ? (
                                <p
                                    role="status"
                                    className="text-muted-foreground text-sm"
                                >
                                    {tokenPrecisionMessage(
                                        tokenId,
                                        failed.has(tokenId),
                                    )}
                                </p>
                            ) : null}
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
                                    tallyPrec === undefined
                                        ? undefined
                                        : {
                                              onChange: amountFieldValidator(
                                                  tallyPrec,
                                                  { allowEmpty: true },
                                              ),
                                              onSubmit: amountFieldValidator(
                                                  tallyPrec,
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
                                            tallyPrec !== undefined
                                                ? amountPlaceholder(tallyPrec)
                                                : "0"
                                        }
                                    />
                                )}
                            />

                            {selling ? null : (
                                <form.AppField
                                    name="fundTokens"
                                    validators={{
                                        onChange: validateFunding,
                                        onSubmit: validateFunding,
                                    }}
                                    children={(field) => (
                                        <field.TextField
                                            label="Add from wallet"
                                            description={
                                                tokenId !== undefined &&
                                                vault.isSuccess
                                                    ? `In your vault: ${displayAmount(vault.data.find((v) => v.tokenId === tokenId)?.balance ?? "0")} ${tokenName}. Adding more is optional. All offers paying this token share that balance.`
                                                    : "Optional. Tokens move from your wallet to the vault when you post."
                                            }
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
                                                !wallet.isSuccess ? null : (
                                                    <BalanceLabel
                                                        balance={wallet.data}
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

                            {walletShort ? (
                                <p
                                    className="text-destructive text-sm"
                                    role="status"
                                >
                                    You can’t add more than your wallet balance.
                                </p>
                            ) : buying &&
                              wallet.isError &&
                              tokenPrec !== undefined ? (
                                <QueryError
                                    what="your wallet balance"
                                    onRetry={() => void wallet.refetch()}
                                />
                            ) : null}
                            {buying && tokenId !== undefined ? (
                                <ClaimToWallet
                                    tokenId={tokenId}
                                    amount={pendingBalance}
                                    claiming={claim.isPending}
                                    disabled={setCash.isPending}
                                    onClaim={(amount) =>
                                        claim.mutate({ tokenId, amount })
                                    }
                                />
                            ) : null}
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
                                        className="text-muted-foreground h-10 w-full justify-between px-2 text-sm font-medium"
                                    >
                                        Set fee and expiry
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
                                            tallyPrec === undefined
                                                ? undefined
                                                : {
                                                      onChange:
                                                          amountFieldValidator(
                                                              tallyPrec,
                                                              {
                                                                  allowEmpty: true,
                                                              },
                                                          ),
                                                      onSubmit:
                                                          amountFieldValidator(
                                                              tallyPrec,
                                                              {
                                                                  allowEmpty: true,
                                                              },
                                                          ),
                                                  }
                                        }
                                        children={(field) => (
                                            <field.TextField
                                                label={`Flat fee (${sym ?? "IOU"})`}
                                                description={
                                                    selling
                                                        ? "Converted to tokens at your price and deducted from the buyer’s tokens before conversion."
                                                        : "Deducted from the IOU amount before calculating the token payout."
                                                }
                                                inputMode="decimal"
                                                placeholder={
                                                    tallyPrec !== undefined
                                                        ? amountPlaceholder(
                                                              tallyPrec,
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

                            {sym && tokenPrec !== undefined ? (
                                <p
                                    className="bg-muted/40 rounded-lg p-3 text-sm tabular-nums [overflow-wrap:anywhere]"
                                    role="status"
                                >
                                    {feeFixed !== null ? (
                                        <>
                                            Your fee per fill:{" "}
                                            <strong>
                                                {displayAmount(feeFixed)}{" "}
                                                {selling ? tokenName : sym}
                                            </strong>
                                            . No forwarding fee applies to this
                                            offer.
                                        </>
                                    ) : priceValid && feeValid ? (
                                        "That fee is too small to convert to tokens. Increase it or enter 0."
                                    ) : (
                                        "Enter a valid price and fee to see your fee per fill."
                                    )}
                                </p>
                            ) : null}
                            <form.AppForm>
                                <form.SubmitButton
                                    labels={["Post offer", "Posting…"]}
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
