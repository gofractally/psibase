import { useMemo, useState } from "react";
import { useParams } from "react-router-dom";

import {
    ArrowDownUp,
    ArrowLeftRight,
    CircleMinus,
    GitBranch,
    HandCoins,
    Handshake,
    History,
    KeyRound,
    Landmark,
    Pencil,
    Receipt,
    Repeat,
    Route,
    Send,
    ShoppingCart,
    Store,
    TriangleAlert,
    Undo2,
} from "lucide-react";

import { AccountSummary } from "@/components/account-summary";
import { AccountTrades } from "@/components/account-trades";
import { ActivityFeed } from "@/components/activity-feed";
import { BookAuthDialog } from "@/components/book-auth-dialog";
import { BookExpenseDialog } from "@/components/book-expense-dialog";
import { CreditLineDialog } from "@/components/credit-line-dialog";
import {
    ActionMenu,
    CurrencyCard,
    type CardAction,
    type CardMenuGroup,
} from "@/components/currency-card";
import {
    liveFromPolicies,
    OfferRepayDialog,
    quoteSummary,
    TakeConvertDialog,
} from "@/components/currency-deal-dialog";
import {
    DisownDialog,
    type DisownTarget,
} from "@/components/disown-dialog";
import {
    ForgiveDialog,
    type ForgiveTarget,
} from "@/components/forgive-dialog";

import {
    RequestDialog,
    type RequestPrefill,
} from "@/components/request-dialog";
import {
    RoutingPolicyDialog,
    type RoutingPolicyPrefill,
} from "@/components/routing-policy-dialog";
import {
    BuyClaimOfferDialog,
    type BuyClaimPrefill,
} from "@/components/buy-claim-offer-dialog";
import {
    SellClaimDialog,
    type SellClaimTarget,
} from "@/components/sell-claim-dialog";
import { NewDepositLoanDialog } from "@/components/new-deposit-loan-dialog";
import { PayAuthDialog } from "@/components/pay-auth-dialog";
import { TransferDialog } from "@/components/transfer-dialog";
import { useAssetMap } from "@/hooks/use-assets";
import { useAccountGroups } from "@/hooks/use-account-groups";
import { useFavorContacts } from "@/hooks/use-favor-contacts";
import {
    useBookAuths,
    useFxOffers,
    usePosterFxOffers,
} from "@/hooks/use-favor-data";
import {
    liveBookAuth,
    mergeCounterparties,
    spendableBookAuth,
    type CounterpartyRow,
} from "@/lib/account-groups";
import { formatRawAmount } from "@/lib/amount";
import {
    REQUEST_INVOICE,
    REQUEST_PLEASE_BOOK,
    type BookAuth,
    type CreditLine,
    type FxOffer,
} from "@/lib/graphql";

import { Avatar } from "@shared/components/avatar";
import { Button } from "@shared/shadcn/ui/button";
import { Separator } from "@shared/shadcn/ui/separator";

