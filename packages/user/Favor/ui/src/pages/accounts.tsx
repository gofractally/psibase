import { useEffect, useMemo, useState } from "react";
import { Link, useSearchParams } from "react-router-dom";
import { useLocalStorage } from "usehooks-ts";
import NumberFlow from "@number-flow/react";

import {
    ArrowDownLeft,
    ArrowUpRight,
    ChevronRight,
    GitBranch,
    HandCoins,
    Landmark,
    Plus,
    Route,
    UserPlus,
} from "lucide-react";

import { ActionMenu } from "@/components/currency-card";
import { ClaimedInviteNicks } from "@/components/claimed-invite-nicks";
import { ForwardBanner } from "@/components/forward-banner";
import { CreditLineDialog } from "@/components/credit-line-dialog";
import { InviteShareDialog } from "@/components/invite-share-dialog";
import {
    LinesToReturn,
    type ReturnableLine,
} from "@/components/lines-to-return";

import { TransferDialog } from "@/components/transfer-dialog";
import { transferPrefillFromSearch } from "@/lib/transfer-url";
import { NewDepositLoanDialog } from "@/components/new-deposit-loan-dialog";
import { PageHeader } from "@/components/page-header";
import { PositionSummary } from "@/components/position-summary";
import { defaultAssetId } from "@/components/asset-select";
import {
    RoutingPolicyDialog,
    type RoutingPolicyPrefill,
} from "@/components/routing-policy-dialog";

import { useAssetMap } from "@/hooks/use-assets";
import { useAccountGroups } from "@/hooks/use-account-groups";
import { useEnableForwarding } from "@/hooks/use-enable-forwarding";
import { useFavorContacts } from "@/hooks/use-favor-contacts";
import { useForwardOffers, useInvites } from "@/hooks/use-favor-data";
import { useInvalidateLedger } from "@/hooks/use-favor-mutations";
import {
    accountHref,
    creditExtendedRaw,
    drawableRaw,
    groupsInAsset,
    mergeCounterparties,
    otherCurrenciesWithBalance,
    positionTotals,
    returnLineLimit,
    type CounterpartyRow,
} from "@/lib/account-groups";
import {
    formatMoney,
    humanToRaw,
    isIsoCurrency,
    moneyFormatOptions,
    rawToNumber,
} from "@/lib/amount";
import { inviteClaimedBy } from "@/lib/contacts";
import type { FavorInvite } from "@/lib/graphql";

import { Avatar } from "@shared/components/avatar";
import { cn } from "@shared/lib/utils";
import { Badge } from "@shared/shadcn/ui/badge";
import { Button } from "@shared/shadcn/ui/button";

import { Skeleton } from "@shared/shadcn/ui/skeleton";

import {
    Tooltip,
    TooltipContent,
    TooltipTrigger,
} from "@shared/shadcn/ui/tooltip";


