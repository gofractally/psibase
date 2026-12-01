// A client for the Esplora REST API (mempool.space, blockstream.info, or a
// node the user runs). Only public data goes out: addresses, txids and, to
// broadcast, a signed transaction. Every answer is checked before it is used,
// since the wallet's balance is only as good as what it is told.
import { z } from "zod";

const sats = z
    .number()
    .int()
    .nonnegative()
    .max(Number.MAX_SAFE_INTEGER)
    .transform((n) => BigInt(n));
const hex = z.string().regex(/^([0-9a-f]{2})*$/);
const txid = z.string().regex(/^[0-9a-f]{64}$/);

const status = z.object({
    confirmed: z.boolean(),
    block_height: z.number().int().nullish(),
    block_time: z.number().int().nullish(),
});

const txOut = z.object({
    scriptpubkey: hex,
    scriptpubkey_address: z.string().nullish(),
    value: sats,
});

const tx = z.object({
    txid,
    version: z.number().int(),
    locktime: z.number().int(),
    vin: z.array(
        z.object({
            txid,
            vout: z.number().int(),
            // A coinbase input spends nothing.
            prevout: txOut.nullable(),
            sequence: z.number().int(),
            is_coinbase: z.boolean().optional(),
        }),
    ),
    vout: z.array(txOut),
    size: z.number().int(),
    weight: z.number().int(),
    fee: sats,
    status,
});

const chainStats = z.object({
    funded_txo_count: z.number().int(),
    funded_txo_sum: sats,
    spent_txo_count: z.number().int(),
    spent_txo_sum: sats,
    tx_count: z.number().int(),
});

const addressStats = z.object({
    address: z.string(),
    chain_stats: chainStats,
    mempool_stats: chainStats,
});

const utxo = z.object({
    txid,
    vout: z.number().int().nonnegative(),
    value: sats,
    status,
});

const feeEstimates = z.record(z.string(), z.number().nonnegative());

export type EsploraTx = z.infer<typeof tx>;
export type EsploraUtxo = z.infer<typeof utxo>;
export type EsploraAddressStats = z.infer<typeof addressStats>;
/** Confirmation target in blocks → sat/vB. */
export type FeeEstimates = z.infer<typeof feeEstimates>;

/** The server answered and said no; another server would say the same. */
export class EsploraRejected extends Error {
    constructor(
        readonly httpStatus: number,
        readonly body: string,
    ) {
        super(body || `The server answered ${httpStatus}.`);
    }
}

/** No configured server could be reached, or none gave a usable answer. */
export class EsploraUnavailable extends Error {}

/** What the wallet needs from a chain data source; faked in tests. */
export interface ChainSource {
    addressStats(address: string): Promise<EsploraAddressStats>;
    /** Newest first: everything in the mempool, then one page of confirmed. */
    addressTxs(address: string): Promise<EsploraTx[]>;
    /** The page of confirmed transactions after `lastSeenTxid`. */
    addressTxsAfter(address: string, lastSeenTxid: string): Promise<EsploraTx[]>;
    utxos(address: string): Promise<EsploraUtxo[]>;
    tx(txid: string): Promise<EsploraTx>;
    txHex(txid: string): Promise<string>;
    feeEstimates(): Promise<FeeEstimates>;
    tipHeight(): Promise<number>;
    /** Returns the txid the network knows the transaction by. */
    broadcast(txHex: string): Promise<string>;
}

/** Confirmed transactions come 25 to a page from every Esplora server. */
export const CONFIRMED_PAGE = 25;

type FetchLike = (input: string, init?: RequestInit) => Promise<Response>;

export interface EsploraOptions {
    fetch?: FetchLike;
    timeoutMs?: number;
    /** Waits before each retry of a request that could not be answered; none: no retries. */
    retryWaitsMs?: number[];
}

export class Esplora implements ChainSource {
    private readonly bases: string[];
    private readonly fetch: FetchLike;
    private readonly timeoutMs: number;
    /** How long to wait before each further round of the endpoints. */
    private readonly waits: number[];

    constructor(bases: string[], opts: EsploraOptions = {}) {
        if (bases.length === 0) throw new Error("No Esplora endpoint.");
        this.bases = bases.map((b) => b.replace(/\/+$/, ""));
        this.fetch = opts.fetch ?? ((i, init) => globalThis.fetch(i, init));
        this.timeoutMs = opts.timeoutMs ?? 15_000;
        this.waits = opts.retryWaitsMs ?? [400, 1200, 3000];
    }

