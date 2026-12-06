import type { AddressRow, TokenInfo } from "@/lib/schemas";

import { useQueryClient } from "@tanstack/react-query";
import dayjs from "dayjs";
import { useEffect, useMemo, useRef, useState } from "react";
import { Link, useParams } from "react-router-dom";

import { AcceptToken } from "@/components/accept-token";
import { AmountDialog } from "@/components/amount-dialog";
import { MemoDialog } from "@/components/memo-dialog";
import { Back, Panel, PanelHeading } from "@/components/screen";

import { useAcceptance } from "@/hooks/use-acceptance";
import { useAddressHistory, useAddresses } from "@/hooks/use-addresses";
import { useCommand } from "@/hooks/use-command";
import { useIssuedTokens, useToken } from "@/hooks/use-tokens";
import { useWallet } from "@/hooks/use-wallet";
import { describeActivity } from "@/lib/activity";
import {
    FIRST_TRUSTEE_KIND,
    type Group,
    actionsOf,
    addressOf,
    groupAddresses,
    isWaiting,
    labelOf,
    marksOf,
    myOrder,
    rowKey,
    tagOfName,
} from "@/lib/addresses";
import { type TermsArg, commands, ownAddress } from "@/lib/commands";
import { formatAmount } from "@/lib/decimal";
import QueryKey from "@/lib/query-keys";
import {
    ACCOUNT_PATTERN,
    BILLING_SERVICE,
    FUEL_KIND,
    acceptedIn,
    balanceOf,
    isFuel,
    tokenName,
    tokenOf,
    zeroOf,
} from "@/lib/wallet";

import { cn } from "@shared/lib/utils";
import { Button } from "@shared/shadcn/ui/button";
import { Checkbox } from "@shared/shadcn/ui/checkbox";
import { Input } from "@shared/shadcn/ui/input";
import { Label } from "@shared/shadcn/ui/label";
import { Skeleton } from "@shared/shadcn/ui/skeleton";

// ONE TOKEN'S ADDRESSES: everything of this token that the account is a
// party of, by what it is to the account. Its own balance; its fuel; what
// others hold for it, under who holds it; what it holds for others, under
// whom it is for. A payment that waits is listed in its group, with the
// button that claims it or takes it back.
//
// A row says what its terms let whom do in plain words, and offers what
// this account can do with it. The rows are read from the chain a page at
// a time; a total is of the rows that were loaded, and says "and more"
// where a list goes on.

const SAVING = {
    loading: "Saving",
    success: "Saved",
    error: "Could not save",
};

/** What is open over the page: one thing at a time, about one row. */
type Asking =
    | { what: "claim" | "send-back" | "recall" | "withdraw-whole"; row: AddressRow }
    | { what: "withdraw" | "deposit" | "take"; row: AddressRow }
    | { what: "add-fuel" };

const Marks = ({ row, me }: { row: AddressRow; me: string }) => (
    <div className="mt-1 flex flex-wrap gap-1.5" data-testid="marks">
        {marksOf(row, me).map((mark) => (
            <span
                key={mark.text}
                data-testid="mark"
                data-tone={mark.tone}
                className={cn(
                    "rounded-full px-2 py-0.5 text-[11px] font-medium",
                    mark.tone === "frozen"
                        ? "bg-destructive/10 text-destructive"
                        : mark.tone === "order"
                          ? "border-primary/40 border"
                          : "bg-muted text-muted-foreground",
                )}
            >
                {mark.text}
            </span>
        ))}
    </div>
);

/**
 * The history of one address. A payment that waited has two entries, each
 * with what was said by whoever made it: they are shown side by side.
 */
