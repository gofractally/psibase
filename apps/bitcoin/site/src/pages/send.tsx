import { ClipboardPaste } from "lucide-react";
import { useMemo, useState } from "react";
import { useLocation } from "react-router-dom";

import { Review, Sent } from "@/components/review";
import {
    Amount,
    NetworkBadge,
    Notice,
    PrimaryButton,
    Row,
    Screen,
    Segmented,
} from "@/components/ui";

import { useWallet } from "@/hooks/use-wallet";
import {
    AddressError,
    type Recipient,
    isBip21,
    parseBip21,
    parseRecipient,
} from "@/lib/bitcoin/address";
import {
    type FeeRate,
    type FeeTierId,
    MAX_FEE_RATE,
    MIN_FEE_RATE,
    formatRate,
    parseRate,
} from "@/lib/bitcoin/fees";
import {
    AmountError,
    formatBtc,
    parseBtc,
    parseSats,
} from "@/lib/bitcoin/format";
import { type Draft, type SignedTx, draftTotals } from "@/lib/bitcoin/tx";
import type { Unit } from "@/lib/prefs";
import { errorText } from "@/lib/words";

import { cn } from "@shared/lib/utils";
import { Button } from "@shared/shadcn/ui/button";
import { Input } from "@shared/shadcn/ui/input";
import { Label } from "@shared/shadcn/ui/label";
import { Skeleton } from "@shared/shadcn/ui/skeleton";

type FeeChoice = FeeTierId | "custom";

const show = (sats: bigint, unit: Unit) =>
    unit === "btc" ? formatBtc(sats).replace(/,/g, "") : sats.toString();

/**
 * What "Move bitcoin in" hands to this screen (pages/move-in.tsx): a
 * deposit is an ordinary payment of the wallet's, to the account's deposit
 * address at the bridge. It is only a filled-in form: the person still
 * reviews it and the vault signs it, like any payment.
 */
export interface ToBridge {
    bridge: true;
    address: string;
    /** Whole satoshis, as digits. */
    sats: string;
    /** The confirmations the bridge waits for. */
    required: number;
}
const toBridge = (state: unknown): ToBridge | undefined => {
    const s = state as Partial<ToBridge> | null;
    return s?.bridge === true && typeof s.address === "string" && typeof s.sats === "string" && /^\d{1,16}$/.test(s.sats) && typeof s.required === "number"
        ? (s as ToBridge)
        : undefined;
};

