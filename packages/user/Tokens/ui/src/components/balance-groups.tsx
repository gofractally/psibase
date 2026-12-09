import type { Group, GroupRow, Groups, RowAction } from "@/lib/groups";
import type { ReactNode } from "react";

import { Info } from "@/components/info";
import { piecesOf } from "@/lib/groups";

import { cn } from "@shared/lib/utils";
import { Button } from "@shared/shadcn/ui/button";

// ONE TOKEN'S BALANCES IN THREE GROUPS (gofractally/psibase#2404): what
// is the user's own, what others hold for the user, what the user holds
// for others. Every word and figure here is the wallet's client plugin's
// (`groups`): which group a row is in, what it is called, what its terms
// let this user do, and who may move it when the user may not. This
// component DRAWS: it has no rule of its own, asks nothing, and hands a
// row's action back to whoever shows it. The terminal view draws the same
// record (Tokens/cli-view/src/draw.rs).
//
// On a wide window a group is a table: the other account, the name, the
// amount, then the row's actions. On a phone a row is stacked: the other
// account and the name, the amount beside them, the actions under them.
// An empty group is one quiet line; the user's own always shows its total.

/** One of the plugin's sentences, with the accounts it names marked. */
export const Said = ({ text, names }: { text: string; names: readonly string[] }) => (
    <>
        {piecesOf(text, names).map((piece, at) =>
            piece.name ? (
                <b key={at} className="font-medium" data-name>
                    {piece.text}
                </b>
            ) : (
                piece.text
            ),
        )}
    </>
);

/**
 * The token's screen is headed by what the plugin calls it: its name,
 * and for a token called by a symbol its issuer's own name of it beside
 * ("PSI · bridge.open.PSI"): this is the token's own screen, where what
 * a list keeps behind the (i) is said outright.
 */
export const GroupTitle = ({ groups }: { groups: Groups }) => (
    <>
        <span data-testid="token-title">{groups.token_name}</span>
        {groups.title.startsWith(groups.token_name) &&
            groups.title.length > groups.token_name.length && (
                <span
                    data-testid="token-issuer-name"
                    className="text-muted-foreground whitespace-nowrap text-[13px] font-normal"
                >
                    {groups.title.slice(groups.token_name.length)}
                </span>
            )}
    </>
);

const SMALL = "h-7 rounded-xl px-2.5 text-xs";

/** The columns of a group's table on a wide window. */
const COLUMNS =
    "lg:grid-cols-[7.5rem_minmax(0,1fr)_8.5rem_minmax(0,1.9fr)]";

export type RowHandlers = {
    /** A command is running: nothing else is started. */
    busy: boolean;
    /** The rows whose details are open, by their key; or all of them. */
    open: ReadonlySet<string> | "all";
    onToggle: (row: GroupRow) => void;
    onAct: (row: GroupRow, action: RowAction) => void;
    /** What stands under an open row besides its marks: its history. */
    under?: (row: GroupRow) => ReactNode;
};

const Marks = ({ row }: { row: GroupRow }) =>
    row.marks.length === 0 ? null : (
        <div className="flex flex-wrap gap-1.5" data-testid="marks">
            {row.marks.map((mark) => (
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
                    <Said text={mark.text} names={row.names} />
                </span>
            ))}
        </div>
    );

const ActionButton = ({
    row,
    action,
    more,
    handlers,
}: {
    row: GroupRow;
    action: RowAction;
    /** A step away: drawn quietly. */
    more?: boolean;
    handlers: RowHandlers;
}) => (
    <Button
        size="sm"
        variant={more ? "ghost" : action.primary ? "default" : "secondary"}
        className={cn(
            SMALL,
            !more &&
                action.primary &&
                "bg-indigo-500 text-white hover:bg-indigo-500/90",
        )}
        disabled={handlers.busy}
        data-testid="row-action"
        data-action={action.draft.kind}
        onClick={() => handlers.onAct(row, action)}
    >
        {action.label}
    </Button>
);

/** What is said of a row once it is opened: its memo, its terms, the rest. */
const Opened = ({ row, handlers }: { row: GroupRow; handlers: RowHandlers }) => (
    <div className="mt-2 space-y-2" data-testid="row-opened">
        {row.memo !== "" && (
            // As it was written: never a place where an account is marked.
            <div className="text-muted-foreground text-xs" data-testid="waiting-memo">
                “{row.memo}”
            </div>
        )}
        <Marks row={row} />
        {row.more.length > 0 && (
            <div className="flex flex-wrap gap-1.5">
                {row.more.map((action) => (
                    <ActionButton
                        key={action.label}
                        row={row}
                        action={action}
                        more
                        handlers={handlers}
                    />
                ))}
            </div>
        )}
        {handlers.under?.(row)}
    </div>
);

