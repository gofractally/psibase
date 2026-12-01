import { ArrowDownLeft, ArrowUpRight, Clock, RefreshCw } from "lucide-react";
import { Link } from "react-router-dom";

import { useWallet } from "@/hooks/use-wallet";
import { ACCOUNT_TYPES, type AccountType } from "@/lib/bitcoin/accounts";
import { formatBtc, formatSats } from "@/lib/bitcoin/format";
import { amountText, unitLabel } from "@/lib/words";

import { cn } from "@shared/lib/utils";
import { Button } from "@shared/shadcn/ui/button";
import { Skeleton } from "@shared/shadcn/ui/skeleton";

import { NetworkBadge, PrimaryButton, SecondaryButton, Segmented } from "./ui";

const ACCOUNT_OPTIONS = (Object.keys(ACCOUNT_TYPES) as AccountType[]).map(
    (value) => ({ value, label: ACCOUNT_TYPES[value].label }),
);

/**
 * The top of the wallet: which account, how much is in it, and the two
 * things to do with it. The first screen on a phone; the left column on a
 * wide window.
 */
export const Overview = () => {
    const {
        network,
        accountType,
        setAccountType,
        unit,
        toggleUnit,
        scan,
        scanError,
        refreshing,
        refresh,
    } = useWallet();
    const other = unit === "btc" ? "sats" : "btc";
    const balance = scan?.balance;

    return (
        <div className="space-y-6">
            <div className="flex items-center justify-between gap-2">
                <Segmented
                    label="Account type"
                    value={accountType}
                    onChange={setAccountType}
                    options={ACCOUNT_OPTIONS}
                />
                <Button
                    variant="ghost"
                    size="icon-lg"
                    className="rounded-xl"
                    onClick={refresh}
                    disabled={refreshing}
                    aria-label="Refresh balance and activity"
                >
                    <RefreshCw
                        className={cn("size-4", refreshing && "animate-spin")}
                    />
                </Button>
            </div>

            <div>
                <div className="text-muted-foreground flex items-center gap-2 text-sm">
                    Balance
                    <NetworkBadge network={network} />
                </div>
                {balance ? (
                    <>
                        <button
                            type="button"
                            onClick={toggleUnit}
                            title={`Show in ${unitLabel(network, other)}`}
                            aria-label={`Balance ${amountText(balance.total, network, unit)}. Show in ${unitLabel(network, other)}.`}
                            className="focus-visible:ring-ring/60 figures -mx-1 mt-1 block rounded-lg px-1 text-left outline-none focus-visible:ring-2"
                            data-testid="balance"
                        >
                            <span className="text-4xl font-semibold tracking-tight sm:text-[2.75rem] sm:leading-none">
                                {unit === "btc"
                                    ? formatBtc(balance.total)
                                    : formatSats(balance.total)}
                            </span>
                            <span className="text-muted-foreground ml-2 text-lg font-medium">
                                {unitLabel(network, unit)}
                            </span>
                        </button>
                        <p className="text-muted-foreground figures mt-1 text-sm">
                            {amountText(balance.total, network, other)}
                        </p>
                        {balance.pending > 0n && (
                            <p className="figures mt-3 inline-flex items-center gap-1.5 rounded-full bg-amber-500/10 px-2.5 py-1 text-xs font-medium text-amber-700 dark:text-amber-300">
                                <Clock className="size-3.5" />
                                {amountText(balance.pending, network, unit)}{" "}
                                pending confirmation
                            </p>
                        )}
                    </>
                ) : scanError ? (
                    <p className="text-muted-foreground mt-2 text-sm">
                        Balance unavailable.
                    </p>
                ) : (
                    <div className="mt-2 space-y-2" aria-busy aria-label="Loading balance">
                        <Skeleton className="h-11 w-56" />
                        <Skeleton className="h-4 w-32" />
                    </div>
                )}
            </div>

            <div className="grid grid-cols-2 gap-3">
                <PrimaryButton asChild>
                    <Link to="/send">
                        <ArrowUpRight className="size-5" />
                        Send
                    </Link>
                </PrimaryButton>
                <SecondaryButton asChild>
                    <Link to="/receive">
                        <ArrowDownLeft className="size-5" />
                        Receive
                    </Link>
                </SecondaryButton>
            </div>
        </div>
    );
};
