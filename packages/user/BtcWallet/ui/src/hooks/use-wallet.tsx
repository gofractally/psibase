import { useQuery, useQueryClient } from "@tanstack/react-query";
import {
    type ReactNode,
    createContext,
    useCallback,
    useContext,
    useEffect,
    useMemo,
    useState,
} from "react";

import {
    type Account,
    type AccountType,
    accountFromXpub,
    accountPath,
} from "@/lib/bitcoin/accounts";
import type { Coins } from "@/lib/bitcoin/coins";
import { type ChainSource, Esplora } from "@/lib/bitcoin/esplora";
import { type FeeTier, feeTiers } from "@/lib/bitcoin/fees";
import {
    NETWORKS,
    type Network,
    type NetworkId,
    loadEndpoints,
    loadNetworkId,
    saveEndpoints,
    saveNetworkId,
} from "@/lib/bitcoin/networks";
import type { ScanResult } from "@/lib/bitcoin/scan";
import type { Draft, SignedTx } from "@/lib/bitcoin/tx";
import type { KeysStatus, WalletKeys } from "@/lib/keys";
import { getKeys } from "@/lib/keys-select";
import {
    type Unit,
    loadAccountType,
    loadReceiveIndex,
    loadUnit,
    saveAccountType,
    saveUnit,
} from "@/lib/prefs";

export interface WalletState {
    keys: WalletKeys;
    /** Undefined while the keys are being asked. */
    status: KeysStatus | undefined;
    statusError: Error | null;

    network: Network;
    setNetwork: (id: NetworkId) => void;
    accountType: AccountType;
    setAccountType: (type: AccountType) => void;
    unit: Unit;
    toggleUnit: () => void;
    endpoints: string[];
    /** Null goes back to the network's default endpoints. */
    setEndpoints: (network: NetworkId, urls: string[] | null) => void;

    /** The open account, once its xpub has arrived. */
    account: Account | undefined;
    accountError: Error | null;
    /** Fee estimates and broadcasting. */
    source: ChainSource;
    /**
     * The wallet's coins, kept by BDK: it builds payments. Undefined until
     * the library has loaded and the wallet is open.
     */
    coins: Coins | undefined;

    /** The wallet's coins and history, both kinds of address as one. */
    scan: ScanResult | undefined;
    scanning: boolean;
    refreshing: boolean;
    scanError: Error | null;
    refresh: () => void;

    fees: FeeTier[];
    /** False when the server gave no estimates and the tiers are the floor. */
    feesKnown: boolean;

    /** Record a payment this wallet just broadcast. */
    addPending: (signed: SignedTx, draft: Draft) => void;
}

const Ctx = createContext<WalletState | null>(null);

export const useWallet = (): WalletState => {
    const value = useContext(Ctx);
    if (!value) throw new Error("useWallet outside WalletProvider");
    return value;
};