const isOpen = (row: GroupRow, handlers: RowHandlers) =>
    handlers.open === "all" || handlers.open.has(row.key);

/** A row's note, its actions, and the way to the rest of it. */
const Beside = ({ row, handlers }: { row: GroupRow; handlers: RowHandlers }) => {
    const open = isOpen(row, handlers);
    return (
        <div className="col-span-2 flex flex-wrap items-center gap-1.5 lg:col-span-1 lg:justify-end">
            {row.note !== "" && (
                <span
                    className="text-muted-foreground text-xs"
                    data-testid="row-note"
                >
                    <Said text={row.note} names={row.names} />
                </span>
            )}
            {row.actions.map((action) => (
                <ActionButton
                    key={action.label}
                    row={row}
                    action={action}
                    handlers={handlers}
                />
            ))}
            <Button
                size="sm"
                variant="ghost"
                className={SMALL}
                aria-expanded={open}
                data-testid="row-details"
                onClick={() => handlers.onToggle(row)}
            >
                {open ? "Hide" : "Details"}
            </Button>
        </div>
    );
};

/** One address of the token: a line of a group's table, stacked on a phone. */
const Row = ({ row, handlers }: { row: GroupRow; handlers: RowHandlers }) => (
    <div
        className="border-t py-2.5"
        data-testid="address-row"
        data-what={row.what}
        data-kind={row.address.kind}
        data-tag={row.address.tag}
        data-trustee={row.address.trustee}
        data-beneficiary={row.address.beneficiary}
    >
        <div
            className={cn(
                "grid grid-cols-[minmax(0,1fr)_auto] items-baseline gap-x-3 gap-y-1.5",
                COLUMNS,
            )}
        >
            <span
                className={cn(
                    "text-muted-foreground col-span-2 break-all text-xs lg:col-span-1 lg:text-sm",
                    row.party === "" && "hidden lg:block",
                )}
                data-testid="row-party"
            >
                {row.party}
            </span>
            <span
                className="min-w-0 break-words text-sm font-semibold"
                data-testid="row-name"
            >
                {row.name}
            </span>
            <span
                className="text-right text-sm font-semibold tabular-nums"
                // (The balance, among the user's own sub-accounts: what
                // there is to spend.)
                data-testid={
                    row.what === "balance" ? "token-balance" : "address-amount"
                }
            >
                {row.figure}
            </span>
            <Beside row={row} handlers={handlers} />
        </div>
        {row.detail.length > 0 && (
            // Said always (fuel: what is credit, what waits in the escrow).
            <div
                className="text-muted-foreground mt-1.5 space-y-1 text-xs"
                data-testid="row-detail"
            >
                {row.detail.map((sentence) => (
                    <p key={sentence}>
                        <Said text={sentence} names={row.names} />
                    </p>
                ))}
            </div>
        )}
        {isOpen(row, handlers) && <Opened row={row} handlers={handlers} />}
    </div>
);

/**
 * What the (i) beside a group's heading says: the plain account of it,
 * and the two words the rest of the network uses for it (the only place
 * the page says them).
 */
const GROUP_INFO: Record<string, string> = {
    "held-for-you":
        "These are yours, but another account keeps them for you: an app holding your deposit, or a payment waiting for you to accept. The account that keeps funds is called their trustee; you, whose funds they are, the beneficiary.",
    "held-by-you":
        "These belong to someone else, and you keep them: a payment you sent that waits to be accepted, or funds you hold for another account. You are their trustee; the account they belong to is the beneficiary.",
};

/** A group's heading: what it is, the user's part in it, what it adds up to. */
const Heading = ({
    group,
    large,
    children,
}: {
    group: Group;
    /** The user's own: its total is the screen's large figure. */
    large?: boolean;
    children?: ReactNode;
}) => (
    <div className="flex flex-wrap items-baseline justify-between gap-x-3 gap-y-0.5">
        <h3 className="text-xs font-semibold uppercase tracking-wider">
            <span data-testid="group-heading">{group.heading}</span>
            {group.role !== "" && (
                <span
                    className="text-muted-foreground ml-2 font-normal normal-case tracking-normal"
                    data-testid="group-role"
                >
                    {group.role}
                </span>
            )}
            {GROUP_INFO[group.id] && (
                <Info
                    about={`About ${group.heading.toLowerCase()}`}
                    className="ml-1 normal-case"
                >
                    <span className="normal-case tracking-normal">
                        {GROUP_INFO[group.id]}
                    </span>
                </Info>
            )}
        </h3>
        <span className="ml-auto text-right tabular-nums">
            {children ?? (
                <b
                    className={large ? "text-3xl tracking-tight" : "text-base"}
                    data-testid="group-total"
                >
                    {group.total}
                </b>
            )}
            {group.total_note !== "" && (
                <span className="text-muted-foreground text-xs">
                    {" "}
                    {group.total_note}
                </span>
            )}
        </span>
    </div>
);

