// Finding an account's coins and history. Addresses are derived in order and
// looked up until 20 in a row have never been used (the BIP44 gap limit), on
// the receive chain and the change chain. What comes back is everything the
// screens show: balance, coins to spend, history, and the next fresh address.
import { hex } from "@scure/base";

import type { Account, AccountType, Chain, WalletAddress } from "./accounts";
import { CONFIRMED_PAGE, type ChainSource, type EsploraTx } from "./esplora";

export const GAP_LIMIT = 20;

export interface WalletUtxo {
    txid: string;
    vout: number;
    value: bigint;
    confirmed: boolean;
    /** The address that holds it, with the path that signs for it. */
    address: WalletAddress;
}

export interface WalletTxPart {
    /** Absent for scripts that have no address form. */
    address?: string;
    /** The scriptPubKey, hex; empty for a coinbase input. */
    script: string;
    value: bigint;
    /** Ours, and where in the account. */
    mine?: WalletAddress;
}

export type Direction = "received" | "sent" | "self";

export interface WalletTx {
    txid: string;
    direction: Direction;
    /**
     * The headline figure: what arrived (received), what went to others not
     * counting the fee (sent), or what was moved between our own addresses
     * (self).
     */
    amount: bigint;
    /** The effect on the wallet's balance, fee included; negative when spending. */
    net: bigint;
    fee: bigint;
    /** Whether the wallet paid the fee (it funded the inputs). */
    feePaidByUs: boolean;
    confirmed: boolean;
    height?: number;
    /** 0 while in the mempool. */
    confirmations: number;
    /** Block time, seconds; for a pending transaction, when it was first seen here. */
    time?: number;
    /** The other side: who was paid, or an address the coins came from. */
    counterparty?: string;
    /** Signals BIP125 replaceability: some input's sequence is below 0xfffffffe. */
    rbf: boolean;
    vsize: number;
    inputs: (WalletTxPart & { txid: string; vout: number })[];
    outputs: WalletTxPart[];
}

export interface Balance {
    /** In confirmed coins. */
    confirmed: bigint;
    /** In coins still waiting for their first confirmation. */
    pending: bigint;
    total: bigint;
}

export interface ScanResult {
    /** Addresses that have appeared in a transaction, both chains. */
    used: { address: WalletAddress; txCount: number }[];
    /** The first receive index never used: the address to hand out next. */
    nextReceiveIndex: number;
    nextChangeIndex: number;
    /**
     * The same two, for each kind of address that was scanned. The two
     * above are the first account's.
     */
    next: Partial<Record<AccountType, { receive: number; change: number }>>;
    utxos: WalletUtxo[];
    balance: Balance;
    /** Newest first, pending before confirmed. */
    history: WalletTx[];
    tipHeight: number;
    /** False when an address had more history than the scan reads. */
    complete: boolean;
}

export interface ScanOptions {
    gapLimit?: number;
    /** Requests in flight at once; public servers rate-limit. */
    concurrency?: number;
    /** Pages of 25 confirmed transactions read per address. */
    maxPagesPerAddress?: number;
    /**
     * Addresses found unused a short while ago. Those far past the last
     * used one are not asked about again until the memory of them lapses,
     * so a wallet that is merely open does not put the whole look-ahead to
     * a public server every minute.
     */
    recentlyEmpty?: RecentlyEmpty;
}

/** How many addresses past the last used one are asked about on every scan. */
const NEAR = 2;

export interface RecentlyEmpty {
    has(address: string): boolean;
    add(address: string): void;
}

/**
 * A memory of unused addresses that lasts `ttlMs`, kept in the browser's
 * storage under `key` where there is one. It holds addresses only, which
 * the servers asked about them already know.
 */
export const recentlyEmpty = (key: string, ttlMs = 10 * 60 * 1000): RecentlyEmpty => {
    let seen: Record<string, number> = {};
    const store = (() => {
        try {
            return globalThis.localStorage;
        } catch {
            return undefined;
        }
    })();
    try {
        seen = JSON.parse(store?.getItem(key) ?? "{}");
    } catch {
        seen = {};
    }
    return {
        has: (address) => (seen[address] ?? 0) > Date.now() - ttlMs,
        add: (address) => {
            seen[address] = Date.now();
            for (const a of Object.keys(seen)) if (seen[a] <= Date.now() - ttlMs) delete seen[a];
            try {
                store?.setItem(key, JSON.stringify(seen));
            } catch {
                // Not kept; the next scan asks again.
            }
        },
    };
};

/** Run `fn` over `items`, at most `limit` at a time, keeping the order. */
export const mapLimit = async <T, R>(
    items: T[],
    limit: number,
    fn: (item: T) => Promise<R>,
): Promise<R[]> => {
    const out = new Array<R>(items.length);
    let next = 0;
    const worker = async () => {
        while (next < items.length) {
            const i = next++;
            out[i] = await fn(items[i]);
        }
    };
    await Promise.all(
        Array.from({ length: Math.min(limit, items.length) }, worker),
    );
    return out;
};

