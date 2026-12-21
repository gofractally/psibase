import type {
    Asset,
    ForwardOffer,
    TallyRelay,
    TokenRelay,
} from "@/lib/graphql";

import { useStore } from "@tanstack/react-form";
import { Plus } from "lucide-react";
import { useRef, useState } from "react";
import { Link } from "react-router-dom";

import {
    Dialog,
    DialogContent,
    DialogDescription,
    DialogHeader,
    DialogTitle,
} from "@/components/ui/dialog";

import { ClaimToWallet } from "@/components/amount-row";
import { BalanceLabel } from "@/components/balance-label";
import { formatExpiresAt } from "@/components/expires-at-picker";
import { AssetField } from "@/components/form-fields";
import { PoolPriceFields } from "@/components/pool-price-fields";
import { QueryError } from "@/components/query-error";

import { useAssetMap } from "@/hooks/use-assets";
import { useConfirm } from "@/hooks/use-confirm";
import {
    useForwardOffers,
    usePendingTokenBalance,
    useTallyRelays,
    useTokenPrecisionMap,
    useTokenRelays,
    useWalletBalance,
} from "@/hooks/use-tally-data";
import {
    useDebitTokens,
    useRemoveRelay,
    useRemoveTokenRelay,
    useSetRelay,
    useSetRelayFee,
    useSetTokenRelay,
    useSetTokenRelayFee,
} from "@/hooks/use-tally-mutations";
import { amountPlaceholder, displayAmount, humanToRaw } from "@/lib/amount";
import { ppmToPercent } from "@/lib/constants";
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
import { tokenLabel, tokenPrecisionMessage } from "@/lib/token";

import { useCurrentUser } from "@shared/hooks/use-current-user";
import { Button } from "@shared/shadcn/ui/button";

function parseTokenId(raw: string): number | undefined {
    const n = Number(raw.trim());
    if (!/^\d+$/.test(raw.trim()) || n <= 0 || n > 0xffffffff) return undefined;
    return n;
}

function poolKey(owner: string, lo: number, hi: number): string {
    return `${owner}:${lo}:${hi}`;
}

/** Form value for a stored reserve. Strips grouping and extra zeros past the asset's precision. */
function prefillAmount(amount: string, precision: number): string {
    const s = amount.trim().replaceAll(",", "");
    if (!s) return "";
    const [wholeRaw, fracRaw = ""] = s.split(".", 2);
    const whole = wholeRaw.replace(/^0+(?=\d)/, "") || "0";
    if (precision <= 0) return whole;
    const frac = fracRaw.slice(0, precision).replace(/0+$/, "");
    return frac ? `${whole}.${frac}` : whole;
}

// Check the written decimal too: percentFieldValidator accepts exponents
// and ignores trailing zeros beyond the fourth place.
const validateFeeDecimal = amountFieldValidator(4);
const validateFeePercent = percentFieldValidator(MAX_HOP_FEE_PERCENT);
function validateSwapFee(field: { value: string }) {
    if (validateFeeDecimal(field) || validateFeePercent(field)) {
        return "Enter 0 to 99.9999, with up to 4 decimal places";
    }
}

const swapFeeField = {
    name: "feePct",
    validators: { onChange: validateSwapFee, onSubmit: validateSwapFee },
} as const;

const swapFeeInput = {
    label: "Swap fee (%)",
    "aria-label": "Swap fee (%)",
    inputMode: "decimal",
    min: 0,
    max: MAX_HOP_FEE_PERCENT,
    step: MIN_PERCENT_STEP,
    required: true,
    description:
        "Taken from what people send in either direction. You keep IOU fees as part of your claim.",
} as const;

const tokenFeeInput = {
    ...swapFeeInput,
    description: `${swapFeeInput.description} Tally credits token fees to your wallet or pending balance.`,
};

function swapFeePpm(percent: string) {
    return percentStringToPpm(percent, MAX_HOP_FEE_PPM);
}

function PoolHeading({ pair, feePpm }: { pair: string; feePpm: number }) {
    return (
        <div className="flex flex-wrap items-baseline gap-x-3">
            <h4 className="font-medium">{pair}</h4>
            <span className="text-sm tabular-nums">
                Swap fee: {ppmToPercent(feePpm)}
            </span>
        </div>
    );
}

function feeText(offer: ForwardOffer, symbol: string) {
    const percent = ppmToPercent(offer.feePpm);
    if (!/[1-9]/.test(offer.feeFixed)) return percent;
    const fixed = `${displayAmount(offer.feeFixed)} ${symbol}`;
    return offer.feePpm ? `${percent} + ${fixed}` : fixed;
}

/** A pool never sets forwarding terms. IOU routes can use specific rules;
 * the token exchange itself uses only the live currency-wide rule. */
