import { hex } from "@scure/base";
import { describe, expect, it } from "vitest";

import type { WalletAddress } from "./accounts";
import {
    type ChainSource,
    Esplora,
    EsploraRejected,
    EsploraUnavailable,
    broadcastTx,
    rejectionReason,
} from "./esplora";
import { mapLimit, scanAccount, withLocalPending } from "./scan";
import { FakeChain, fakeTxid, mockAccount } from "./testing";

const out = (a: WalletAddress, value: bigint) => ({
    address: a.address,
    script: a.script,
    value,
});
const stranger = {
    address: "tb1qstranger",
    script: hex.decode("0014" + "cd".repeat(20)),
};

describe("scanning an account", async () => {
    const account = await mockAccount("segwit");
    const r = (i: number) => account.address(0, i);
    const c = (i: number) => account.address(1, i);

    it("finds nothing in an unused wallet after one gap of receive addresses, and asks about few of them again", async () => {
        const chain = new FakeChain();
        const seen = new Map<string, true>();
        const memory = { has: (a: string) => seen.has(a), add: (a: string) => void seen.set(a, true) };
        const scan = await scanAccount(account, chain, { concurrency: 4, recentlyEmpty: memory });
        expect(scan.used).toEqual([]);
        expect(scan.nextReceiveIndex).toBe(0);
        expect(scan.nextChangeIndex).toBe(0);
        expect(scan.balance).toEqual({ confirmed: 0n, pending: 0n, total: 0n });
        expect(scan.history).toEqual([]);
        expect(scan.complete).toBe(true);
        // 20 receive lookups and the tip. An account that never received
        // has no change, so its change addresses are not asked about.
        expect(chain.requests).toBe(21);
        expect(chain.maxInFlight).toBeLessThanOrEqual(5);
        // A moment later only the nearest addresses are asked about again.
        const again = await scanAccount(account, chain, { concurrency: 4, recentlyEmpty: memory });
        expect(again.used).toEqual([]);
        expect(chain.requests).toBe(21 + 2 + 1);
    });

    it("follows the gap limit, and reports coins, balance and history", async () => {
        const chain = new FakeChain();
        chain.tip = 500;
        // Received twice, the second at index 19: the scan must reach index 39.
        const t1 = chain.add({ outputs: [out(r(0), 100_000n)], height: 400 });
        const t2 = chain.add({ outputs: [out(r(19), 50_000n)], height: 450 });
        // Paid a stranger 30,000 from the first coin; change to change/0.
        const t3 = chain.add({
            spends: [`${t1}:0`],
            outputs: [{ ...stranger, value: 30_000n }, out(c(0), 69_500n)],
            height: 480,
        });
        // Moved the change to a fresh receive address; still in the mempool.
        const t4 = chain.add({
            spends: [`${t3}:1`],
            outputs: [out(r(1), 69_000n)],
        });
        // Beyond the gap: must not be found.
        chain.add({ outputs: [out(r(45), 1_000_000n)], height: 100 });

        const scan = await scanAccount(account, chain);

        expect(scan.nextReceiveIndex).toBe(20);
        expect(scan.nextChangeIndex).toBe(1);
        expect(
            scan.used.map((u) => `${u.address.chain}/${u.address.index}`).sort(),
        ).toEqual(["0/0", "0/1", "0/19", "1/0"]);

        expect(
            scan.utxos.map((u) => [u.txid, u.vout, u.value, u.confirmed]),
        ).toEqual([
            [t4, 0, 69_000n, false],
            [t2, 0, 50_000n, true],
        ]);
        expect(scan.utxos[0].address.path).toEqual(r(1).path);
        expect(scan.balance).toEqual({
            confirmed: 50_000n,
            pending: 69_000n,
            total: 119_000n,
        });

        expect(scan.history.map((t) => t.txid)).toEqual([t4, t3, t2, t1]);
        const [self, sent, recv2, recv1] = scan.history;
        expect(self).toMatchObject({
            direction: "self",
            amount: 69_000n,
            net: -500n,
            fee: 500n,
            confirmed: false,
            confirmations: 0,
            rbf: true,
        });
        expect(sent).toMatchObject({
            direction: "sent",
            amount: 30_000n,
            net: -30_500n,
            fee: 500n,
            feePaidByUs: true,
            confirmations: 21,
            counterparty: stranger.address,
            height: 480,
        });
        expect(sent.outputs.map((o) => o.mine?.chain)).toEqual([undefined, 1]);
        expect(sent.inputs[0].mine?.index).toBe(0);
        expect(recv2).toMatchObject({
            direction: "received",
            amount: 50_000n,
            net: 50_000n,
            feePaidByUs: false,
            confirmations: 51,
        });
        expect(recv1).toMatchObject({ direction: "received", amount: 100_000n });
        expect(recv1.time).toBe(1_700_000_000 + 400 * 600);
        // The history's net effects add up to the balance.
        expect(scan.history.reduce((s, t) => s + t.net, 0n)).toBe(
            scan.balance.total,
        );
    });

    it("pages through an address with a long history", async () => {
        const chain = new FakeChain();
        for (let i = 0; i < 60; i++)
            chain.add({ outputs: [out(r(0), 1000n)], height: 100 + i });
        const scan = await scanAccount(account, chain);
        expect(scan.history.length).toBe(60);
        expect(scan.balance.confirmed).toBe(60_000n);
        expect(scan.complete).toBe(true);
        const capped = await scanAccount(account, chain, { maxPagesPerAddress: 2 });
        expect(capped.history.length).toBe(50);
        expect(capped.complete).toBe(false);
        // Coins do not depend on how much history was read.
        expect(capped.balance.confirmed).toBe(60_000n);
    });

    it("shows a just-sent payment until the server reports it", async () => {
        const chain = new FakeChain();
        const t1 = chain.add({ outputs: [out(r(0), 100_000n)], height: 400 });
        const scan = await scanAccount(account, chain);
        const sentTxid = fakeTxid(0x5e);
        const local = {
            tx: {
                ...scan.history[0],
                txid: sentTxid,
                direction: "sent" as const,
                confirmed: false,
                inputs: [
                    { txid: t1, vout: 0, script: "", value: 100_000n, mine: r(0) },
                ],
            },
            change: {
                txid: sentTxid,
                vout: 1,
                value: 60_000n,
                confirmed: false,
                address: c(0),
            },
        };
        const merged = withLocalPending(scan, [local]);
        expect(merged.history.map((t) => t.txid)).toEqual([sentTxid, t1]);
        expect(merged.utxos.map((u) => u.txid)).toEqual([sentTxid]);
        expect(merged.balance).toEqual({
            confirmed: 0n,
            pending: 60_000n,
            total: 60_000n,
        });
        expect(merged.nextChangeIndex).toBe(1);

        // A replacement hides the transaction it replaces and its change.
        const bumpTxid = fakeTxid(0x5f);
        const bumped = withLocalPending(scan, [
            local,
            {
                tx: { ...local.tx, txid: bumpTxid },
                change: { ...local.change, txid: bumpTxid, value: 59_000n },
                replaces: sentTxid,
            },
        ]);
        expect(bumped.history.map((t) => t.txid)).toEqual([bumpTxid, t1]);
        expect(bumped.balance.total).toBe(59_000n);
        expect(bumped.utxos.map((u) => u.txid)).toEqual([bumpTxid]);

        // Once a scan has the transaction, the local copy is dropped.
        const seen = { ...scan, history: [local.tx, ...scan.history] };
        expect(withLocalPending(seen, [local])).toBe(seen);
    });
});

