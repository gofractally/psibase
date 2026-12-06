import type { Wallet } from "@/lib/schemas";

import { Link } from "react-router-dom";

import { TokenIcon } from "@/components/token-icon";

import { formatAmount, fromUnits, isZero, sumAmounts } from "@/lib/decimal";
import { CANCELLED } from "@/lib/issuer";
import {
    listedBalances,
    tokenName,
    tokenOf,
    waitingToClaim,
} from "@/lib/wallet";

import { cn } from "@shared/lib/utils";

/** One token of the user's, with everything of theirs that is not in its balance. */
export type Row = {
    tokenId: number;
    /** What they can spend; zero, written as the token writes it, if none. */
    amount: string;
    /** The total that waits for them to accept, if any. */
    waiting?: string;
    /**
     * Of a token they have not accepted: what waits, from whom, and that
     * accepting the token's terms is what claims it (`waitingToClaim`).
     */
    toClaim?: string;
    /** The total others hold for them, and who, if it is one holder. */
    held?: { amount: string; by?: string };
};

/**
 * The user's tokens: those they have some of or chose to accept, and any
 * other of which something waits for them or is held for them, so that
 * nothing of theirs is anywhere but on this list.
 */
export function tokenRows(wallet: Wallet, user: string): Row[] {
    const ids = new Set(listedBalances(wallet).map((b) => b.tokenId));
    const incoming = wallet.pending.filter((p) => p.debitor === user);
    const held = wallet.heldForMe.filter((h) => !isZero(h.amount));
    for (const p of incoming) ids.add(p.tokenId);
    for (const h of held) ids.add(h.tokenId);

    return [...ids]
        .sort((a, b) => a - b)
        .map((tokenId) => {
            const precision = tokenOf(wallet, tokenId)?.precision ?? 0;
            const row: Row = {
                tokenId,
                amount:
                    wallet.balances.find((b) => b.tokenId === tokenId)
                        ?.amount ?? fromUnits(0n, precision),
            };
            const waits = incoming.filter((p) => p.tokenId === tokenId);
            if (waits.length) {
                row.waiting = sumAmounts(
                    waits.map((p) => p.amount),
                    precision,
                );
                row.toClaim = waitingToClaim(wallet, user, tokenId);
            }
            const holds = held.filter((h) => h.tokenId === tokenId);
            if (holds.length) {
                const holders = new Set(holds.map((h) => h.custodian));
                row.held = {
                    amount: sumAmounts(
                        holds.map((h) => h.amount),
                        precision,
                    ),
                    by: holders.size === 1 ? holds[0].custodian : undefined,
                };
            }
            return row;
        });
}

/** The account, how many tokens it has, and how many transfers wait. */
export const Summary = ({
    wallet,
    user,
    rows,
}: {
    wallet: Wallet;
    user: string;
    rows: Row[];
}) => {
    const waiting = wallet.pending.filter((p) => p.debitor === user).length;
    // The wallet holds the first hundred of each list and counts nothing
    // past them: with more than that, it says so instead of a number
    // that would be wrong.
    return (
        <div className="px-5 pb-3.5 pt-1.5">
            <div className="text-muted-foreground text-[13px]">{user}</div>
            <div className="my-1 text-3xl font-bold tracking-tight">
                {wallet.moreBalances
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

/**
 * One row per token: its mark, what it is called, the balance, and on the
 * row anything of the user's that is not in the balance (what waits, what
 * is held). A row opens the token.
 */
export const TokenList = ({
    wallet,
    user,
    rows,
    selected,
    brief,
}: {
    wallet: Wallet;
    user: string;
    rows: Row[];
    /** The token whose screen is open beside the list, if any. */
    selected?: number;
    /** Beside a pane that already says how to get some: only that there are none. */
    brief?: boolean;
}) =>
    rows.length === 0 ? (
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
                <li key={row.tokenId}>
                    <Link
                        to={`/token/${row.tokenId}`}
                        data-testid="token-row"
                        data-token={row.tokenId}
                        aria-current={
                            row.tokenId === selected ? "true" : undefined
                        }
                        className={cn(
                            "hover:bg-muted/60 flex flex-wrap items-center gap-x-3 rounded-2xl px-3.5 py-2.5",
                            row.tokenId === selected && "bg-muted",
                        )}
                    >
                        <TokenIcon
                            tokenId={row.tokenId}
                            iconHash={tokenOf(wallet, row.tokenId)?.iconHash}
                            className="size-10 text-[15px]"
                        />
                        <div className="min-w-0 flex-1">
                            <div className="font-semibold">
                                <span data-testid="token-name">
                                    {tokenName(row.tokenId)}
                                </span>
                                {row.waiting && (
                                    <span
                                        aria-hidden
                                        className="ml-1.5 inline-block size-2 rounded-full bg-amber-400"
                                    />
                                )}
                            </div>
                            {tokenOf(wallet, row.tokenId)?.symbol && (
                                <div className="text-muted-foreground text-xs">
                                    Token #{row.tokenId}
                                </div>
                            )}
                            {tokenOf(wallet, row.tokenId)?.cancelled ? (
                                <div
                                    className="text-destructive text-xs"
                                    data-testid="token-row-cancelled"
                                >
                                    {CANCELLED}
                                </div>
                            ) : null}
                        </div>
                        <div className="text-right">
                            <div
                                className="font-semibold tabular-nums"
                                data-testid="token-amount"
                            >
                                {formatAmount(row.amount)}
                            </div>
                            {row.waiting && !row.toClaim && (
                                <div
                                    className="text-muted-foreground text-xs tabular-nums"
                                    data-testid="token-waiting"
                                >
                                    +{formatAmount(row.waiting)} waiting
                                </div>
                            )}
                            {row.held && (
                                <div className="text-muted-foreground text-xs tabular-nums">
                                    {formatAmount(row.held.amount)} held
                                    {row.held.by
                                        ? ` by ${row.held.by}`
                                        : " for you"}
                                </div>
                            )}
                        </div>
                        {/* Of a token not accepted yet: the amount above
                            is the user's own (0), and this line, the
                            row's whole width, says where the rest is and
                            what claims it. */}
                        {row.toClaim && (
                            <div
                                className="text-muted-foreground basis-full pl-[3.25rem] text-xs tabular-nums"
                                data-testid="token-waiting"
                            >
                                {row.toClaim}
                            </div>
                        )}
                    </Link>
                </li>
            ))}
        </ul>
    );
