import type { Wallet } from "@/lib/schemas";

import { Link } from "react-router-dom";

import { Actions } from "@/components/actions";
import { Panel, PanelHeading } from "@/components/screen";
import { TokenIcon } from "@/components/token-icon";

import { useWallet } from "@/hooks/use-wallet";
import { formatAmount, fromUnits, isZero, toUnits } from "@/lib/decimal";
import { listedBalances, tokenName, tokenOf } from "@/lib/wallet";

/** One token of the user's, with everything of theirs that is not in its balance. */
type Row = {
    tokenId: number;
    /** What they can spend; zero, written as the token writes it, if none. */
    amount: string;
    /** The total that waits for them to accept, if any. */
    waiting?: string;
    /** The total others hold for them, and who, if it is one holder. */
    held?: { amount: string; by?: string };
};

/** Adds decimal amounts of one token. */
const sum = (amounts: string[], precision: number) =>
    fromUnits(
        amounts.reduce((total, a) => total + (toUnits(a, precision) ?? 0n), 0n),
        precision,
    );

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
                row.waiting = sum(
                    waits.map((p) => p.amount),
                    precision,
                );
            }
            const holds = held.filter((h) => h.tokenId === tokenId);
            if (holds.length) {
                const holders = new Set(holds.map((h) => h.custodian));
                row.held = {
                    amount: sum(
                        holds.map((h) => h.amount),
                        precision,
                    ),
                    by: holders.size === 1 ? holds[0].custodian : undefined,
                };
            }
            return row;
        });
}

/**
 * The first screen answers "what do I have?": one row per token, and
 * anything waiting on a token shows on its row. The newest thing that
 * needs a decision is a banner; a token's own screen has the rest.
 */
export const Home = () => {
    const { user, wallet } = useWallet();
    const rows = tokenRows(wallet, user);
    const incoming = wallet.pending.filter((p) => p.debitor === user);
    const newest = incoming[incoming.length - 1];

    return (
        <div className="flex flex-1 flex-col">
            <div className="px-5 pb-3.5 pt-1.5">
                <div className="text-muted-foreground text-[13px]">{user}</div>
                <div className="my-1 text-3xl font-bold tracking-tight">
                    {rows.length === 1 ? "1 token" : `${rows.length} tokens`}
                </div>
                <div className="text-muted-foreground text-[13px]">
                    {incoming.length === 0
                        ? "Nothing is waiting for you"
                        : incoming.length === 1
                          ? "1 transfer waiting for you"
                          : `${incoming.length} transfers waiting for you`}
                </div>
            </div>
            <Actions />
            {newest && (
                <Link
                    to={`/token/${newest.tokenId}`}
                    data-testid="banner"
                    className="mx-4 mb-3 block rounded-2xl border border-amber-500/40 bg-amber-500/10 px-3.5 py-2.5 text-[13px] text-amber-700 dark:text-amber-300"
                >
                    <b className="text-foreground">
                        {newest.creditor} sent you{" "}
                        {formatAmount(newest.amount)}{" "}
                        {tokenName(newest.tokenId)}
                    </b>
                    {newest.memo && <> · “{newest.memo}”</>}
                    <br />
                    Tap to accept or decline
                    {incoming.length > 1 &&
                        `. ${incoming.length - 1} more ${incoming.length === 2 ? "is" : "are"} waiting.`}
                </Link>
            )}
            <Panel data-testid="your-tokens">
                <PanelHeading>Your tokens</PanelHeading>
                {rows.length === 0 ? (
                    <div className="px-6 py-8 text-center">
                        <p className="font-medium">You have no tokens yet</p>
                        <p className="text-muted-foreground mx-auto mt-1 max-w-sm text-sm">
                            To receive some, give the sender your account
                            name, <span className="font-mono">{user}</span>,
                            or send them a request.
                        </p>
                    </div>
                ) : (
                    <ul>
                        {rows.map((row) => (
                            <li key={row.tokenId}>
                                <Link
                                    to={`/token/${row.tokenId}`}
                                    data-testid="token-row"
                                    data-token={row.tokenId}
                                    className="hover:bg-muted/60 flex items-center gap-3 rounded-2xl px-3.5 py-2.5"
                                >
                                    <TokenIcon
                                        tokenId={row.tokenId}
                                        iconHash={
                                            tokenOf(wallet, row.tokenId)
                                                ?.iconHash
                                        }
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
                                        {tokenOf(wallet, row.tokenId)
                                            ?.symbol && (
                                            <div className="text-muted-foreground text-xs">
                                                Token #{row.tokenId}
                                            </div>
                                        )}
                                    </div>
                                    <div className="text-right">
                                        <div
                                            className="font-semibold tabular-nums"
                                            data-testid="token-amount"
                                        >
                                            {formatAmount(row.amount)}
                                        </div>
                                        {row.waiting && (
                                            <div className="text-muted-foreground text-xs tabular-nums">
                                                +{formatAmount(row.waiting)}{" "}
                                                waiting
                                            </div>
                                        )}
                                        {row.held && (
                                            <div className="text-muted-foreground text-xs tabular-nums">
                                                {formatAmount(row.held.amount)}{" "}
                                                held
                                                {row.held.by
                                                    ? ` by ${row.held.by}`
                                                    : " for you"}
                                            </div>
                                        )}
                                    </div>
                                </Link>
                            </li>
                        ))}
                    </ul>
                )}
            </Panel>
        </div>
    );
};
