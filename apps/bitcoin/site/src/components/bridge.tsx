import { ArrowDownToLine, ArrowUpFromLine, RefreshCw } from "lucide-react";
import { useState } from "react";
import { Link } from "react-router-dom";

import { useBridge } from "@/hooks/use-bridge";
import { useOwnProofs } from "@/hooks/use-own-proofs";
import { useWallet } from "@/hooks/use-wallet";
import { formatBtc } from "@/lib/bitcoin/format";
import { NETWORKS } from "@/lib/bitcoin/networks";
import {
    BRIDGE_UNIT,
    bridgeNetworkName,
    depositProgressText,
    outpointOf,
    relayText,
    withdrawalProgressText,
} from "@/lib/bridge";
import { bridgePlugin, u64Arg } from "@/lib/bridge-plugin";
import { batchKey, batchStateText, payoutButtonText, payoutKey, payoutStateText, proofButtonText, proofStateText } from "@/lib/proofs";
import { clockTime, relativeTime } from "@/lib/words";

import { cn } from "@shared/lib/utils";
import { Button } from "@shared/shadcn/ui/button";

import { InfoNote, Notice, PartHeading, PrimaryButton, SecondaryButton } from "./ui";

const headingClass = "text-muted-foreground text-xs font-semibold uppercase tracking-wider";

/**
 * THE BRIDGE: bitcoin that three signers hold (two must sign), which is a
 * token on this network. What it holds for the account, the two ways to
 * move bitcoin, what is on its way, and how current its view of Bitcoin is.
 * It is the Bridge screen, whole: its figure is written in the token's own
 * unit and marked a token, so that it is never read as the wallet's.
 */