/** Looks up one of our addresses by its scriptPubKey (hex). */
export type OwnScripts = (scriptHex: string) => WalletAddress | undefined;

/** What one transaction did to the wallet. */
export const classifyTx = (
    tx: EsploraTx,
    own: OwnScripts,
    tipHeight: number,
): WalletTx => {
    const inputs = tx.vin.map((i) => ({
        txid: i.txid,
        vout: i.vout,
        address: i.prevout?.scriptpubkey_address ?? undefined,
        script: i.prevout?.scriptpubkey ?? "",
        value: i.prevout?.value ?? 0n,
        mine: i.prevout ? own(i.prevout.scriptpubkey) : undefined,
    }));
    const outputs = tx.vout.map((o) => ({
        address: o.scriptpubkey_address ?? undefined,
        script: o.scriptpubkey,
        value: o.value,
        mine: own(o.scriptpubkey),
    }));
    const sum = (parts: WalletTxPart[]) =>
        parts.reduce((s, p) => s + p.value, 0n);
    const spent = sum(inputs.filter((p) => p.mine));
    const gained = sum(outputs.filter((p) => p.mine));
    const external = outputs.filter((p) => !p.mine);
    const feePaidByUs = spent > 0n;

    let direction: Direction;
    let amount: bigint;
    let counterparty: string | undefined;
    if (!feePaidByUs) {
        direction = "received";
        amount = gained;
        counterparty = inputs.find((p) => p.address)?.address;
    } else if (external.length === 0) {
        direction = "self";
        // What landed on receive addresses; a consolidation to change is 0.
        amount = sum(outputs.filter((p) => p.mine?.chain === 0));
        counterparty = outputs.find((p) => p.mine?.chain === 0)?.address;
    } else {
        direction = "sent";
        amount = sum(external);
        counterparty = external.find((p) => p.address)?.address;
    }

    const height = tx.status.confirmed
        ? (tx.status.block_height ?? undefined)
        : undefined;
    return {
        txid: tx.txid,
        direction,
        amount,
        net: gained - spent,
        fee: tx.fee,
        feePaidByUs,
        confirmed: tx.status.confirmed,
        height,
        confirmations:
            height !== undefined ? Math.max(1, tipHeight - height + 1) : 0,
        time: tx.status.block_time ?? undefined,
        counterparty,
        rbf: tx.vin.some((i) => i.sequence < 0xfffffffe),
        vsize: Math.ceil(tx.weight / 4),
        inputs,
        outputs,
    };
};

const byNewest = (a: WalletTx, b: WalletTx) =>
    a.confirmed !== b.confirmed
        ? a.confirmed
            ? 1
            : -1
        : (b.height ?? 0) - (a.height ?? 0) ||
          (b.time ?? 0) - (a.time ?? 0) ||
          a.txid.localeCompare(b.txid);

export const balanceOf = (utxos: WalletUtxo[]): Balance => {
    let confirmed = 0n;
    let pending = 0n;
    for (const u of utxos)
        if (u.confirmed) confirmed += u.value;
        else pending += u.value;
    return { confirmed, pending, total: confirmed + pending };
};

export const scanAccount = (
    account: Account,
    source: ChainSource,
    opts: ScanOptions = {},
): Promise<ScanResult> => scanAccounts([account], source, opts);

/**
 * One wallet's coins and history across several accounts of the same
 * hierarchy (its SegWit and its Taproot addresses): one balance, one
 * history, in which a payment between the two is the wallet's own.
 */
