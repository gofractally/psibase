import {
    ArrowDownUp,
    ArrowLeftRight,
    CircleMinus,
    Handshake,
    Repeat,
    ShoppingCart,
    Store,
    TriangleAlert,
} from "lucide-react";
import { useState } from "react";
import { useParams, useSearchParams } from "react-router-dom";

import { AccountActions } from "@/components/account-actions";
import { AccountPermissions } from "@/components/account-permissions";
import { AccountTrades } from "@/components/account-trades";
import { ActivityFeed } from "@/components/activity-feed";
import { BuyClaimOfferDialog } from "@/components/buy-claim-offer-dialog";
import { type CardAction, CurrencyCard } from "@/components/currency-card";
import {
    OfferRepayDialog,
    TakeConvertDialog,
    liveFromPolicies,
    quoteSummary,
} from "@/components/currency-deal-dialog";
import { CurrencyPicker } from "@/components/currency-picker";
import { DisownDialog, type DisownTarget } from "@/components/disown-dialog";
import { EntryDialog } from "@/components/entry-dialog";
import { ForgiveDialog, type ForgiveTarget } from "@/components/forgive-dialog";
import { PayAuthDialog } from "@/components/pay-auth-dialog";
import { QueryError } from "@/components/query-error";
import { RequestDialog } from "@/components/request-dialog";
import {
    SellClaimDialog,
    type SellClaimTarget,
} from "@/components/sell-claim-dialog";
import { TransferDialog } from "@/components/transfer-dialog";

import { useAccountGroups } from "@/hooks/use-account-groups";
import { useAssetMap } from "@/hooks/use-assets";
import { useAvatarTransitionStyle } from "@/hooks/use-avatar-transition";
import { usePreferredAsset } from "@/hooks/use-preferred-asset";
import { useTallyContacts } from "@/hooks/use-tally-contacts";
import { useFxOffers, usePosterFxOffers } from "@/hooks/use-tally-data";
import {
    type CounterpartyRow,
    mergeCounterparties,
} from "@/lib/account-groups";
import { formatMoney, rawToFixed } from "@/lib/amount";
import { isNamedAccount } from "@/lib/contacts";
import { type Asset, type FxOffer, REQUEST_PLEASE_BOOK } from "@/lib/graphql";

import { Avatar } from "@shared/components/avatar";
import { Button } from "@shared/shadcn/ui/button";

export function AccountDetailPage() {
    const account = useParams().account?.trim() ?? "";
    const [params, setParams] = useSearchParams();
    const avatar = useAvatarTransitionStyle(account);
    const { user, savings, loans, isLoading, isError, retry } =
        useAccountGroups();
    const { assets, byId } = useAssetMap();
    const { assetId: preferred } = usePreferredAsset(assets);
    const { label } = useTallyContacts("/accounts");
    const display = label(account);
    const rows = mergeCounterparties(
        savings.filter((g) => g.counterparty === account),
        loans.filter((g) => g.counterparty === account),
    );
    // A link from People takes precedence. Otherwise prefer an open balance
    // over an unused line, then the user's usual payment currency.
    const balances = rows.filter((r) => r.net !== 0n);
    const relevant = balances.length ? balances : rows;
    const fallback =
        relevant.find((r) => r.assetId === preferred) ?? relevant[0];
    const asset =
        assets.find((a) => String(a.id) === params.get("asset")) ??
        assets.find((a) => a.id === (fallback?.assetId ?? preferred));
    const choose = (id: number) =>
        setParams({ asset: String(id) }, { replace: true });

    if (!isNamedAccount(account)) return <p>Missing account.</p>;
    return (
        <div className="mx-auto w-full max-w-3xl space-y-5">
            <header className="flex items-center gap-3">
                <Avatar
                    account={account}
                    className="size-12 shrink-0"
                    style={avatar}
                />
                <div className="min-w-0 flex-1">
                    <h1 className="truncate text-2xl font-semibold tracking-tight">
                        {display}
                    </h1>
                    {display !== account && (
                        <p className="text-muted-foreground truncate text-sm">
                            @{account}
                        </p>
                    )}
                </div>
                <CurrencyPicker
                    variant="pill"
                    assets={assets}
                    assetId={asset?.id}
                    onAssetId={choose}
                />
            </header>
            {isError ? (
                <QueryError
                    what="your balances and credit limits"
                    onRetry={retry}
                />
            ) : isLoading ? (
                <p role="status" className="text-muted-foreground text-sm">
                    Loading balances…
                </p>
            ) : !asset || !user ? (
                <p className="text-muted-foreground text-sm">
                    Choose or add a currency to get started.
                </p>
            ) : user === account ? (
                <AccountTrades account={account} display={display} />
            ) : (
                <PersonAccount
                    key={`${user}:${account}:${asset.id}`}
                    user={user}
                    account={account}
                    asset={asset}
                    row={rows.find((r) => r.assetId === asset.id)}
                    label={label}
                />
            )}
            {!isError &&
                !isLoading &&
                balances.some((r) => r.assetId !== asset?.id) && (
                    <div className="text-muted-foreground flex flex-wrap items-center gap-2 text-sm">
                        Other balances
                        {balances.map(({ assetId, net }) => {
                            const other = byId.get(assetId);
                            if (!other || other.id === asset?.id) return null;
                            return (
                                <Button
                                    key={assetId}
                                    variant="outline"
                                    size="sm"
                                    className="h-auto min-h-9 whitespace-normal [overflow-wrap:anywhere]"
                                    onClick={() => choose(assetId)}
                                >
                                    {other.symbol} ·{" "}
                                    {net > 0n ? "Owes you" : "You owe"}{" "}
                                    {formatMoney(
                                        net > 0n ? net : -net,
                                        other.precision,
                                        other.symbol,
                                    )}
                                </Button>
                            );
                        })}
                    </div>
                )}
            <section className="space-y-3">
                <h2 className="text-lg font-semibold tracking-tight">
                    Activity
                </h2>
                <ActivityFeed counterparty={account} />
            </section>
        </div>
    );
}