function PoolEarnings({
    assetIds,
    symbolOf,
    token = false,
    compact = false,
}: {
    assetIds: (number | undefined)[];
    symbolOf: (id: number) => string;
    token?: boolean;
    compact?: boolean;
}) {
    const forwards = useForwardOffers();
    const ids = [...new Set(assetIds.filter((id) => id !== undefined))];
    if (!ids.length) return null;
    if (forwards.isError) {
        return (
            <QueryError
                what="your forwarding fees"
                onRetry={() => void forwards.refetch()}
            />
        );
    }
    if (!forwards.isSuccess) {
        return (
            <p className="text-muted-foreground text-sm" role="status">
                Checking forwarding fees…
            </p>
        );
    }
    const now = Math.floor(Date.now() / 1000);
    return (
        <div
            className={
                compact
                    ? "text-sm"
                    : "bg-muted/40 space-y-2 rounded-lg p-3 text-sm"
            }
        >
            {!compact ? (
                <>
                    <h3 className="font-medium">Forwarding fees</h3>
                    <p className="text-muted-foreground">
                        {token
                            ? "Your optional currency-wide fee is added to a direct buyer’s IOU cost and deducted from a seller’s IOU payout. Routed token delivery adds no forwarding fee."
                            : "You keep the forwarding fee on the outgoing IOU. The pool can only pay out where you allow forwarding."}
                    </p>
                </>
            ) : null}
            <ul className="divide-y">
                {ids.map((id) => {
                    const symbol = symbolOf(id);
                    const terms = forwards.data.filter(
                        (offer) => offer.assetId === id,
                    );
                    const live = terms.filter(
                        (offer) => !offer.expiresAt || offer.expiresAt >= now,
                    );
                    const global = live.find((offer) => offer.isGlobal);
                    const off = terms.some((offer) => offer.isGlobal)
                        ? "Expired"
                        : "Off";
                    const custom = token
                        ? []
                        : [
                              ...new Set(
                                  live
                                      .filter((offer) => !offer.isGlobal)
                                      .map((offer) => feeText(offer, symbol)),
                              ),
                          ];
                    return (
                        <li
                            key={id}
                            className="flex flex-wrap items-center justify-between gap-x-3 py-1"
                        >
                            <div className="min-w-0 [overflow-wrap:anywhere]">
                                <p className="tabular-nums">
                                    <span className="font-medium">
                                        {token
                                            ? `Currency-wide ${symbol} forwarding`
                                            : `Forwarding ${symbol} out`}
                                        :{" "}
                                    </span>
                                    {global ? (
                                        <>
                                            {feeText(global, symbol)}
                                            {global.expiresAt
                                                ? ` until ${formatExpiresAt(global.expiresAt)}`
                                                : null}
                                        </>
                                    ) : token ? (
                                        off
                                    ) : custom.length ? (
                                        "Custom rules only"
                                    ) : (
                                        `${off} — no ${symbol} payouts`
                                    )}
                                </p>
                                {custom.length ? (
                                    <p className="text-muted-foreground">
                                        Custom forwarding fees take priority:{" "}
                                        {custom.join("; ")}.
                                    </p>
                                ) : null}
                            </div>
                            <Link
                                className="text-primary inline-flex min-h-10 items-center underline underline-offset-4"
                                to={`/settings?asset=${id}`}
                            >
                                {global || custom.length ? "Manage" : "Set up"}{" "}
                                {symbol} forwarding
                            </Link>
                        </li>
                    );
                })}
            </ul>
            {!compact ? (
                <p className="text-muted-foreground">
                    Pool changes don’t affect your forwarding settings.
                </p>
            ) : null}
        </div>
    );
}