export const BridgeSection = () => {
    const { status, network, setNetwork, refresh, refreshing } = useWallet();
    const bridge = useBridge();
    const proofs = useOwnProofs();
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
        <section aria-labelledby="bridge-heading" id="bridge" data-testid="bridge" className="px-5 pb-12 pt-6 lg:px-8">
            <PartHeading
                id="bridge-heading"
                title="Bridge"
                lede="a token on this network, backed by bitcoin three signers hold"
                info={
                    <InfoNote label="About the bridge" more="/about#bridge" testId="bridge-info">
                        <p>
                            A token on this network, not bitcoin in your wallet. Each unit is a claim on one satoshi that the
                            bridge&apos;s three signers hold on Bitcoin; two of them must sign to pay it out.
                        </p>
                        <p>It moves with your account here, not with your Bitcoin keys.</p>
                        <p>
                            The bridge holds it for you. To pay or bid with it on this network, accept the token {BRIDGE_UNIT} in
                            the network&apos;s Wallet app and take it into your balance there.
                        </p>
                    </InfoNote>
                }
            />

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
                        <span className="figures text-4xl font-semibold tracking-tight" data-testid="bridge-held">
                            {formatBtc(overview.mine.held)}{" "}
                            <span className="text-muted-foreground ml-1 text-lg font-medium">{BRIDGE_UNIT}</span>
                        </span>
                        <span className="bg-muted text-muted-foreground rounded-full px-2.5 py-0.5 text-xs font-medium">token</span>
                        <span className="text-muted-foreground text-sm">held for you</span>
                    </div>
                    <p className="text-muted-foreground mt-2 text-sm" data-testid="bridge-backing">
                        Backed by bitcoin on{" "}
                        <span className={bridge.network && NETWORKS[bridge.network].isTest ? "font-medium text-[var(--net)]" : "font-medium"}>
                            {bridgeNetworkName(state.network)}
                        </span>
                        , paid out by 2 of 3 signers.
                    </p>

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

                    <div className="mt-8 flex items-center gap-1.5">
                        <h3 className={headingClass}>In progress</h3>
                        {bridge.sameNetwork && (
                            // (A deposit's confirmations are Bitcoin's, which the wallet reads: this has the WALLET
                            // look at Bitcoin again. Nothing of the bridge is asked by it.)
                            <Button
                                variant="ghost"
                                size="icon"
                                className="size-7 rounded-lg"
                                onClick={refresh}
                                disabled={refreshing}
                                aria-label="Look at Bitcoin again"
                                title="Look at Bitcoin again"
                                data-testid="bridge-refresh"
                            >
                                <RefreshCw className={cn("size-3.5", refreshing && "animate-spin")} />
                            </Button>
                        )}
                    </div>
                    {bridge.deposits.length === 0 && overview.mine.withdrawals.length === 0 ? (
                        <p className="text-muted-foreground mt-2 text-sm" data-testid="nothing-in-progress">
                            Nothing is on its way.
                        </p>
                    ) : (
                        <ul className="mt-2 max-w-xl divide-y" data-testid="in-progress">
                            {bridge.deposits.map((d) => {
                                // Deep enough on Bitcoin: what is left is its proof here, which waits for the
                                // person's press (a transaction on their fuel), unless they switched on that this
                                // page sends it without asking (hooks/use-own-proofs.tsx).
                                const deep = d.confirmations >= state.required;
                                const proof = proofs.states[outpointOf(d)];
                                return (
                                    <li key={outpointOf(d)} className="flex flex-wrap items-baseline gap-x-4 py-2.5 text-sm" data-kind="deposit">
                                        <span className="w-20 font-medium">Deposit</span>
                                        <span className="figures w-28">{formatBtc(d.sats)}</span>
                                        <span className="text-muted-foreground" data-testid="deposit-progress">
                                            {depositProgressText(d.confirmations, state.required, deep ? proofStateText(proof, proofs.own) : undefined)}
                                        </span>
                                        {deep && bridge.sameNetwork && proof?.kind !== "working" && (!proofs.own || proof !== undefined) && (
                                            <Button
                                                variant="outline"
                                                size="sm"
                                                className="ml-auto h-7 rounded-lg"
                                                disabled={proofs.busy}
                                                onClick={() => proofs.prove(d)}
                                                data-testid="prove-deposit"
                                            >
                                                {proofButtonText(proof)}
                                            </Button>
                                        )}
                                    </li>
                                );
                            })}
                            {overview.mine.withdrawals.map((w) => {
                                // Signed by two: the payment is whole. Sending it to Bitcoin and proving it
                                // here each wait for the person's press, the oldest batch first, unless they
                                // switched on that this page does both without asking (hooks/use-own-proofs.tsx).
                                const mine = w.status === 1 && w.signed >= 2 && proofs.payout?.batch === w.batch;
                                const payout = mine ? proofs.states[payoutKey(w.batch)] : undefined;
                                // Waiting for its batch: from the time the bridge named, the batch is started at
                                // the person's press, or by the app's plugin where they allowed it background
                                // transactions in their client (the account's oldest such withdrawal).
                                const next = w.status === 0 && proofs.queued?.id === BigInt(w.id);
                                const making = next ? proofs.states[batchKey(BigInt(w.id))] : undefined;
                                return (
                                    <li key={w.id.toString()} className="flex flex-wrap items-baseline gap-x-4 py-2.5 text-sm" data-kind="withdraw">
                                        <span className="w-20 font-medium">Withdraw</span>
                                        <span className="figures w-28">{formatBtc(w.amount)}</span>
                                        <span className="text-muted-foreground" data-testid="withdraw-progress">
                                            {withdrawalProgressText(
                                                w,
                                                mine ? payoutStateText(payout, proofs.own) : undefined,
                                                next && proofs.queued
                                                    ? batchStateText(making, proofs.background, proofs.startSaid, proofs.queued.due, proofs.due, clockTime)
                                                    : undefined,
                                            )}
                                        </span>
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
                                        {next && proofs.due && making?.kind !== "working" && (
                                            <Button
                                                variant="outline"
                                                size="sm"
                                                className="h-7 rounded-lg"
                                                disabled={proofs.busy}
                                                onClick={proofs.start}
                                                data-testid="make-batch"
                                            >
                                                {making?.kind === "failed" ? "Try again" : "Start it now"}
                                            </Button>
                                        )}
                                        {mine && bridge.sameNetwork && payout?.kind !== "working" && (!proofs.own || payout !== undefined) && (
                                            <Button
                                                variant="outline"
                                                size="sm"
                                                className="ml-auto h-7 rounded-lg"
                                                disabled={proofs.busy}
                                                onClick={proofs.settle}
                                                data-testid="settle-payout"
                                            >
                                                {payoutButtonText(payout)}
                                            </Button>
                                        )}
                                    </li>
                                );
                            })}
                        </ul>
                    )}

                    {cancelError && (
                        <Notice tone="error" title="It was not cancelled" className="mt-3 max-w-xl">
                            {cancelError}
                        </Notice>
                    )}

                    <p className="text-muted-foreground mt-6 text-sm">
                        <span data-testid="relay">Relay: {relayText(state, relativeTime)}</span>{" "}
                        <Link to="/relay" className="text-foreground ml-1 underline underline-offset-4" data-testid="relay-link">
                            Headers
                        </Link>
                    </p>
                </>
            )}
        </section>
    );
};