type Action =
    | { kind: "send" | "request" | "paid" | "record" | "schedule" }
    | { kind: "offer"; creditor: boolean; amount: bigint; edit?: FxOffer }
    | {
          kind: "convert";
          creditor: boolean;
          amount: bigint;
          policies: FxOffer[];
      }
    | { kind: "post-claim"; side: "buy" | "sell" }
    | { kind: "trade-claim"; side: "buy" | "sell"; target: SellClaimTarget }
    | { kind: "forgive"; target: ForgiveTarget }
    | { kind: "disown"; target: DisownTarget };

function PersonAccount({
    user,
    account,
    asset,
    row,
    label,
}: {
    user: string;
    account: string;
    asset: Asset;
    row?: CounterpartyRow;
    label: (name: string) => string;
}) {
    const { assets, precisionOf, symbolOf } = useAssetMap();
    const myOffers = useFxOffers();
    const theirOffers = usePosterFxOffers(account);
    const [action, setAction] = useState<Action | null>(null);
    const onOpenChange = (open: boolean) => {
        if (!open) setAction(null);
    };
    const dialog = { open: true, onOpenChange };
    const { id: assetId, symbol, precision } = asset;
    const display = label(account);
    const net = row?.net ?? 0n;
    const now = Math.floor(Date.now() / 1000);
    const balance = net < 0n ? -net : net;
    const claim = {
        debtor: account,
        assetId,
        symbol,
        precision,
        maxRaw: balance.toString(),
    };
    const conversions: CardAction[] = [];
    const claims: CardAction[] = [];
    const irreversible: CardAction[] = [];
    if (net !== 0n) {
        // Their role as the poster is the opposite of ours.
        const policies = liveFromPolicies(
            theirOffers.data ?? [],
            assetId,
            precision,
            now,
            net < 0n,
        );
        if (theirOffers.isSuccess && policies.length) {
            conversions.push({
                key: "convert",
                label: "Convert at their rate",
                icon: ArrowDownUp,
                description: `Change the currency of this balance at ${display}’s rate.`,
                onClick: () =>
                    setAction({
                        kind: "convert",
                        amount: balance,
                        creditor: net < 0n,
                        policies,
                    }),
            });
        }
        if (myOffers.isSuccess) {
            conversions.push({
                key: "offer",
                label: "Offer a conversion",
                icon: Handshake,
                description:
                    "Set a rate to change the currency of a debt. This won’t pay it off.",
                onClick: () =>
                    setAction({
                        kind: "offer",
                        amount: balance,
                        creditor: net > 0n,
                    }),
            });
        }
    }
    if (row?.lineToThem || net > 0n) {
        claims.push(
            {
                key: "bid",
                label: "Offer to buy claims",
                description: `Offer to buy debts ${display} owes others.`,
                icon: Handshake,
                onClick: () => setAction({ kind: "post-claim", side: "buy" }),
            },
            {
                key: "ask",
                label: "Offer to sell a claim",
                description: `Set terms for selling what ${display} owes you.`,
                icon: Store,
                onClick: () => setAction({ kind: "post-claim", side: "sell" }),
            },
            {
                key: "buy",
                label: "Buy a posted claim",
                description: `Buy a debt ${display} owes someone else.`,
                icon: ShoppingCart,
                onClick: () =>
                    setAction({
                        kind: "trade-claim",
                        side: "buy",
                        target: { ...claim, maxRaw: "0" },
                    }),
            },
        );
    }
    if (net > 0n) {
        claims.push({
            key: "sell",
            label: "Sell this claim",
            description: "Sell what they owe you to someone else.",
            icon: ArrowLeftRight,
            onClick: () =>
                setAction({ kind: "trade-claim", side: "sell", target: claim }),
        });
        irreversible.push({
            key: "forgive",
            label: "Write off",
            description: "Forgive some or all of what they owe you.",
            icon: CircleMinus,
            destructive: true,
            onClick: () => setAction({ kind: "forgive", target: claim }),
        });
    }
    if (net < 0n) {
        irreversible.push({
            key: "disown",
            label: "Disown debt",
            icon: TriangleAlert,
            destructive: true,
            description:
                "Only to correct a mistake. Reduces your debt without their agreement.",
            onClick: () =>
                setAction({
                    kind: "disown",
                    target: {
                        creditor: account,
                        display,
                        assetId,
                        symbol,
                        precision,
                        maxRaw: balance.toString(),
                    },
                }),
        });
    }
    const mine = [true, false].flatMap((creditor) => {
        if (
            !row ||
            !(creditor
                ? row.lineToThem || row.owedToYou
                : row.lineFromThem || row.youOwe)
        )
            return [];
        const amount = creditor ? row.owedToYou : row.youOwe;
        return liveFromPolicies(
            myOffers.data ?? [],
            assetId,
            precision,
            now,
            creditor,
        ).map((edit) => ({
            key: `${creditor}:${edit.fromAsset}:${edit.toAsset}`,
            text: `${creditor ? "Owed to you" : "You owe"}: ${quoteSummary(edit, symbol, precision, symbolOf(edit.toAsset), precisionOf(edit.toAsset))}`,
            onEdit: () => setAction({ kind: "offer", amount, creditor, edit }),
        }));
    });

    return (
        <>
            <div className="space-y-3">
                <CurrencyCard
                    asset={asset}
                    display={display}
                    net={net}
                    onPaid={() => setAction({ kind: "paid" })}
                    menu={[
                        {
                            title: "Payments",
                            items: [
                                {
                                    key: "schedule",
                                    label: "Schedule a payment",
                                    description: `Let ${display} collect a repeating payment.`,
                                    icon: Repeat,
                                    onClick: () =>
                                        setAction({ kind: "schedule" }),
                                },
                            ],
                        },
                        { title: "Change currency", items: conversions },
                        { title: "Trade claims", items: claims },
                        { title: "Cannot be undone", items: irreversible },
                    ]}
                />
                <AccountActions
                    onSend={() => setAction({ kind: "send" })}
                    onRequest={() => setAction({ kind: "request" })}
                    onRecord={() => setAction({ kind: "record" })}
                />
            </div>
            <div className="space-y-2">
                <AccountPermissions
                    user={user}
                    account={account}
                    row={row}
                    asset={asset}
                    label={label}
                />
                {myOffers.isError && (
                    <QueryError
                        what="your conversion offers"
                        onRetry={() => void myOffers.refetch()}
                    />
                )}
                <AccountTrades
                    account={account}
                    display={display}
                    mine={myOffers.isSuccess ? mine : []}
                />
            </div>

            {action?.kind === "send" && (
                <TransferDialog
                    {...dialog}
                    prefill={{
                        payee: account,
                        fromAsset: assetId,
                        toAsset: assetId,
                    }}
                />
            )}
            <RequestDialog
                open={action?.kind === "request" || action?.kind === "paid"}
                onOpenChange={onOpenChange}
                assets={assets}
                precisionOf={precisionOf}
                prefill={
                    action?.kind === "paid"
                        ? {
                              counterparty: account,
                              assetId,
                              kind: REQUEST_PLEASE_BOOK,
                              amount: rawToFixed(balance, precision),
                          }
                        : { counterparty: account, assetId }
                }
            />
            {action?.kind === "record" && (
                <EntryDialog
                    {...dialog}
                    mode="record"
                    assets={assets}
                    precisionOf={precisionOf}
                    editing={null}
                    prefillDebtor={account}
                    assetId={assetId}
                />
            )}
            {action?.kind === "schedule" && (
                <PayAuthDialog
                    {...dialog}
                    payee={account}
                    defaultAsset={assetId}
                    assets={assets}
                    precisionOf={precisionOf}
                />
            )}
            {action?.kind === "post-claim" && (
                <BuyClaimOfferDialog
                    {...dialog}
                    assets={assets}
                    prefill={{ debtor: account, assetId, side: action.side }}
                />
            )}
            {action?.kind === "trade-claim" && (
                <SellClaimDialog
                    {...dialog}
                    target={action.target}
                    mode={action.side}
                />
            )}
            {action?.kind === "forgive" && (
                <ForgiveDialog {...dialog} target={action.target} />
            )}
            {action?.kind === "disown" && (
                <DisownDialog {...dialog} target={action.target} />
            )}
            {action?.kind === "offer" && (
                <OfferRepayDialog
                    {...dialog}
                    counterparty={display}
                    fromAsset={assetId}
                    fromSymbol={symbol}
                    fromPrecision={precision}
                    owedRaw={action.amount.toString()}
                    assets={assets}
                    precisionOf={precisionOf}
                    policies={myOffers.data ?? []}
                    editPolicy={action.edit}
                    posterIsCreditor={action.creditor}
                />
            )}
            {action?.kind === "convert" && (
                <TakeConvertDialog
                    {...dialog}
                    counterparty={account}
                    counterpartyLabel={display}
                    fromAsset={assetId}
                    fromSymbol={symbol}
                    fromPrecision={precision}
                    claimRaw={action.amount.toString()}
                    policies={action.policies}
                    assets={assets}
                    precisionOf={precisionOf}
                    posterIsCreditor={action.creditor}
                />
            )}
        </>
    );
}