function IouPoolForm({
    assets,
    symbolOf,
    precisionOf,
    existing,
    onPosted,
}: {
    assets: Asset[];
    symbolOf: (id: number) => string;
    precisionOf: (id: number) => number;
    existing?: TallyRelay | null;
    onPosted: () => void;
}) {
    const setRelay = useSetRelay();
    const setFee = useSetRelayFee();
    const { data: user } = useCurrentUser();
    const [initial] = useState(() => ({
        assetA: existing?.assetLo,
        assetB: existing?.assetHi,
        reserveA: existing
            ? prefillAmount(existing.reserveLo, precisionOf(existing.assetLo))
            : "",
        reserveB: existing
            ? prefillAmount(existing.reserveHi, precisionOf(existing.assetHi))
            : "",
        feePct: ppmToPercentInput(existing?.feePpm ?? 0),
    }));
    // Compare to the opening snapshot, not live reserves that may have moved
    // during the edit. A change in decimal formatting isn't a reserve edit.
    const changeFor = (values: typeof initial) => {
        if (
            !existing ||
            prefillAmount(values.reserveA, precisionOf(existing.assetLo)) !==
                initial.reserveA ||
            prefillAmount(values.reserveB, precisionOf(existing.assetHi)) !==
                initial.reserveB
        )
            return "pool";
        return swapFeePpm(values.feePct) === existing.feePpm ? "none" : "fee";
    };
    const form = useAppForm({
        defaultValues: initial,
        onSubmit: async ({ value }) => {
            if (
                value.assetA === undefined ||
                value.assetB === undefined ||
                value.assetA === value.assetB ||
                !value.reserveA.trim() ||
                !value.reserveB.trim()
            ) {
                return;
            }
            const change = changeFor(value);
            if (change === "none") return;
            const pool = {
                assetA: value.assetA,
                assetB: value.assetB,
                feePpm: swapFeePpm(value.feePct),
            };
            if (change === "fee") {
                await setFee.mutateAsync(pool);
            } else {
                await setRelay.mutateAsync({
                    ...pool,
                    reserveA: value.reserveA.trim(),
                    reserveB: value.reserveB.trim(),
                });
            }
            onPosted();
        },
    });

    return (
        <form
            className="grid min-w-0 grid-cols-1 gap-4 [&_button[type=submit]]:min-h-11"
            onSubmit={(e) => {
                e.preventDefault();
                e.stopPropagation();
                void form.handleSubmit();
            }}
        >
            <form.Subscribe
                selector={(s) => s.values}
                children={(values) => {
                    const precA =
                        values.assetA !== undefined
                            ? precisionOf(values.assetA)
                            : 0;
                    const precB =
                        values.assetB !== undefined
                            ? precisionOf(values.assetB)
                            : 0;

                    const assetsDiffer =
                        values.assetA !== undefined &&
                        values.assetB !== undefined &&
                        values.assetA !== values.assetB;
                    const change = changeFor(values);
                    return (
                        <>
                            <div className="grid gap-4 sm:grid-cols-2">
                                <form.Field
                                    name="assetA"
                                    children={(field) => (
                                        <AssetField
                                            label="Asset A"
                                            assets={assets}
                                            value={field.state.value}
                                            disabled={!!existing}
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
                                            label="Asset B"
                                            assets={assets}
                                            value={field.state.value}
                                            disabled={!!existing}
                                            onChange={(id) =>
                                                field.handleChange(id)
                                            }
                                        />
                                    )}
                                />
                            </div>
                            {values.assetA !== undefined &&
                            values.assetA === values.assetB ? (
                                <p className="text-destructive text-sm">
                                    Pick two different assets.
                                </p>
                            ) : null}
                            <PoolPriceFields
                                symbolA={
                                    values.assetA !== undefined
                                        ? symbolOf(values.assetA).toUpperCase()
                                        : "Asset A"
                                }
                                symbolB={
                                    values.assetB !== undefined
                                        ? symbolOf(values.assetB).toUpperCase()
                                        : "Asset B"
                                }
                                precisionA={precA}
                                precisionB={precB}
                                reserveA={values.reserveA}
                                reserveB={values.reserveB}
                                disabled={!assetsDiffer}
                                onReserves={(reserveA, reserveB) => {
                                    form.setFieldValue("reserveA", reserveA);
                                    form.setFieldValue("reserveB", reserveB);
                                }}
                            />
                            <div className="grid gap-4 sm:grid-cols-2">
                                <form.AppField
                                    name="reserveA"
                                    validators={{
                                        onChange: amountFieldValidator(precA, {
                                            allowZero: false,
                                        }),
                                        onSubmit: amountFieldValidator(precA, {
                                            allowZero: false,
                                        }),
                                    }}
                                    children={(field) => (
                                        <field.TextField
                                            label={
                                                values.assetA !== undefined
                                                    ? `${symbolOf(values.assetA).toUpperCase()} reserve`
                                                    : "Reserve A"
                                            }
                                            inputMode="decimal"
                                            placeholder={amountPlaceholder(
                                                precA,
                                            )}
                                            required
                                        />
                                    )}
                                />
                                <form.AppField
                                    name="reserveB"
                                    validators={{
                                        onChange: amountFieldValidator(precB, {
                                            allowZero: false,
                                        }),
                                        onSubmit: amountFieldValidator(precB, {
                                            allowZero: false,
                                        }),
                                    }}
                                    children={(field) => (
                                        <field.TextField
                                            label={
                                                values.assetB !== undefined
                                                    ? `${symbolOf(values.assetB).toUpperCase()} reserve`
                                                    : "Reserve B"
                                            }
                                            inputMode="decimal"
                                            placeholder={amountPlaceholder(
                                                precB,
                                            )}
                                            required
                                        />
                                    )}
                                />
                            </div>
                            <form.AppField {...swapFeeField}>
                                {(field) => (
                                    <field.TextField {...swapFeeInput} />
                                )}
                            </form.AppField>
                            {assetsDiffer ? (
                                <PoolEarnings
                                    assetIds={[values.assetA, values.assetB]}
                                    symbolOf={symbolOf}
                                />
                            ) : null}
                            <form.AppForm>
                                <form.SubmitButton
                                    labels={
                                        existing
                                            ? [
                                                  change === "fee"
                                                      ? "Save fee"
                                                      : "Save",
                                                  "Saving…",
                                              ]
                                            : ["Post pool", "Posting…"]
                                    }
                                    loading={
                                        setRelay.isPending || setFee.isPending
                                    }
                                    disabled={
                                        !user ||
                                        change === "none" ||
                                        !assetsDiffer ||
                                        !values.reserveA.trim() ||
                                        !values.reserveB.trim()
                                    }
                                />
                            </form.AppForm>
                        </>
                    );
                }}
            />
        </form>
    );
}