export const Send = () => {
    const wallet = useWallet();
    const { network, accountType, coins, scan, searched, searching, scanError, fees, feesKnown } =
        wallet;

    const deposit = toBridge(useLocation().state);
    const [to, setTo] = useState(deposit?.address ?? "");
    const [note, setNote] = useState<string>();
    const [amountText, setAmountText] = useState(deposit ? show(BigInt(deposit.sats), wallet.unit) : "");
    const [amountUnit, setAmountUnit] = useState<Unit>(wallet.unit);
    const [max, setMax] = useState(false);
    const [feeChoice, setFeeChoice] = useState<FeeChoice>("normal");
    const [customRate, setCustomRate] = useState("");
    const [review, setReview] = useState<Draft>();
    const [sent, setSent] = useState<{ signed: SignedTx; draft: Draft }>();

    // ---- What the fields mean ----

    const recipient = useMemo((): { value?: Recipient; error?: string } => {
        if (!to.trim()) return {};
        try {
            return { value: parseRecipient(to, network) };
        } catch (e) {
            return { error: errorText(e, network) };
        }
    }, [to, network]);

    const amount = useMemo((): { sats?: bigint; error?: string } => {
        if (max || !amountText.trim()) return {};
        try {
            return {
                sats:
                    amountUnit === "btc"
                        ? parseBtc(amountText)
                        : parseSats(amountText),
            };
        } catch (e) {
            return {
                error: e instanceof AmountError ? e.message : "Enter an amount.",
            };
        }
    }, [amountText, amountUnit, max]);

    const feeRate = useMemo((): { rate?: FeeRate; error?: string } => {
        if (feeChoice !== "custom")
            return { rate: fees.find((f) => f.id === feeChoice)?.rate };
        if (!customRate.trim()) return {};
        const rate = parseRate(customRate);
        if (rate === null) return { error: "Enter a rate in sat/vB, like 12." };
        if (rate < MIN_FEE_RATE)
            return { error: "The network does not relay below 1 sat/vB." };
        if (rate > MAX_FEE_RATE)
            return { error: "That rate is far too high to be intended." };
        return { rate };
    }, [feeChoice, customRate, fees]);

    // ---- The payment those fields describe, or why there is none ----

    const draftAt = useMemo(() => {
        const target = max ? ("max" as const) : amount.sats;
        return (rate: FeeRate | undefined): { draft?: Draft; error?: string } => {
            // `scan` is the state of the coins the payment is built from.
            // And only of a wallet searched through: a payment is not
            // built from part of its coins.
            if (!coins || !scan || !searched || !recipient.value || rate === undefined)
                return {};
            if (target === undefined) return {};
            try {
                return {
                    draft: coins.draftPayment({
                        recipient: recipient.value,
                        amount: target,
                        feeRate: rate,
                        changeType: accountType,
                    }),
                };
            } catch (e) {
                return { error: errorText(e, network) };
            }
        };
    }, [coins, accountType, scan, searched, recipient.value, amount.sats, max, network]);

    const current = useMemo(() => draftAt(feeRate.rate), [draftAt, feeRate.rate]);
    const totals = current.draft ? draftTotals(current.draft) : undefined;

    // ---- Editing ----

    const changeTo = (text: string) => {
        setNote(undefined);
        if (!isBip21(text)) return setTo(text);
        // A payment link fills in the address and, if it names one, the amount.
        try {
            const link = parseBip21(text);
            setTo(link.address);
            if (link.amount !== undefined) {
                setMax(false);
                setAmountText(show(link.amount, amountUnit));
            }
            setNote(link.label ?? link.message);
        } catch (e) {
            setTo(text);
            if (e instanceof AddressError) setNote(e.message);
        }
    };

    const paste = async () => {
        try {
            changeTo((await navigator.clipboard.readText()).trim());
        } catch {
            // Reading the clipboard can be refused; typing still works.
        }
    };

    const changeUnit = (next: Unit) => {
        // Keep the amount, change how it is written.
        if (amount.sats !== undefined) setAmountText(show(amount.sats, next));
        setAmountUnit(next);
    };

    if (sent) return <Sent signed={sent.signed} draft={sent.draft} />;
    if (review)
        return (
            <Review
                draft={review}
                onBack={() => setReview(undefined)}
                onSent={(signed) => setSent({ signed, draft: review })}
            />
        );

    const loading = !searched && !scanError;
    const available = searched ? (scan?.balance.total ?? 0n) : 0n;
    const amountShown =
        max && current.draft
            ? show(draftTotals(current.draft).sent, amountUnit)
            : max
              ? ""
              : amountText;
    // An error under the amount field: its own, or the payment's.
    const amountError =
        amount.error ??
        current.error ??
        // Known to be too much before a recipient has been entered.
        (searched && amount.sats !== undefined && amount.sats > available
            ? `Not enough funds. You have ${formatBtc(available)} ${network.unit}.`
            : undefined);

    return (
        <Screen
            title={deposit ? "Move bitcoin in" : "Send"}
            back={deposit ? { to: "/bridge/in", label: "Move bitcoin in" } : undefined}
            aside={<NetworkBadge network={network} />}
            lede={
                network.isTest
                    ? `You are sending ${network.name} test coins.`
                    : undefined
            }
        >
            {deposit && to === deposit.address && (
                <div data-testid="to-bridge">
                    <Notice title="This payment goes to your deposit address at the bridge">
                        After {deposit.required} confirmation{deposit.required === 1 ? "" : "s"} on Bitcoin the bridge
                        holds the same amount for you on this network, less its fee.
                    </Notice>
                </div>
            )}
            {scanError && (
                <Notice tone="error" title="Could not load your wallet">
                    {scanError.message}
                </Notice>
            )}
            {!searched && !scanError && (
                <Notice tone="info" title="You can send in a moment">
                    {searching
                        ? "The wallet is still looking for your payments. Sending opens when it has found them all, so that a payment is made from everything you have."
                        : "The wallet has not been looked through yet."}
                </Notice>
            )}

            <form
                className="space-y-6"
                onSubmit={(e) => {
                    e.preventDefault();
                    if (current.draft) setReview(current.draft);
                }}
                noValidate
            >
                {/* Recipient */}
                <div className="space-y-1.5">
                    <div className="flex items-center justify-between">
                        <Label htmlFor="send-to">To</Label>
                        <Button
                            type="button"
                            variant="ghost"
                            size="sm"
                            onClick={() => void paste()}
                        >
                            <ClipboardPaste className="size-3.5" />
                            Paste
                        </Button>
                    </div>
                    <textarea
                        id="send-to"
                        rows={2}
                        spellCheck={false}
                        autoCapitalize="none"
                        autoCorrect="off"
                        autoComplete="off"
                        placeholder={`${network.address.bech32}1… address or bitcoin: link`}
                        value={to}
                        onChange={(e) => changeTo(e.target.value)}
                        aria-invalid={recipient.error !== undefined || undefined}
                        aria-describedby="send-to-help"
                        className={cn(
                            "border-input dark:bg-input/30 placeholder:text-muted-foreground w-full resize-none rounded-xl border bg-transparent px-3 py-2.5 font-mono text-sm leading-relaxed shadow-xs outline-none transition-[color,box-shadow]",
                            "focus-visible:border-ring focus-visible:ring-ring/50 focus-visible:ring-[3px]",
                            "aria-invalid:border-destructive aria-invalid:ring-destructive/20",
                        )}
                    />
                    <p
                        id="send-to-help"
                        className={cn(
                            "min-h-5 text-sm",
                            recipient.error
                                ? "text-destructive"
                                : "text-muted-foreground",
                        )}
                        aria-live="polite"
                    >
                        {recipient.error ??
                            (note
                                ? `For: ${note}`
                                : recipient.value
                                  ? "Valid address."
                                  : "")}
                    </p>
                </div>

                {/* Amount */}
                <div className="space-y-1.5">
                    <div className="flex items-center justify-between gap-3">
                        <Label htmlFor="send-amount">Amount</Label>
                        <Segmented
                            label="Amount unit"
                            value={amountUnit}
                            onChange={changeUnit}
                            options={[
                                { value: "btc", label: network.unit },
                                { value: "sats", label: "sats" },
                            ]}
                            className="[&_label]:px-2.5 [&_label]:py-1 [&_label]:text-xs"
                        />
                    </div>
                    <div className="relative">
                        <Input
                            id="send-amount"
                            inputMode={amountUnit === "btc" ? "decimal" : "numeric"}
                            autoComplete="off"
                            placeholder={amountUnit === "btc" ? "0.00" : "0"}
                            value={amountShown}
                            onChange={(e) => {
                                setMax(false);
                                setAmountText(e.target.value);
                            }}
                            aria-invalid={amountError !== undefined}
                            aria-describedby="send-amount-help"
                            className="figures h-14 rounded-xl pr-20 text-xl font-medium md:text-xl"
                        />
                        <Button
                            type="button"
                            variant={max ? "default" : "secondary"}
                            size="sm"
                            aria-pressed={max}
                            onClick={() => {
                                setMax((m) => !m);
                                setAmountText("");
                            }}
                            disabled={available === 0n}
                            className="absolute right-3 top-1/2 -translate-y-1/2"
                        >
                            Max
                        </Button>
                    </div>
                    <div
                        id="send-amount-help"
                        className={cn(
                            "min-h-5 text-sm",
                            amountError ? "text-destructive" : "text-muted-foreground",
                        )}
                        aria-live="polite"
                    >
                        {amountError ??
                            (loading ? (
                                <Skeleton className="inline-block h-4 w-40 align-middle" />
                            ) : (
                                <>
                                    Available:{" "}
                                    <Amount
                                        sats={available}
                                        network={network}
                                        unit={amountUnit}
                                    />
                                </>
                            ))}
                    </div>
                </div>

                {/* Fee */}
                <fieldset className="space-y-2">
                    <legend className="mb-1.5 text-sm font-medium">
                        Network fee
                    </legend>
                    <div
                        role="radiogroup"
                        aria-label="Fee speed"
                        className="grid grid-cols-3 gap-2"
                    >
                        {fees.map((tier) => {
                            const quote = draftAt(tier.rate).draft;
                            const selected = feeChoice === tier.id;
                            return (
                                <label
                                    key={tier.id}
                                    className={cn(
                                        "cursor-pointer rounded-2xl border px-3 py-3 transition-colors",
                                        "has-[:focus-visible]:ring-ring/60 has-[:focus-visible]:ring-2",
                                        selected
                                            ? "border-[var(--net)] bg-[var(--net)]/10"
                                            : "hover:bg-muted/60",
                                    )}
                                >
                                    <input
                                        type="radio"
                                        name="fee"
                                        className="sr-only"
                                        checked={selected}
                                        onChange={() => setFeeChoice(tier.id)}
                                    />
                                    <span className="block text-sm font-semibold">
                                        {tier.label}
                                    </span>
                                    <span className="text-muted-foreground block text-xs">
                                        {tier.eta}
                                    </span>
                                    <span className="figures mt-2 block text-sm">
                                        {formatRate(tier.rate)}{" "}
                                        <span className="text-muted-foreground text-xs">
                                            sat/vB
                                        </span>
                                    </span>
                                    <span className="text-muted-foreground figures block min-h-4 text-xs">
                                        {quote
                                            ? `${quote.fee.toLocaleString("en")} sats`
                                            : ""}
                                    </span>
                                </label>
                            );
                        })}
                    </div>
                    <div
                        className={cn(
                            "flex items-center gap-3 rounded-2xl border px-3 py-2.5 transition-colors",
                            "has-[input[type=radio]:focus-visible]:ring-ring/60 has-[input[type=radio]:focus-visible]:ring-2",
                            feeChoice === "custom"
                                ? "border-[var(--net)] bg-[var(--net)]/10"
                                : "hover:bg-muted/60",
                        )}
                    >
                        <label className="flex flex-1 cursor-pointer items-center self-stretch">
                            <input
                                type="radio"
                                name="fee"
                                className="sr-only"
                                checked={feeChoice === "custom"}
                                onChange={() => setFeeChoice("custom")}
                            />
                            <span className="text-sm font-semibold">Custom</span>
                        </label>
                        <Input
                            inputMode="decimal"
                            autoComplete="off"
                            aria-label="Custom fee rate in sat/vB"
                            placeholder={formatRate(fees[1].rate)}
                            value={customRate}
                            onFocus={() => setFeeChoice("custom")}
                            onChange={(e) => {
                                setFeeChoice("custom");
                                setCustomRate(e.target.value);
                            }}
                            aria-invalid={
                                feeChoice === "custom" &&
                                feeRate.error !== undefined
                            }
                            className="figures h-9 w-28 rounded-lg text-right"
                        />
                        <span className="text-muted-foreground text-sm">
                            sat/vB
                        </span>
                    </div>
                    <p className="text-destructive min-h-5 text-sm" aria-live="polite">
                        {feeChoice === "custom" ? feeRate.error : ""}
                    </p>
                    {!feesKnown && (
                        <p className="text-muted-foreground text-sm">
                            Current fee estimates are not available, so these
                            are the network minimum. A payment at this rate
                            may take a long time; set a custom rate if you
                            know a better one.
                        </p>
                    )}
                </fieldset>

                {/* Summary */}
                <div
                    className="bg-card divide-y rounded-2xl border px-4"
                    aria-live="polite"
                    data-testid="send-summary"
                >
                    <Row label="Amount">
                        {totals ? (
                            <Amount sats={totals.sent} network={network} />
                        ) : (
                            "—"
                        )}
                    </Row>
                    <Row label="Network fee">
                        {totals ? (
                            <>
                                <Amount sats={totals.fee} network={network} />
                                <span className="text-muted-foreground figures block text-xs">
                                    {formatRate(totals.feeRate)} sat/vB ·{" "}
                                    {current.draft!.vsize} vB
                                </span>
                            </>
                        ) : (
                            "—"
                        )}
                    </Row>
                    <Row label="Total" strong>
                        {totals ? (
                            <Amount sats={totals.total} network={network} />
                        ) : (
                            "—"
                        )}
                    </Row>
                </div>

                <PrimaryButton
                    type="submit"
                    className="w-full"
                    disabled={!current.draft || !searched}
                >
                    Review
                </PrimaryButton>
                <p className="text-muted-foreground -mt-2 text-center text-xs">
                    Nothing is sent until you confirm on the next screen.
                </p>
            </form>
        </Screen>
    );
};