export function AccountDetailPage() {
    const params = useParams();
    const account = decodeURIComponent(params.account ?? "").trim();
    const { user, savings, loans, isLoading, isError } = useAccountGroups();
    const { label } = useFavorContacts("/accounts");
    const { assets, symbolOf, precisionOf } = useAssetMap();
    const { data: bookAuths = [] } = useBookAuths();
    const { data: myPolicies = [] } = useFxOffers();
    const { data: theirPolicies = [] } = usePosterFxOffers(account);
    const nowSec = Math.floor(Date.now() / 1000);

    const savingsHere = useMemo(
        () => savings.filter((g) => g.counterparty === account),
        [savings, account],
    );
    const loansHere = useMemo(
        () => loans.filter((g) => g.counterparty === account),
        [loans, account],
    );
    // One row per currency, both directions together.
    const rows = useMemo(
        () => mergeCounterparties(savingsHere, loansHere),
        [savingsHere, loansHere],
    );
    const savingsBy = useMemo(
        () => new Map(savingsHere.map((g) => [g.assetId, g])),
        [savingsHere],
    );
    const loansBy = useMemo(
        () => new Map(loansHere.map((g) => [g.assetId, g])),
        [loansHere],
    );

    const [transferOpen, setTransferOpen] = useState(false);
    const [payAuthOpen, setPayAuthOpen] = useState(false);
    const [depositOpen, setDepositOpen] = useState(false);
    const [creditLineOpen, setCreditLineOpen] = useState(false);
    const [editingLine, setEditingLine] = useState<CreditLine | null>(null);
    // Their line to you, being copied as your line back to them.
    const [returnFrom, setReturnFrom] = useState<CreditLine | null>(null);
    const [routingOpen, setRoutingOpen] = useState(false);
    const [routingPrefill, setRoutingPrefill] =
        useState<RoutingPolicyPrefill | null>(null);
    const [buyClaimOpen, setBuyClaimOpen] = useState(false);
    const [buyClaimPrefill, setBuyClaimPrefill] =
        useState<BuyClaimPrefill | null>(null);
    const [requestOpen, setRequestOpen] = useState(false);
    const [requestPrefill, setRequestPrefill] =
        useState<RequestPrefill | null>(null);
    const [sellOpen, setSellOpen] = useState(false);
    const [sellTarget, setSellTarget] = useState<SellClaimTarget | null>(null);
    const [sellTradeMode, setSellTradeMode] = useState<"sell" | "buy">("sell");
    const [forgiveOpen, setForgiveOpen] = useState(false);
    const [forgiveTarget, setForgiveTarget] = useState<ForgiveTarget | null>(
        null,
    );
    const [disownOpen, setDisownOpen] = useState(false);
    const [disownTarget, setDisownTarget] = useState<DisownTarget | null>(null);
    const [bookAuthOpen, setBookAuthOpen] = useState(false);
    const [bookAuthPrefill, setBookAuthPrefill] = useState<{
        creditor?: string;
        assetId?: number;
    } | null>(null);
    const [editingBookAuth, setEditingBookAuth] = useState<BookAuth | null>(
        null,
    );
    const [bookExpenseAuth, setBookExpenseAuth] = useState<BookAuth | null>(
        null,
    );
    const [offer, setOffer] = useState<{
        fromAsset: number;
        fromSymbol: string;
        fromPrecision: number;
        owedRaw: string;
        /** True when they owe you the from-asset. */
        posterIsCreditor: boolean;
        edit?: FxOffer;
    } | null>(null);
    const [take, setTake] = useState<{
        fromAsset: number;
        fromSymbol: string;
        fromPrecision: number;
        claimRaw: string;
        policies: FxOffer[];
        /** True when you owe them and are taking their buy. */
        posterIsCreditor: boolean;
    } | null>(null);

    const display = label(account);
    const hasAnything = rows.length > 0;
    const canDeal = !!user && account !== user;

    const openOffer = (
        assetId: number,
        posterIsCreditor: boolean,
        owed: bigint,
        edit?: FxOffer,
    ) =>
        setOffer({
            fromAsset: assetId,
            fromSymbol: symbolOf(assetId),
            fromPrecision: precisionOf(assetId),
            owedRaw: owed.toString(),
            posterIsCreditor,
            edit,
        });

    const openTake = (
        assetId: number,
        claim: bigint,
        posterIsCreditor: boolean,
        policies: FxOffer[],
    ) =>
        setTake({
            fromAsset: assetId,
            fromSymbol: symbolOf(assetId),
            fromPrecision: precisionOf(assetId),
            claimRaw: claim.toString(),
            policies,
            posterIsCreditor,
        });

    const theirs = (assetId: number, posterIsCreditor: boolean) =>
        liveFromPolicies(
            theirPolicies,
            assetId,
            precisionOf(assetId),
            nowSec,
            posterIsCreditor,
        );

    // Your own offers that apply to what is owed between you.
    const mine = rows.flatMap((row) => {
        const assetId = row.assetId;
        const s = savingsBy.get(assetId);
        const l = loansBy.get(assetId);
        const summarise = (p: FxOffer) =>
            quoteSummary(
                p,
                symbolOf(assetId),
                precisionOf(assetId),
                symbolOf(p.toAsset),
                precisionOf(p.toAsset),
            );
        const out: { key: string; text: string; onEdit: () => void }[] = [];
        if (s) {
            for (const p of liveFromPolicies(
                myPolicies,
                assetId,
                precisionOf(assetId),
                nowSec,
                true,
            )) {
                out.push({
                    key: `mine-c-${p.fromAsset}-${p.toAsset}`,
                    text: `For ${symbolOf(assetId)} owed to you: ${summarise(p)}`,
                    onEdit: () => openOffer(assetId, true, s.total, p),
                });
            }
        }
        if (l) {
            for (const p of liveFromPolicies(
                myPolicies,
                assetId,
                precisionOf(assetId),
                nowSec,
                false,
            )) {
                out.push({
                    key: `mine-d-${p.fromAsset}-${p.toAsset}`,
                    text: `For ${symbolOf(assetId)} you owe: ${summarise(p)}`,
                    onEdit: () => openOffer(assetId, false, l.total, p),
                });
            }
        }
        return out;
    });

    const actionsFor = (
        row: CounterpartyRow,
    ): { primary: CardAction[]; menu: CardMenuGroup[] } => {
        const assetId = row.assetId;
        const symbol = symbolOf(assetId);
        const s = savingsBy.get(assetId);
        const l = loansBy.get(assetId);
        const primary: CardAction[] = [];
        const credit: CardAction[] = [];
        const claims: CardAction[] = [];
        const debt: CardAction[] = [];
        const danger: CardAction[] = [];

        // Their rate, if they have posted one for what is owed.
        if (canDeal && s && s.total > 0n) {
            const policies = theirs(assetId, false);
            if (policies.length > 0) {
                primary.push({
                    key: "use-their-rate-owed",
                    label: "Use their rate",
                    description:
                        "Take their quote and rebook this claim into the asset they priced.",
                    icon: ArrowDownUp,
                    onClick: () => openTake(assetId, s.total, false, policies),
                });
            }
        }
        if (canDeal && l && l.total > 0n) {
            const policies = theirs(assetId, true);
            if (policies.length > 0) {
                primary.push({
                    key: "use-their-rate-owing",
                    label: "Use their rate",
                    description:
                        "Take their quote and rebook what you owe into the asset they priced.",
                    icon: ArrowDownUp,
                    onClick: () => openTake(assetId, l.total, true, policies),
                });
            }
        }

        // Your rate, so they can settle in another asset.
        if (canDeal && s && s.total > 0n) {
            primary.push({
                key: "offer-settle",
                label: "Offer to settle",
                description: `Let ${display} turn the ${symbol} they owe you into another asset at your rate.`,
                icon: Handshake,
                onClick: () => openOffer(assetId, true, s.total),
            });
        }
        if (canDeal && l && l.total > 0n) {
            primary.push({
                key: "offer-repay",
                label: "Offer to repay",
                description: `Let ${display} turn the ${symbol} you owe them into another asset at your rate.`,
                icon: Handshake,
                onClick: () => openOffer(assetId, false, l.total),
            });
        }
        // They lined you and you have not lined them back.
        if (canDeal && row.lineFromThem && !row.lineToThem) {
            const theirLine = row.lineFromThem;
            primary.push({
                key: "return-line",
                label: "Return line",
                description: `Offer ${display} a ${symbol} line like the one they gave you. You can change it before saving.`,
                icon: Undo2,
                onClick: () => {
                    setEditingLine(null);
                    setReturnFrom(theirLine);
                    setCreditLineOpen(true);
                },
            });
        }
        if (s?.creditLine) {
            const line = s.creditLine;
            primary.push({
                key: "edit-line",
                label: "Edit line",
                description: "Change the limit or terms of your line to them.",
                icon: Pencil,
                onClick: () => {
                    setEditingLine(line);
                    setCreditLineOpen(true);
                },
            });
        }

        credit.push({
            key: "routing",
            label: "Forward payments to them",
            description: "Forward other people's payments on to this person.",
            icon: Route,
            onClick: () => {
                setRoutingPrefill({ creditor: account, assetId });
                setRoutingOpen(true);
            },
        });
        if (l) {
            credit.push({
                key: "book-auth",
                label: "Let them book expenses",
                description: "Allow them to record expenses onto you.",
                icon: KeyRound,
                onClick: () => {
                    const existing = user
                        ? liveBookAuth(bookAuths, user, account, assetId)
                        : undefined;
                    setEditingBookAuth(existing ?? null);
                    setBookAuthPrefill({ creditor: account, assetId });
                    setBookAuthOpen(true);
                },
            });
        }
        if (s && user) {
            const auth = spendableBookAuth(bookAuths, account, user, assetId);
            if (auth) {
                credit.push({
                    key: "book-expense",
                    label: "Book an expense",
                    description: "Record an expense against what they allow.",
                    icon: Receipt,
                    onClick: () => setBookExpenseAuth(auth),
                });
            }
        }

        if (s) {
            claims.push(
                {
                    key: "buy-claims",
                    label: "Offer to buy claims on them",
                    description:
                        "Buy other people's claims on this person.",
                    icon: Handshake,
                    onClick: () => {
                        setBuyClaimPrefill({ debtor: account, assetId });
                        setBuyClaimOpen(true);
                    },
                },
                {
                    key: "post-sell",
                    label: "Offer to sell this claim",
                    description:
                        "Post an ask so others can buy your claim on them.",
                    icon: Store,
                    onClick: () => {
                        setBuyClaimPrefill({
                            debtor: account,
                            assetId,
                            side: "sell",
                        });
                        setBuyClaimOpen(true);
                    },
                },
            );
            if (s.total > 0n) {
                claims.push({
                    key: "sell-claim",
                    label: "Sell this claim",
                    description: "Sell what they owe you to someone else.",
                    icon: ArrowLeftRight,
                    onClick: () => {
                        setSellTradeMode("sell");
                        setSellTarget({
                            debtor: account,
                            assetId,
                            maxRaw: s.total.toString(),
                            symbol,
                            precision: precisionOf(assetId),
                        });
                        setSellOpen(true);
                    },
                });
            }
            claims.push({
                key: "buy-posted",
                label: "Buy a posted claim",
                description: "Take up a claim on them someone has put up for sale.",
                icon: ShoppingCart,
                onClick: () => {
                    setSellTradeMode("buy");
                    setSellTarget({
                        debtor: account,
                        assetId,
                        maxRaw: "0",
                        symbol,
                        precision: precisionOf(assetId),
                    });
                    setSellOpen(true);
                },
            });
            if (s.total > 0n) {
                debt.push({
                    key: "write-off",
                    label: "Write off",
                    description: "Forgive some or all of what they owe you.",
                    icon: CircleMinus,
                    onClick: () => {
                        setForgiveTarget({
                            debtor: account,
                            assetId,
                            maxRaw: s.total.toString(),
                            symbol,
                            precision: precisionOf(assetId),
                        });
                        setForgiveOpen(true);
                    },
                });
            }
        }

        // You owe them. This is the debtor's own way out when something went
        // wrong, so it sits apart and in red.
        if (l && l.total > 0n && canDeal) {
            danger.push({
                key: "disown",
                label: "Disown debt",
                description: `Reduce what you owe ${display}. They do not sign. Only for when something went wrong. Cannot be undone.`,
                icon: TriangleAlert,
                destructive: true,
                onClick: () => {
                    setDisownTarget({
                        creditor: account,
                        display,
                        assetId,
                        maxRaw: l.total.toString(),
                        symbol,
                        precision: precisionOf(assetId),
                    });
                    setDisownOpen(true);
                },
            });
        }

        return {
            primary,
            menu: [
                { title: "Credit", items: credit },
                { title: "Trade claims", items: claims },
                { title: "Debt", items: debt },
                { title: "Danger zone", items: danger },
            ],
        };
    };

    const requestMenu: CardMenuGroup[] = [
        {
            title: "Ask them for",
            items: [
                {
                    key: "request-payment",
                    label: "A payment",
                    description: "Send them an invoice so you can be paid.",
                    icon: Send,
                    onClick: () => {
                        setRequestPrefill({
                            kind: REQUEST_INVOICE,
                            counterparty: account,
                        });
                        setRequestOpen(true);
                    },
                },
                {
                    key: "request-deposit",
                    label: "A deposit",
                    description:
                        "Ask them to record something you already gave them.",
                    icon: HandCoins,
                    onClick: () => {
                        setRequestPrefill({
                            kind: REQUEST_PLEASE_BOOK,
                            counterparty: account,
                        });
                        setRequestOpen(true);
                    },
                },
            ],
        },
    ];

    const openNewLine = () => {
        setEditingLine(null);
        setReturnFrom(null);
        setCreditLineOpen(true);
    };

    const moreMenu: CardMenuGroup[] = [
        {
            title: "Record or offer",
            items: [
                {
                    key: "deposit",
                    label: "Record a deposit",
                    description:
                        "Record something you received. You owe the person who gave it.",
                    icon: HandCoins,
                    onClick: () => setDepositOpen(true),
                },
                {
                    key: "credit-line",
                    label: "Offer a credit line",
                    description: "Let them owe you, up to a limit you choose.",
                    icon: Landmark,
                    onClick: openNewLine,
                },
                ...(canDeal
                    ? [
                          {
                              key: "repeating",
                              label: "Repeating payment",
                              description: "Pay them on a schedule.",
                              icon: Repeat,
                              onClick: () => setPayAuthOpen(true),
                          },
                      ]
                    : []),
            ],
        },
    ];

    if (!account) {
        return (
            <p className="text-muted-foreground text-sm">Missing account.</p>
        );
    }

    return (
        <div className="space-y-8">
            <div className="space-y-4">

                <div className="flex flex-col gap-3 sm:flex-row sm:items-start sm:justify-between">
                    <div className="flex items-center gap-3">
                        <Avatar account={account} className="size-12" />
                        <div className="min-w-0">
                            <h1 className="truncate text-2xl font-semibold tracking-tight">
                                {display}
                            </h1>
                            {display !== account ? (
                                <p className="text-muted-foreground truncate font-mono text-sm">
                                    {account}
                                </p>
                            ) : null}
                        </div>
                    </div>
                    <div className="flex flex-wrap items-center gap-2">
                        <Button
                            type="button"
                            className="gap-1.5"
                            onClick={() => setTransferOpen(true)}
                        >
                            <GitBranch className="size-4" />
                            Transfer
                        </Button>
                        {canDeal ? (
                            <ActionMenu
                                groups={requestMenu}
                                label="Request"
                                icon={Send}
                                className="h-9 sm:h-9"
                            />
                        ) : null}
                        <ActionMenu
                            groups={moreMenu}
                            label="More"
                            className="h-9 sm:h-9"
                        />
                    </div>
                </div>
            </div>

            {isLoading ? (
                <p className="text-muted-foreground text-sm">Loading…</p>
            ) : isError ? (
                <p className="text-destructive text-sm">
                    Could not load accounts.
                </p>
            ) : !hasAnything ? (
                <div className="flex flex-col items-start gap-3 rounded-xl border border-dashed p-4">
                    <p className="text-muted-foreground text-sm">
                        No lines or balances with {display} yet.
                    </p>
                    <div className="flex flex-wrap gap-2">
                        <Button
                            type="button"
                            size="sm"
                            variant="outline"
                            className="gap-1.5"
                            onClick={openNewLine}
                        >
                            <Landmark className="size-4" />
                            Offer a credit line
                        </Button>
                        <Button
                            type="button"
                            size="sm"
                            variant="outline"
                            className="gap-1.5"
                            onClick={() => setDepositOpen(true)}
                        >
                            <HandCoins className="size-4" />
                            Record a deposit
                        </Button>
                    </div>
                </div>
            ) : (
                <div className="space-y-4">
                    <AccountSummary
                        rows={rows}
                        display={display}
                        symbolOf={symbolOf}
                        precisionOf={precisionOf}
                    />
                    <div className="space-y-3">
                        {rows.map((row) => {
                            const { primary, menu } = actionsFor(row);
                            return (
                                <CurrencyCard
                                    key={row.key}
                                    row={row}
                                    symbol={symbolOf(row.assetId)}
                                    precision={precisionOf(row.assetId)}
                                    primary={primary}
                                    menu={menu}
                                />
                            );
                        })}
                    </div>
                </div>
            )}

            <AccountTrades account={account} display={display} mine={mine} />

            <Separator />

            <section className="space-y-4">
                <div className="flex items-center gap-3">
                    <div className="bg-muted text-muted-foreground flex size-9 shrink-0 items-center justify-center rounded-xl sm:size-10">
                        <History className="size-4 sm:size-5" />
                    </div>
                    <div className="min-w-0">
                        <h2 className="text-base font-semibold tracking-tight sm:text-lg">
                            History
                        </h2>
                        <p className="text-muted-foreground hidden text-sm sm:block">
                            Activity with {display}, newest first.
                        </p>
                    </div>
                </div>
                <ActivityFeed counterparty={account} />
            </section>

            <TransferDialog
                open={transferOpen}
                onOpenChange={setTransferOpen}
                prefill={{ payee: account }}
            />
            <NewDepositLoanDialog
                open={depositOpen}
                onOpenChange={setDepositOpen}
                assets={assets}
                precisionOf={precisionOf}
                initialAccount={account}
            />
            <PayAuthDialog
                open={payAuthOpen}
                onOpenChange={setPayAuthOpen}
                payee={account}
                assets={assets}
                precisionOf={precisionOf}
            />
            <CreditLineDialog
                open={creditLineOpen}
                onOpenChange={(open) => {
                    setCreditLineOpen(open);
                    if (!open) {
                        setEditingLine(null);
                        setReturnFrom(null);
                    }
                }}
                assets={assets}
                precisionOf={precisionOf}
                editing={editingLine}
                prefillDebtor={account}
                assetId={returnFrom?.assetId}
                prefillLimit={
                    returnFrom
                        ? formatRawAmount(
                              returnFrom.limit,
                              precisionOf(returnFrom.assetId),
                          ).replace(/,/g, "")
                        : undefined
                }
                prefillDeplete={returnFrom?.depleteOnDebit}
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
            <BuyClaimOfferDialog
                open={buyClaimOpen}
                onOpenChange={(open) => {
                    setBuyClaimOpen(open);
                    if (!open) setBuyClaimPrefill(null);
                }}
                assets={assets}
                prefill={buyClaimPrefill}
            />
            <RequestDialog
                open={requestOpen}
                onOpenChange={(open) => {
                    setRequestOpen(open);
                    if (!open) setRequestPrefill(null);
                }}
                assets={assets}
                precisionOf={precisionOf}
                prefill={requestPrefill}
            />
            <SellClaimDialog
                open={sellOpen}
                onOpenChange={(open) => {
                    setSellOpen(open);
                    if (!open) setSellTarget(null);
                }}
                target={sellTarget}
                mode={sellTradeMode}
            />
            <ForgiveDialog
                open={forgiveOpen}
                onOpenChange={(open) => {
                    setForgiveOpen(open);
                    if (!open) setForgiveTarget(null);
                }}
                target={forgiveTarget}
            />
            <DisownDialog
                open={disownOpen}
                onOpenChange={(open) => {
                    setDisownOpen(open);
                    if (!open) setDisownTarget(null);
                }}
                target={disownTarget}
            />
            <BookAuthDialog
                open={bookAuthOpen}
                onOpenChange={(open) => {
                    setBookAuthOpen(open);
                    if (!open) {
                        setEditingBookAuth(null);
                        setBookAuthPrefill(null);
                    }
                }}
                assets={assets}
                precisionOf={precisionOf}
                prefill={bookAuthPrefill ?? undefined}
                existing={editingBookAuth}
            />
            <BookExpenseDialog
                open={!!bookExpenseAuth}
                onOpenChange={(open) => {
                    if (!open) setBookExpenseAuth(null);
                }}
                auth={bookExpenseAuth}
                symbol={
                    bookExpenseAuth ? symbolOf(bookExpenseAuth.assetId) : ""
                }
                precision={
                    bookExpenseAuth
                        ? precisionOf(bookExpenseAuth.assetId)
                        : 0
                }
            />
            <OfferRepayDialog
                open={!!offer}
                onOpenChange={(open) => {
                    if (!open) setOffer(null);
                }}
                counterparty={display}
                fromAsset={offer?.fromAsset ?? 0}
                fromSymbol={offer?.fromSymbol ?? ""}
                fromPrecision={offer?.fromPrecision ?? 0}
                owedRaw={offer?.owedRaw ?? "0"}
                assets={assets}
                precisionOf={precisionOf}
                policies={myPolicies}
                editPolicy={offer?.edit}
                posterIsCreditor={offer?.posterIsCreditor ?? false}
            />
            <TakeConvertDialog
                open={!!take}
                onOpenChange={(open) => {
                    if (!open) setTake(null);
                }}
                counterparty={account}
                counterpartyLabel={display}
                fromAsset={take?.fromAsset ?? 0}
                fromSymbol={take?.fromSymbol ?? ""}
                fromPrecision={take?.fromPrecision ?? 0}
                claimRaw={take?.claimRaw ?? "0"}
                policies={take?.policies ?? []}
                assets={assets}
                precisionOf={precisionOf}
                posterIsCreditor={take?.posterIsCreditor ?? false}
            />
        </div>
    );
}
