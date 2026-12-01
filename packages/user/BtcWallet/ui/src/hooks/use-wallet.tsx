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
import {
    type LocalPending,
    type ScanResult,
    recentlyEmpty,
    scanAccounts,
    withLocalPending,
} from "@/lib/bitcoin/scan";
import type { KeysStatus, WalletKeys } from "@/lib/keys";
import { getKeys } from "@/lib/keys-select";
import {
    type Unit,
    loadAccountType,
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
    source: ChainSource;

    /** The account's coins and history, with just-sent payments applied. */
    scan: ScanResult | undefined;
    scanning: boolean;
    refreshing: boolean;
    scanError: Error | null;
    refresh: () => void;

    fees: FeeTier[];
    /** False when the server gave no estimates and the tiers are the floor. */
    feesKnown: boolean;

    /** Record a payment this wallet just broadcast. */
    addPending: (pending: LocalPending) => void;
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

    // Unused addresses far ahead are remembered for a while, per account.
    const emptyMemory = useMemo(
        () =>
            accounts
                ? recentlyEmpty(`btcwallet.unused.${accounts.segwit.address(0, 0).address}`)
                : undefined,
        [accounts],
    );
    const scanQuery = useQuery({
        queryKey: ["btc", "scan", networkId, xpub, endpoints],
        queryFn: () =>
            scanAccounts([accounts!.segwit, accounts!.taproot], source, {
                recentlyEmpty: emptyMemory,
            }),
        enabled: accounts !== undefined,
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

    // Kept per account, in memory: after a reload the server knows the
    // transaction and the scan reports it.
    const [pending, setPending] = useState<Record<string, LocalPending[]>>({});
    const pendingKey = `${networkId}:${xpub ?? ""}`;
    const { refetch } = scanQuery;
    const addPending = useCallback(
        (p: LocalPending) => {
            setPending((all) => ({
                ...all,
                [pendingKey]: [p, ...(all[pendingKey] ?? [])],
            }));
            // Give the server a moment to index it, then look again.
            setTimeout(() => void refetch(), 4000);
        },
        [pendingKey, refetch],
    );
    const scan = useMemo(() => {
        if (!scanQuery.data) return undefined;
        const all = withLocalPending(scanQuery.data, pending[pendingKey] ?? []);
        // The next fresh addresses are those of the kind in use.
        const next = all.next[accountType];
        return next
            ? { ...all, nextReceiveIndex: next.receive, nextChangeIndex: next.change }
            : all;
    }, [scanQuery.data, pending, pendingKey, accountType]);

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
        scan,
        scanning: usable && scan === undefined && !scanQuery.error && !xpubQuery.error,
        refreshing: scanQuery.isFetching,
        scanError: scanQuery.error,
        refresh,
        fees,
        feesKnown: feesQuery.data !== undefined,
        addPending,
    };
    return <Ctx.Provider value={value}>{children}</Ctx.Provider>;
};
