// The two things the wallet asks an Esplora server (mempool.space,
// blockstream.info, or a node the user runs) itself: what fees are going,
// and to take a signed transaction. Finding the wallet's coins and history
// is BDK's work, through its own Esplora client (coins.ts). These two stay
// here because each endpoint is tried in turn and a refusal's own words are
// kept, which is what a person needs when a payment is not accepted.
import { z } from "zod";

const txid = z.string().regex(/^[0-9a-f]{64}$/);

const feeEstimates = z.record(z.string(), z.number().nonnegative());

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

/** What the wallet asks of a server directly; faked in tests. */
export interface ChainSource {
    feeEstimates(): Promise<FeeEstimates>;
    /** Returns the txid the network knows the transaction by. */
    broadcast(txHex: string): Promise<string>;
}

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

    feeEstimates() {
        return this.json("/fee-estimates", feeEstimates);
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
