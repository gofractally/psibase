import { useQuery, useQueryClient } from "@tanstack/react-query";
import { useEffect, useMemo } from "react";

import { useWallet } from "@/hooks/use-wallet";
import { type NetworkId, networkOfBridge } from "@/lib/bitcoin/networks";
import {
    type DepositPayment,
    type Overview,
    depositPayments,
    depositsInProgress,
    onBridgeNetwork,
} from "@/lib/bridge";
import { bridgePlugin } from "@/lib/bridge-plugin";
import { isMock } from "@/lib/keys-select";

export interface BridgeState {
    /** Undefined until the plugin has answered. */
    overview: Overview | undefined;
    error: Error | null;
    /** The Bitcoin network the bridge holds its bitcoin on, where the wallet knows it. */
    network: NetworkId | undefined;
    /** The wallet is looking at that network: bitcoin can be moved in and out. */
    sameNetwork: boolean;
    /** The wallet's payments to the account's deposit addresses that the bridge has not credited yet. */
    deposits: DepositPayment[];
    /** Reads the bridge again. */
    refresh: () => void;
}

const KEY = ["btc", "bridge"];

/**
 * What the bridge holds for the signed-in account, read through the app's
 * client plugin AS THAT ACCOUNT (`callAs`: a page that shows one account
 * never acts as another). It is read when the page opens, when the plugin
 * says something changed, and again whenever the wallet has looked at
 * Bitcoin (which is when a deposit's confirmations can have moved).
 */
export const useBridge = (): BridgeState => {
    const { status, network, scan } = useWallet();
    const queryClient = useQueryClient();
    const account = status?.account ?? null;
    const enabled = !isMock() && account !== null;

    const overviewQuery = useQuery({
        queryKey: [...KEY, "overview", account],
        queryFn: () => bridgePlugin().callAs(account, "overview", {}),
        enabled,
        staleTime: 5_000,
        retry: 1,
    });
    const overview = overviewQuery.data;

    useEffect(() => {
        if (!enabled) return;
        return bridgePlugin().on("changed", () => void queryClient.invalidateQueries({ queryKey: KEY }));
    }, [enabled, queryClient]);
    // The wallet looked at Bitcoin again: the bridge may have moved too.
    // (`scan` is a new record each time the wallet has looked.)
    useEffect(() => {
        if (enabled && scan !== undefined) void queryClient.invalidateQueries({ queryKey: KEY });
    }, [enabled, scan, queryClient]);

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
    const asked = payments.map((p) => `${p.txid}:${p.vout}`).join(",");
    const creditedQuery = useQuery({
        queryKey: [...KEY, "credited", account, asked],
        queryFn: () =>
            bridgePlugin().callAs(account, "credited", {
                outpoints: payments.map((p) => ({ txid: p.txid, vout: p.vout })),
            }),
        enabled: enabled && payments.length > 0,
        staleTime: 5_000,
        retry: 1,
    });

    return {
        overview,
        error: overviewQuery.error ?? creditedQuery.error,
        network: bridgeNetwork,
        sameNetwork,
        deposits: depositsInProgress(payments, creditedQuery.data),
        refresh: () => void queryClient.invalidateQueries({ queryKey: KEY }),
    };
};
