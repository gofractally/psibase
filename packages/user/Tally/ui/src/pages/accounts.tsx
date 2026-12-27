import { useState } from "react";
import { Navigate, useSearchParams } from "react-router-dom";

import { AccountActions } from "@/components/account-actions";
import { CircularSettlement } from "@/components/circular-settlement";
import { CurrencyPicker } from "@/components/currency-picker";
import { EntryDialog, type EntryMode } from "@/components/entry-dialog";
import { InviteShareDialog } from "@/components/invite-share-dialog";
import { LoginGate } from "@/components/login-gate";
import { PeopleList, type PeopleView } from "@/components/people-list";
import { PositionSummary } from "@/components/position-summary";
import { QueryError } from "@/components/query-error";
import { RequestDialog } from "@/components/request-dialog";
import { TransferDialog } from "@/components/transfer-dialog";

import { useAccountGroups } from "@/hooks/use-account-groups";
import { useAssetMap } from "@/hooks/use-assets";
import { usePreferredAsset } from "@/hooks/use-preferred-asset";
import {
    groupsInAsset,
    mergeCounterparties,
    otherCurrenciesWithBalance,
    positionTotals,
} from "@/lib/account-groups";
import { invoicePayPath, parseInvoiceId } from "@/lib/invoice-url";
import { transferPrefillFromSearch } from "@/lib/transfer-url";

import { Skeleton } from "@shared/shadcn/ui/skeleton";

export function AccountsPage() {
    const [params] = useSearchParams();
    // Never turn a malformed legacy invoice into an ordinary transfer.
    const requests = params.getAll("request");
    if (requests.length) {
        const id = requests.length === 1 ? parseInvoiceId(requests[0]) : null;
        return <Navigate replace to={id ? invoicePayPath(id) : "/pay"} />;
    }
    // LoginGate preserves only the pathname through sign-in.
    return (
        <LoginGate>
            <Accounts />
        </LoginGate>
    );
}

function Accounts() {
    const [params, setParams] = useSearchParams();
    const { user, savings, loans, isLoading, isError, retry } =
        useAccountGroups();
    const { assets, precisionOf, symbolOf } = useAssetMap();
    const preferred = usePreferredAsset(assets);
    const asset =
        assets.find((a) => String(a.id) === params.get("asset")) ??
        assets.find((a) => a.id === preferred.assetId);
    const requested = params.get("view");
    const view =
        requested === "all" || requested === "credit" ? requested : "balances";
    const selectView = (next: PeopleView) => {
        const search = new URLSearchParams(params);
        if (next === "balances") search.delete("view");
        else search.set("view", next);
        setParams(search, { replace: true });
    };
    const changeCurrency = (id: number) => {
        preferred.setAssetId(id);
        if (params.has("asset")) {
            const search = new URLSearchParams(params);
            search.delete("asset");
            setParams(search, { replace: true });
        }
    };

    const link = transferPrefillFromSearch(params);
    const [sendTo, setSendTo] = useState<string | null>(null);
    const [requestOpen, setRequestOpen] = useState(false);
    const [entry, setEntry] = useState<EntryMode | null>(null);
    const [shareInviteId, setShareInviteId] = useState<number | null>(null);
    const position = positionTotals(
        groupsInAsset(savings, asset?.id),
        groupsInAsset(loans, asset?.id),
    );
    const otherCurrencies = otherCurrenciesWithBalance(
        savings,
        loans,
        asset?.id,
    );

    return (
        <div className="mx-auto w-full max-w-3xl space-y-5 sm:space-y-6">
            <header className="flex items-center justify-between gap-3">
                <h1 className="text-2xl font-semibold tracking-tight">
                    Accounts
                </h1>
                <CurrencyPicker
                    variant="pill"
                    assets={assets}
                    assetId={asset?.id}
                    onAssetId={changeCurrency}
                />
            </header>
            {isError ? (
                <QueryError
                    what="your balances and credit limits"
                    onRetry={retry}
                />
            ) : isLoading ? (
                <div
                    aria-busy="true"
                    aria-label="Loading accounts"
                    className="space-y-4"
                >
                    <Skeleton className="h-24 rounded-xl" />
                    <Skeleton className="h-11" />
                    <Skeleton className="h-40 rounded-xl" />
                </div>
            ) : asset && user ? (
                <>
                    <div className="space-y-3">
                        <PositionSummary
                            key={asset.id}
                            held={position.assets}
                            owed={position.liabilities}
                            precision={asset.precision}
                            symbol={asset.symbol}
                        />
                        <AccountActions
                            onSend={() => setSendTo("")}
                            onRequest={() => setRequestOpen(true)}
                            onRecord={() => setEntry("record")}
                        />
                        {otherCurrencies.length > 0 && (
                            <div className="text-muted-foreground flex flex-wrap items-center gap-x-3 text-sm">
                                Other balances
                                {otherCurrencies.slice(0, 3).map((id) => (
                                    <button
                                        key={id}
                                        type="button"
                                        className="text-foreground py-1 underline underline-offset-4"
                                        onClick={() => changeCurrency(id)}
                                    >
                                        {symbolOf(id)}
                                    </button>
                                ))}
                                {otherCurrencies.length > 3 &&
                                    `+${otherCurrencies.length - 3} more`}
                            </div>
                        )}
                    </div>
                    <CircularSettlement
                        key={`${user}:${asset.id}`}
                        asset={asset}
                        held={position.assets}
                        owed={position.liabilities}
                    />
                    <PeopleList
                        key={`${user}:${asset.id}:${view}`}
                        asset={asset}
                        rows={mergeCounterparties(savings, loans)}
                        view={view}
                        onView={selectView}
                        onAdd={setEntry}
                        onSend={setSendTo}
                        onShare={setShareInviteId}
                    />
                </>
            ) : (
                <p className="text-muted-foreground text-sm">
                    Choose or add a currency to get started.
                </p>
            )}

            <TransferDialog
                open={!!link || sendTo !== null}
                defaultAsset={asset?.id}
                prefill={link ?? (sendTo ? { payee: sendTo } : null)}
                onOpenChange={(open) => {
                    if (open) return;
                    setSendTo(null);
                    if (link) setParams({}, { replace: true });
                }}
            />
            <RequestDialog
                open={requestOpen}
                onOpenChange={setRequestOpen}
                assets={assets}
                precisionOf={precisionOf}
                prefill={{ assetId: asset?.id }}
            />
            {entry && asset && (
                <EntryDialog
                    open
                    mode={entry}
                    onOpenChange={(open) => {
                        if (!open) setEntry(null);
                    }}
                    assets={assets}
                    precisionOf={precisionOf}
                    editing={null}
                    assetId={asset.id}
                    onInviteCreated={setShareInviteId}
                    onSaved={() => {
                        if (entry === "credit") selectView("credit");
                        if (entry === "record") selectView("balances");
                    }}
                />
            )}
            <InviteShareDialog
                inviteId={shareInviteId}
                onClose={() => setShareInviteId(null)}
            />
        </div>
    );
}
