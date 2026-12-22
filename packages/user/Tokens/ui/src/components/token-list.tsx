import type { Wallet } from "@/lib/schemas";
import type { ListedToken, TokenGroup, TokenList as List } from "@/lib/token-list";

import { ArrowDown, ArrowUp, ChevronDown, GripVertical, Search } from "lucide-react";
import { type PointerEvent, useEffect, useMemo, useState } from "react";
import { Link } from "react-router-dom";

import { Said } from "@/components/balance-groups";
import { Coin, CoinFront, IssuerMark } from "@/components/coin";
import { TokenName } from "@/components/info";

import { useCoins } from "@/hooks/use-coins";
import { useArrange, useTokenList } from "@/hooks/use-token-list";
import { BACK, FRONT, LIST } from "@/lib/coins";
import { formatAmount } from "@/lib/decimal";
import { draggedTo, moveOf, tokensOf } from "@/lib/token-list";
import { iconShownFor, tokenName } from "@/lib/wallet";

import { cn } from "@shared/lib/utils";
import { Skeleton } from "@shared/shadcn/ui/skeleton";
import { toast } from "@shared/shadcn/ui/sonner";

/**
 * A token of the user's as the list shows it: the wallet's client
 * plugin's row (`tokenList`), under the person's own name where they gave
 * one, with a figure only for what is not zero. Which tokens are listed,
 * in which order and under which issuer, the figures and what waits to
 * be claimed are the plugin's.
 */
export type Row = ListedToken;

/** How many tokens' coins one query names: the plugin answers no more (its `coins`). */
const COINS_ASKED = 100;

/** The account, and how many transfers wait. */
export const Summary = ({ wallet, user }: { wallet: Wallet; user: string }) => {
    const waiting = wallet.pending.filter((p) => p.debitor === user).length;
    // (No count of tokens: a number at the top read as a balance.)
    return (
        <div className="px-5 pb-3.5 pt-1.5">
            <div className="text-muted-foreground text-[13px]">{user}</div>
            <div className="text-muted-foreground mt-1 text-[13px]">
                {wallet.morePending
                    ? `${waiting} transfers waiting for you, and more`
                    : waiting === 0
                      ? "Nothing is waiting for you"
                      : waiting === 1
                        ? "1 transfer waiting for you"
                        : `${waiting} transfers waiting for you`}
            </div>
        </div>
    );
};

/**
 * The newest transfer that needs a decision: who sent how much of what,
 * and what they said it is for. It opens the token, where it is accepted
 * or declined.
 */
export const Banner = ({ wallet, user }: { wallet: Wallet; user: string }) => {
    const incoming = wallet.pending.filter((p) => p.debitor === user);
    const newest = incoming[incoming.length - 1];
    if (!newest) return null;
    return (
        <Link
            to={`/token/${newest.tokenId}`}
            data-testid="banner"
            className="mx-4 mb-3 block rounded-2xl border border-amber-500/40 bg-amber-500/10 px-3.5 py-2.5 text-[13px] text-amber-700 dark:text-amber-300"
        >
            <b className="text-foreground">
                {newest.creditor} sent you {formatAmount(newest.amount)}{" "}
                {tokenName(newest.tokenId)}
            </b>
            {newest.memo && <> · “{newest.memo}”</>}
            <br />
            Tap to accept or decline
            {incoming.length > 1 &&
                `. ${incoming.length - 1} more ${incoming.length === 2 ? "is" : "are"} waiting.`}
        </Link>
    );
};

/**
 * A token's figures, each under the plugin's label: only those that are
 * not zero (the plugin leaves the rest out). The person's own balance
 * stands out; where none of the token is in their own balance, what is
 * held for them does.
 */