export function AccountsPage() {
    const { label } = useFavorContacts("/accounts");
    const [searchParams, setSearchParams] = useSearchParams();
    const urlTransferPrefill = useMemo(
        () => transferPrefillFromSearch(searchParams),
        [searchParams],
    );
    const [transferOpen, setTransferOpen] = useState(!!urlTransferPrefill);
    useEffect(() => {
        if (urlTransferPrefill) setTransferOpen(true);
    }, [urlTransferPrefill]);
    const {
        savings: savingsAll,
        loans: loansAll,
        isLoading,
        isError,
    } = useAccountGroups();
    const refresh = useInvalidateLedger();
    const { data: forwardOffers = [], isSuccess: forwardOffersReady } =
        useForwardOffers();

    const { assets, symbolOf, precisionOf } = useAssetMap();

    const nowSec = Math.floor(Date.now() / 1000);

    const [createOpen, setCreateOpen] = useState(false);
    const [creditLineOpen, setCreditLineOpen] = useState(false);

    const [shareInviteId, setShareInviteId] = useState<number | null>(null);
    const [routingOpen, setRoutingOpen] = useState(false);
    const [routingPrefill, setRoutingPrefill] =
        useState<RoutingPolicyPrefill | null>(null);

    // Lines with no balance start folded away. Saving a line here opens them,
    // because a line you just offered has no balance and would otherwise
    // seem to vanish.
    const [showEmpty, setShowEmpty] = useState(false);
    const [storedAssetId, setStoredAssetId] = useLocalStorage<number | null>(
        "favor.accounts.assetId",
        null,
    );
    const selectedAssetId = useMemo(() => {
        if (
            storedAssetId != null &&
            assets.some((a) => a.id === storedAssetId)
        ) {
            return storedAssetId;
        }
        return defaultAssetId(assets);
    }, [assets, storedAssetId]);
    const currencySymbol =
        selectedAssetId !== undefined ? symbolOf(selectedAssetId) : "";
    const currencyPrecision =
        selectedAssetId !== undefined ? precisionOf(selectedAssetId) : 0;
    const globalForwardOn = useMemo(
        () =>
            selectedAssetId !== undefined &&
            forwardOffers.some(
                (p) =>
                    p.isGlobal &&
                    p.assetId === selectedAssetId &&
                    (p.expiresAt === 0 || p.expiresAt >= nowSec),
            ),
        [forwardOffers, nowSec, selectedAssetId],
    );


    const openRouting = (prefill?: RoutingPolicyPrefill | null) => {
        setRoutingPrefill(prefill ?? null);
        setRoutingOpen(true);
    };
    const { enable: enableForwarding, isPending: enablingForward } =
        useEnableForwarding((assetId) => openRouting({ assetId }));
    // An expired global offer still holds terms the user chose. One click
    // would replace them, so that case goes through the dialog.
    const hasStaleGlobalForward = useMemo(
        () =>
            selectedAssetId !== undefined &&
            forwardOffers.some(
                (p) => p.isGlobal && p.assetId === selectedAssetId,
            ),
        [forwardOffers, selectedAssetId],
    );
    const canEnableInOneClick =
        forwardOffersReady &&
        selectedAssetId !== undefined &&
        !globalForwardOn &&
        !hasStaleGlobalForward;
    const onForwardClick = () => {
        if (selectedAssetId === undefined) {
            openRouting(null);
        } else if (canEnableInOneClick) {
            enableForwarding(selectedAssetId, currencySymbol);
        } else {
            openRouting({ assetId: selectedAssetId });
        }
    };
    const showForwardBanner =
        !isLoading &&
        !isError &&
        forwardOffersReady &&
        selectedAssetId !== undefined &&
        !globalForwardOn;


    const savingsInCurrency = useMemo(
        () => groupsInAsset(savingsAll, selectedAssetId),
        [savingsAll, selectedAssetId],
    );
    const loansInCurrency = useMemo(
        () => groupsInAsset(loansAll, selectedAssetId),
        [loansAll, selectedAssetId],
    );
    const rowsInCurrency = useMemo(
        () => mergeCounterparties(savingsInCurrency, loansInCurrency),
        [savingsInCurrency, loansInCurrency],
    );
    const emptyCount = useMemo(
        () => rowsInCurrency.filter((r) => !r.hasBalance).length,
        [rowsInCurrency],
    );
    const rows = useMemo(
        () =>
            showEmpty
                ? rowsInCurrency
                : rowsInCurrency.filter((r) => r.hasBalance),
        [rowsInCurrency, showEmpty],
    );
    // Lines other people extended to you that you have not returned, in any
    // currency. "Not now" is remembered on this device.
    const [dismissedReturns, setDismissedReturns] = useLocalStorage<string[]>(
        "favor.accounts.dismissedReturns",
        [],
    );
    const [returning, setReturning] = useState<ReturnableLine | null>(null);
    const linesToReturn = useMemo<ReturnableLine[]>(
        () =>
            mergeCounterparties(savingsAll, loansAll)
                .filter((r) => r.lineFromThem && !r.lineToThem)
                .map((r) => ({
                    key: `${r.counterparty}:${r.assetId}`,
                    counterparty: r.counterparty,
                    title: label(r.counterparty),
                    symbol: symbolOf(r.assetId),
                    precision: precisionOf(r.assetId),
                    line: r.lineFromThem!,
                }))
                .filter((item) => !dismissedReturns.includes(item.key)),
        [savingsAll, loansAll, dismissedReturns, label, symbolOf, precisionOf],
    );
    const { data: invites = [] } = useInvites();
    // Claimed invites are already real credit lines. They show as account
    // rows, plus a card from ClaimedInviteNicks until the inviter finishes it.
    const pendingInvites = useMemo(
        () =>
            invites
                .filter(
                    (inv) =>
                        !inviteClaimedBy(inv) &&
                        inv.assetId === selectedAssetId,
                )
                .sort((a, b) => b.createdAt - a.createdAt),
        [invites, selectedAssetId],
    );
    const position = useMemo(
        () => positionTotals(savingsInCurrency, loansInCurrency),
        [savingsInCurrency, loansInCurrency],
    );
    const creditLimit = useMemo(() => {
        if (selectedAssetId === undefined) return 0n;
        return creditExtendedRaw(loansInCurrency, currencyPrecision);
    }, [loansInCurrency, currencyPrecision, selectedAssetId]);
    const otherCurrencies = useMemo(
        () =>
            otherCurrenciesWithBalance(savingsAll, loansAll, selectedAssetId),
        [savingsAll, loansAll, selectedAssetId],
    );

    return (
        <div className="space-y-6 overflow-x-hidden sm:space-y-8">
            <PageHeader
                title="Accounts"
                action={
                    <div className="flex w-full flex-wrap items-center gap-2 sm:w-auto">
                        <Button
                            type="button"
                            className="min-h-11 flex-1 gap-1.5 sm:min-h-9 sm:flex-none"
                            onClick={() => setTransferOpen(true)}
                        >
                            <GitBranch className="size-4" />
                            Transfer
                        </Button>
                        <Tooltip>
                            <TooltipTrigger asChild>
                                <Button
                                    type="button"
                                    variant="ghost"
                                    size="sm"
                                    className="text-muted-foreground min-h-11 gap-2 sm:min-h-8"
                                    disabled={enablingForward}
                                    aria-label={
                                        globalForwardOn
                                            ? "Forwarding is on — click to edit"
                                            : canEnableInOneClick
                                              ? "Forwarding is off — click to turn it on"
                                              : "Forwarding is off — click to set terms"
                                    }
                                    onClick={
                                        globalForwardOn
                                            ? () =>
                                                  openRouting(
                                                      selectedAssetId !== undefined
                                                          ? {
                                                                assetId:
                                                                    selectedAssetId,
                                                            }
                                                          : null,
                                                  )
                                            : onForwardClick
                                    }
                                >
                                    <span
                                        aria-hidden
                                        className={cn(
                                            "size-2 rounded-full",
                                            globalForwardOn
                                                ? "bg-emerald-500"
                                                : "bg-red-500",
                                        )}
                                    />
                                    <Route className="size-4" />
                                    {globalForwardOn
                                        ? "Forwarding on"
                                        : "Forwarding off"}
                                </Button>
                            </TooltipTrigger>
                            <TooltipContent side="bottom" className="max-w-xs">
                                {globalForwardOn
                                    ? "Forwarding is on. You forward friends' payments."
                                    : canEnableInOneClick
                                      ? "Forwarding is off. Click to turn it on with no fee. You can change the terms afterwards."
                                      : "Forwarding is off. Click to set the terms and turn it on."}
                            </TooltipContent>
                        </Tooltip>

                    </div>
                }
            />

            {showForwardBanner && selectedAssetId !== undefined ? (
                <ForwardBanner
                    assetId={selectedAssetId}
                    symbol={currencySymbol}
                    pending={enablingForward}
                    onEnable={onForwardClick}
                    onCustomize={() => openRouting({ assetId: selectedAssetId })}
                />
            ) : null}

            <div className="space-y-3">
                <PositionSummary
                    assets={assets}
                    assetId={selectedAssetId}
                    onAssetId={setStoredAssetId}
                    held={position.assets}
                    owed={position.liabilities}
                    limit={creditLimit}
                    precision={currencyPrecision}
                    symbol={currencySymbol}
                    isLoading={isLoading || isError}
                />
                <OtherCurrencies
                    ids={otherCurrencies}
                    symbolOf={symbolOf}
                    onSelect={setStoredAssetId}
                />
            </div>

            <TransferDialog
                open={transferOpen}
                onOpenChange={(open) => {
                    setTransferOpen(open);
                    if (!open && urlTransferPrefill) {
                        setSearchParams({}, { replace: true });
                    }
                }}
                prefill={urlTransferPrefill}
                defaultAsset={selectedAssetId}
            />

            <RoutingPolicyDialog
                open={routingOpen}
                onOpenChange={(open) => {
                    setRoutingOpen(open);
                    if (!open) setRoutingPrefill(null);
                }}
                assets={assets}
                prefill={routingPrefill}
            />


            <CreditLineDialog
                open={creditLineOpen}
                onOpenChange={setCreditLineOpen}
                assets={assets}
                precisionOf={precisionOf}
                editing={null}
                assetId={selectedAssetId}
                onInviteCreated={setShareInviteId}
                onSaved={() => setShowEmpty(true)}
            />

            <CreditLineDialog
                open={returning !== null}
                onOpenChange={(open) => {
                    if (!open) setReturning(null);
                }}
                assets={assets}
                precisionOf={precisionOf}
                editing={null}
                prefillDebtor={returning?.counterparty}
                assetId={returning?.line.assetId}
                prefillLimit={
                    returning
                        ? returnLineLimit(returning.line, returning.precision)
                        : undefined
                }
                prefillDeplete={returning?.line.depleteOnDebit}
                onSaved={() => setShowEmpty(true)}
            />

            <InviteShareDialog
                inviteId={shareInviteId}
                onClose={() => setShareInviteId(null)}
            />

            <NewDepositLoanDialog
                open={createOpen}
                onOpenChange={setCreateOpen}
                assets={assets}
                precisionOf={precisionOf}
                assetId={selectedAssetId}
                onInviteCreated={setShareInviteId}
            />

            {!isLoading && !isError ? (
                <LinesToReturn
                    items={linesToReturn}
                    onReturn={setReturning}
                    onDismiss={(item) =>
                        setDismissedReturns((prev) =>
                            prev.includes(item.key)
                                ? prev
                                : [...prev, item.key],
                        )
                    }
                />
            ) : null}

            <section className="space-y-4">
                <div className="flex items-center justify-between gap-3">
                    <h2 className="text-base font-semibold tracking-tight sm:text-lg">
                        Balances
                        {rows.length > 0 ? (
                            <Badge
                                variant="secondary"
                                className="ml-2 align-middle"
                            >
                                {rows.length}
                            </Badge>
                        ) : null}
                    </h2>
                    <ActionMenu
                        label="Add"
                        icon={Plus}
                        groups={[
                            {
                                title: "Add",
                                items: [
                                    {
                                        key: "credit-line",
                                        label: "Credit line",
                                        description:
                                            `Let someone owe you ${currencySymbol || "money"}, up to a limit.`,
                                        icon: Landmark,
                                        onClick: () => setCreditLineOpen(true),
                                    },
                                    {
                                        key: "deposit",
                                        label: "Deposit",
                                        description:
                                            `Record ${currencySymbol || "something"} you received. You owe the person who gave it.`,
                                        icon: HandCoins,
                                        onClick: () => setCreateOpen(true),
                                    },
                                ],
                            },
                        ]}
                    />
                </div>

                <ClaimedInviteNicks returnPath="/accounts" />

                {isLoading ? (
                    <AccountsSkeleton />
                ) : isError ? (
                    <div
                        role="alert"
                        className="border-destructive/40 flex items-center justify-between gap-3 rounded-xl border p-4"
                    >
                        <p className="text-destructive text-sm">
                            Could not load your accounts.
                        </p>
                        <Button
                            type="button"
                            size="sm"
                            variant="outline"
                            onClick={refresh}
                        >
                            Retry
                        </Button>
                    </div>
                ) : rows.length === 0 && pendingInvites.length === 0 ? (
                    <EmptyAccounts
                        symbol={currencySymbol}
                        hiddenCount={emptyCount}
                        onShowHidden={() => setShowEmpty(true)}
                    />
                ) : (
                    <div className="divide-y overflow-hidden rounded-xl border">
                        {rows.map((row) => (
                            <AccountRow
                                key={row.key}
                                row={row}
                                title={label(row.counterparty)}
                                symbol={symbolOf(row.assetId)}
                                precision={precisionOf(row.assetId)}
                            />
                        ))}
                        {pendingInvites.map((invite) => (
                            <PendingInviteRow
                                key={`invite-${invite.id}`}
                                invite={invite}
                                symbol={symbolOf(invite.assetId)}
                                precision={precisionOf(invite.assetId)}
                                onOpen={() => setShareInviteId(invite.id)}
                            />
                        ))}
                    </div>
                )}
                {emptyCount > 0 && rows.length > 0 ? (
                    <Button
                        type="button"
                        variant="link"
                        size="sm"
                        className="text-muted-foreground h-auto p-0 text-xs"
                        onClick={() => setShowEmpty((v) => !v)}
                    >
                        {showEmpty
                            ? `Hide ${emptyCount} with no balance`
                            : `Show ${emptyCount} with no balance`}
                    </Button>
                ) : null}
            </section>
        </div>
    );
}

