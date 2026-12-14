// The Bitcoin networks the wallet can look at. Everything that differs
// between them is here: the BIP44 coin type, the address encodings, where
// public chain data is read from, and how the network is shown.
//
// Three are public and always offered: Bitcoin, Testnet4 and Signet. The
// fourth, Regtest, is a private test network a developer runs: it is offered
// only where this psibase network's bridge holds its bitcoin there
// (`networkIdsFor`), so that the wallet and the bridge can be on the same
// Bitcoin network on a development chain. It has no public server: its
// chain data is read from this machine.
import { NETWORK, TEST_NETWORK } from "@scure/btc-signer";

export type NetworkId = "mainnet" | "testnet4" | "signet" | "regtest";

export interface AddressParams {
    bech32: string;
    pubKeyHash: number;
    scriptHash: number;
    wif: number;
}

export interface Network {
    id: NetworkId;
    /** The name in sentences and menus. */
    name: string;
    /** Shown beside everything on a network whose coins have no value. */
    badge: string | null;
    isTest: boolean;
    /** BIP44 coin type: 0 for bitcoin, 1 for every test network. */
    coinType: number;
    /** What the coin is called here, so test coins never read as bitcoin. */
    unit: string;
    address: AddressParams;
    /** Esplora REST base URLs, the first preferred, the rest fallbacks. */
    esplora: string[];
    /** A block explorer's site for links; no data is read from it. Empty: there is none. */
    explorer: string;
    /** Where test coins are given away, for the hint on an empty wallet. */
    faucet?: string;
}

export const NETWORKS: Record<NetworkId, Network> = {
    mainnet: {
        id: "mainnet",
        name: "Bitcoin",
        badge: null,
        isTest: false,
        coinType: 0,
        unit: "BTC",
        address: NETWORK,
        esplora: ["https://blockstream.info/api", "https://mempool.space/api"],
        explorer: "https://mempool.space",
    },
    testnet4: {
        id: "testnet4",
        name: "Testnet4",
        badge: "TESTNET4",
        isTest: true,
        coinType: 1,
        unit: "tBTC",
        address: TEST_NETWORK,
        esplora: ["https://blockstream.info/testnet4/api", "https://mempool.space/testnet4/api"],
        explorer: "https://mempool.space/testnet4",
        faucet: "https://mempool.space/testnet4/faucet",
    },
    signet: {
        id: "signet",
        name: "Signet",
        badge: "SIGNET",
        isTest: true,
        coinType: 1,
        unit: "sBTC",
        address: TEST_NETWORK,
        esplora: [
            "https://blockstream.info/signet/api",
            "https://mempool.space/signet/api",
        ],
        explorer: "https://mempool.space/signet",
        faucet: "https://signetfaucet.com",
    },
    regtest: {
        id: "regtest",
        name: "Regtest",
        badge: "REGTEST",
        isTest: true,
        coinType: 1,
        unit: "rBTC",
        address: { bech32: "bcrt", pubKeyHash: 0x6f, scriptHash: 0xc4, wif: 0xef },
        // A developer's own Esplora (electrs' usual address for regtest).
        esplora: ["http://127.0.0.1:3002"],
        explorer: "",
    },
};

/** The public networks: always offered. */
export const NETWORK_IDS: NetworkId[] = ["mainnet", "testnet4", "signet"];
export const DEFAULT_NETWORK: NetworkId = "testnet4";

export const isNetworkId = (v: unknown): v is NetworkId =>
    typeof v === "string" && Object.prototype.hasOwnProperty.call(NETWORKS, v);

/**
 * The Bitcoin network a bridge holds its bitcoin on, from the name the
 * Bitcoin relay gives it (`bitcoin`, `signet`, `regtest`). Undefined for a
 * name the wallet does not know.
 */
export const networkOfBridge = (relayName: string): NetworkId | undefined =>
    relayName === "bitcoin"
        ? "mainnet"
        : relayName === "signet" || relayName === "regtest"
          ? relayName
          : undefined;

/**
 * The networks offered: the public ones, and the bridge's own where it is
 * a private one. The one in use is always among them.
 */
export const networkIdsFor = (bridge: NetworkId | undefined, inUse: NetworkId): NetworkId[] => {
    const ids = [...NETWORK_IDS];
    for (const id of [bridge, inUse]) if (id && !ids.includes(id)) ids.push(id);
    return ids;
};

/** A block explorer's page for a transaction; undefined where the network has no explorer. */
export const explorerTxUrl = (network: Network, txid: string) =>
    network.explorer ? `${network.explorer}/tx/${txid}` : undefined;
export const explorerAddressUrl = (network: Network, address: string) =>
    `${network.explorer}/address/${address}`;

// ---- What the user chose, kept in this browser ----

type Store = Pick<Storage, "getItem" | "setItem" | "removeItem">;

const NETWORK_KEY = "btcwallet.network";
const ENDPOINTS_KEY = "btcwallet.esplora";

const defaultStore = (): Store | undefined => {
    try {
        return globalThis.localStorage;
    } catch {
        // Storage can be forbidden (private modes); choices then last a visit.
        return undefined;
    }
};

export const loadNetworkId = (store = defaultStore()): NetworkId => {
    const v = store?.getItem(NETWORK_KEY);
    return isNetworkId(v) ? v : DEFAULT_NETWORK;
};

export const saveNetworkId = (id: NetworkId, store = defaultStore()) =>
    store?.setItem(NETWORK_KEY, id);

/**
 * An Esplora base URL as the client uses it: https (http only for a node on
 * this machine), no query, no trailing slash. Null when it is not one.
 */
export const normalizeEndpoint = (text: string): string | null => {
    let url: URL;
    try {
        url = new URL(text.trim());
    } catch {
        return null;
    }
    const local = url.hostname === "localhost" || url.hostname === "127.0.0.1";
    if (url.protocol !== "https:" && !(local && url.protocol === "http:"))
        return null;
    if (url.username || url.password || url.search || url.hash) return null;
    return `${url.origin}${url.pathname.replace(/\/+$/, "")}`;
};

type EndpointOverrides = Partial<Record<NetworkId, string[]>>;

const loadOverrides = (store?: Store): EndpointOverrides => {
    try {
        const parsed: unknown = JSON.parse(
            store?.getItem(ENDPOINTS_KEY) ?? "{}",
        );
        if (typeof parsed !== "object" || parsed === null) return {};
        const out: EndpointOverrides = {};
        for (const id of Object.keys(NETWORKS) as NetworkId[]) {
            const list = (parsed as Record<string, unknown>)[id];
            if (!Array.isArray(list)) continue;
            const urls = list
                .map((u) => (typeof u === "string" ? normalizeEndpoint(u) : null))
                .filter((u): u is string => u !== null);
            if (urls.length > 0) out[id] = urls;
        }
        return out;
    } catch {
        return {};
    }
};

/** The Esplora endpoints in use for a network: the user's, or the defaults. */
export const loadEndpoints = (id: NetworkId, store = defaultStore()) =>
    loadOverrides(store)[id] ?? NETWORKS[id].esplora;

/** Keep the user's endpoints for a network; null goes back to the defaults. */
export const saveEndpoints = (
    id: NetworkId,
    urls: string[] | null,
    store = defaultStore(),
) => {
    const all = loadOverrides(store);
    if (urls === null || urls.length === 0) delete all[id];
    else all[id] = urls;
    store?.setItem(ENDPOINTS_KEY, JSON.stringify(all));
};
