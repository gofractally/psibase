import type { Asset } from "@/lib/graphql";

import { Check, ChevronsUpDown, Plus } from "lucide-react";
import { useEffect, useMemo, useRef, useState } from "react";

import {
    Dialog,
    DialogContent,
    DialogDescription,
    DialogHeader,
    DialogTitle,
} from "@/components/ui/dialog";

import { AddAssetForm } from "@/components/add-asset-dialog";
import { defaultAssetId } from "@/components/asset-select";

import { useAccountGroups } from "@/hooks/use-account-groups";
import { useActivityFeed } from "@/hooks/use-tally-data";
import { currencyGlyph, formatRawAmount } from "@/lib/amount";
import {
    type CurrencyUsage,
    currencyMatches,
    currencyNet,
    currencyUsage,
    precisionLabel,
    splitCurrencyUsage,
} from "@/lib/currency-usage";
import { tokenLabel } from "@/lib/token";

import { cn } from "@shared/lib/utils";
import { Button } from "@shared/shadcn/ui/button";
import { Input } from "@shared/shadcn/ui/input";

/** A token you can pick next to the IOUs. Tokens have an id, not a symbol. */
export type TokenOption = {
    id: number;
    label: string;
    detail: string;
};

export function CurrencyPicker({
    assets,
    assetId,
    onAssetId,
    tokenOptions,
    tokenId,
    onTokenId,
    tokenDisabledReason,
    pickerLabel,
    variant = "summary",
    disabled = false,
}: {
    assets: Asset[];
    assetId?: number;
    onAssetId: (id: number) => void;
    /** Tokens offered in their own group. Choosing one clears the IOU. */
    tokenOptions?: TokenOption[];
    /** The chosen token. When set, no IOU is chosen. */
    tokenId?: number;
    onTokenId?: (id: number) => void;
    /** Hide incompatible tokens and explain why, without changing the selection. */
    tokenDisabledReason?: string;
    pickerLabel?: string;
    /** `summary` is the accounts header. `field` matches a form control. `pill` sits in an amount row. */
    variant?: "summary" | "field" | "pill";
    disabled?: boolean;
}) {
    const [open, setOpen] = useState(false);
    const [createOpen, setCreateOpen] = useState(false);
    const [createdSymbol, setCreatedSymbol] = useState<string | null>(null);
    const [query, setQuery] = useState("");
    const {
        savings,
        loans,
        isLoading: groupsLoading,
        isError: groupsError,
    } = useAccountGroups();
    const { data: events = [], isLoading: activityLoading } = useActivityFeed();
    const fallbackId = useMemo(() => defaultAssetId(assets), [assets]);
    const valueInList =
        assetId !== undefined && assets.some((asset) => asset.id === assetId);
    const shownId = variant === "field" && !valueInList ? fallbackId : assetId;
    const pushedFallback = useRef<number | undefined>(undefined);
    const selectedToken =
        tokenId === undefined
            ? undefined
            : (tokenOptions?.find((option) => option.id === tokenId) ?? {
                  id: tokenId,
                  label: tokenLabel(tokenId),
                  detail: "",
              });
    const selected = selectedToken
        ? undefined
        : assets.find((asset) => asset.id === shownId);
    const needle = query.trim().toLowerCase();
    const availableTokens = tokenDisabledReason ? [] : (tokenOptions ?? []);
    const tokenRows = availableTokens.filter(
        (option) =>
            !needle ||
            option.label.toLowerCase().includes(needle) ||
            String(option.id) === needle.replace(/^#/, ""),
    );
    const glyph = selected ? currencyGlyph(selected.symbol) : null;
    const selection = selectedToken
        ? selectedToken.label
        : selected
          ? `Currency, ${selected.symbol.toUpperCase()}, ${selected.description}`
          : "Choose a currency";
    const usage = useMemo(
        () => currencyUsage(assets, savings, loans, events),
        [assets, savings, loans, events],
    );
    const filtered = usage.filter((row) => currencyMatches(row, query));
    const { active, unused } = splitCurrencyUsage(filtered);
    const waiting = groupsLoading || activityLoading;

    const choose = (id: number) => {
        onAssetId(id);
        setOpen(false);
        setQuery("");
    };
    const chooseToken = (id: number) => {
        onTokenId?.(id);
        setOpen(false);
        setQuery("");
    };

    useEffect(() => {
        if (variant !== "field" || valueInList || fallbackId === undefined) {
            return;
        }
        if (assetId === fallbackId || pushedFallback.current === fallbackId) {
            return;
        }
        pushedFallback.current = fallbackId;
        onAssetId(fallbackId);
    }, [variant, valueInList, assetId, fallbackId, onAssetId]);

    useEffect(() => {
        if (!createdSymbol) return;
        const created = assets.find(
            (asset) => asset.symbol.toLowerCase() === createdSymbol,
        );
        if (!created) return;
        onAssetId(created.id);
        setCreatedSymbol(null);
        setOpen(false);
        setQuery("");
    }, [assets, createdSymbol, onAssetId]);

    return (
        <>
            <Button
                type="button"
                variant="outline"
                disabled={disabled}
                className={
                    variant === "pill"
                        ? "ml-auto h-10 max-w-full gap-1 rounded-full px-3 font-normal"
                        : variant === "field"
                          ? "h-9 w-full justify-between px-3 font-normal"
                          : "h-auto w-full justify-between gap-3 px-3 py-2 text-left sm:w-56"
                }
                aria-haspopup="dialog"
                aria-expanded={open}
                aria-label={
                    pickerLabel ? `${pickerLabel}: ${selection}` : selection
                }
                onClick={() => setOpen(true)}
            >
                {variant === "field" || variant === "pill" ? (
                    <span className="flex min-w-0 items-center gap-1.5">
                        {glyph ? (
                            <span className="text-sm font-semibold" aria-hidden>
                                {glyph}
                            </span>
                        ) : null}
                        <span
                            className={cn(
                                "truncate font-mono text-sm font-medium",
                                variant === "pill" &&
                                    !selected &&
                                    !selectedToken &&
                                    "text-muted-foreground italic",
                            )}
                        >
                            {selectedToken
                                ? selectedToken.label
                                : selected
                                  ? selected.symbol.toUpperCase()
                                  : variant === "pill"
                                    ? "Select"
                                    : "Currency"}
                        </span>
                    </span>
                ) : (
                    <span className="min-w-0">
                        <span className="flex items-baseline gap-1.5 font-mono text-sm font-semibold tracking-tight">
                            {glyph ? (
                                <span className="font-sans" aria-hidden>
                                    {glyph}
                                </span>
                            ) : null}
                            {selectedToken
                                ? selectedToken.label
                                : selected
                                  ? selected.symbol.toUpperCase()
                                  : "Currency"}
                        </span>
                        <span className="text-muted-foreground block truncate text-xs font-normal">
                            {selectedToken
                                ? selectedToken.detail || "Token"
                                : selected?.description || "Choose a currency"}
                        </span>
                    </span>
                )}
                <ChevronsUpDown className="size-4 shrink-0 opacity-60" />
            </Button>
            <Dialog
                open={open}
                onOpenChange={(next) => {
                    setOpen(next);
                    if (!next) {
                        setQuery("");
                        setCreateOpen(false);
                    }
                }}
            >
                <DialogContent className="flex max-h-[min(calc(var(--vv-height,100dvh)_-_2rem),40rem)] flex-col gap-3 sm:max-w-lg">
                    {createOpen ? (
                        <AddAssetForm
                            onCancel={() => setCreateOpen(false)}
                            onCreated={(symbol) => {
                                setCreatedSymbol(symbol);
                                setCreateOpen(false);
                            }}
                        />
                    ) : (
                        <>
                            <div className="flex items-start gap-3 pr-8">
                                <DialogHeader className="min-w-0 flex-1">
                                    <DialogTitle>
                                        {pickerLabel ?? "Currency"}
                                    </DialogTitle>
                                    <DialogDescription>
                                        {tokenDisabledReason ??
                                            "Currencies you hold, owe, or have a line in come first."}
                                    </DialogDescription>
                                </DialogHeader>
                                <Button
                                    type="button"
                                    size="icon"
                                    className="size-8 shrink-0 rounded-full"
                                    aria-label="New asset"
                                    onClick={() => setCreateOpen(true)}
                                >
                                    <Plus className="size-4" />
                                </Button>
                            </div>
                            <Input
                                value={query}
                                onChange={(event) =>
                                    setQuery(event.target.value)
                                }
                                placeholder={
                                    availableTokens.length > 0
                                        ? "Search currencies or token number"
                                        : "Search name or description"
                                }
                                aria-label="Search currencies"
                            />
                            <div className="min-h-0 flex-1 space-y-4 overflow-y-auto pr-1">
                                {groupsError ? (
                                    <>
                                        <p className="text-destructive text-sm">
                                            Could not load balances.
                                        </p>
                                        <CurrencySection
                                            title="Currencies"
                                            rows={filtered}
                                            selectedId={
                                                selectedToken
                                                    ? undefined
                                                    : shownId
                                            }
                                            onChoose={choose}
                                        />
                                    </>
                                ) : waiting &&
                                  usage.every((row) => !row.inUse) ? (
                                    <p className="text-muted-foreground text-sm">
                                        Loading…
                                    </p>
                                ) : filtered.length === 0 &&
                                  tokenRows.length === 0 ? (
                                    <p className="text-muted-foreground text-sm">
                                        No currency matches that.
                                    </p>
                                ) : (
                                    <>
                                        <CurrencySection
                                            title="In use"
                                            rows={active}
                                            selectedId={
                                                selectedToken
                                                    ? undefined
                                                    : shownId
                                            }
                                            onChoose={choose}
                                        />
                                        <CurrencySection
                                            title="No activity"
                                            rows={unused}
                                            selectedId={
                                                selectedToken
                                                    ? undefined
                                                    : shownId
                                            }
                                            onChoose={choose}
                                            quiet
                                        />
                                    </>
                                )}
                                <TokenSection
                                    rows={tokenRows}
                                    selectedId={tokenId}
                                    onChoose={chooseToken}
                                />
                            </div>
                        </>
                    )}
                </DialogContent>
            </Dialog>
        </>
    );
}

function TokenSection({
    rows,
    selectedId,
    onChoose,
}: {
    rows: TokenOption[];
    selectedId?: number;
    onChoose: (id: number) => void;
}) {
    if (rows.length === 0) return null;
    return (
        <section>
            <h3 className="text-muted-foreground mb-1.5 px-1 text-[10px] font-medium uppercase tracking-wide sm:text-xs">
                Tokens
                <span className="ml-1.5 font-normal tabular-nums">
                    {rows.length}
                </span>
            </h3>
            <ul className="space-y-0.5">
                {rows.map((row) => {
                    const selected = row.id === selectedId;
                    return (
                        <li key={row.id}>
                            <button
                                type="button"
                                className={cn(
                                    "flex min-h-11 w-full items-center gap-3 rounded-lg px-2.5 py-2 text-left",
                                    selected ? "bg-muted" : "hover:bg-muted/60",
                                )}
                                aria-pressed={selected}
                                onClick={() => onChoose(row.id)}
                            >
                                <span className="min-w-0 flex-1">
                                    <span className="font-mono text-sm font-semibold tracking-tight">
                                        {row.label}
                                    </span>
                                    {row.detail ? (
                                        <span className="text-muted-foreground mt-0.5 block text-xs leading-snug">
                                            {row.detail}
                                        </span>
                                    ) : null}
                                </span>
                                {selected ? (
                                    <Check
                                        className="mt-0.5 size-4 shrink-0"
                                        aria-hidden
                                    />
                                ) : (
                                    <span
                                        className="size-4 shrink-0"
                                        aria-hidden
                                    />
                                )}
                            </button>
                        </li>
                    );
                })}
            </ul>
        </section>
    );
}

function CurrencySection({
    title,
    rows,
    selectedId,
    onChoose,
    quiet = false,
}: {
    title: string;
    rows: CurrencyUsage[];
    selectedId?: number;
    onChoose: (id: number) => void;
    quiet?: boolean;
}) {
    if (rows.length === 0) return null;
    return (
        <section>
            <h3 className="text-muted-foreground mb-1.5 px-1 text-[10px] font-medium uppercase tracking-wide sm:text-xs">
                {title}
                <span className="ml-1.5 font-normal tabular-nums">
                    {rows.length}
                </span>
            </h3>
            <ul className="space-y-0.5">
                {rows.map((row) => (
                    <li key={row.asset.id}>
                        <CurrencyRow
                            row={row}
                            selected={row.asset.id === selectedId}
                            quiet={quiet}
                            onChoose={onChoose}
                        />
                    </li>
                ))}
            </ul>
        </section>
    );
}

function CurrencyRow({
    row,
    selected,
    quiet,
    onChoose,
}: {
    row: CurrencyUsage;
    selected: boolean;
    quiet: boolean;
    onChoose: (id: number) => void;
}) {
    const symbol = row.asset.symbol.toUpperCase();
    const net = currencyNet(row);
    const netText =
        net === null
            ? null
            : net > 0n
              ? `+${formatRawAmount(net.toString(), row.asset.precision)}`
              : formatRawAmount(net.toString(), row.asset.precision);
    const description = row.asset.description.trim() || "No description";
    return (
        <button
            type="button"
            className={cn(
                "flex w-full items-start gap-3 rounded-lg px-2.5 py-2 text-left",
                selected ? "bg-muted" : "hover:bg-muted/60",
            )}
            aria-pressed={selected}
            onClick={() => onChoose(row.asset.id)}
        >
            <span className="min-w-0 flex-1">
                <span className="flex flex-wrap items-baseline justify-between gap-x-3 [overflow-wrap:anywhere]">
                    <span
                        className={cn(
                            "font-mono text-sm font-semibold tracking-tight",
                            quiet && "text-muted-foreground font-medium",
                        )}
                    >
                        {symbol}
                    </span>
                    {netText ? (
                        <span
                            className={cn(
                                "font-mono text-sm font-semibold tabular-nums",
                                net !== null && net < 0n
                                    ? "text-amber-900 dark:text-amber-300"
                                    : "text-emerald-800 dark:text-emerald-300",
                            )}
                        >
                            {netText}
                        </span>
                    ) : null}
                </span>
                <span className="text-muted-foreground mt-0.5 block text-xs leading-snug">
                    {description}
                    <span className="mx-1.5 opacity-40">·</span>
                    {precisionLabel(row.asset.precision)}
                </span>
            </span>
            {selected ? (
                <Check className="mt-0.5 size-4 shrink-0" aria-hidden />
            ) : (
                <span className="size-4 shrink-0" aria-hidden />
            )}
        </button>
    );
}
