import type { Asset, ForwardOffer } from "@/lib/graphql";

import { ChevronRight, HandCoins, Route } from "lucide-react";
import { useState } from "react";
import { Link, useSearchParams } from "react-router-dom";

import { SettlementSettings } from "@/components/circular-settlement";
import { CurrencyPicker } from "@/components/currency-picker";
import { QueryError } from "@/components/query-error";
import { RoutingPolicyDialog } from "@/components/routing-policy-dialog";

import { useAssetMap } from "@/hooks/use-assets";
import { usePreferredAsset } from "@/hooks/use-preferred-asset";
import { useTallyContacts } from "@/hooks/use-tally-contacts";
import { useForwardOffers } from "@/hooks/use-tally-data";
import { displayAmount } from "@/lib/amount";
import { ppmToPercentInput } from "@/lib/form";

import { Button } from "@shared/shadcn/ui/button";

export function SettingsPage() {
    const { assets, isError, isPending, refetch } = useAssetMap();
    const { user, label } = useTallyContacts("/settings");
    const preferred = usePreferredAsset(assets);
    const [params, setParams] = useSearchParams();
    // A link from a pool should not change the user's payment currency.
    const asset =
        assets.find((a) => String(a.id) === params.get("asset")) ??
        assets.find((a) => a.id === preferred.assetId);

    return (
        <div className="mx-auto w-full max-w-3xl space-y-5">
            <h1 className="text-2xl font-semibold tracking-tight">Settings</h1>
            {isError ? (
                <QueryError what="currencies" onRetry={() => void refetch()} />
            ) : isPending ? (
                <p role="status">Loading settings…</p>
            ) : (
                <div className="flex flex-wrap items-center justify-between gap-3">
                    <div className="space-y-1">
                        <h2 className="font-medium">Currency</h2>
                        {asset && asset.id !== preferred.assetId ? (
                            <Button
                                variant="link"
                                className="h-auto whitespace-normal p-0 text-left"
                                onClick={() => preferred.setAssetId(asset.id)}
                            >
                                Use {asset.symbol} for Accounts and new requests
                            </Button>
                        ) : (
                            <p className="text-muted-foreground text-sm">
                                Accounts and new requests use this currency on
                                this device.
                            </p>
                        )}
                    </div>
                    <CurrencyPicker
                        assets={assets}
                        assetId={asset?.id}
                        onAssetId={(id) =>
                            setParams({ asset: String(id) }, { replace: true })
                        }
                    />
                </div>
            )}
            {asset && user && !isError && (
                <section key={`${user}:${asset.id}`} className="space-y-3">
                    <h2 className="text-lg font-semibold">
                        {asset.symbol} permissions
                    </h2>
                    <div className="bg-card divide-y rounded-xl border">
                        <Link
                            to={`/accounts?view=credit&asset=${asset.id}`}
                            className="hover:bg-muted/40 flex items-center gap-3 p-4"
                        >
                            <HandCoins className="size-5 shrink-0" />
                            <div className="flex-1 space-y-1">
                                <h3 className="font-medium">
                                    Credit and expenses
                                </h3>
                                <p className="text-muted-foreground text-sm">
                                    Review limits and who can record expenses
                                    without asking first.
                                </p>
                            </div>
                            <ChevronRight className="size-4" />
                        </Link>
                        <SettlementSettings
                            assetId={asset.id}
                            symbol={asset.symbol}
                            label={label}
                        />
                        <Forwarding asset={asset} label={label} />
                    </div>
                </section>
            )}
        </div>
    );
}

function Forwarding({
    asset,
    label,
}: {
    asset: Asset;
    label: (name: string) => string;
}) {
    const offers = useForwardOffers();
    const [editing, setEditing] = useState<string | null>(null);
    const live = (offers.data ?? []).filter(
        (p) =>
            p.assetId === asset.id &&
            (!p.expiresAt || p.expiresAt * 1000 >= Date.now()),
    );
    const global = live.find((p) => p.isGlobal);
    const overrides = live.filter((p) => !p.isGlobal);
    const terms = (p: ForwardOffer) => {
        const fixed =
            Number(p.feeFixed) > 0
                ? `${displayAmount(p.feeFixed)} ${asset.symbol}`
                : "";
        const pct = p.feePpm
            ? `${ppmToPercentInput(p.feePpm)}%`
            : "";
        return [fixed, pct].filter(Boolean).join(" + ") || "No fee";
    };
    return (
        <div>
            <button
                type="button"
                className="hover:bg-muted/40 flex w-full cursor-pointer items-center gap-3 p-4 text-left"
                onClick={() => setEditing("")}
            >
                <Route className="size-5 shrink-0" aria-hidden />
                <span className="min-w-0 flex-1 space-y-1">
                    <span className="block font-medium">
                        Payment forwarding
                    </span>
                    <span className="text-muted-foreground block text-sm">
                        Let friends pay through you. This can change who owes
                        you and who you owe.
                        <span className="mt-1 block [overflow-wrap:anywhere]">
                            Default:{" "}
                            {offers.isError
                                ? "Unavailable"
                                : offers.isPending
                                  ? "…"
                                  : global
                                    ? `On · ${terms(global)}`
                                    : "Off"}
                        </span>
                    </span>
                </span>
                <ChevronRight className="size-4" aria-hidden />
            </button>
            {offers.isError && (
                <QueryError
                    what="forwarding terms"
                    onRetry={() => void offers.refetch()}
                />
            )}
            {offers.isSuccess && overrides.length > 0 && (
                <details className="px-4 pb-3 text-sm sm:ml-8">
                    <summary className="cursor-pointer py-2">
                        Custom terms ({overrides.length})
                    </summary>
                    {overrides.map((p) => (
                        <div
                            key={p.nextHop}
                            className="flex flex-wrap items-center justify-between gap-2 py-1"
                        >
                            <span>
                                {label(p.nextHop)} · {terms(p)}
                            </span>
                            <Button
                                variant="ghost"
                                onClick={() => setEditing(p.nextHop)}
                            >
                                Edit
                            </Button>
                        </div>
                    ))}
                </details>
            )}
            {editing !== null && (
                <RoutingPolicyDialog
                    asset={asset}
                    nextHop={editing}
                    onClose={() => setEditing(null)}
                />
            )}
        </div>
    );
}