const AddressHistory = ({
    user,
    tokenId,
    row,
}: {
    user: string;
    tokenId: number;
    row: AddressRow;
}) => {
    const history = useAddressHistory(user, tokenId, addressOf(row), true);
    if (history.isPending) return <Skeleton className="mt-2 h-10 w-full" />;
    if (history.isError) {
        return (
            <p className="text-muted-foreground mt-2 text-xs">
                Its history could not be read.
            </p>
        );
    }
    if (history.data.items.length === 0) {
        return (
            <p className="text-muted-foreground mt-2 text-xs">
                Nothing has moved in or out of it yet.
            </p>
        );
    }
    const who = (account: string) => (account === user ? "You" : account);
    return (
        <ul className="mt-2 space-y-2" data-testid="address-history">
            {history.data.items.map((item) => (
                <li
                    key={item.cursor}
                    className="border-t pt-2 text-xs"
                    data-testid="address-history-entry"
                >
                    <div className="flex justify-between gap-3">
                        <span className="font-medium">
                            {describeActivity(item, user).title}
                        </span>
                        <span className="tabular-nums">
                            {formatAmount(item.amount)}
                        </span>
                    </div>
                    <div className="text-muted-foreground">
                        {item.by && `By ${item.by === user ? "you" : item.by}`}
                        {item.by && item.time && " · "}
                        {item.time && dayjs(item.time).isValid()
                            ? dayjs(item.time).format("D MMM LT")
                            : ""}
                    </div>
                    {item.sentMemo !== "" ? (
                        // The entry that ended a payment that waited: what
                        // its sender said, beside what was said on ending it.
                        <div
                            className="mt-1 grid grid-cols-2 gap-2"
                            data-testid="both-memos"
                        >
                            <div
                                className="bg-muted rounded-xl px-2.5 py-1.5"
                                data-testid="sent-memo"
                            >
                                <div className="text-muted-foreground">
                                    {who(item.fromHolder)} said, sending it
                                </div>
                                “{item.sentMemo}”
                            </div>
                            <div
                                className="bg-muted rounded-xl px-2.5 py-1.5"
                                data-testid="ending-memo"
                            >
                                <div className="text-muted-foreground">
                                    {who(item.by)} said
                                </div>
                                {item.memo ? `“${item.memo}”` : "(nothing)"}
                            </div>
                        </div>
                    ) : (
                        item.memo !== "" && (
                            <div className="mt-1" data-testid="memo">
                                “{item.memo}”
                            </div>
                        )
                    )}
                </li>
            ))}
        </ul>
    );
};

/** One row of a group: what it is, its terms as marks, what can be done. */
const Row = ({
    row,
    me,
    tokenId,
    issuer,
    first,
    refused,
    busy,
    ask,
    onOrder,
    onFreeze,
}: {
    row: AddressRow;
    me: string;
    tokenId: number;
    /** The account is the token's issuer, and what it gave up. */
    issuer: { unrecallable: boolean; unfreezable: boolean } | undefined;
    /** The account has not accepted the token: a claim accepts it too. */
    first: boolean;
    /** And its issuer has rejected the account: nothing can be claimed. */
    refused: boolean;
    busy: boolean;
    ask: (asking: Asking) => void;
    onOrder: (row: AddressRow, on: boolean) => void;
    onFreeze: (row: AddressRow, frozen: boolean) => void;
}) => {
    const [history, setHistory] = useState(false);
    const can = actionsOf(row, me);
    const placed = myOrder(row, me);
    const small = "h-7 rounded-xl px-2.5 text-xs";
    return (
        <div
            className="px-3.5 py-2.5"
            data-testid="address-row"
            data-kind={row.kind}
            data-tag={row.tag}
            data-trustee={row.trustee}
            data-beneficiary={row.beneficiary}
        >
            <div className="flex items-baseline justify-between gap-3 text-sm">
                <span className="font-semibold">{labelOf(row)}</span>
                <span
                    className="font-semibold tabular-nums"
                    data-testid="address-amount"
                >
                    {formatAmount(row.amount)}
                </span>
            </div>
            {isWaiting(row) && row.memo !== "" && (
                <div
                    className="text-muted-foreground text-xs"
                    data-testid="waiting-memo"
                >
                    “{row.memo}”
                </div>
            )}
            <Marks row={row} me={me} />
            <div className="mt-2 flex flex-wrap gap-1.5">
                {can.claim && (
                    <>
                        {!refused && (
                            <Button
                                size="sm"
                                className={cn(
                                    small,
                                    "bg-indigo-500 text-white hover:bg-indigo-500/90",
                                )}
                                disabled={busy}
                                onClick={() => ask({ what: "claim", row })}
                            >
                                {first ? "Accept token and claim" : "Claim"}
                            </Button>
                        )}
                        <Button
                            size="sm"
                            variant="secondary"
                            className={small}
                            disabled={busy}
                            onClick={() => ask({ what: "send-back", row })}
                        >
                            Send back
                        </Button>
                    </>
                )}
                {can.recall && (
                    <Button
                        size="sm"
                        variant="secondary"
                        className={small}
                        disabled={busy}
                        onClick={() => ask({ what: "recall", row })}
                    >
                        Recall
                    </Button>
                )}
                {can.withdraw && (
                    <Button
                        size="sm"
                        variant="secondary"
                        className={small}
                        disabled={busy}
                        onClick={() =>
                            ask({
                                what: can.whole ? "withdraw-whole" : "withdraw",
                                row,
                            })
                        }
                    >
                        {can.whole ? "Withdraw all" : "Withdraw"}
                    </Button>
                )}
                {can.deposit && (
                    <Button
                        size="sm"
                        variant="secondary"
                        className={small}
                        disabled={busy}
                        onClick={() => ask({ what: "deposit", row })}
                    >
                        Deposit
                    </Button>
                )}
                {can.order && (
                    <Button
                        size="sm"
                        variant="ghost"
                        className={small}
                        disabled={busy}
                        onClick={() => onOrder(row, !placed)}
                    >
                        {placed
                            ? "Withdraw my standing order"
                            : "Place a standing order"}
                    </Button>
                )}
                {issuer && (!issuer.unfreezable || row.frozen) && (
                    <Button
                        size="sm"
                        variant="ghost"
                        className={small}
                        disabled={busy}
                        onClick={() => onFreeze(row, !row.frozen)}
                    >
                        {row.frozen ? "Unfreeze" : "Freeze"}
                    </Button>
                )}
                {issuer && !issuer.unrecallable && /[1-9]/.test(row.amount) && (
                    <Button
                        size="sm"
                        variant="ghost"
                        className={small}
                        disabled={busy}
                        onClick={() => ask({ what: "take", row })}
                    >
                        Take as issuer
                    </Button>
                )}
                <Button
                    size="sm"
                    variant="ghost"
                    className={small}
                    aria-expanded={history}
                    onClick={() => setHistory((was) => !was)}
                >
                    {history ? "Hide history" : "History"}
                </Button>
            </div>
            {history && <AddressHistory user={me} tokenId={tokenId} row={row} />}
        </div>
    );
};