function PendingTokenCredit({
    tokenId,
    claim,
    disabled,
}: {
    tokenId: number;
    claim: ReturnType<typeof useDebitTokens>;
    disabled: boolean;
}) {
    const pending = usePendingTokenBalance(tokenId);
    if (pending.isError) {
        return (
            <QueryError
                what={`your pending ${tokenLabel(tokenId)} balance`}
                onRetry={() => void pending.refetch()}
            />
        );
    }
    return (
        <ClaimToWallet
            amount={pending.data}
            tokenId={tokenId}
            claiming={claim.isPending && claim.variables.tokenId === tokenId}
            disabled={disabled || claim.isPending || pending.isFetching}
            onClaim={(amount) => claim.mutate({ tokenId, amount })}
        />
    );
}

function TokenPoolForm({
    assets,
    symbolOf,
    precisionOf,
    pools,
    onPosted,
}: {
    assets: Asset[];
    pools: TokenRelay[];
    symbolOf: (id: number) => string;
    precisionOf: (id: number) => number;
    onPosted: () => void;
}) {
    const setRelay = useSetTokenRelay();
    // useAppForm keeps the first onSubmit. Re-check the current funding state
    // before the mutation credits tokens from the wallet.
    const tokenState = useRef({
        tokenId: undefined as number | undefined,
        canFund: false,
    });
    const form = useAppForm({
        defaultValues: {
            assetId: undefined as number | undefined,
            tokenId: "",
            reserveTally: "",
            reserveTokens: "",
            feePct: "0",
        },
        onSubmit: async ({ value }) => {
            const tokenId = parseTokenId(value.tokenId);
            const state = tokenState.current;
            if (
                value.assetId === undefined ||
                tokenId === undefined ||
                state.tokenId !== tokenId ||
                !state.canFund ||
                !value.reserveTally.trim() ||
                !value.reserveTokens.trim()
            ) {
                return;
            }
            await setRelay.mutateAsync({
                assetId: value.assetId,
                tokenId,
                reserveTally: value.reserveTally.trim(),
                reserveTokens: value.reserveTokens.trim(),
                feePpm: swapFeePpm(value.feePct),
            });
            onPosted();
        },
    });
    const assetId = useStore(form.store, (s) => s.values.assetId);
    const tokenIdRaw = useStore(form.store, (s) => s.values.tokenId);
    const reserveTokensRaw = useStore(
        form.store,
        (s) => s.values.reserveTokens,
    );
    const tokenId = parseTokenId(tokenIdRaw);
    const {
        precision: tokenPrecisions,

        failed: tokenFailed,
    } = useTokenPrecisionMap(tokenId === undefined ? [] : [tokenId]);
    const tokenPrecision =
        tokenId === undefined ? undefined : tokenPrecisions.get(tokenId);
    const duplicate = pools.some(
        (p) => p.assetId === assetId && p.tokenId === tokenId,
    );
    const wallet = useWalletBalance(tokenId);
    const debitTokens = useDebitTokens();

    // A claim changes the wallet without editing the amount. Don't leave a
    // stale field error blocking a newly funded reserve.
    const walletShort =
        wallet.isSuccess &&
        tokenPrecision !== undefined &&
        humanToRaw(reserveTokensRaw, tokenPrecision) >
            humanToRaw(wallet.data, tokenPrecision);
    const canFund =
        tokenPrecision !== undefined &&
        wallet.isSuccess &&
        !walletShort &&
        !duplicate &&
        !debitTokens.isPending;
    tokenState.current = { tokenId, canFund };
    const validateTokens =
        tokenPrecision === undefined
            ? undefined
            : amountFieldValidator(tokenPrecision, { allowZero: false });

    return (
        <form
            className="grid min-w-0 grid-cols-1 gap-4 [&_button[type=submit]]:min-h-11"
            onSubmit={(e) => {
                e.preventDefault();
                e.stopPropagation();
                void form.handleSubmit();
            }}
        >
            <form.Subscribe
                selector={(s) => s.values}
                children={(values) => {
                    const prec =
                        values.assetId !== undefined
                            ? precisionOf(values.assetId)
                            : 0;

                    return (
                        <>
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
                                    validators={{
                                        onSubmit: ({ value }) =>
                                            parseTokenId(value) === undefined
                                                ? "Enter a token id"
                                                : undefined,
                                    }}
                                    children={(field) => (
                                        <field.TextField
                                            label="Token id"
                                            inputMode="numeric"
                                            required
                                        />
                                    )}
                                />
                            </div>
                            {duplicate ? (
                                <p
                                    className="text-destructive text-sm"
                                    role="status"
                                >
                                    You already have this pool. Edit its fee
                                    while it’s open, or close it to change
                                    reserves.
                                </p>
                            ) : null}
                            <PoolPriceFields
                                symbolA={
                                    values.assetId !== undefined
                                        ? symbolOf(values.assetId).toUpperCase()
                                        : "IOU"
                                }
                                symbolB={
                                    tokenId !== undefined
                                        ? tokenLabel(tokenId)
                                        : "Token"
                                }
                                precisionA={prec}
                                precisionB={tokenPrecision ?? 0}
                                reserveA={values.reserveTally}
                                reserveB={values.reserveTokens}
                                disabled={
                                    values.assetId === undefined ||
                                    tokenId === undefined ||
                                    tokenPrecision === undefined
                                }
                                onReserves={(reserveTally, reserveTokens) => {
                                    form.setFieldValue(
                                        "reserveTally",
                                        reserveTally,
                                    );
                                    form.setFieldValue(
                                        "reserveTokens",
                                        reserveTokens,
                                    );
                                }}
                            />
                            <div className="grid gap-4 sm:grid-cols-2">
                                <form.AppField
                                    name="reserveTally"
                                    validators={{
                                        onChange: amountFieldValidator(prec, {
                                            allowZero: false,
                                        }),
                                        onSubmit: amountFieldValidator(prec, {
                                            allowZero: false,
                                        }),
                                    }}
                                    children={(field) => (
                                        <field.TextField
                                            label="Virtual IOU reserve"
                                            inputMode="decimal"
                                            placeholder={amountPlaceholder(
                                                prec,
                                            )}
                                            required
                                        />
                                    )}
                                />
                                <form.AppField
                                    name="reserveTokens"
                                    validators={{
                                        onChange: validateTokens,
                                        onSubmit: validateTokens,
                                    }}
                                    children={(field) => (
                                        <field.TextField
                                            label="Tokens from wallet"
                                            inputMode="decimal"
                                            placeholder={
                                                tokenPrecision === undefined
                                                    ? ""
                                                    : amountPlaceholder(
                                                          tokenPrecision,
                                                      )
                                            }
                                            rightLabel={
                                                <BalanceLabel
                                                    balance={
                                                        wallet.isSuccess
                                                            ? wallet.data
                                                            : undefined
                                                    }
                                                    precision={tokenPrecision}
                                                    onUse={(amount) =>
                                                        field.handleChange(
                                                            amount,
                                                        )
                                                    }
                                                />
                                            }
                                            required
                                        />
                                    )}
                                />
                            </div>
                            {walletShort ? (
                                <p
                                    className="text-destructive text-sm"
                                    role="status"
                                >
                                    The token reserve exceeds your wallet
                                    balance.
                                </p>
                            ) : wallet.isError &&
                              tokenPrecision !== undefined ? (
                                <QueryError
                                    what="your wallet balance"
                                    onRetry={() => void wallet.refetch()}
                                />
                            ) : null}
                            {tokenId !== undefined ? (
                                <PendingTokenCredit
                                    tokenId={tokenId}
                                    claim={debitTokens}
                                    disabled={setRelay.isPending}
                                />
                            ) : null}
                            {tokenId !== undefined &&
                            tokenPrecision === undefined ? (
                                <p
                                    className="text-destructive text-sm"
                                    role="status"
                                >
                                    {tokenPrecisionMessage(
                                        tokenId,
                                        tokenFailed.has(tokenId),
                                    )}
                                </p>
                            ) : null}
                            <form.AppField {...swapFeeField}>
                                {(field) => (
                                    <field.TextField {...tokenFeeInput} />
                                )}
                            </form.AppField>
                            <PoolEarnings
                                assetIds={[values.assetId]}
                                symbolOf={symbolOf}
                                token
                            />
                            <form.AppForm>
                                <form.SubmitButton
                                    labels={["Post pool", "Posting…"]}
                                    loading={setRelay.isPending}
                                    disabled={
                                        values.assetId === undefined ||
                                        tokenId === undefined ||
                                        !values.reserveTally.trim() ||
                                        !values.reserveTokens.trim() ||
                                        !canFund
                                    }
                                />
                            </form.AppForm>
                        </>
                    );
                }}
            />
        </form>
    );
}

