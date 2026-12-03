import type { AccountRow, Home, WaitingRow } from "@/lib/plugin";

import { Link } from "react-router-dom";

import { Said, figureOf } from "@/components/said";
import { TokenIcon } from "@/components/token-icon";

import { cn } from "@shared/lib/utils";

/** The user's own balance of a token: the row a token is listed by. */
export const isBalance = (row: AccountRow) =>
    row.keeper === "" &&
    row.address.kind === 0 &&
    row.address.tag === "" &&
    row.address.trustee === row.address.beneficiary;

/**
 * One token of the user's as the list shows it: its balance, and with it
 * the user's other accounts of that token (a sub-account, what a keeper
 * holds for them), so that nothing of theirs is anywhere but on this
 * list. The plugin lists the accounts; this only puts each under its
 * token's balance.
 */
export type TokenRow = { balance: AccountRow; others: AccountRow[] };

export const tokenRows = (accounts: readonly AccountRow[]): TokenRow[] =>
    accounts.filter(isBalance).map((balance) => ({
        balance,
        others: accounts.filter(
            (row) => row.token.id === balance.token.id && !isBalance(row),
        ),
    }));

/** The tokens of which a transfer waits for the user. */
export const waitingTokens = (waiting: readonly WaitingRow[]) =>
    new Set(
        waiting
            .filter(({ transfer }) => transfer.incoming)
            .map(({ transfer }) => transfer.token_id),
    );

/** The account, how many tokens it has, and how many transfers wait. */
export const Summary = ({ home }: { home: Home }) => (
    <div className="px-5 pb-3.5 pt-1.5">
        <div className="text-muted-foreground text-[13px]">{home.user}</div>
        <div className="my-1 text-3xl font-bold tracking-tight">
            {home.title}
        </div>
        <div className="text-muted-foreground text-[13px]">{home.waiting}</div>
    </div>
);

/**
 * The newest transfer that needs a decision: who sent how much of what,
 * and what they said it is for. It opens the token, where it is accepted
 * or declined.
 */
export const Banner = ({ home }: { home: Home }) =>
    home.banner ? (
        <Link
            to={`/token/${home.banner_token}`}
            data-testid="banner"
            className="mx-4 mb-3 block rounded-2xl border border-amber-500/40 bg-amber-500/10 px-3.5 py-2.5 text-[13px] text-amber-700 dark:text-amber-300"
        >
            <b className="text-foreground">
                <Said text={home.banner} names={home.names} />
            </b>
            {home.banner_memo && <> · “{home.banner_memo}”</>}
            <br />
            {home.banner_hint}
        </Link>
    ) : null;

/** What the row of one of a token's other accounts says: how much, and where it is. */
const Other = ({ row }: { row: AccountRow }) => {
    const [figure] = figureOf(row.shown.amount, row.token_name);
    return (
        <div className="text-muted-foreground text-xs">
            <span className="tabular-nums">{figure}</span>{" "}
            {row.keeper ? (
                <Said text={row.group} names={row.shown.names} />
            ) : (
                row.shown.what
            )}
        </div>
    );
};

/**
 * One row per token: its mark, what it is called, the balance, and on the
 * row anything of the user's that is not in the balance (what waits, what
 * is kept elsewhere). A row opens the token.
 */
export const TokenList = ({
    home,
    rows,
    waiting,
    selected,
    brief,
}: {
    home: Home;
    rows: TokenRow[];
    /** The tokens of which a transfer waits for the user: their rows are marked. */
    waiting?: ReadonlySet<number>;
    /** The token whose screen is open beside the list, if any. */
    selected?: number;
    /** Beside a pane that already says how to get some: only that there are none. */
    brief?: boolean;
}) =>
    rows.length === 0 ? (
        brief ? (
            <p className="text-muted-foreground px-3.5 py-2 text-sm">
                {home.empty}
            </p>
        ) : (
            <div className="px-6 py-8 text-center">
                <p className="font-medium">{home.empty}</p>
                <p className="text-muted-foreground mx-auto mt-1 max-w-sm text-sm">
                    To receive some, give the sender your account name,{" "}
                    <span className="font-mono">{home.user}</span>, or send them
                    a request.
                </p>
            </div>
        )
    ) : (
        <ul>
            {rows.map(({ balance, others }) => {
                const { token, shown } = balance;
                const [figure] = figureOf(shown.amount, balance.token_name);
                return (
                    <li key={token.id}>
                        <Link
                            to={`/token/${token.id}`}
                            data-testid="token-row"
                            data-token={token.id}
                            aria-current={
                                token.id === selected ? "true" : undefined
                            }
                            className={cn(
                                "hover:bg-muted/60 flex items-center gap-3 rounded-2xl px-3.5 py-2.5",
                                token.id === selected && "bg-muted",
                            )}
                        >
                            <TokenIcon
                                tokenId={token.id}
                                symbol={token.symbol}
                                iconHash={token.icon_hash}
                                className="size-10 text-[15px]"
                            />
                            <div className="min-w-0 flex-1">
                                <div className="font-semibold">
                                    <span data-testid="token-name">
                                        {shown.what}
                                    </span>
                                    {waiting?.has(token.id) && (
                                        <span
                                            aria-hidden
                                            className="ml-1.5 inline-block size-2 rounded-full bg-amber-400"
                                        />
                                    )}
                                </div>
                                {token.symbol && (
                                    <div className="text-muted-foreground text-xs">
                                        Token #{token.id}
                                    </div>
                                )}
                            </div>
                            <div className="text-right">
                                <div
                                    className="font-semibold tabular-nums"
                                    data-testid="token-amount"
                                >
                                    {figure}
                                </div>
                                {shown.status && (
                                    <div className="text-muted-foreground text-xs tabular-nums">
                                        {shown.status}
                                    </div>
                                )}
                                {others.map((row) => (
                                    <Other key={row.route} row={row} />
                                ))}
                            </div>
                        </Link>
                    </li>
                );
            })}
        </ul>
    );