const Figures = ({ row }: { row: Row }) =>
    row.figures.length === 0 ? null : (
        <dl
            className="col-start-2 grid grid-cols-[1fr_auto] items-baseline gap-x-2.5 text-[11.5px]"
            data-testid="token-figures"
        >
            {row.figures.map((figure, at) => (
                <div key={figure.id} className="contents" data-figure={figure.id}>
                    <dt className="text-muted-foreground">{figure.label}</dt>
                    <dd
                        className={cn(
                            "text-right tabular-nums",
                            figure.id === "yours" ||
                                (at === 0 && figure.id === "held-for-you")
                                ? "text-[14.5px] font-bold"
                                : "font-medium",
                        )}
                        data-testid={
                            figure.id === "yours"
                                ? "token-amount"
                                : figure.id === "held-for-you"
                                  ? "token-held-for-you"
                                  : "token-held-by-you"
                        }
                    >
                        {figure.figure}
                    </dd>
                </div>
            ))}
        </dl>
    );

/**
 * What a token is called in the list: the person's own name first, where
 * they gave one, with the token's unique name always under it (a name a
 * person typed never stands for the token); else the unique name.
 */
const Words = ({ row }: { row: Row }) => (
    <div className="min-w-0 self-center">
        {row.own_name !== "" ? (
            <>
                <div
                    className="truncate text-[14.5px] font-bold leading-tight"
                    data-testid="token-own-name"
                >
                    {row.own_name}
                </div>
                <div
                    className="text-muted-foreground mt-0.5 break-all text-[11.5px] leading-snug"
                    data-testid="token-unique"
                >
                    <TokenName tokenId={row.token.id} name={row.token_name} />
                </div>
            </>
        ) : (
            <div className="break-all text-[14.5px] font-bold leading-tight">
                <TokenName tokenId={row.token.id} name={row.token_name} />
            </div>
        )}
        {row.waiting && (
            <span
                aria-hidden
                className="mt-1 inline-block size-2 rounded-full bg-amber-400"
            />
        )}
        {row.status !== "" && (
            <div className="text-destructive text-xs" data-testid="token-row-cancelled">
                {row.status}
            </div>
        )}
    </div>
);

/**
 * An account as a group's head writes it: with its mark, whole, as the
 * plugin's own sentences write one (an account the host has no spelling
 * for is the `#` text of its number, there and here).
 */
const account = (issuer: string) => `@${issuer}`;

/** The two arrows that move a row, or a group, one place. */
const Moves = ({
    what,
    first,
    last,
    busy,
    onMove,
}: {
    /** What they move, for a screen reader: "psi.b2612201530", "@psi". */
    what: string;
    first: boolean;
    last: boolean;
    busy: boolean;
    onMove: (down: boolean) => void;
}) => (
    <span className="flex shrink-0 gap-0.5">
        {[false, true].map((down) => (
            <button
                key={String(down)}
                type="button"
                aria-label={`Move ${what} ${down ? "down" : "up"}`}
                data-testid={down ? "move-down" : "move-up"}
                disabled={busy || (down ? last : first)}
                onClick={() => onMove(down)}
                className="bg-muted text-muted-foreground hover:text-foreground flex size-6 items-center justify-center rounded-md disabled:opacity-30"
            >
                {down ? (
                    <ArrowDown aria-hidden className="size-3.5" />
                ) : (
                    <ArrowUp aria-hidden className="size-3.5" />
                )}
            </button>
        ))}
    </span>
);

const QUIET =
    "text-muted-foreground hover:text-foreground rounded-full border px-2.5 py-0.5 text-xs font-medium aria-pressed:border-primary aria-pressed:bg-primary aria-pressed:text-primary-foreground";

/** A row that is being dragged, and where its group's rows are meanwhile. */
type Drag = {
    /** The row held; none: it was let go, and the plugin's answer is awaited. */
    id: number | undefined;
    /** The issuer of the group the row is in (empty: the one list). */
    group: string;
    /** The group's rows, in the order drawn while this lasts. */
    ids: number[];
};