export const scanAccounts = async (
    accounts: Account[],
    source: ChainSource,
    opts: ScanOptions = {},
): Promise<ScanResult> => {
    const gap = opts.gapLimit ?? GAP_LIMIT;
    // Few at a time: a public server refuses a burst.
    const concurrency = opts.concurrency ?? 3;
    const maxPages = opts.maxPagesPerAddress ?? 20;
    let complete = true;

    const derived = new Map<string, WalletAddress>();
    const own: OwnScripts = (scriptHex) => derived.get(scriptHex);

    // All of one address's transactions: the first request has the mempool
    // and the newest page of confirmed ones; older pages follow by txid.
    const history = async (address: WalletAddress): Promise<EsploraTx[]> => {
        const all = await source.addressTxs(address.address);
        let page = all.filter((t) => t.status.confirmed);
        for (let n = 1; page.length >= CONFIRMED_PAGE; n++) {
            if (n >= maxPages) {
                complete = false;
                break;
            }
            page = await source.addressTxsAfter(
                address.address,
                page[page.length - 1].txid,
            );
            all.push(...page);
        }
        return all;
    };

    const memory = opts.recentlyEmpty;
    const scanChain = async (account: Account, chain: Chain) => {
        const found: { address: WalletAddress; txs: EsploraTx[] }[] = [];
        let next = 0;
        let lastUsed = -1;
        // Look ahead until `gap` addresses past the last used one are
        // empty, a few at a time: each small batch moves the frontier
        // before the next is asked about.
        while (next < lastUsed + 1 + gap) {
            const batch: WalletAddress[] = [];
            const end = Math.min(lastUsed + 1 + gap, next + concurrency);
            for (; next < end; next++) {
                const a = account.address(chain, next);
                derived.set(hex.encode(a.script), a);
                batch.push(a);
            }
            const frontier = lastUsed + 1;
            const results = await mapLimit(batch, concurrency, async (a) => {
                // Far past the last used address and seen unused a moment
                // ago: taken as still unused.
                if (memory && a.index >= frontier + NEAR && memory.has(a.address)) return [];
                const txs = await history(a);
                if (txs.length === 0) memory?.add(a.address);
                return txs;
            });
            results.forEach((txs, i) => {
                if (txs.length === 0) return;
                found.push({ address: batch[i], txs });
                lastUsed = Math.max(lastUsed, batch[i].index);
            });
        }
        return { found, nextIndex: lastUsed + 1 };
    };

    const tip = source.tipHeight();
    const per: { type: AccountType; receive: number; change: number }[] = [];
    const found: { address: WalletAddress; txs: EsploraTx[] }[] = [];
    // One account after the other: a public server refuses a burst.
    for (const account of accounts) {
        const receive = await scanChain(account, 0);
        // Change comes only from spending, and there is nothing to spend
        // on an account that never received: its change addresses are not
        // asked about.
        const change = receive.found.length
            ? await scanChain(account, 1)
            : { found: [], nextIndex: 0 };
        found.push(...receive.found, ...change.found);
        per.push({ type: account.type, receive: receive.nextIndex, change: change.nextIndex });
    }
    const tipHeight = await tip;

    const utxoLists = await mapLimit(found, concurrency, async ({ address }) =>
        (await source.utxos(address.address)).map(
            (u): WalletUtxo => ({
                txid: u.txid,
                vout: u.vout,
                value: u.value,
                confirmed: u.status.confirmed,
                address,
            }),
        ),
    );
    const utxos = utxoLists.flat();

    // A transaction touching several of our addresses is listed under each.
    const txs = new Map<string, EsploraTx>();
    for (const { txs: list } of found) for (const t of list) txs.set(t.txid, t);

    return {
        used: found.map(({ address, txs: list }) => ({
            address,
            txCount: list.length,
        })),
        nextReceiveIndex: per[0]?.receive ?? 0,
        nextChangeIndex: per[0]?.change ?? 0,
        next: Object.fromEntries(per.map((p) => [p.type, { receive: p.receive, change: p.change }])),
        utxos,
        balance: balanceOf(utxos),
        history: [...txs.values()]
            .map((t) => classifyTx(t, own, tipHeight))
            .sort(byNewest),
        tipHeight,
        complete,
    };
};

/**
 * A payment this wallet just broadcast, remembered until a scan sees it.
 * Servers take a moment to index a new transaction; meanwhile the coins it
 * spent must not be offered again and it should already be in the activity.
 */
export interface LocalPending {
    tx: WalletTx;
    /** The change it pays back to the wallet, if any. */
    change?: WalletUtxo;
    /** A transaction this one replaces (a fee bump), to hide meanwhile. */
    replaces?: string;
}

export const withLocalPending = (
    scan: ScanResult,
    pending: LocalPending[],
): ScanResult => {
    const known = new Set(scan.history.map((t) => t.txid));
    const unseen = pending.filter((p) => !known.has(p.tx.txid));
    if (unseen.length === 0) return scan;
    // A payment replaced by a later one of ours is gone, change and all.
    const superseded = new Set(unseen.flatMap((p) => p.replaces ?? []));
    const fresh = unseen.filter((p) => !superseded.has(p.tx.txid));

    const spent = new Set(
        fresh.flatMap((p) => p.tx.inputs.map((i) => `${i.txid}:${i.vout}`)),
    );
    const replaced = new Set(fresh.flatMap((p) => p.replaces ?? []));
    const utxos = [
        ...scan.utxos.filter(
            (u) => !spent.has(`${u.txid}:${u.vout}`) && !replaced.has(u.txid),
        ),
        ...fresh.flatMap((p) => p.change ?? []),
    ];
    const nextChange = Math.max(
        scan.nextChangeIndex,
        ...fresh.map((p) => (p.change ? p.change.address.index + 1 : 0)),
    );
    return {
        ...scan,
        utxos,
        balance: balanceOf(utxos),
        nextChangeIndex: nextChange,
        history: [
            ...fresh.map((p) => p.tx),
            ...scan.history.filter((t) => !replaced.has(t.txid)),
        ],
    };
};