/** The rows under one account, with what the loaded ones add up to. */
const GroupCard = ({
    group,
    heading,
    more,
    side,
    children,
}: {
    group: Group;
    heading: string;
    /** The list this group is of goes on past what was loaded. */
    more: boolean;
    side: "trustee" | "beneficiary";
    children: React.ReactNode;
}) => (
    <section
        className="bg-muted/40 mx-3.5 mb-2.5 rounded-2xl"
        data-testid="address-group"
        data-side={side}
        data-account={group.account}
    >
        <div className="flex items-baseline justify-between gap-3 px-3.5 pt-3 text-sm">
            <span>{heading}</span>
            <span className="tabular-nums" data-testid="group-total">
                <b>{formatAmount(group.total)}</b>
                {more && (
                    <span className="text-muted-foreground"> and more</span>
                )}
            </span>
        </div>
        <div className="divide-y">{children}</div>
    </section>
);

const NO_TERMS: TermsArg = {
    trusteeWithdraws: true,
    beneficiaryWithdraws: false,
    strangersDeposit: false,
    keptAtZero: false,
    allOrNothing: false,
};

/**
 * A trustee opens an escrow in its own name before anybody funds it: for
 * whom, of which kind, on which terms. Only its trustee creates an escrow;
 * the terms are fixed from then on.
 */