function OtherCurrencies({
    ids,
    symbolOf,
    onSelect,
}: {
    ids: number[];
    symbolOf: (id: number) => string;
    onSelect: (id: number) => void;
}) {
    if (ids.length === 0) return null;
    const shown = ids.slice(0, 3);
    const more = ids.length - shown.length;
    return (
        <p className="text-muted-foreground text-sm">
            You also have balances in{" "}
            {shown.map((id, i) => (
                <span key={id}>
                    {i > 0 ? ", " : ""}
                    <button
                        type="button"
                        className="text-foreground underline underline-offset-4"
                        onClick={() => onSelect(id)}
                    >
                        {symbolOf(id)}
                    </button>
                </span>
            ))}
            {more > 0 ? ` and ${more} more` : ""}.
        </p>
    );
}

function AccountRow({
    row,
    title,
    symbol,
    precision,
}: {
    row: CounterpartyRow;
    title: string;
    symbol: string;
    precision: number;
}) {
    const owed = row.net > 0n;
    const owing = row.net < 0n;
    const amount = owing ? -row.net : row.net;
    const format = moneyFormatOptions(symbol, precision);
    const ticker =
        !isIsoCurrency(symbol) && symbol ? (
            <span className="text-muted-foreground ml-1 text-xs font-sans font-normal sm:ml-1.5 sm:text-sm">
                {symbol}
            </span>
        ) : null;
    const offered = row.lineToThem
        ? humanToRaw(row.lineToThem.limit || "0", precision)
        : null;
    const drawable = drawableRaw(row.lineFromThem, row.youOwe, precision);
    const amountCls = owed
        ? "text-emerald-800 dark:text-emerald-300"
        : owing
          ? "text-amber-900 dark:text-amber-300"
          : "text-muted-foreground";
    const caption = owed ? "Owed to you" : owing ? "You owe" : "Even";

    return (
        <Link
            to={accountHref(row.counterparty)}
            className="hover:bg-muted/40 flex items-center gap-3 px-3 py-3 transition-colors sm:px-4 sm:py-4"
        >
            <Avatar
                account={row.counterparty}
                className="size-10 shrink-0 sm:size-11"
            />
            <div className="min-w-0 flex-1">
                <div className="flex flex-wrap items-center gap-x-2 gap-y-1">
                    <span className="truncate font-semibold tracking-tight">
                        {title}
                    </span>
                    {title !== row.counterparty ? (
                        <span className="text-muted-foreground truncate text-xs">
                            {row.counterparty}
                        </span>
                    ) : null}
                </div>
                {drawable !== undefined || offered !== null || !row.hasBalance ? (
                    <div className="text-muted-foreground mt-1 flex flex-wrap items-center gap-x-4 gap-y-0.5 text-xs sm:text-sm">
                        {drawable !== undefined ? (
                            <span className="inline-flex items-center gap-1">
                                <ArrowDownLeft
                                    aria-hidden
                                    className="size-3.5 shrink-0"
                                />
                                You can draw{" "}
                                <span className="text-foreground tabular-nums">
                                    {formatMoney(drawable, precision, symbol)}
                                </span>
                            </span>
                        ) : null}
                        {offered !== null ? (
                            <span className="inline-flex items-center gap-1">
                                <ArrowUpRight
                                    aria-hidden
                                    className="size-3.5 shrink-0"
                                />
                                You offered up to{" "}
                                <span className="text-foreground tabular-nums">
                                    {formatMoney(offered, precision, symbol)}
                                </span>
                            </span>
                        ) : null}
                        {!row.hasBalance ? <span>No balance</span> : null}
                    </div>
                ) : null}
            </div>
            <div className="shrink-0 text-right">
                <p className="text-muted-foreground text-[10px] font-medium tracking-wide uppercase sm:text-xs">
                    {caption}
                </p>
                <p className="text-lg font-semibold tracking-tight sm:text-2xl">
                    <NumberFlow
                        value={rawToNumber(amount, precision)}
                        locales="en"
                        format={format}
                        className={cn("whitespace-nowrap", amountCls)}
                    />
                    {ticker}
                </p>
            </div>
            <ChevronRight
                aria-hidden
                className="text-muted-foreground size-4 shrink-0"
            />
        </Link>
    );
}