function IouPools({
    mine,
    loading,
    assets,
    symbolOf,
    precisionOf,
}: {
    mine: TallyRelay[];
    loading: boolean;
    assets: Asset[];
    symbolOf: (id: number) => string;
    precisionOf: (id: number) => number;
}) {
    const removeRelay = useRemoveRelay();
    const { confirm, confirmDialog } = useConfirm();
    const [editing, setEditing] = useState<TallyRelay | null>(null);
    const remove = async (pool: TallyRelay) => {
        const ok = await confirm({
            title: `Remove your ${symbolOf(pool.assetLo)} / ${symbolOf(pool.assetHi)} pool?`,
            description:
                "This stops swaps through the pool. Balances and forwarding settings won’t change.",
            confirmLabel: "Remove pool",
            cancelLabel: "Keep pool",
            destructive: true,
        });
        if (ok)
            removeRelay.mutate({ assetA: pool.assetLo, assetB: pool.assetHi });
    };
    return (
        <section className="grid min-w-0 gap-3">
            <h3 className="font-medium">IOU pools</h3>
            {loading ? (
                <p className="text-muted-foreground text-sm">Loading pools…</p>
            ) : mine.length === 0 ? (
                <p className="text-muted-foreground text-sm">
                    You have not posted an IOU pool.
                </p>
            ) : (
                <ul className="grid min-w-0 gap-3">
                    {mine.map((row) => (
                        <li
                            key={poolKey(row.owner, row.assetLo, row.assetHi)}
                            className="min-w-0 space-y-2 rounded-xl border p-4"
                        >
                            <div className="flex flex-wrap items-center justify-between gap-3">
                                <div className="min-w-0 [overflow-wrap:anywhere]">
                                    <PoolHeading
                                        pair={`${symbolOf(row.assetLo)} / ${symbolOf(row.assetHi)}`}
                                        feePpm={row.feePpm}
                                    />
                                    <p className="text-muted-foreground text-sm tabular-nums">
                                        Virtual reserves:{" "}
                                        {displayAmount(row.reserveLo)}{" "}
                                        {symbolOf(row.assetLo)} ·{" "}
                                        {displayAmount(row.reserveHi)}{" "}
                                        {symbolOf(row.assetHi)}
                                    </p>
                                </div>
                                <div className="flex flex-wrap gap-2">
                                    <Button
                                        type="button"
                                        variant="outline"
                                        className="min-h-10 sm:min-h-9"
                                        onClick={() => setEditing(row)}
                                    >
                                        Adjust
                                    </Button>
                                    <Button
                                        type="button"
                                        variant="outline"
                                        className="min-h-10 sm:min-h-9"
                                        disabled={removeRelay.isPending}
                                        onClick={() => void remove(row)}
                                    >
                                        Remove
                                    </Button>
                                </div>
                            </div>
                            <PoolEarnings
                                assetIds={[row.assetLo, row.assetHi]}
                                symbolOf={symbolOf}
                                compact
                            />
                        </li>
                    ))}
                </ul>
            )}
            {confirmDialog}
            <Dialog
                open={editing !== null}
                onOpenChange={(next) => {
                    if (!next) setEditing(null);
                }}
            >
                <DialogContent className="flex w-[calc(100vw-1.5rem)] flex-col overflow-y-auto sm:max-w-xl">
                    <DialogHeader className="pr-8">
                        <DialogTitle>Adjust pool</DialogTitle>
                        <DialogDescription>
                            Changing just the fee keeps the current reserves.
                            Editing the price or reserves replaces both reserves
                            without moving funds.
                        </DialogDescription>
                    </DialogHeader>
                    {editing ? (
                        <IouPoolForm
                            key={poolKey(
                                editing.owner,
                                editing.assetLo,
                                editing.assetHi,
                            )}
                            assets={assets}
                            symbolOf={symbolOf}
                            precisionOf={precisionOf}
                            existing={editing}
                            onPosted={() => setEditing(null)}
                        />
                    ) : null}
                </DialogContent>
            </Dialog>
        </section>
    );
}