const SetUpEscrow = ({
    tokenId,
    me,
    onDone,
}: {
    tokenId: number;
    me: string;
    onDone: () => void;
}) => {
    const [open, setOpen] = useState(false);
    const [beneficiary, setBeneficiary] = useState("");
    const [kind, setKind] = useState(String(FIRST_TRUSTEE_KIND));
    const [name, setName] = useState("");
    const [terms, setTerms] = useState<TermsArg>(NO_TERMS);
    const [order, setOrder] = useState(true);

    const setUp = useCommand(commands.setUpEscrow, {
        toast: {
            loading: "Setting the escrow up",
            success: "The escrow is set up",
            error: "Could not set it up",
        },
        onSuccess: () => {
            setOpen(false);
            onDone();
        },
    });

    const who = beneficiary.trim();
    const kindNumber = /^\d{1,3}$/.test(kind.trim()) ? Number(kind) : NaN;
    const tag = tagOfName(name);
    const problem = !ACCOUNT_PATTERN.test(who)
        ? who === ""
            ? null
            : "That is not an account's name."
        : !(kindNumber >= FIRST_TRUSTEE_KIND && kindNumber <= 255)
          ? `A kind of your own is a number from ${FIRST_TRUSTEE_KIND} to 255.`
          : tag === undefined
            ? "A tag is a name of at most 16 bytes, or 32 hex digits."
            : !terms.trusteeWithdraws && !terms.beneficiaryWithdraws
              ? "Somebody has to be able to take the funds out: you, the beneficiary, or both."
              : !order && !terms.keptAtZero
                ? "An empty escrow stays only if it is kept when empty or has your standing order: choose one."
                : null;
    const ready = who !== "" && problem === null;

    const term = (key: keyof TermsArg, label: string) => (
        <div className="flex items-center gap-2">
            <Checkbox
                id={`set-up-${key}`}
                checked={terms[key]}
                onCheckedChange={(on) =>
                    setTerms((was) => ({ ...was, [key]: on === true }))
                }
            />
            <Label htmlFor={`set-up-${key}`} className="font-normal">
                {label}
            </Label>
        </div>
    );

    if (!open) {
        return (
            <div className="mx-3.5 mb-3">
                <Button
                    variant="outline"
                    size="sm"
                    className="rounded-xl"
                    onClick={() => setOpen(true)}
                >
                    Set up an escrow
                </Button>
            </div>
        );
    }
    return (
        <form
            className="bg-muted/40 mx-3.5 mb-3 space-y-3 rounded-2xl px-3.5 py-3"
            data-testid="set-up-escrow"
            onSubmit={(e) => {
                e.preventDefault();
                if (!ready || setUp.isPending || tag === undefined) return;
                setUp.mutate([tokenId, who, kindNumber, tag, terms, order]);
            }}
        >
            <div>
                <div className="text-sm font-semibold">Set up an escrow</div>
                <p className="text-muted-foreground text-xs">
                    You will hold it, as {me}, for the account you name. It
                    starts empty; its terms cannot be changed afterwards.
                </p>
            </div>
            <div className="grid gap-3 sm:grid-cols-3">
                <div className="space-y-1.5">
                    <Label htmlFor="set-up-beneficiary">For (account)</Label>
                    <Input
                        id="set-up-beneficiary"
                        value={beneficiary}
                        onChange={(e) => setBeneficiary(e.target.value)}
                        autoComplete="off"
                        autoCapitalize="none"
                        spellCheck={false}
                    />
                </div>
                <div className="space-y-1.5">
                    <Label htmlFor="set-up-kind">Kind (a number)</Label>
                    <Input
                        id="set-up-kind"
                        value={kind}
                        onChange={(e) => setKind(e.target.value)}
                        inputMode="numeric"
                        autoComplete="off"
                    />
                </div>
                <div className="space-y-1.5">
                    <Label htmlFor="set-up-tag">Tag (optional name)</Label>
                    <Input
                        id="set-up-tag"
                        value={name}
                        onChange={(e) => setName(e.target.value)}
                        autoComplete="off"
                    />
                </div>
            </div>
            <div className="space-y-2">
                {term("trusteeWithdraws", "I may withdraw")}
                {term("beneficiaryWithdraws", "The beneficiary may withdraw")}
                {term("strangersDeposit", "Anyone may deposit")}
                {term("keptAtZero", "Kept when empty")}
                {term("allOrNothing", "All or nothing: it leaves only whole")}
                <div className="flex items-center gap-2">
                    <Checkbox
                        id="set-up-order"
                        checked={order}
                        onCheckedChange={(on) => setOrder(on === true)}
                    />
                    <Label htmlFor="set-up-order" className="font-normal">
                        Place my standing order: every transfer out of it can
                        be proven to another chain
                    </Label>
                </div>
            </div>
            {problem && (
                <p className="text-destructive text-sm" data-testid="set-up-problem">
                    {problem}
                </p>
            )}
            <div className="flex gap-2">
                <Button
                    type="submit"
                    size="sm"
                    className="rounded-xl"
                    disabled={!ready || setUp.isPending}
                >
                    Set it up
                </Button>
                <Button
                    type="button"
                    size="sm"
                    variant="ghost"
                    className="rounded-xl"
                    onClick={() => setOpen(false)}
                >
                    Cancel
                </Button>
            </div>
        </form>
    );
};

