import type { Asset } from "@/lib/graphql";

import { useId } from "react";

import { CurrencyPicker, type TokenOption } from "@/components/currency-picker";

import { displayAmount } from "@/lib/amount";
import { tokenLabel } from "@/lib/token";

import { cn } from "@shared/lib/utils";
import { Button } from "@shared/shadcn/ui/button";
import { Input } from "@shared/shadcn/ui/input";
import { Label } from "@shared/shadcn/ui/label";

/** Digits and one dot, so a pasted "1,000.50 USD" becomes "1000.50". */
export function sanitizeAmount(raw: string): string {
    const cleaned = raw.replace(/[^\d.]/g, "");
    const dot = cleaned.indexOf(".");
    if (dot === -1) return cleaned;
    return `${cleaned.slice(0, dot + 1)}${cleaned.slice(dot + 1).replace(/\./g, "")}`;
}

/** Pending credits are separate from the spendable wallet balance. */
export function ClaimToWallet({
    amount,
    tokenId,
    claiming,
    disabled,
    onClaim,
}: {
    amount?: string;
    tokenId?: number;
    claiming?: boolean;
    disabled?: boolean;
    onClaim: (amount: string) => void;
}) {
    const pendingId = useId();
    if (!amount || !/[1-9]/.test(amount)) return null;
    return (
        <div className="flex flex-wrap items-center justify-between gap-2 rounded-lg border px-3 py-2 text-sm">
            <span
                id={pendingId}
                className="min-w-0 tabular-nums [overflow-wrap:anywhere]"
            >
                Pending from Tally: {displayAmount(amount)}{" "}
                {tokenId !== undefined ? tokenLabel(tokenId) : null}
            </span>
            <Button
                type="button"
                variant="outline"
                className="min-h-10 sm:min-h-9"
                disabled={disabled || claiming}
                aria-describedby={pendingId}
                onClick={() => onClaim(amount)}
            >
                {claiming ? "Claiming…" : "Claim to wallet"}
            </Button>
        </div>
    );
}

/** An amount box with its currency picker inside. */
export function AmountRow({
    label,
    amount,
    onAmount,
    readOnly,
    disabled,
    assetLocked,
    error,
    placeholder,
    assets,
    assetId,
    onAsset,
    tokenOptions,
    tokenDisabledReason,
    tokenId,
    onToken,
    balance,
    onUseBalance,
    pendingBalance,
    onDebitPending,
    debitingPending,
}: {
    label: string;
    amount: string;
    onAmount?: (amount: string) => void;
    readOnly?: boolean;
    disabled?: boolean;
    /** The currency cannot be changed here; the amount still can. */
    assetLocked?: boolean;
    error?: string;
    placeholder: string;
    assets: Asset[];
    assetId: number | undefined;
    onAsset: (id: number) => void;
    /** Tokens that can be picked next to the IOUs. */
    tokenOptions?: TokenOption[];
    tokenDisabledReason?: string;
    /** The chosen token. When set, no IOU is chosen. */
    tokenId?: number;
    onToken?: (id: number) => void;
    /** Human decimal balance to show beside the label. Hidden when undefined. */
    balance?: string;
    /** Fills the amount with the balance. Without it the balance is plain text. */
    onUseBalance?: () => void;
    /** Unclaimed token balance credited by Tally. */
    pendingBalance?: string;
    /** Claims `pendingBalance` into the user's wallet. */
    onDebitPending?: () => void;
    debitingPending?: boolean;
}) {
    const inputId = useId();
    const useBalance =
        onUseBalance && balance && /[1-9]/.test(balance) && !readOnly;
    const balanceText =
        balance === undefined ? null : (
            <>
                {tokenId !== undefined ? "Wallet" : "Balance"}:{" "}
                {displayAmount(balance)}
            </>
        );
    return (
        <div className="flex min-w-0 flex-col gap-1.5">
            <div className="flex flex-wrap items-center justify-between gap-x-2 gap-y-1">
                <Label
                    htmlFor={inputId}
                    className="text-muted-foreground text-sm font-medium"
                >
                    {label}
                </Label>
                {useBalance ? (
                    <button
                        type="button"
                        disabled={disabled}
                        className="text-muted-foreground hover:text-foreground min-h-9 cursor-pointer text-sm tabular-nums [overflow-wrap:anywhere] disabled:opacity-50"
                        onClick={onUseBalance}
                    >
                        {balanceText}{" "}
                        <span className="text-primary font-medium underline underline-offset-4">
                            Max
                        </span>
                    </button>
                ) : balanceText ? (
                    <span className="text-muted-foreground text-sm tabular-nums [overflow-wrap:anywhere]">
                        {balanceText}
                    </span>
                ) : null}
            </div>
            <div
                className={cn(
                    "border-input shadow-xs flex min-w-0 flex-wrap items-center gap-2 rounded-xl border p-2",
                    error && "border-destructive",
                )}
            >
                <Input
                    id={inputId}
                    value={amount}
                    readOnly={readOnly}
                    disabled={disabled}
                    tabIndex={readOnly || disabled ? -1 : undefined}
                    inputMode="decimal"
                    placeholder={placeholder}
                    aria-invalid={error ? true : undefined}
                    aria-describedby={error ? `${inputId}-error` : undefined}
                    onChange={
                        readOnly || disabled
                            ? undefined
                            : (e) => onAmount?.(sanitizeAmount(e.target.value))
                    }
                    className={cn(
                        "h-10 flex-1 basis-28 border-0 px-1 font-mono text-xl tabular-nums shadow-none md:text-2xl dark:bg-transparent",
                        amount.length > 9 && "basis-full",
                        amount.length > 16 && "text-base md:text-lg",
                    )}
                />
                <CurrencyPicker
                    variant="pill"
                    pickerLabel={label}
                    assets={assets}
                    assetId={assetId}
                    onAssetId={onAsset}
                    tokenOptions={tokenOptions}
                    tokenDisabledReason={tokenDisabledReason}
                    tokenId={tokenId}
                    onTokenId={onToken}
                    disabled={disabled || assetLocked}
                />
            </div>
            {error ? (
                <p id={`${inputId}-error`} className="text-destructive text-sm">
                    {error}
                </p>
            ) : null}
            {onDebitPending ? (
                <ClaimToWallet
                    amount={pendingBalance}
                    tokenId={tokenId}
                    claiming={debitingPending}
                    disabled={disabled}
                    onClaim={onDebitPending}
                />
            ) : null}
        </div>
    );
}
