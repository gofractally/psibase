import { ArrowDownToLine, ArrowUpFromLine } from "lucide-react";
import { useState } from "react";
import { Link } from "react-router-dom";

import { useBridge } from "@/hooks/use-bridge";
import { useWallet } from "@/hooks/use-wallet";
import { formatBtc } from "@/lib/bitcoin/format";
import { NETWORKS } from "@/lib/bitcoin/networks";
import {
    bridgeNetworkName,
    depositProgressText,
    relayText,
    withdrawalProgressText,
} from "@/lib/bridge";
import { bridgePlugin, u64Arg } from "@/lib/bridge-plugin";
import { relativeTime } from "@/lib/words";

import { Button } from "@shared/shadcn/ui/button";

import { Notice, PrimaryButton, SecondaryButton } from "./ui";

const headingClass = "text-muted-foreground text-xs font-semibold uppercase tracking-wider";

/**
 * THE BRIDGE: bitcoin that three signers hold (two must sign), which is a
 * token on this network. What it holds for the account, the two ways to
 * move bitcoin, what is on its way, and how current its view of Bitcoin is.
 */
export const BridgeSection = () => {
    const { status, network, setNetwork } = useWallet();
    const bridge = useBridge();
    const { overview } = bridge;
    const state = overview?.bridge;
    const [cancelling, setCancelling] = useState<bigint>();
    const [cancelError, setCancelError] = useState<string>();

    // A withdrawal that is in no batch yet is taken back: one transaction,
    // and what was set aside for it is held for the account again. (The
    // list below is the plugin's answer: the row leaves it when the chain
    // has said so, and nothing is read here.)
    const cancel = async (request: bigint) => {
        setCancelError(undefined);
        setCancelling(request);
        try {
            await bridgePlugin().callAs(status?.account ?? null, "cancel", { request: u64Arg(request) });
        } catch (e) {
            setCancelError(e instanceof Error ? e.message : String(e));
        } finally {
            setCancelling(undefined);
        }
    };

    return (
        <section aria-labelledby="bridge-heading" id="bridge" data-testid="bridge" className="border-t px-5 pb-12 pt-6 lg:px-8">
            <h2 id="bridge-heading" className={headingClass}>
                Bridge{" "}
                <span className="ml-1 font-normal normal-case tracking-normal">
                    bitcoin held 2-of-3, a token on this network
                </span>
            </h2>

            {bridge.error && !overview ? (
                <Notice
                    tone="error"
                    title="The bridge could not be read"
                    className="mt-4"
                    action={
                        <Button variant="outline" onClick={bridge.retry} data-testid="bridge-retry">
                            Try again
                        </Button>
                    }
                >
                    {bridge.error}
                </Notice>
            ) : !state ? (
                <p className="text-muted-foreground mt-4 text-sm" aria-busy>
                    Reading the bridge…
                </p>
            ) : !state.ready ? (
                <p className="text-muted-foreground mt-4 text-sm" data-testid="bridge-not-set-up">
                    The bridge is not set up on this network yet.
                </p>
            ) : (
                <>
                    <div className="mt-4 flex flex-wrap items-baseline gap-x-3 gap-y-1">
                        <span className="text-muted-foreground text-sm">On this network</span>
                        <span className="figures text-2xl font-semibold tracking-tight" data-testid="bridge-held">
                            {formatBtc(overview.mine.held)}{" "}
                            <span className="text-muted-foreground ml-0.5 text-base font-medium">BTC</span>
                        </span>
                        <span className="text-muted-foreground text-sm">held for you</span>
                    </div>

                    {(state.paused || state.relayPaused) && (
                        <Notice tone="warn" title="The bridge is stopped" className="mt-4">
                            {state.reason || "Nothing can be moved in or out until it runs again."}
                        </Notice>
                    )}

                    {bridge.sameNetwork ? (
                        <div className="mt-5 grid max-w-xl grid-cols-2 gap-3">
                            <PrimaryButton asChild>
                                <Link to="/bridge/in" data-testid="move-in">
                                    <ArrowDownToLine className="size-5" />
                                    Move bitcoin in
                                </Link>
                            </PrimaryButton>
                            <SecondaryButton asChild>
                                <Link to="/bridge/out" data-testid="move-out">
                                    <ArrowUpFromLine className="size-5" />
                                    Move bitcoin out
                                </Link>
                            </SecondaryButton>
                        </div>
                    ) : (
                        <div className="mt-4 max-w-xl" data-testid="bridge-other-network">
                        <Notice
                            action={
                                bridge.network && (
                                    <Button variant="outline" onClick={() => setNetwork(bridge.network!)}>
                                        Switch the wallet to {NETWORKS[bridge.network].name}
                                    </Button>
                                )
                            }
                        >
                            This network&apos;s bridge holds its bitcoin on {bridgeNetworkName(state.network)}. Your wallet is
                            looking at {network.name}, so nothing can be moved in or out from here.
                        </Notice>
                        </div>
                    )}

                    <h3 className={`${headingClass} mt-8`}>In progress</h3>
                    {bridge.deposits.length === 0 && overview.mine.withdrawals.length === 0 ? (
                        <p className="text-muted-foreground mt-2 text-sm" data-testid="nothing-in-progress">
                            Nothing is on its way.
                        </p>
                    ) : (
                        <ul className="mt-2 max-w-xl divide-y" data-testid="in-progress">
                            {bridge.deposits.map((d) => (
                                <li key={`${d.txid}:${d.vout}`} className="flex flex-wrap items-baseline gap-x-4 py-2.5 text-sm" data-kind="deposit">
                                    <span className="w-20 font-medium">Deposit</span>
                                    <span className="figures w-28">{formatBtc(d.sats)}</span>
                                    <span className="text-muted-foreground">{depositProgressText(d.confirmations, state.required)}</span>
                                </li>
                            ))}
                            {overview.mine.withdrawals.map((w) => (
                                <li key={w.id.toString()} className="flex flex-wrap items-baseline gap-x-4 py-2.5 text-sm" data-kind="withdraw">
                                    <span className="w-20 font-medium">Withdraw</span>
                                    <span className="figures w-28">{formatBtc(w.amount)}</span>
                                    <span className="text-muted-foreground">{withdrawalProgressText(w)}</span>
                                    {w.canCancel && (
                                        <Button
                                            variant="outline"
                                            size="sm"
                                            className="ml-auto h-7 rounded-lg"
                                            disabled={cancelling !== undefined}
                                            onClick={() => void cancel(w.id)}
                                            data-testid="cancel-withdrawal"
                                        >
                                            {cancelling === w.id ? "Cancelling…" : "Cancel"}
                                        </Button>
                                    )}
                                </li>
                            ))}
                        </ul>
                    )}

                    {cancelError && (
                        <Notice tone="error" title="It was not cancelled" className="mt-3 max-w-xl">
                            {cancelError}
                        </Notice>
                    )}

                    <p className="text-muted-foreground mt-6 text-sm" data-testid="relay">
                        Relay: {relayText(state, relativeTime)}
                    </p>
                </>
            )}
        </section>
    );
};