/**
 * THE USER'S TOKENS: one row per token, in the person's own order, each
 * under the name they gave it, with a figure only for what is not zero;
 * grouped by issuer where they asked for that, each group under its
 * issuer and folded away by a press on it. "Arrange" turns the rows into
 * handles: a row is dragged by its grip or moved by its arrows, a group
 * by its arrows. A long list has a box to find a token in. A row opens
 * the token.
 *
 * Every one of these is the wallet's client plugin's: the page asks it to
 * move, group, fold or search, and draws what it answers. What is held
 * here is what belongs to this one view: whether it is being arranged,
 * what is typed in the box, and the row under the finger.
 */
export const YourTokens = ({
    wallet,
    user,
    list,
    failed,
    selected,
    side,
}: {
    /** The live wallet: which of the tokens the user has accepted. */
    wallet: Wallet;
    user: string;
    /** The whole list, as the plugin answers it; `undefined`: not yet. */
    list: List | undefined;
    /** The plugin could not be asked. */
    failed?: boolean;
    /** The token whose screen is open beside the list, if any. */
    selected?: number;
    /** In the side column of a wide window (beside a pane that says how to get tokens). */
    side?: boolean;
}) => {
    const arrange = useArrange(user);
    const [arranging, setArranging] = useState(false);
    const [search, setSearch] = useState("");
    const [busy, setBusy] = useState(false);
    const [drag, setDrag] = useState<Drag | null>(null);

    // What was typed is the plugin's to find: the same list, narrowed.
    const typed = search.trim();
    const searching = typed !== "" && !arranging && list?.searchable === true;
    const found = useTokenList(searching ? user : null, typed);
    const shown = searching ? (found.data ?? list) : list;

    // THE COINS OF THE WHOLE LIST, in one live query: their fronts, as a
    // list draws them. (Named by number: the same query whatever the
    // order, the grouping or what is typed in the box.) The plugin
    // answers at most a hundred, which is what it lists.
    const ids = useMemo(
        () =>
            list
                ? tokensOf(list)
                      .map((row) => row.token.id)
                      .sort((a, b) => a - b)
                      .slice(0, COINS_ASKED)
                : [],
        [list],
    );
    const fronts = useCoins(user, ids, FRONT, LIST).data;
    const frontOf = (id: number) => fronts?.find((coin) => coin.token === id);
    // AN ISSUER'S MARK, at the head of its group: the back of its token
    // of the lowest number (the same one however the list is arranged).
    const marks = useMemo(() => {
        const of = new Map<string, number>();
        if (list?.by_issuer)
            for (const group of list.groups)
                if (group.issuer !== "" && group.tokens.length > 0)
                    of.set(group.issuer, Math.min(...group.tokens.map((row) => row.token.id)));
        return of;
    }, [list]);
    const backs = useCoins(
        user,
        [...marks.values()].sort((a, b) => a - b).slice(0, COINS_ASKED),
        BACK,
        LIST,
    ).data;
    const markOf = (issuer: string) => backs?.find((coin) => coin.token === marks.get(issuer));

    // (A row let go stays where it was dropped until the plugin answers
    // the list again: no row jumps back for the moment between the two.)
    useEffect(() => {
        setDrag((was) => (was && was.id === undefined ? null : was));
    }, [list]);

    /** One of the person's changes: kept by the plugin, or refused in its words. */
    const act = (change: Promise<unknown>, undo?: () => void) => {
        setBusy(true);
        change
            .catch((error: unknown) => {
                undo?.();
                toast.error(
                    error instanceof Error && error.message
                        ? error.message
                        : "That could not be kept.",
                );
            })
            .finally(() => setBusy(false));
    };

    /** A group's rows in the order drawn: as answered, or as dragged. */
    const rowsOf = (group: TokenGroup): Row[] =>
        drag && drag.group === group.issuer
            ? drag.ids.flatMap((id) => group.tokens.find((row) => row.token.id === id) ?? [])
            : group.tokens;

    const grip = (event: PointerEvent<HTMLDivElement>) => {
        const handle = (event.target as Element).closest?.("[data-grip]");
        const row = handle?.closest<HTMLElement>("[data-arrange-row]");
        if (!row || !shown || busy) return;
        const group = shown.groups.find((g) => g.issuer === row.dataset.group);
        if (!group) return;
        event.preventDefault();
        event.currentTarget.setPointerCapture(event.pointerId);
        setDrag({
            id: Number(row.dataset.token),
            group: group.issuer,
            ids: group.tokens.map((token) => token.token.id),
        });
    };
    const dragged = (event: PointerEvent<HTMLDivElement>) => {
        if (!drag || drag.id === undefined) return;
        const over = document
            .elementFromPoint(event.clientX, event.clientY)
            ?.closest<HTMLElement>("[data-arrange-row]");
        // (Another issuer's group: a token stays with its issuer.)
        if (!over || over.dataset.group !== drag.group) return;
        const other = Number(over.dataset.token);
        const from = drag.ids.indexOf(drag.id);
        const to = drag.ids.indexOf(other);
        if (to < 0 || from === to) return;
        const box = over.getBoundingClientRect();
        const middle = box.top + box.height / 2;
        // (Past the middle of the row it comes to: no flicker at an edge.)
        if (from < to ? event.clientY <= middle : event.clientY >= middle) return;
        setDrag({ ...drag, ids: draggedTo(drag.ids, drag.id, other) });
    };
    const dropped = (cancelled: boolean) => {
        if (!drag || drag.id === undefined) return;
        const group = shown?.groups.find((g) => g.issuer === drag.group);
        const was = group?.tokens.map((token) => token.token.id) ?? [];
        const move = moveOf(drag.ids, drag.id);
        if (cancelled || !move || was.join() === drag.ids.join()) {
            setDrag(null);
            return;
        }
        setDrag({ ...drag, id: undefined });
        act(arrange.move(drag.id, move.beside, move.after), () => setDrag(null));
    };

    const heading = (
        <div
            className={cn(
                "flex items-center justify-between gap-2",
                side ? "mx-5 mb-1 mt-2" : "mx-3.5 mb-1 mt-3",
            )}
        >
            <h3 className="text-muted-foreground text-xs font-semibold uppercase tracking-wider">
                Your tokens
            </h3>
            {list !== undefined && tokensOf(list).length > 1 && (
                <span className="flex gap-1.5">
                    <button
                        type="button"
                        aria-pressed={list.by_issuer}
                        disabled={busy}
                        data-testid="by-issuer"
                        onClick={() => act(arrange.byIssuer(!list.by_issuer))}
                        className={QUIET}
                    >
                        By issuer
                    </button>
                    {(arranging || typed === "") && (
                        <button
                            type="button"
                            aria-pressed={arranging}
                            data-testid="arrange"
                            onClick={() => {
                                setDrag(null);
                                setArranging((was) => !was);
                            }}
                            className={QUIET}
                        >
                            {arranging ? "Done" : "Arrange"}
                        </button>
                    )}
                </span>
            )}
        </div>
    );

    if (shown === undefined || list === undefined) {
        return (
            <>
                {heading}
                {failed ? (
                    <p className="text-muted-foreground px-5 py-2 text-sm">
                        Your tokens could not be listed.
                    </p>
                ) : (
                    <div className="space-y-2 px-5 py-2">
                        <Skeleton className="h-12 w-full" />
                        <Skeleton className="h-12 w-full" />
                    </div>
                )}
            </>
        );
    }

    return (
        <>
            {heading}
            {list.searchable && !arranging && (
                <label
                    className={cn("relative mb-2 block", side ? "mx-4" : "mx-3")}
                    data-testid="find-token"
                >
                    <Search
                        aria-hidden
                        className="text-muted-foreground pointer-events-none absolute left-2.5 top-1/2 size-4 -translate-y-1/2"
                    />
                    <input
                        type="search"
                        value={search}
                        onChange={(event) => setSearch(event.target.value)}
                        placeholder="Find a token"
                        aria-label="Find a token"
                        autoComplete="off"
                        className="bg-background focus-visible:ring-ring w-full rounded-xl border py-1.5 pl-8 pr-2.5 text-sm focus-visible:outline-none focus-visible:ring-2"
                    />
                </label>
            )}
            <div
                className={cn("pb-2", side ? "px-1.5" : "")}
                data-testid="token-list"
                data-arranging={arranging || undefined}
                onPointerDown={arranging ? grip : undefined}
                onPointerMove={arranging ? dragged : undefined}
                onPointerUp={arranging ? () => dropped(false) : undefined}
                onPointerCancel={arranging ? () => dropped(true) : undefined}
            >
                {shown.groups.length === 0 ? (
                    shown.no_match !== "" ? (
                        <p
                            className="text-muted-foreground px-3.5 py-2 text-[12.5px]"
                            data-testid="no-match"
                        >
                            {shown.no_match}
                        </p>
                    ) : side ? (
                        <p className="text-muted-foreground px-3.5 py-2 text-sm">
                            You have no tokens yet
                        </p>
                    ) : (
                        <div className="px-6 py-8 text-center">
                            <p className="font-medium">You have no tokens yet</p>
                            <p className="text-muted-foreground mx-auto mt-1 max-w-sm text-sm">
                                To receive some, give the sender your account name,{" "}
                                <span className="font-mono">{user}</span>, or send them a
                                request.
                            </p>
                        </div>
                    )
                ) : (
                    shown.groups.map((group, at) => {
                        const rows = rowsOf(group);
                        const grouped = group.issuer !== "";
                        return (
                            <div key={group.issuer} data-testid="token-group" data-issuer={group.issuer}>
                                {grouped && (
                                    <div className="mt-1.5 flex items-center gap-1 pl-1.5 pr-2">
                                        {shown.searched ? (
                                            // WHAT A SEARCH FOUND IS SHOWN WHATEVER WAS FOLDED
                                            // (the plugin says so: `searched`), so its head
                                            // offers no fold: one pressed here would be kept
                                            // and seen only when the box is emptied.
                                            <div
                                                data-testid="issuer-head"
                                                className="flex min-w-0 flex-1 items-center gap-2 px-2 py-1.5"
                                            >
                                                <IssuerMark
                                                    issuer={group.issuer}
                                                    back={markOf(group.issuer)}
                                                />
                                                <span className="truncate text-[13.5px]">
                                                    <Said
                                                        text={account(group.issuer)}
                                                        names={[group.issuer]}
                                                    />
                                                </span>
                                            </div>
                                        ) : (
                                            <button
                                                type="button"
                                                aria-expanded={!group.folded}
                                                disabled={busy}
                                                data-testid="issuer-fold"
                                                onClick={() =>
                                                    act(arrange.fold(group.issuer, !group.folded))
                                                }
                                                className="hover:bg-muted/60 flex min-w-0 flex-1 items-center gap-2 rounded-lg px-2 py-1.5 text-left"
                                            >
                                                <IssuerMark
                                                    issuer={group.issuer}
                                                    back={markOf(group.issuer)}
                                                />
                                                <span className="truncate text-[13.5px]">
                                                    <Said
                                                        text={account(group.issuer)}
                                                        names={[group.issuer]}
                                                    />
                                                </span>
                                                <ChevronDown
                                                    aria-hidden
                                                    className={cn(
                                                        "text-muted-foreground ml-auto size-3.5 shrink-0 transition-transform motion-reduce:transition-none",
                                                        group.folded && "-rotate-90",
                                                    )}
                                                />
                                            </button>
                                        )}
                                        {arranging && (
                                            <Moves
                                                what={account(group.issuer)}
                                                first={at === 0}
                                                last={at === shown.groups.length - 1}
                                                busy={busy}
                                                onMove={(down) =>
                                                    act(arrange.moveIssuer(group.issuer, down))
                                                }
                                            />
                                        )}
                                    </div>
                                )}
                                {!group.folded && (
                                    <ul className={cn(grouped && "pl-2")}>
                                        {rows.map((row, place) => (
                                            <li key={row.token.id}>
                                                {arranging ? (
                                                    <div
                                                        data-testid="token-row"
                                                        data-arrange-row
                                                        data-token={row.token.id}
                                                        data-group={group.issuer}
                                                        className={cn(
                                                            "grid grid-cols-[1.125rem_2rem_minmax(0,1fr)_auto] items-center gap-x-2.5 rounded-2xl py-1.5 pl-2 pr-2.5",
                                                            drag?.id === row.token.id &&
                                                                "bg-muted outline-primary outline outline-1",
                                                        )}
                                                    >
                                                        <span
                                                            data-grip
                                                            aria-hidden
                                                            title="Drag to move"
                                                            className={cn(
                                                                "text-muted-foreground flex touch-none select-none items-center py-2",
                                                                drag?.id === row.token.id
                                                                    ? "cursor-grabbing"
                                                                    : "cursor-grab",
                                                            )}
                                                        >
                                                            <GripVertical className="size-4" />
                                                        </span>
                                                        <CoinFront
                                                            token={row.token}
                                                            accepted={iconShownFor(
                                                                wallet,
                                                                user,
                                                                row.token.id,
                                                            )}
                                                            front={frontOf(row.token.id)}
                                                            size="arrange"
                                                        />
                                                        <Words row={row} />
                                                        <Moves
                                                            what={row.token_name}
                                                            first={place === 0}
                                                            last={place === rows.length - 1}
                                                            // (Not while a row is held.)
                                                            busy={busy || drag?.id !== undefined}
                                                            onMove={(down) =>
                                                                act(
                                                                    arrange.move(
                                                                        row.token.id,
                                                                        rows[place + (down ? 1 : -1)]
                                                                            .token.id,
                                                                        down,
                                                                    ),
                                                                )
                                                            }
                                                        />
                                                    </div>
                                                ) : (
                                                    <Link
                                                        to={row.route}
                                                        data-testid="token-row"
                                                        data-token={row.token.id}
                                                        aria-current={
                                                            row.token.id === selected
                                                                ? "true"
                                                                : undefined
                                                        }
                                                        className={cn(
                                                            "hover:bg-muted/60 grid grid-cols-[2.5rem_minmax(0,1fr)] items-start gap-x-3 gap-y-1 rounded-2xl px-3.5 py-2.5",
                                                            row.token.id === selected && "bg-muted",
                                                        )}
                                                    >
                                                        <Coin
                                                            user={user}
                                                            token={row.token}
                                                            accepted={iconShownFor(
                                                                wallet,
                                                                user,
                                                                row.token.id,
                                                            )}
                                                            front={frontOf(row.token.id)}
                                                            size="row"
                                                            className="row-span-2"
                                                        />
                                                        <Words row={row} />
                                                        <Figures row={row} />
                                                        {/* Of a token not accepted yet: nothing of it is
                                                            the user's own, and this line, the row's whole
                                                            width, says where the rest is and what claims it. */}
                                                        {row.to_claim !== "" && (
                                                            <div
                                                                className="text-muted-foreground col-span-2 text-xs tabular-nums"
                                                                data-testid="token-waiting"
                                                            >
                                                                <Said
                                                                    text={row.to_claim}
                                                                    names={row.names}
                                                                />
                                                            </div>
                                                        )}
                                                    </Link>
                                                )}
                                            </li>
                                        ))}
                                    </ul>
                                )}
                            </div>
                        );
                    })
                )}
                {list.more && typed === "" && (
                    <p className="text-muted-foreground px-3.5 py-2 text-xs">
                        Your first hundred tokens are listed.
                    </p>
                )}
            </div>
        </>
    );
};
