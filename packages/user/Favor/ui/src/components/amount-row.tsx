import { useId } from "react";

import { CurrencyPicker, type TokenOption } from "@/components/currency-picker";
import type { Asset } from "@/lib/graphql";

import { Input } from "@shared/shadcn/ui/input";
import { Label } from "@shared/shadcn/ui/label";

/** Digits and one dot, so a pasted "1,000.50 USD" becomes "1000.50". */
export function sanitizeAmount(raw: string): string {
    const cleaned = raw.replace(/[^\d.]/g, "");
    const dot = cleaned.indexOf(".");
    if (dot === -1) return cleaned;
    return `${cleaned.slice(0, dot + 1)}${cleaned.slice(dot + 1).replace(/\./g, "")}`;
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
    tokenId,
    onToken,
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
    /** The chosen token. When set, no IOU is chosen. */
    tokenId?: number;
    onToken?: (id: number) => void;
}) {
    const inputId = useId();
    return (
        <div className="flex flex-col gap-1.5">
            <Label
                htmlFor={inputId}
                className="text-muted-foreground text-[11px] font-medium tracking-wider uppercase"
            >
                {label}
            </Label>
            <div className="relative">
                <Input
                    id={inputId}
                    value={amount}
                    readOnly={readOnly}
                    disabled={disabled}
                    tabIndex={readOnly || disabled ? -1 : undefined}
                    inputMode="decimal"
                    placeholder={placeholder}
                    aria-invalid={error ? true : undefined}
                    onChange={
                        readOnly || disabled
                            ? undefined
                            : (e) => onAmount?.(sanitizeAmount(e.target.value))
                    }
                    className="h-14 pr-32 font-mono text-2xl tabular-nums md:text-2xl"
                />
                <div className="absolute top-1/2 right-2 -translate-y-1/2">
                    <CurrencyPicker
                        variant="pill"
                        assets={assets}
                        assetId={assetId}
                        onAssetId={onAsset}
                        tokenOptions={tokenOptions}
                        tokenId={tokenId}
                        onTokenId={onToken}
                        disabled={disabled || assetLocked}
                    />
                </div>
            </div>
            {error ? (
                <p className="text-destructive text-xs">{error}</p>
            ) : null}
        </div>
    );
}