function TokenFeeForm({
    pool,
    onSaved,
}: {
    pool: TokenRelay;
    onSaved: () => void;
}) {
    const setFee = useSetTokenRelayFee();
    const form = useAppForm({
        defaultValues: { feePct: ppmToPercentInput(pool.feePpm) },
        onSubmit: async ({ value }) => {
            const feePpm = swapFeePpm(value.feePct);
            if (feePpm === pool.feePpm) return;
            await setFee.mutateAsync({
                assetId: pool.assetId,
                tokenId: pool.tokenId,
                feePpm,
            });
            onSaved();
        },
    });
    const feePct = useStore(form.store, (s) => s.values.feePct);
    return (
        <form
            className="grid gap-4 [&_button[type=submit]]:min-h-11"
            onSubmit={(e) => {
                e.preventDefault();
                e.stopPropagation();
                void form.handleSubmit();
            }}
        >
            <form.AppField {...swapFeeField}>
                {(field) => <field.TextField {...tokenFeeInput} />}
            </form.AppField>
            <form.AppForm>
                <form.SubmitButton
                    labels={["Save fee", "Saving…"]}
                    loading={setFee.isPending}
                    disabled={swapFeePpm(feePct) === pool.feePpm}
                />
            </form.AppForm>
        </form>
    );
}

