import { useMemo } from "react";

import { useLiveQuery } from "@/hooks/use-live-query";
import { useWallet } from "@/hooks/use-wallet";
import { bridgeQuery } from "@/generated/bridge.pql";
import { creditedQuery } from "@/generated/credited.pql";
import { type NetworkId, networkOfBridge } from "@/lib/bitcoin/networks";
import {
    type DepositPayment,
    type Overview,
    depositPayments,
    depositsInProgress,
    onBridgeNetwork,
    outpointOf,
} from "@/lib/bridge";
import { bridgePlugin } from "@/lib/bridge-plugin";
import { isMock } from "@/lib/keys-select";

export interface BridgeState {
    /** Undefined until the plugin has answered (or while it cannot). */
    overview: Overview | undefined;
    /** Why there is nothing to show, in the plugin's words; undefined: nothing failed. */
    error: string | undefined;
    /** The Bitcoin network the bridge holds its bitcoin on, where the wallet knows it. */
    network: NetworkId | undefined;
    /** The wallet is looking at that network: bitcoin can be moved in and out. */
    sameNetwork: boolean;
    /** The wallet's payments to the account's deposit addresses that the bridge has not credited yet. */
    deposits: DepositPayment[];
    /** Opens the page's queries anew: what "Try again" presses, and nothing else calls. */
    retry: () => void;
}

const NO_VARIABLES = {};

/**
 * What the bridge holds for the signed-in account: the answer of the page's
 * live query (src/queries/bridge.graphql), which the app's client plugin
 * answers at once and again whenever it changes. THIS HOOK READS NOTHING
 * AND DECIDES NOTHING ABOUT WHEN TO READ: it names the query, and joins the
 * answer with what the wallet half knows of Bitcoin (which of the wallet's
 * payments went to the account's deposit addresses; the bridge is asked,
 * by a second live query, which of those it has credited).
 */
export const useBridge = (): BridgeState => {
    const { status, network, scan } = useWallet();
    const account = status?.account ?? null;
    const enabled = !isMock() && account !== null;
    const plugin = enabled ? bridgePlugin() : undefined;

    const live = useLiveQuery(plugin, "bridge", bridgeQuery, enabled ? NO_VARIABLES : undefined, account);
    const overview = useMemo((): Overview | undefined => {
        const data = live.data;
        return data && data.bridge && data.mine ? { user: data.user, bridge: data.bridge, mine: data.mine } : undefined;
    }, [live.data]);

    const bridgeNetwork = overview?.bridge.ready ? networkOfBridge(overview.bridge.network) : undefined;
    const sameNetwork = onBridgeNetwork(network.id, bridgeNetwork);

    const payments = useMemo(
        () =>
            sameNetwork && scan && overview
                ? depositPayments(
                      scan.history,
                      overview.mine.addresses.map((a) => a.address),
                  )
                : [],
        [sameNetwork, scan, overview],
    );
    // (A new list only when the outputs asked about are others: the query is named by its variables.)
    const asked = payments.map(outpointOf).join(",");
    const outpoints = useMemo(() => (asked ? { outpoints: asked.split(",") } : undefined), [asked]);
    const credited = useLiveQuery(plugin, "credited", creditedQuery, outpoints, null);

    return {
        overview,
        error: live.error ?? credited.error,
        network: bridgeNetwork,
        sameNetwork,
        deposits: depositsInProgress(payments, credited.data?.credited),
        retry: () => {
            live.retry();
            credited.retry();
        },
    };
};