describe("mapLimit", () => {
    it("keeps order and bounds concurrency", async () => {
        let running = 0;
        let peak = 0;
        const result = await mapLimit([5, 1, 4, 2, 3, 0], 2, async (n) => {
            peak = Math.max(peak, ++running);
            await new Promise((r) => setTimeout(r, n));
            running--;
            return n * 2;
        });
        expect(result).toEqual([10, 2, 8, 4, 6, 0]);
        expect(peak).toBe(2);
    });
});

describe("the Esplora client", () => {
    const utxoJson = [
        {
            txid: fakeTxid(1),
            vout: 0,
            value: 12_345,
            status: { confirmed: true, block_height: 10, block_time: 1 },
        },
    ];
    const respond = (body: unknown, status = 200) =>
        new Response(typeof body === "string" ? body : JSON.stringify(body), {
            status,
        });

    it("validates answers and turns amounts into bigints", async () => {
        const calls: string[] = [];
        const api = new Esplora(["https://a.example/api/"], {
            retryWaitsMs: [],
            fetch: async (url) => {
                calls.push(url);
                if (url.endsWith("/utxo")) return respond(utxoJson);
                if (url.endsWith("/blocks/tip/height")) return respond("123\n");
                if (url.endsWith("/fee-estimates")) return respond({ "1": 3.5 });
                return respond("nope", 404);
            },
        });
        expect(await api.utxos("tb1qx")).toEqual([
            {
                txid: fakeTxid(1),
                vout: 0,
                value: 12_345n,
                status: { confirmed: true, block_height: 10, block_time: 1 },
            },
        ]);
        expect(await api.tipHeight()).toBe(123);
        expect(await api.feeEstimates()).toEqual({ "1": 3.5 });
        expect(calls[0]).toBe("https://a.example/api/address/tb1qx/utxo");
        await expect(api.tx(fakeTxid(9))).rejects.toThrow(EsploraRejected);
    });

    it("falls back to the second endpoint when the first fails", async () => {
        for (const failure of [
            async () => {
                throw new TypeError("network down");
            },
            async () => respond("busy", 503),
            async () => respond("slow down", 429),
            async () => respond([{ txid: "not-a-txid" }]),
            async () => respond("<html>"),
        ]) {
            const calls: string[] = [];
            const api = new Esplora(["https://a.example", "https://b.example"], {
                retryWaitsMs: [],
                fetch: async (url) => {
                    calls.push(url);
                    return url.startsWith("https://a.") ? failure() : respond(utxoJson);
                },
            });
            expect((await api.utxos("tb1qx"))[0].value).toBe(12_345n);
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
        await expect(down.tipHeight()).rejects.toThrow(EsploraUnavailable);

        // A server that refuses twice and then answers is waited for.
        let tries = 0;
        const flaky = new Esplora(["https://a.example"], {
            retryWaitsMs: [1, 1],
            fetch: async () => {
                if (++tries < 3) throw new TypeError("Failed to fetch");
                return new Response("100000", { status: 200 });
            },
        });
        expect(await flaky.tipHeight()).toBe(100000);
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
        await expect(hung.tipHeight()).rejects.toThrow(/could not be reached/);
    });

    it("posts a transaction and does not shop a rejection around", async () => {
        const calls: { url: string; init?: RequestInit }[] = [];
        const body =
            'sendrawtransaction RPC error: {"code":-26,"message":"min relay fee not met, 110 < 141"}';
        const api = new Esplora(["https://a.example", "https://b.example"], {
            retryWaitsMs: [],
            fetch: async (url, init) => {
                calls.push({ url, init });
                return init?.body === "beef"
                    ? respond(fakeTxid(7))
                    : respond(body, 400);
            },
        });
        expect(await api.broadcast("beef")).toBe(fakeTxid(7));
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
            broadcastTx(source(async () => fakeTxid(3)), "00", fakeTxid(3)),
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
                fakeTxid(3),
            ),
        ).resolves.toBeUndefined();
        await expect(
            broadcastTx(
                source(async () => {
                    throw new EsploraRejected(400, "txn-already-known");
                }),
                "00",
                fakeTxid(3),
            ),
        ).resolves.toBeUndefined();
        await expect(
            broadcastTx(source(async () => fakeTxid(4)), "00", fakeTxid(3)),
        ).rejects.toThrow(/different transaction id/);
        await expect(
            broadcastTx(
                source(async () => {
                    throw new EsploraRejected(400, "insufficient fee");
                }),
                "00",
                fakeTxid(3),
            ),
        ).rejects.toThrow(EsploraRejected);
    });
});