/** The rows of a group under their headings, or its one quiet line. */
const Rows = ({ group, handlers }: { group: Group; handlers: RowHandlers }) =>
    group.rows.length === 0 ? (
        group.empty === "" ? null : (
            <p
                className="text-muted-foreground mt-1 text-sm"
                // (The names these two lines had on the addresses page.)
                data-testid={
                    group.id === "held-by-you"
                        ? "none-held-for-others"
                        : "none-held-for-me"
                }
            >
                {group.empty}
            </p>
        )
    ) : (
        <div className="mt-1.5" data-testid="group-rows">
            <div
                className={cn(
                    "text-muted-foreground hidden gap-x-3 pb-1 text-xs font-medium lg:grid",
                    COLUMNS,
                )}
                data-testid="group-columns"
            >
                <span>{group.party_heading}</span>
                <span>{group.name_heading}</span>
                <span className="text-right">{group.amount_heading}</span>
                <span />
            </div>
            {group.rows.map((row) => (
                <Row key={row.key} row={row} handlers={handlers} />
            ))}
        </div>
    );

/**
 * What is said of the token as a whole before its balances: that it is
 * cancelled, that its issuer's contract runs it.
 */
export const GroupNotes = ({ groups }: { groups: Groups }) => (
    <>
        {groups.notes.map((note) => (
            <p key={note} data-testid="token-note">
                <Said text={note} names={groups.names} />
            </p>
        ))}
    </>
);

export const BalanceGroups = ({
    groups,
    onChange,
    onMore,
    loadingMore,
    ...handlers
}: {
    groups: Groups;
    /** Opens where what happens to what the user is sent is changed. */
    onChange?: () => void;
    /** Reads more rows of the lists that go on. */
    onMore?: () => void;
    loadingMore?: boolean;
} & RowHandlers) => {
    const { balance, yours } = groups;
    // The user's own balance is the group's own line where it has no
    // sub-account: what is said of it stands under the total.
    const alone = yours.rows.length === 0;
    return (
        <div className="space-y-5 px-5 pb-5" data-testid="balance-groups">
            <section
                data-testid="group"
                data-group={yours.id}
                data-accepted={groups.accepted}
            >
                <Heading group={yours} large>
                    <b
                        className="text-3xl tracking-tight"
                        data-testid={alone ? "token-balance" : "group-total"}
                    >
                        {yours.total}
                    </b>
                </Heading>
                {groups.to_claim !== "" && (
                    // Not accepted, and something waits: the figure above
                    // is the user's own, and this says where the rest is.
                    <div
                        className="text-muted-foreground mt-0.5 text-xs"
                        data-testid="waiting-to-claim"
                    >
                        <Said text={groups.to_claim} names={groups.names} />
                    </div>
                )}
                {alone && (
                    <div
                        className="mt-1.5 flex flex-wrap items-center gap-1.5"
                        data-testid="own-balance"
                    >
                        {balance.note !== "" && (
                            <span
                                className="text-muted-foreground basis-full text-xs"
                                data-testid="balance-note"
                            >
                                <Said text={balance.note} names={balance.names} />
                            </span>
                        )}
                        <Marks row={balance} />
                        {onChange && balance.marks.length > 0 && (
                            <button
                                type="button"
                                onClick={onChange}
                                className="text-muted-foreground hover:text-foreground text-xs underline underline-offset-2"
                            >
                                Change
                            </button>
                        )}
                        {balance.more.map((action) => (
                            <ActionButton
                                key={action.label}
                                row={balance}
                                action={action}
                                more
                                handlers={handlers}
                            />
                        ))}
                    </div>
                )}
                <Rows group={yours} handlers={handlers} />
            </section>
            {[groups.held_for_you, groups.held_by_you].map((group) => (
                <section key={group.id} data-testid="group" data-group={group.id}>
                    <Heading group={group} />
                    <Rows group={group} handlers={handlers} />
                </section>
            ))}
            {groups.more !== "" && (
                <div className="text-center">
                    <p
                        className="text-muted-foreground mb-2 text-xs"
                        data-testid="addresses-more"
                    >
                        {groups.more}
                    </p>
                    {onMore && (
                        <Button
                            variant="outline"
                            className="rounded-xl"
                            disabled={loadingMore}
                            onClick={onMore}
                        >
                            {loadingMore ? "Loading" : "Load more"}
                        </Button>
                    )}
                </div>
            )}
        </div>
    );
};