const AddressesScreen = ({ tokenId }: { tokenId: number }) => {
    const { user, wallet } = useWallet();
    const client = useQueryClient();
    const held = tokenOf(wallet, tokenId);
    const lookup = useToken(tokenId, held === undefined);
    const token: TokenInfo | undefined = held ?? lookup.data ?? undefined;
    const precision = token?.precision ?? 0;
    const name = tokenName(tokenId);

    const addresses = useAddresses(user, tokenId);
    // The issuer of a token is the account that created it: the token
    // itself says who that is.
    const owned = useIssuedTokens(user);
    const issued =
        token?.issuer === user
            ? token
            : owned.data?.tokens.find((t) => t.id === tokenId);
    const issuer = issued && {
        unrecallable: issued.unrecallable,
        unfreezable: issued.unfreezable,
    };

    // Whether the account has accepted the token (it has a balance of it):
    // until then nothing held for it can be claimed into its balance.
    const live = acceptedIn(wallet, tokenId);
    const standing = useAcceptance(user, tokenId, !live);
    const accepted = live || standing.data?.accepted === true;
    const refused = !accepted && (standing.data?.refused ?? false);

    const [asking, setAsking] = useState<Asking | null>(null);

    // The rows are read at a block. They are read again when the live
    // wallet shows that something of the account's changed (an amount, a
    // payment that waits, a freeze), and after each command given here.
    const stamp = useMemo(
        () =>
            JSON.stringify([
                wallet.since,
                wallet.moves,
                wallet.balances.map((b) => [b.tokenId, b.amount, b.state, b.frozen]),
                wallet.pending.map((p) => [p.tag, p.frozen]),
                wallet.heldForMe.map((h) => [h.custodian, h.kind, h.tag, h.amount, h.frozen]),
            ]),
        [wallet],
    );
    const refetch = addresses.refetch;
    const first = useRef(true);
    useEffect(() => {
        if (first.current) {
            first.current = false;
            return;
        }
        void refetch();
    }, [stamp, refetch]);
    const again = () => {
        setAsking(null);
        void refetch();
        void client.invalidateQueries({
            queryKey: QueryKey.addressHistoryOf(user, tokenId),
        });
        void client.invalidateQueries({
            queryKey: QueryKey.acceptance(user, tokenId),
        });
        // Whatever was done cost fuel, and adding fuel changed it.
        void client.invalidateQueries({ queryKey: QueryKey.fuel(user) });
    };

    const said = (loading: string, success: string, error: string) => ({
        toast: { loading, success, error },
        onSuccess: again,
    });
    const accept = useCommand(commands.accept, said("Claiming", "It is in your balance", "Could not claim"));
    const decline = useCommand(commands.decline, said("Sending it back", "Sent back", "Could not send it back"));
    const cancel = useCommand(commands.cancel, said("Recalling", "Recalled; it is back in your balance", "Could not recall"));
    const transfer = useCommand(commands.transfer, said("Moving", "Moved", "Could not move"));
    const deposit = useCommand(commands.deposit, said("Adding fuel", "Fuel added", "Could not add fuel"));
    const setOrder = useCommand(commands.setOrder, {
        toast: SAVING,
        onSuccess: again,
    });
    const freeze = useCommand(commands.freeze, {
        toast: SAVING,
        onSuccess: again,
    });
    const take = useCommand(commands.take, said("Taking", "Taken into your balance", "Could not take"));
    const busy =
        accept.isPending ||
        decline.isPending ||
        cancel.isPending ||
        transfer.isPending ||
        deposit.isPending ||
        setOrder.isPending ||
        freeze.isPending ||
        take.isPending;

    const rows = addresses.data?.pages.flatMap((page) => page.rows) ?? [];
    const last = addresses.data?.pages[addresses.data.pages.length - 1];
    const moreMine = !!last?.nextMine;
    const moreHeld = !!last?.nextHeld;
    const groups = groupAddresses(rows, user, precision);
    const balance = balanceOf(wallet, tokenId) ?? zeroOf(token);
    // Fuel is the account's credit with the billing service and what
    // waits in the escrow it holds (gofractally/psibase#2408). The wallet
    // has both (the escrow kept current by the live wallet, the credit as
    // the billing service said it); the page's own read of the escrow's
    // row is what is shown until the wallet has it.
    const liveFuel = wallet.heldForMe.find(
        (h) => h.tokenId === tokenId && isFuel(h),
    );
    const fuel = liveFuel?.amount ?? groups.fuel?.amount;

    const row = asking && "row" in asking ? asking.row : undefined;
    const own = ownAddress(user);

    return (
        <div className="flex flex-1 flex-col" data-testid="addresses">
            <Back to={`/token/${tokenId}`} label={name} />
            <div className="px-5 pb-3 pt-2 lg:px-7 lg:pt-6">
                <h1 className="text-2xl font-bold tracking-tight">
                    Addresses of {name}
                </h1>
                <p className="text-muted-foreground mt-1 text-sm">
                    Everything of this token you are a party of: what is
                    yours to spend, what others hold for you, and what you
                    hold for others.{" "}
                    <Link
                        to={`/token/${tokenId}`}
                        className="underline underline-offset-2"
                    >
                        Back to {name}
                    </Link>
                </p>
            </div>

            {/* The step before anything here can be claimed. */}
            {!accepted && token && (
                <AcceptToken
                    user={user}
                    token={token}
                    waiting={rows.some(
                        (r) => isWaiting(r) && r.beneficiary === user,
                    )}
                />
            )}

            <div
                className="bg-muted/40 mx-3.5 mb-2.5 rounded-2xl px-3.5 py-3"
                data-testid="own-balance"
            >
                <div className="flex items-baseline justify-between gap-3">
                    <span className="text-sm">Your balance, to spend</span>
                    <span
                        className="text-xl font-bold tabular-nums"
                        data-testid="own-balance-amount"
                    >
                        {formatAmount(balance)}
                    </span>
                </div>
                {groups.own && <Marks row={groups.own} me={user} />}
                {issuer && groups.own && (!issuer.unfreezable || groups.own.frozen) && (
                    <Button
                        size="sm"
                        variant="ghost"
                        className="mt-1 h-7 rounded-xl px-2.5 text-xs"
                        disabled={busy}
                        onClick={() =>
                            freeze.mutate([tokenId, own, !groups.own!.frozen])
                        }
                    >
                        {groups.own.frozen ? "Unfreeze" : "Freeze"}
                    </Button>
                )}
            </div>

            {fuel !== undefined && (
                <div
                    className="mx-3.5 mb-2.5 rounded-2xl border border-dashed px-3.5 py-3"
                    data-testid="fuel-line"
                >
                    <div className="flex items-baseline justify-between gap-3">
                        <span className="text-sm">
                            Fuel, held by {BILLING_SERVICE}
                        </span>
                        <span
                            className="font-semibold tabular-nums"
                            data-testid="fuel-amount"
                        >
                            {formatAmount(fuel)}
                        </span>
                    </div>
                    {liveFuel?.credit !== undefined &&
                        liveFuel.waiting !== undefined && (
                            <dl
                                className="text-muted-foreground mt-1 grid grid-cols-[1fr_auto] gap-x-3 text-xs"
                                data-testid="fuel-split"
                            >
                                <dt>
                                    Credit with {BILLING_SERVICE}, which
                                    your transactions are charged to
                                </dt>
                                <dd
                                    className="text-right tabular-nums"
                                    data-testid="fuel-credit"
                                >
                                    {formatAmount(liveFuel.credit)}
                                </dd>
                                <dt>
                                    Waiting in its escrow, to be taken into
                                    the credit
                                </dt>
                                <dd
                                    className="text-right tabular-nums"
                                    data-testid="fuel-waiting"
                                >
                                    {formatAmount(liveFuel.waiting)}
                                </dd>
                            </dl>
                        )}
                    <p className="text-muted-foreground mt-1 text-xs">
                        It pays for this account's transactions and is not
                        part of the balance you spend. Fuel you add waits in
                        the escrow until {BILLING_SERVICE} takes it, all at
                        once, into the credit. Only {BILLING_SERVICE} takes
                        from it.
                    </p>
                    {groups.fuel && <Marks row={groups.fuel} me={user} />}
                    <Button
                        size="sm"
                        variant="secondary"
                        className="mt-2 h-7 rounded-xl px-2.5 text-xs"
                        disabled={busy || groups.fuel?.frozen}
                        onClick={() => setAsking({ what: "add-fuel" })}
                    >
                        Add fuel
                    </Button>
                </div>
            )}

            <Panel>
                {addresses.isPending ? (
                    <div className="space-y-3 px-3.5 pt-3">
                        <Skeleton className="h-16 w-full" />
                        <Skeleton className="h-16 w-full" />
                    </div>
                ) : addresses.isError ? (
                    <div className="py-6 text-center">
                        <p className="text-sm">
                            The addresses could not be loaded.
                        </p>
                        <Button
                            variant="outline"
                            className="mt-3"
                            onClick={() => addresses.refetch()}
                        >
                            Try again
                        </Button>
                    </div>
                ) : (
                    <>
                        <PanelHeading>Held for you</PanelHeading>
                        {groups.heldForMe.length === 0 && (
                            <p
                                className="text-muted-foreground mx-3.5 mb-3 text-sm"
                                data-testid="none-held-for-me"
                            >
                                Nobody holds any {name} for you
                                {moreMine ? " among what was loaded" : ""}.
                            </p>
                        )}
                        {groups.heldForMe.map((group) => (
                            <GroupCard
                                key={group.account}
                                group={group}
                                side="trustee"
                                more={moreMine}
                                heading={
                                    group.account === user
                                        ? "You hold for yourself"
                                        : `${group.account} holds for you`
                                }
                            >
                                {group.rows.map((r) => (
                                    <Row
                                        key={rowKey(r)}
                                        row={r}
                                        me={user}
                                        tokenId={tokenId}
                                        issuer={issuer}
                                        first={!accepted}
                                        refused={refused}
                                        busy={busy}
                                        ask={setAsking}
                                        onOrder={(at, on) =>
                                            setOrder.mutate([tokenId, addressOf(at), on])
                                        }
                                        onFreeze={(at, frozen) =>
                                            freeze.mutate([tokenId, addressOf(at), frozen])
                                        }
                                    />
                                ))}
                            </GroupCard>
                        ))}

                        <PanelHeading>You hold for others</PanelHeading>
                        {groups.heldForOthers.length === 0 && (
                            <p
                                className="text-muted-foreground mx-3.5 mb-3 text-sm"
                                data-testid="none-held-for-others"
                            >
                                You hold no {name} for anybody
                                {moreHeld ? " among what was loaded" : ""}.
                            </p>
                        )}
                        {groups.heldForOthers.map((group) => (
                            <GroupCard
                                key={group.account}
                                group={group}
                                side="beneficiary"
                                more={moreHeld}
                                heading={`You hold for ${group.account}`}
                            >
                                {group.rows.map((r) => (
                                    <Row
                                        key={rowKey(r)}
                                        row={r}
                                        me={user}
                                        tokenId={tokenId}
                                        issuer={issuer}
                                        first={!accepted}
                                        refused={refused}
                                        busy={busy}
                                        ask={setAsking}
                                        onOrder={(at, on) =>
                                            setOrder.mutate([tokenId, addressOf(at), on])
                                        }
                                        onFreeze={(at, frozen) =>
                                            freeze.mutate([tokenId, addressOf(at), frozen])
                                        }
                                    />
                                ))}
                            </GroupCard>
                        ))}

                        {addresses.hasNextPage && (
                            <div className="pb-3 text-center">
                                <p
                                    className="text-muted-foreground mb-2 text-xs"
                                    data-testid="addresses-more"
                                >
                                    There are more than were loaded: the totals
                                    are of these rows.
                                </p>
                                <Button
                                    variant="outline"
                                    className="rounded-xl"
                                    disabled={addresses.isFetchingNextPage}
                                    onClick={() => addresses.fetchNextPage()}
                                >
                                    {addresses.isFetchingNextPage
                                        ? "Loading"
                                        : "Load more"}
                                </Button>
                            </div>
                        )}

                        <SetUpEscrow
                            tokenId={tokenId}
                            me={user}
                            onDone={again}
                        />
                    </>
                )}
            </Panel>

            <MemoDialog
                open={asking?.what === "claim"}
                onOpenChange={(open) => !open && setAsking(null)}
                title={
                    accepted
                        ? `Claim ${row ? formatAmount(row.amount) : ""} ${name}`
                        : `Accept ${name} and claim ${row ? formatAmount(row.amount) : ""}`
                }
                description={
                    row &&
                    (accepted
                        ? `${row.trustee} holds it for you until you claim it. What you say here is kept with the claim, beside what ${row.trustee} said.`
                        : `You have not accepted ${name}. This accepts the token, which is agreeing to the terms of its issuer${token ? `, ${token.issuer}` : ""}, and claims what ${row.trustee} holds for you, in one transaction: both happen or neither. What you say here is kept with the claim.`)
                }
                confirmLabel={accepted ? "Claim" : "Accept token and claim"}
                pending={accept.isPending}
                onSubmit={(memo) =>
                    row && accept.mutate([tokenId, row.trustee, row.tag, row.amount, memo])
                }
            />
            <MemoDialog
                open={asking?.what === "send-back"}
                onOpenChange={(open) => !open && setAsking(null)}
                title={`Send ${row ? formatAmount(row.amount) : ""} ${name} back`}
                description={row && `It goes back into ${row.trustee}'s balance, with what you say here.`}
                confirmLabel="Send back"
                pending={decline.isPending}
                onSubmit={(memo) =>
                    row && decline.mutate([tokenId, row.trustee, row.tag, row.amount, memo])
                }
            />
            <MemoDialog
                open={asking?.what === "recall"}
                onOpenChange={(open) => !open && setAsking(null)}
                title={`Recall ${row ? formatAmount(row.amount) : ""} ${name}`}
                description={
                    row &&
                    `${row.beneficiary} has not claimed it: until they do you hold it, and can take it back into your balance.`
                }
                confirmLabel="Recall"
                pending={cancel.isPending}
                onSubmit={(memo) =>
                    row && cancel.mutate([tokenId, row.beneficiary, row.tag, row.amount, memo])
                }
            />
            <MemoDialog
                open={asking?.what === "withdraw-whole"}
                onOpenChange={(open) => !open && setAsking(null)}
                title={`Withdraw ${row ? formatAmount(row.amount) : ""} ${name}`}
                description="It leaves only all at once, into your balance."
                confirmLabel="Withdraw all"
                pending={transfer.isPending}
                onSubmit={(memo) =>
                    row && transfer.mutate([tokenId, addressOf(row), own, row.amount, memo])
                }
            />
            <AmountDialog
                open={asking?.what === "withdraw"}
                onOpenChange={(open) => !open && setAsking(null)}
                title={`Withdraw ${name}`}
                description="Into your balance."
                precision={precision}
                max={row?.amount}
                askMemo
                confirmLabel="Withdraw"
                pending={transfer.isPending}
                onSubmit={({ amount, memo }) =>
                    row && transfer.mutate([tokenId, addressOf(row), own, amount, memo])
                }
            />
            <AmountDialog
                open={asking?.what === "deposit"}
                onOpenChange={(open) => !open && setAsking(null)}
                title={`Deposit ${name}`}
                description={
                    row &&
                    (row.trustee === user
                        ? `From your balance into what you hold for ${row.beneficiary === user ? "yourself" : row.beneficiary}.`
                        : `From your balance into what ${row.trustee} holds for you.`)
                }
                precision={precision}
                max={balance}
                askMemo
                confirmLabel="Deposit"
                pending={transfer.isPending}
                onSubmit={({ amount, memo }) =>
                    row && transfer.mutate([tokenId, own, addressOf(row), amount, memo])
                }
            />
            <AmountDialog
                open={asking?.what === "take"}
                onOpenChange={(open) => !open && setAsking(null)}
                title={`Take ${name} as its issuer`}
                description="By the issuer's right, out of this address into your own balance, whatever its terms say. Its two accounts see that you did it."
                precision={precision}
                max={row?.amount}
                askMemo
                confirmLabel="Take"
                destructive
                pending={take.isPending}
                onSubmit={({ amount, memo }) =>
                    row && take.mutate([tokenId, addressOf(row), amount, memo, false])
                }
            />
            <AmountDialog
                open={asking?.what === "add-fuel"}
                onOpenChange={(open) => !open && setAsking(null)}
                title="Add fuel"
                description={`From your balance into what ${BILLING_SERVICE} holds for this account. It is spent on this account's transactions and does not come back into the balance.`}
                precision={precision}
                max={balance}
                confirmLabel="Add fuel"
                pending={deposit.isPending}
                onSubmit={({ amount }) =>
                    deposit.mutate([tokenId, BILLING_SERVICE, FUEL_KIND, amount, ""])
                }
            />
        </div>
    );
};

/** /token/<number>/addresses */
export const AddressesPage = () => {
    const { id = "" } = useParams();
    if (!/^[1-9]\d{0,9}$/.test(id)) {
        return (
            <div className="space-y-4 px-5 pt-6 text-center">
                <p className="font-semibold">There is no such token</p>
                <Button asChild variant="outline" className="rounded-xl">
                    <Link to="/">Back to your tokens</Link>
                </Button>
            </div>
        );
    }
    return <AddressesScreen key={id} tokenId={Number(id)} />;
};
