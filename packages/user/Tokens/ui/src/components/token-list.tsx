import type { TokenFigures } from "@/lib/groups";
import type { Wallet } from "@/lib/schemas";

import { Link } from "react-router-dom";

import { Said } from "@/components/balance-groups";
import { TokenName } from "@/components/info";
import { TokenIcon } from "@/components/token-icon";

import { formatAmount } from "@/lib/decimal";
import { iconShownFor, tokenName } from "@/lib/wallet";

import { cn } from "@shared/lib/utils";
import { Skeleton } from "@shared/shadcn/ui/skeleton";

/**
 * A token of the user's as the list shows it: the wallet's client
 * plugin's row (`figures`), with the three figures of the token's three
 * groups: yours, held for you, held by you. Which tokens are listed, the
 * figures and what waits to be claimed are the plugin's; the terminal
 * view lists the same rows.
 */
export type Row = TokenFigures;

/** The account, how many tokens it has, and how many transfers wait. */
export const Summary = ({
    wallet,
    user,
    rows,
}: {
    wallet: Wallet;
    user: string;
    /** `undefined`: the plugin has not answered yet. */
    rows: Row[] | undefined;
}) => {
    const waiting = wallet.pending.filter((p) => p.debitor === user).length;
    // The wallet holds the first hundred of each list and counts nothing
    // past them: with more than that, it says so instead of a number
    // that would be wrong.
    return (
        <div className="px-5 pb-3.5 pt-1.5">
            <div className="text-muted-foreground text-[13px]">{user}</div>
            <div className="my-1 text-3xl font-bold tracking-tight">
                {rows === undefined
                    ? "…"
                    : wallet.moreBalances
                      ? `${rows.length} tokens and more`
                      : rows.length === 1
                        ? "1 token"
                        : `${rows.length} tokens`}
            </div>
            <div className="text-muted-foreground text-[13px]">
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

/** The three figures of a token, each under the plugin's label. */
const Figures = ({ row }: { row: Row }) => (
    <dl
        className="grid grid-cols-[auto_auto] items-baseline gap-x-2.5 text-right"
        data-testid="token-three-figures"
    >
        {row.figures.map((figure) => (
            <div key={figure.id} className="contents" data-figure={figure.id}>
                <dt className="text-muted-foreground text-[11px]">
                    {figure.label}
                </dt>
                <dd
                    className={cn(
                        "tabular-nums",
                        figure.id === "yours"
                            ? "font-semibold"
                            : "text-xs",
                        figure.id !== "yours" &&
                            figure.zero &&
                            "text-muted-foreground",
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
 * One row per token: its mark, what it is called, and its three figures
 * (yours, held for you, held by you: the three groups of its own screen).
 * Of a token not accepted yet with something waiting, a line the row's
 * whole width says what waits and what claims it. A row opens the token.
 */
export const TokenList = ({
    wallet,
    user,
    rows,
    failed,
    selected,
    brief,
}: {
    /** The live wallet: which of the tokens the user has accepted. */
    wallet: Wallet;
    user: string;
    /** `undefined`: the plugin has not answered yet. */
    rows: Row[] | undefined;
    /** The plugin could not be asked. */
    failed?: boolean;
    /** The token whose screen is open beside the list, if any. */
    selected?: number;
    /** Beside a pane that already says how to get some: only that there are none. */
    brief?: boolean;
}) =>
    rows === undefined ? (
        failed ? (
            <p className="text-muted-foreground px-3.5 py-2 text-sm">
                Your tokens could not be listed.
            </p>
        ) : (
            <div className="space-y-2 px-3.5 py-2">
                <Skeleton className="h-12 w-full" />
                <Skeleton className="h-12 w-full" />
            </div>
        )
    ) : rows.length === 0 ? (
        brief ? (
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
        <ul>
            {rows.map((row) => (
                <li key={row.token.id}>
                    <Link
                        to={row.route}
                        data-testid="token-row"
                        data-token={row.token.id}
                        aria-current={
                            row.token.id === selected ? "true" : undefined
                        }
                        className={cn(
                            "hover:bg-muted/60 flex flex-wrap items-center gap-x-3 rounded-2xl px-3.5 py-2.5",
                            row.token.id === selected && "bg-muted",
                        )}
                    >
                        <TokenIcon
                            tokenId={row.token.id}
                            icon={row.token.icon}
                            accepted={iconShownFor(
                                wallet,
                                user,
                                row.token.id,
                            )}
                            className="size-10 text-[15px]"
                        />
                        <div className="min-w-0 flex-1">
                            <div className="break-all font-semibold leading-tight">
                                <TokenName
                                    tokenId={row.token.id}
                                    name={row.token_name}
                                />
                                {row.waiting && (
                                    <span
                                        aria-hidden
                                        className="ml-1.5 inline-block size-2 rounded-full bg-amber-400"
                                    />
                                )}
                            </div>
                            {row.status !== "" && (
                                <div
                                    className="text-destructive text-xs"
                                    data-testid="token-row-cancelled"
                                >
                                    {row.status}
                                </div>
                            )}
                        </div>
                        <Figures row={row} />
                        {/* Of a token not accepted yet: "Yours" above is
                            the user's own (0), and this line, the row's
                            whole width, says where the rest is and what
                            claims it. */}
                        {row.to_claim !== "" && (
                            <div
                                className="text-muted-foreground basis-full pl-[3.25rem] text-xs tabular-nums"
                                data-testid="token-waiting"
                            >
                                <Said text={row.to_claim} names={row.names} />
                            </div>
                        )}
                    </Link>
                </li>
            ))}
        </ul>
    );