function TokenPools({
    pools,
    loading,
    symbolOf,
}: {
    pools: TokenRelay[];
    loading: boolean;
    symbolOf: (id: number) => string;
}) {
    const removeRelay = useRemoveTokenRelay();
    const { confirm, confirmDialog } = useConfirm();
    const [editing, setEditing] = useState<TokenRelay | null>(null);
    const claim = useDebitTokens();
    // Pending credits from Tally are per token, not per pool. A close can
    // leave a credit even after the last pool for that token disappears.
    const pendingTokenIds = new Set(pools.map((pool) => pool.tokenId));
    if (removeRelay.isSuccess)
        pendingTokenIds.add(removeRelay.variables.tokenId);
    const pair = (pool: TokenRelay) =>
        `${symbolOf(pool.assetId)} / ${tokenLabel(pool.tokenId)}`;

    const closePool = async (pool: TokenRelay) => {
        const ok = await confirm({
            title: `Close your ${pair(pool)} pool?`,
            description:
                "You’ll get the tokens left after swaps, which may differ from what you put in. Claim them to your wallet if they’re pending. Outstanding IOUs won’t change.",
            confirmLabel: "Close pool",
            cancelLabel: "Keep pool",
            destructive: true,
        });
        if (!ok) return;
        removeRelay.mutate({ assetId: pool.assetId, tokenId: pool.tokenId });
    };

    return (
        <section className="grid min-w-0 gap-3">
            <h3 className="font-medium">Token pools</h3>
            {Array.from(pendingTokenIds, (tokenId) => (
                <PendingTokenCredit
                    key={tokenId}
                    tokenId={tokenId}
                    claim={claim}
                    disabled={removeRelay.isPending}
                />
            ))}
            {loading ? (
                <p className="text-muted-foreground text-sm">Loading pools…</p>
            ) : pools.length === 0 ? (
                <p className="text-muted-foreground text-sm">
                    You have not posted a token pool.
                </p>
            ) : (
                <>
                    <p className="text-muted-foreground text-sm">
                        Edit fees or claim pending credits without closing a
                        pool. To change reserves, close and repost.
                    </p>
                    <ul className="grid gap-3">
                        {pools.map((pool) => (
                            <li
                                key={poolKey(
                                    pool.owner,
                                    pool.assetId,
                                    pool.tokenId,
                                )}
                                className="min-w-0 space-y-2 rounded-xl border p-4"
                            >
                                <div className="flex flex-wrap items-center justify-between gap-3">
                                    <div className="min-w-0 [overflow-wrap:anywhere]">
                                        <PoolHeading
                                            pair={pair(pool)}
                                            feePpm={pool.feePpm}
                                        />
                                        <p className="text-muted-foreground text-sm tabular-nums">
                                            Virtual:{" "}
                                            {displayAmount(pool.reserveTally)}{" "}
                                            {symbolOf(pool.assetId)} · Held:{" "}
                                            {displayAmount(pool.tokenReserve)}{" "}
                                            {tokenLabel(pool.tokenId)}
                                        </p>
                                    </div>
                                    <div className="flex flex-wrap gap-2">
                                        <Button
                                            type="button"
                                            className="min-h-10 sm:min-h-9"
                                            variant="outline"
                                            disabled={removeRelay.isPending}
                                            onClick={() => setEditing(pool)}
                                        >
                                            Edit fee
                                        </Button>
                                        <Button
                                            type="button"
                                            className="min-h-10 sm:min-h-9"
                                            variant="outline"
                                            disabled={
                                                removeRelay.isPending ||
                                                claim.isPending
                                            }
                                            onClick={() => void closePool(pool)}
                                        >
                                            Close pool
                                        </Button>
                                    </div>
                                </div>
                                <PoolEarnings
                                    assetIds={[pool.assetId]}
                                    symbolOf={symbolOf}
                                    token
                                    compact
                                />
                            </li>
                        ))}
                    </ul>
                </>
            )}
            {confirmDialog}
            <Dialog
                open={editing !== null}
                onOpenChange={(next) => {
                    if (!next) setEditing(null);
                }}
            >
                {editing ? (
                    <DialogContent className="w-[calc(100vw-1.5rem)] sm:max-w-md">
                        <DialogHeader className="pr-8">
                            <DialogTitle>Edit swap fee</DialogTitle>
                            <DialogDescription>
                                Your {pair(editing)} pool stays open. Changing
                                the fee doesn’t move tokens or change
                                forwarding.
                            </DialogDescription>
                        </DialogHeader>
                        <TokenFeeForm
                            pool={editing}
                            onSaved={() => setEditing(null)}
                        />
                    </DialogContent>
                ) : null}
            </Dialog>
        </section>
    );
}