function PendingInviteRow({
    invite,
    symbol,
    precision,
    onOpen,
}: {
    invite: FavorInvite;
    symbol: string;
    precision: number;
    onOpen: () => void;
}) {
    const offered = humanToRaw(invite.limit || "0", precision);
    const deposit = humanToRaw(invite.deposit || "0", precision);
    const expired = invite.expiry > 0 && invite.expiry * 1000 < Date.now();
    return (
        <button
            type="button"
            onClick={onOpen}
            className="hover:bg-muted/40 flex w-full items-center gap-3 px-3 py-3 text-left transition-colors sm:px-4 sm:py-4"
        >
            <span className="text-muted-foreground bg-muted flex size-10 shrink-0 items-center justify-center rounded-full border border-dashed sm:size-11">
                <UserPlus aria-hidden className="size-5" />
            </span>
            <div className="min-w-0 flex-1">
                <span className="truncate font-semibold tracking-tight">
                    Invite
                </span>
                <div className="text-muted-foreground mt-1 text-xs sm:text-sm">
                    {expired
                        ? "Expired. Revoke it to get a new one."
                        : "Waiting to be claimed. Tap for the link."}
                    {!expired && deposit > 0n && offered > 0n
                        ? ` Also offers a line of ${formatMoney(offered, precision, symbol)}.`
                        : ""}
                </div>
            </div>
            <div className="shrink-0 text-right">
                <p className="text-muted-foreground text-[10px] font-medium tracking-wide uppercase sm:text-xs">
                    {deposit > 0n ? "You will owe them" : "You offered up to"}
                </p>
                <p className="text-muted-foreground text-lg font-semibold tracking-tight whitespace-nowrap sm:text-2xl">
                    {formatMoney(
                        deposit > 0n ? deposit : offered,
                        precision,
                        symbol,
                    )}
                </p>
            </div>
            <ChevronRight
                aria-hidden
                className="text-muted-foreground size-4 shrink-0"
            />
        </button>
    );
}