export const WalletProvider = ({ children }: { children: ReactNode }) => {
    const keys = useMemo(() => getKeys(), []);
    const queryClient = useQueryClient();

    const [networkId, setNetworkId] = useState(loadNetworkId);
    const [accountType, setType] = useState(loadAccountType);
    const [unit, setUnit] = useState(loadUnit);
    const network = NETWORKS[networkId];
    const [endpoints, setEndpointsState] = useState(() =>
        loadEndpoints(networkId),
    );

    // The accent colour follows the network everywhere, menus included.
    useEffect(() => {
        document.documentElement.dataset.network = networkId;
    }, [networkId]);

    const setNetwork = useCallback((id: NetworkId) => {
        saveNetworkId(id);
        setNetworkId(id);
        setEndpointsState(loadEndpoints(id));
    }, []);
    const setAccountType = useCallback((type: AccountType) => {
        saveAccountType(type);
        setType(type);
    }, []);
    const toggleUnit = useCallback(
        () =>
            setUnit((u) => {
                const next = u === "btc" ? "sats" : "btc";
                saveUnit(next);
                return next;
            }),
        [],
    );
    const setEndpoints = useCallback(
        (id: NetworkId, urls: string[] | null) => {
            saveEndpoints(id, urls);
            if (id === networkId) setEndpointsState(loadEndpoints(id));
        },
        [networkId],
    );

    const statusQuery = useQuery({
        queryKey: ["btc", "keys-status"],
        queryFn: () => keys.status(),
        staleTime: 30_000,
        refetchOnWindowFocus: true,
    });
    const status = statusQuery.data;
    const usable = Boolean(status?.account && status.exists && status.unlocked);

    // The wallet is both kinds of address at once: one balance, one
    // history. `accountType` is only which kind is handed out to be paid
    // to, and where change goes.
    const xpubQuery = useQuery({
        queryKey: ["btc", "xpubs", status?.account, network.coinType],
        queryFn: async () => ({
            segwit: await keys.xpub(accountPath("segwit", network)),
            taproot: await keys.xpub(accountPath("taproot", network)),
        }),
        enabled: usable,
        staleTime: Infinity,
        retry: 1,
    });
    const xpubs = xpubQuery.data;
    const accounts = useMemo(
        () =>
            xpubs
                ? {
                      segwit: accountFromXpub("segwit", network, xpubs.segwit),
                      taproot: accountFromXpub("taproot", network, xpubs.taproot),
                  }
                : undefined,
        [xpubs, network],
    );
    const account = accounts?.[accountType];
    const xpub = xpubs ? `${xpubs.segwit}:${xpubs.taproot}` : undefined;

    const source = useMemo(() => new Esplora(endpoints), [endpoints]);

    // BDK, and the wallet's record from an earlier visit if there is one.
    // Loaded here, after the page is up and the keys have answered.
    const coinsQuery = useQuery({
        queryKey: ["btc", "coins", networkId, xpub],
        queryFn: async () =>
            (await import("@/lib/bitcoin/bdk-web")).openCoins(network, accounts!),
        enabled: accounts !== undefined,
        staleTime: Infinity,
        gcTime: Infinity,
        retry: 1,
    });
    const coins = coinsQuery.data;
    // What was known when the wallet was last open, shown until the
    // servers have answered.
    const remembered = useMemo(
        () => (coins?.restored ? coins.snapshot() : undefined),
        [coins],
    );

    const scanKey = useMemo(
        () => ["btc", "scan", networkId, xpub, endpoints],
        [networkId, xpub, endpoints],
    );
    const scanQuery = useQuery({
        queryKey: scanKey,
        queryFn: async () => {
            await coins!.sync(endpoints, {
                // An address on the Receive screen is watched from then on.
                shown: {
                    segwit: loadReceiveIndex(networkId, "segwit", xpubs!.segwit),
                    taproot: loadReceiveIndex(networkId, "taproot", xpubs!.taproot),
                },
            });
            return coins!.snapshot();
        },
        enabled: coins !== undefined && xpubs !== undefined,
        staleTime: 20_000,
        refetchInterval: 60_000,
        retry: 1,
    });

    const feesQuery = useQuery({
        queryKey: ["btc", "fees", networkId, endpoints],
        queryFn: () => source.feeEstimates(),
        enabled: usable,
        staleTime: 30_000,
        refetchInterval: 60_000,
        retry: 1,
    });
    const fees = useMemo(
        () => feeTiers(feesQuery.data ?? {}),
        [feesQuery.data],
    );

    const { refetch } = scanQuery;
    const addPending = useCallback(
        (signed: SignedTx, draft: Draft) => {
            if (!coins) return;
            // The wallets know it at once; keeping the record follows.
            void coins.sent(signed, draft);
            queryClient.setQueryData(scanKey, coins.snapshot());
            // Give the server a moment to index it, then look again.
            setTimeout(() => void refetch(), 4000);
        },
        [coins, queryClient, scanKey, refetch],
    );
    const scan = useMemo(() => {
        const all: ScanResult | undefined = scanQuery.data ?? remembered;
        if (!all) return undefined;
        // The next fresh addresses are those of the kind in use.
        const next = all.next[accountType];
        return { ...all, nextReceiveIndex: next.receive, nextChangeIndex: next.change };
    }, [scanQuery.data, remembered, accountType]);

    const refresh = useCallback(() => {
        void refetch();
        void queryClient.invalidateQueries({ queryKey: ["btc", "fees"] });
    }, [refetch, queryClient]);

    const value: WalletState = {
        keys,
        status,
        statusError: statusQuery.error,
        network,
        setNetwork,
        accountType,
        setAccountType,
        unit,
        toggleUnit,
        endpoints,
        setEndpoints,
        account,
        accountError: xpubQuery.error,
        source,
        coins,
        scan,
        scanning:
            usable &&
            scan === undefined &&
            !scanQuery.error &&
            !coinsQuery.error &&
            !xpubQuery.error,
        refreshing: scanQuery.isFetching,
        scanError: scanQuery.error ?? coinsQuery.error,
        refresh,
        fees,
        feesKnown: feesQuery.data !== undefined,
        addPending,
    };
    return <Ctx.Provider value={value}>{children}</Ctx.Provider>;
};
