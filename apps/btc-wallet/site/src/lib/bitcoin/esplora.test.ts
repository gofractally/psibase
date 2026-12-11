import { describe, expect, it } from "vitest";

import {
    type ChainSource,
    Esplora,
    EsploraRejected,
    EsploraUnavailable,
    broadcastTx,
    rejectionReason,
} from "./esplora";

const txid = (n: number) => n.toString(16).padStart(64, "0");

describe("the Esplora client for fees and broadcasting", () => {
    const respond = (body: unknown, status = 200) =>
        new Response(typeof body === "string" ? body : JSON.stringify(body), {
            status,
        });

    it("reads fee estimates from the first endpoint", async () => {
        const calls: string[] = [];
        const api = new Esplora(["https://a.example/api/"], {
            retryWaitsMs: [],
            fetch: async (url) => {
                calls.push(url);
                return respond({ "1": 3.5 });
            },
        });
        expect(await api.feeEstimates()).toEqual({ "1": 3.5 });
        expect(calls).toEqual(["https://a.example/api/fee-estimates"]);
    });

    it("falls back to the second endpoint when the first fails", async () => {
        for (const failure of [
            async () => {
                throw new TypeError("network down");
            },
            async () => respond("busy", 503),
            async () => respond("slow down", 429),
            async () => respond({ "1": "not a number" }),
            async () => respond("<html>"),
        ]) {
            const calls: string[] = [];
            const api = new Esplora(["https://a.example", "https://b.example"], {
                retryWaitsMs: [],
                fetch: async (url) => {
                    calls.push(url);
                    return url.startsWith("https://a.") ? failure() : respond({ "1": 2 });
                },
            });
            expect(await api.feeEstimates()).toEqual({ "1": 2 });
            expect(calls.length).toBe(2);
        }
    });

    it("gives up clearly when no endpoint answers, and on a timeout", async () => {
        const down = new Esplora(["https://a.example", "https://b.example"], {
            retryWaitsMs: [],
            fetch: async () => {
                throw new TypeError("network down");
            },
        });
        await expect(down.feeEstimates()).rejects.toThrow(EsploraUnavailable);

        // A server that refuses twice and then answers is waited for.
        let tries = 0;
        const flaky = new Esplora(["https://a.example"], {
            retryWaitsMs: [1, 1],
            fetch: async () => {
                if (++tries < 3) throw new TypeError("Failed to fetch");
                return respond({ "1": 2 });
            },
        });
        expect(await flaky.feeEstimates()).toEqual({ "1": 2 });
        expect(tries).toBe(3);

        const hung = new Esplora(["https://a.example"], {
            retryWaitsMs: [],
            timeoutMs: 10,
            fetch: (_url, init) =>
                new Promise((_resolve, reject) =>
                    init!.signal!.addEventListener("abort", () =>
                        reject(new DOMException("aborted", "AbortError")),
                    ),
                ),
        });
        await expect(hung.feeEstimates()).rejects.toThrow(/could not be reached/);
    });

    it("posts a transaction and does not shop a rejection around", async () => {
        const calls: { url: string; init?: RequestInit }[] = [];
        const body =
            'sendrawtransaction RPC error: {"code":-26,"message":"min relay fee not met, 110 < 141"}';
        const api = new Esplora(["https://a.example", "https://b.example"], {
            retryWaitsMs: [],
            fetch: async (url, init) => {
                calls.push({ url, init });
                return init?.body === "beef" ? respond(txid(7)) : respond(body, 400);
            },
        });
        expect(await api.broadcast("beef")).toBe(txid(7));
        expect(calls[0].url).toBe("https://a.example/tx");
        expect(calls[0].init?.method).toBe("POST");
        expect(calls[0].init?.credentials).toBe("omit");

        calls.length = 0;
        const err = await api.broadcast("dead").catch((e) => e);
        expect(err).toBeInstanceOf(EsploraRejected);
        expect(calls.length).toBe(1);
        expect(rejectionReason((err as EsploraRejected).body)).toBe(
            "min relay fee not met, 110 < 141",
        );
        expect(rejectionReason("bad-txns-inputs-missingorspent")).toBe(
            "bad-txns-inputs-missingorspent",
        );
    });

    it("treats an already-known transaction as sent, and a txid mismatch as an error", async () => {
        const source = (broadcast: ChainSource["broadcast"]) =>
            ({ broadcast }) as ChainSource;
        await expect(
            broadcastTx(source(async () => txid(3)), "00", txid(3)),
        ).resolves.toBeUndefined();
        await expect(
            broadcastTx(
                source(async () => {
                    throw new EsploraRejected(
                        400,
                        'RPC error: {"code":-27,"message":"Transaction already in block chain"}',
                    );
                }),
                "00",
                txid(3),
            ),
        ).resolves.toBeUndefined();
        await expect(
            broadcastTx(
                source(async () => {
                    throw new EsploraRejected(400, "txn-already-known");
                }),
                "00",
                txid(3),
            ),
        ).resolves.toBeUndefined();
        await expect(
            broadcastTx(source(async () => txid(4)), "00", txid(3)),
        ).rejects.toThrow(/different transaction id/);
        await expect(
            broadcastTx(
                source(async () => {
                    throw new EsploraRejected(400, "insufficient fee");
                }),
                "00",
                txid(3),
            ),
        ).rejects.toThrow(EsploraRejected);
    });
});