function AccountsSkeleton() {
    return (
        <div
            className="divide-y overflow-hidden rounded-xl border"
            aria-busy="true"
            aria-label="Loading accounts"
        >
            {[0, 1, 2].map((i) => (
                <div
                    key={i}
                    className="flex items-center justify-between gap-3 px-3 py-4 sm:px-4"
                >
                    <div className="space-y-2">
                        <Skeleton className="h-4 w-32" />
                        <Skeleton className="h-3 w-24" />
                    </div>
                    <Skeleton className="h-6 w-20" />
                </div>
            ))}
        </div>
    );
}

function EmptyAccounts({
    symbol,
    hiddenCount,
    onShowHidden,
}: {
    symbol: string;
    hiddenCount: number;
    onShowHidden: () => void;
}) {
    const hidden = hiddenCount > 0;
    const currency = symbol ? `${symbol} ` : "";
    return (
        <div className="flex flex-col items-center justify-center gap-2 rounded-xl border border-dashed px-6 py-12 text-center">
            <p className="font-medium">
                {hidden
                    ? `No ${currency}balances`
                    : `No ${currency}accounts yet`}
            </p>
            <p className="text-muted-foreground max-w-md text-sm">
                {hidden
                    ? `${hiddenCount} credit line${hiddenCount === 1 ? "" : "s"} with no balance ${hiddenCount === 1 ? "is" : "are"} hidden.`
                    : "Offer a credit line so someone can draw on you (or invite someone new), or book a deposit. Balances show up here once value moves."}
            </p>
            {hidden ? (
                <Button
                    type="button"
                    size="sm"
                    variant="outline"
                    onClick={onShowHidden}
                >
                    Show them
                </Button>
            ) : null}
        </div>
    );
}
