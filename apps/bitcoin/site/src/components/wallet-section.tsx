import { ArrowDownLeft, ArrowUpRight, Clock, Loader2, RefreshCw } from "lucide-react";
import { Link } from "react-router-dom";

import { useWallet } from "@/hooks/use-wallet";
import { formatBtc, formatSats } from "@/lib/bitcoin/format";
import { amountText, searchStepText, unitLabel } from "@/lib/words";

import { cn } from "@shared/lib/utils";
import { Button } from "@shared/shadcn/ui/button";

import { Activity } from "./activity";
import { BackupReminder } from "./backup-reminder";
import { InfoNote, NetworkBadge, PartHeading, PrimaryButton, SecondaryButton } from "./ui";

/**
 * THE WALLET: a person's own bitcoin, whose keys are in their vault. The
 * balance with the two things to do with it on one line, then the activity.
 * It is the Wallet screen, whole: what the bridge holds is another screen,
 * so that the two holdings are never read as one.
 */
export const WalletSection = () => {
    const { network, unit, toggleUnit, scan, searched, searching, searchStep, refreshing, refresh } = useWallet();
    const other = unit === "btc" ? "sats" : "btc";
    const balance = scan?.balance;

    return (
        <section aria-labelledby="wallet-heading" id="wallet" data-testid="wallet">
            <div className="px-5 pt-6 lg:px-8">
                <PartHeading
                    id="wallet-heading"
                    title="Wallet"
                    lede={`bitcoin on ${network.name}, spent only by your keys`}
                    info={
                        <InfoNote label="About your wallet" more="/about#wallet" testId="wallet-info">
                            <p>
                                Bitcoin on the Bitcoin network itself ({network.name}). Its keys are in your vault: only you can
                                spend it, and nobody on this network can move, freeze or recover it.
                            </p>
                            <p>What the Bridge screen shows is a different thing: a token here, held by others.</p>
                        </InfoNote>
                    }
                />
                <div className="mt-4 flex flex-wrap items-center gap-x-6 gap-y-4">
                    <div className="min-w-0 flex-1">
                        <div className="text-muted-foreground flex items-center gap-2 text-sm">
                            Balance
                            <NetworkBadge network={network} />
                            <Button
                                variant="ghost"
                                size="icon"
                                className="size-7 rounded-lg"
                                onClick={refresh}
                                disabled={refreshing}
                                aria-label="Refresh"
                                data-testid="refresh"
                            >
                                <RefreshCw className={cn("size-3.5", refreshing && "animate-spin")} />
                            </Button>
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
                                    <span className="text-4xl font-semibold tracking-tight">
                                        {unit === "btc" ? formatBtc(balance.total) : formatSats(balance.total)}
                                    </span>{" "}
                                    <span className="text-muted-foreground ml-1 text-lg font-medium">{unitLabel(network, unit)}</span>
                                </button>
                                {!searched && (
                                    <p className="text-muted-foreground mt-2 flex items-center gap-2 text-sm" data-testid="looking">
                                        {searching ? (
                                            <>
                                                <Loader2 className="size-4 shrink-0 animate-spin" />
                                                Found so far. Still looking for more…
                                            </>
                                        ) : (
                                            "Found so far. Not every address could be checked."
                                        )}
                                    </p>
                                )}
                                {balance.pending > 0n && (
                                    <p className="figures mt-2 inline-flex items-center gap-1.5 rounded-full bg-amber-500/10 px-2.5 py-1 text-xs font-medium text-amber-700 dark:text-amber-300">
                                        <Clock className="size-3.5" />
                                        {amountText(balance.pending, network, unit)} pending confirmation
                                    </p>
                                )}
                            </>
                        ) : searching ? (
                            // Not a figure: nothing found yet is not an empty wallet.
                            <div className="mt-2" aria-live="polite" data-testid="looking">
                                <p className="flex items-center gap-2 text-xl font-medium">
                                    <Loader2 className="text-muted-foreground size-5 shrink-0 animate-spin" />
                                    Looking for your payments…
                                </p>
                                <p className="text-muted-foreground mt-1 text-sm">{searchStepText(searchStep)}</p>
                            </div>
                        ) : (
                            <p className="text-muted-foreground mt-2 text-sm">Balance unavailable.</p>
                        )}
                    </div>
                    <div className="grid w-full max-w-sm grid-cols-2 gap-3 sm:w-auto">
                        <PrimaryButton asChild>
                            <Link to="/send" data-testid="send">
                                <ArrowUpRight className="size-5" />
                                Send
                            </Link>
                        </PrimaryButton>
                        <SecondaryButton asChild>
                            <Link to="/receive" data-testid="receive">
                                <ArrowDownLeft className="size-5" />
                                Receive
                            </Link>
                        </SecondaryButton>
                    </div>
                </div>
            </div>
            <BackupReminder />
            <Activity />
        </section>
    );
};
