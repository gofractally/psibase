import { ArrowDownLeft, ArrowUpRight, Inbox, Loader2, Repeat2 } from "lucide-react";
import { Link } from "react-router-dom";

import { useWallet } from "@/hooks/use-wallet";
import { shorten } from "@/lib/bitcoin/format";
import type { WalletTx } from "@/lib/bitcoin/scan";
import { confirmationsText, relativeTime, searchStepText } from "@/lib/words";

import { cn } from "@shared/lib/utils";
import { Button } from "@shared/shadcn/ui/button";

import { Amount, Notice, PrimaryButton } from "./ui";

export const DIRECTION = {
    received: { label: "Received", Icon: ArrowDownLeft, from: "from" },
    sent: { label: "Sent", Icon: ArrowUpRight, from: "to" },
    self: { label: "Moved within wallet", Icon: Repeat2, from: "to" },
} as const;

export const DirectionIcon = ({
    tx,
    className,
}: {
    tx: Pick<WalletTx, "direction" | "confirmed">;
    className?: string;
}) => {
    const { Icon } = DIRECTION[tx.direction];
    return (
        <span
            className={cn(
                "flex size-10 shrink-0 items-center justify-center rounded-full",
                tx.direction === "received"
                    ? "bg-emerald-500/15 text-emerald-600 dark:text-emerald-400"
                    : "bg-muted text-foreground",
                !tx.confirmed && "opacity-70",
                className,
            )}
        >
            <Icon className="size-5" />
        </span>
    );
};

/** The amount a history line leads with, signed as it changed the balance. */
export const headline = (tx: WalletTx): bigint =>
    tx.direction === "received"
        ? tx.amount
        : tx.direction === "sent"
          ? -tx.amount
          : -tx.fee;

const ActivityRow = ({ tx }: { tx: WalletTx }) => {
    const { network, unit } = useWallet();
    const d = DIRECTION[tx.direction];
    return (
        <li>
            <Link
                to={`/tx/${tx.txid}`}
                className="hover:bg-muted/60 focus-visible:ring-ring/60 flex items-center gap-3 rounded-2xl px-3 py-3 outline-none focus-visible:ring-2"
            >
                <DirectionIcon tx={tx} />
                <span className="min-w-0 flex-1">
                    <span className="block truncate">
                        <span className="font-medium">{d.label}</span>
                        <span className="text-muted-foreground text-sm">
                            {" · "}
                            {tx.time ? relativeTime(tx.time) : "just now"}
                        </span>
                    </span>
                    <span className="text-muted-foreground block truncate font-mono text-[13px]">
                        {tx.counterparty && tx.direction !== "self"
                            ? `${d.from} ${shorten(tx.counterparty, 8, 5)}`
                            : shorten(tx.txid, 8, 5)}
                    </span>
                </span>
                <span className="shrink-0 text-right">
                    <Amount
                        sats={headline(tx)}
                        network={network}
                        unit={unit}
                        sign
                        className={cn(
                            "block font-medium",
                            tx.direction === "received" &&
                                "text-emerald-600 dark:text-emerald-400",
                        )}
                    />
                    <span
                        className={cn(
                            "block text-sm",
                            tx.confirmed
                                ? "text-muted-foreground"
                                : "font-medium text-amber-600 dark:text-amber-400",
                        )}
                    >
                        {confirmationsText(tx.confirmations)}
                    </span>
                </span>
            </Link>
        </li>
    );
};

const Empty = () => {
    const { network } = useWallet();
    return (
        <div className="flex flex-col items-center px-6 py-14 text-center">
            <div className="bg-muted text-muted-foreground mb-5 flex size-14 items-center justify-center rounded-2xl">
                <Inbox className="size-7" />
            </div>
            <h3 className="text-lg font-semibold">No activity yet</h3>
            <p className="text-muted-foreground mt-1.5 max-w-xs text-sm leading-relaxed">
                Payments you receive and send will be listed here.
            </p>
            <PrimaryButton asChild className="mt-6">
                <Link to="/receive">
                    <ArrowDownLeft className="size-5" />
                    Receive your first bitcoin
                </Link>
            </PrimaryButton>
            {network.isTest && network.faucet && (
                <p className="text-muted-foreground mt-6 max-w-xs text-sm leading-relaxed">
                    {network.name} coins are for testing and have no value. A
                    faucet may give you some:{" "}
                    <a
                        href={network.faucet}
                        target="_blank"
                        rel="noreferrer noopener"
                        className="text-foreground underline underline-offset-2"
                    >
                        {new URL(network.faucet).host}
                        {new URL(network.faucet).pathname.replace(/\/$/, "")}
                    </a>
                </p>
            )}
        </div>
    );
};

/** The account's history, newest first; or why there is none to show. */
export const Activity = () => {
    const wallet = useWallet();
    const { scan, searched, searching, searchStep, refresh, refreshing } = wallet;
    // Without the account's public key there is nothing to look up at all.
    const scanError = wallet.accountError ?? wallet.scanError;
    return (
        <section aria-labelledby="activity-heading" className="px-2 pb-10 lg:px-5">
            <h2
                id="activity-heading"
                className="text-muted-foreground px-3 pb-1 pt-5 text-xs font-semibold uppercase tracking-wider lg:pt-8"
            >
                Activity
            </h2>
            {scanError && (
                <Notice
                    tone="error"
                    title="Could not load your wallet"
                    className="mx-3 my-3"
                    action={
                        <Button
                            variant="outline"
                            onClick={refresh}
                            disabled={refreshing}
                        >
                            Try again
                        </Button>
                    }
                >
                    {scanError.message}
                </Notice>
            )}
            {scan && scan.history.length > 0 ? (
                <ul>
                    {scan.history.map((tx) => (
                        <ActivityRow key={tx.txid} tx={tx} />
                    ))}
                </ul>
            ) : scan && searched ? (
                <Empty />
            ) : null}
            {searching && (
                // The first search of a wallet: what is found is listed
                // above as it comes; the rest of the wallet is usable.
                <div
                    className="text-muted-foreground flex items-start gap-3 px-3 py-6 text-sm"
                    aria-live="polite"
                    data-testid="looking-activity"
                >
                    <Loader2 className="mt-0.5 size-4 shrink-0 animate-spin" />
                    <p className="leading-relaxed">
                        <span className="text-foreground font-medium">
                            Looking for your payments…
                        </span>
                        <br />
                        {searchStepText(searchStep)}. This takes a little
                        while the first time; you can already{" "}
                        <Link to="/receive" className="text-foreground underline underline-offset-2">
                            receive
                        </Link>
                        .
                    </p>
                </div>
            )}
        </section>
    );
};