    /**
     * One request, tried on each endpoint in turn. A 4xx other than 429 is
     * the server's answer and is not retried elsewhere; anything else (no
     * connection, timeout, 5xx, rate limit, an answer that does not parse)
     * moves on to the next endpoint.
     */
    private async request<T>(
        path: string,
        parse: (res: Response) => Promise<T>,
        init?: RequestInit,
    ): Promise<T> {
        let last: unknown;
        // A public server answers a burst of lookups with a refusal for a
        // moment (and a refusal that a browser reports only as a failed
        // request). So each round of the endpoints is followed by a
        // longer wait before the next, a few times.
        for (let attempt = 0; attempt < this.waits.length + 1; ++attempt) {
            if (attempt > 0)
                await new Promise((r) =>
                    setTimeout(r, this.waits[attempt - 1] * (0.75 + Math.random() / 2)),
                );
            for (const base of this.bases) {
                const abort = new AbortController();
                const timer = setTimeout(() => abort.abort(), this.timeoutMs);
                try {
                    const res = await this.fetch(`${base}${path}`, {
                        ...init,
                        signal: abort.signal,
                        // Nothing identifying travels with a request.
                        credentials: "omit",
                        referrerPolicy: "no-referrer",
                    });
                    if (res.ok) return await parse(res);
                    const body = (await res.text()).trim();
                    if (res.status >= 400 && res.status < 500 && res.status !== 429)
                        throw new EsploraRejected(res.status, body);
                    last = new Error(`${base} answered ${res.status}`);
                } catch (e) {
                    if (e instanceof EsploraRejected) throw e;
                    last = e;
                } finally {
                    clearTimeout(timer);
                }
            }
        }
        throw new EsploraUnavailable(
            "The Bitcoin data server could not be reached. Check your connection, or the endpoints in Settings.",
            { cause: last },
        );
    }

    private json<T>(path: string, schema: z.ZodType<T, z.ZodTypeDef, unknown>) {
        return this.request(path, async (res) => schema.parse(await res.json()));
    }

    addressStats(address: string) {
        return this.json(`/address/${address}`, addressStats);
    }
    addressTxs(address: string) {
        return this.json(`/address/${address}/txs`, z.array(tx));
    }
    addressTxsAfter(address: string, lastSeenTxid: string) {
        return this.json(
            `/address/${address}/txs/chain/${lastSeenTxid}`,
            z.array(tx),
        );
    }
    utxos(address: string) {
        return this.json(`/address/${address}/utxo`, z.array(utxo));
    }
    tx(id: string) {
        return this.json(`/tx/${id}`, tx);
    }
    txHex(id: string) {
        return this.request(`/tx/${id}/hex`, async (res) =>
            hex.parse((await res.text()).trim()),
        );
    }
    feeEstimates() {
        return this.json("/fee-estimates", feeEstimates);
    }
    tipHeight() {
        return this.request("/blocks/tip/height", async (res) =>
            z.coerce
                .number()
                .int()
                .nonnegative()
                .parse((await res.text()).trim()),
        );
    }
    broadcast(txHex: string) {
        return this.request(
            "/tx",
            async (res) => txid.parse((await res.text()).trim()),
            { method: "POST", body: txHex },
        );
    }
}

/**
 * The reason inside a broadcast rejection. Servers wrap bitcoind's answer in
 * different ways (`sendrawtransaction RPC error: {"code":-26,"message":"…"}`),
 * and the message is the part a person can act on.
 */
export const rejectionReason = (body: string): string => {
    const m = /"message"\s*:\s*"((?:[^"\\]|\\.)*)"/.exec(body);
    const reason = (m ? m[1].replace(/\\(.)/g, "$1") : body).trim();
    return reason.length > 300 ? `${reason.slice(0, 300)}…` : reason;
};

/**
 * Broadcast a signed transaction whose txid the wallet computed itself. A
 * node that already has the transaction (a retry after a lost answer) counts
 * as success; a server that names a different txid does not.
 */
export const broadcastTx = async (
    source: ChainSource,
    txHex: string,
    txid: string,
): Promise<void> => {
    try {
        const told = await source.broadcast(txHex);
        if (told !== txid)
            throw new Error(
                "The server answered with a different transaction id than the one that was signed.",
            );
    } catch (e) {
        if (
            e instanceof EsploraRejected &&
            /already[ -](known|in (block ?chain|mempool|utxo set))/i.test(e.body)
        )
            return;
        throw e;
    }
};