export function PoolsSection() {
    const { data: user } = useCurrentUser();
    const { assets, symbolOf, precisionOf } = useAssetMap();
    const {
        data: relays = [],
        isLoading: relaysLoading,
        isError: relaysError,
        refetch: refetchRelays,
    } = useTallyRelays(user ?? null);
    const {
        data: tokenRelays = [],
        isLoading: tokenLoading,
        isError: tokenError,
        refetch: refetchTokenRelays,
    } = useTokenRelays();
    const [open, setOpen] = useState(false);
    const [kind, setKind] = useState<"iou" | "token">("iou");
    const mine = relays.filter((row) => row.owner === user);

    return (
        <section id="pools" className="scroll-mt-4 space-y-5">
            <div className="flex flex-wrap items-center justify-between gap-3">
                <div className="min-w-0 flex-1 basis-64">
                    <h2 className="text-lg font-semibold tracking-tight">
                        Pools
                    </h2>
                    <p className="text-muted-foreground text-sm">
                        Set reserves and a swap fee for each pool. The price
                        changes as people swap.
                    </p>
                </div>
                <Button
                    type="button"
                    className="min-h-11 sm:min-h-9"
                    onClick={() => {
                        setKind("iou");
                        setOpen(true);
                    }}
                >
                    <Plus aria-hidden /> Post a pool
                </Button>
            </div>
            {relaysError || tokenError ? (
                <QueryError
                    what="pools"
                    onRetry={() => {
                        if (relaysError) void refetchRelays();
                        if (tokenError) void refetchTokenRelays();
                    }}
                />
            ) : null}
            {!relaysError ? (
                <IouPools
                    mine={mine}
                    loading={relaysLoading}
                    assets={assets}
                    symbolOf={symbolOf}
                    precisionOf={precisionOf}
                />
            ) : null}
            {!tokenError ? (
                <TokenPools
                    pools={tokenRelays}
                    loading={tokenLoading}
                    symbolOf={symbolOf}
                />
            ) : null}
            <Dialog open={open} onOpenChange={setOpen}>
                <DialogContent className="flex w-[calc(100vw-1.5rem)] flex-col overflow-y-auto sm:max-w-xl">
                    <DialogHeader className="pr-8">
                        <DialogTitle>Post a pool</DialogTitle>
                        {kind === "iou" ? (
                            <DialogDescription>
                                Both reserves are virtual. Posting creates no
                                debt. Swaps can change what you owe and what
                                you’re owed. Posting again replaces both
                                reserves and the swap fee. You can’t also post a
                                public fixed rate for this pair.
                            </DialogDescription>
                        ) : (
                            <DialogDescription>
                                The IOU reserve sets the price. Tokens move from
                                your wallet into this pool, not your trading
                                vault. When people sell tokens to the pool, you
                                can owe them IOUs.
                            </DialogDescription>
                        )}
                    </DialogHeader>
                    <div className="grid grid-cols-2 gap-2">
                        <Button
                            type="button"
                            className="min-h-10"
                            variant={kind === "iou" ? "default" : "outline"}
                            aria-pressed={kind === "iou"}
                            onClick={() => setKind("iou")}
                        >
                            Two IOUs
                        </Button>
                        <Button
                            type="button"
                            className="min-h-10"
                            variant={kind === "token" ? "default" : "outline"}
                            aria-pressed={kind === "token"}
                            onClick={() => setKind("token")}
                        >
                            IOU + token
                        </Button>
                    </div>
                    {kind === "iou" ? (
                        <IouPoolForm
                            assets={assets}
                            symbolOf={symbolOf}
                            precisionOf={precisionOf}
                            onPosted={() => setOpen(false)}
                        />
                    ) : (
                        <TokenPoolForm
                            pools={tokenRelays}
                            assets={assets}
                            symbolOf={symbolOf}
                            precisionOf={precisionOf}
                            onPosted={() => setOpen(false)}
                        />
                    )}
                </DialogContent>
            </Dialog>
        </section>
    );
}
