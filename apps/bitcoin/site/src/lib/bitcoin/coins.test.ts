import { afterEach, describe, expect, it, vi } from "vitest";

import { mockKeys } from "../keys-mock";
import { parseRecipient } from "./address";
import { Coins } from "./coins";
import { EsploraUnavailable } from "./esplora";
import { NETWORKS } from "./networks";
import { type WalletStore, memoryStore } from "./store";
import {
    FakeEsplora,
    mockAccounts,
    spendFacts,
    testBdk,
    witnessesValid,
} from "./testing";
import { type Draft, RBF_SEQUENCE, SpendError, canBump, minBumpRate, signDraft } from "./tx";

const net = NETWORKS.testnet4;
const payee = parseRecipient("tb1qw508d6qejxtdg4y5r3zarvary0c5xw7kxpjzsx", net);
/** The address of the coins the pretend network pays out of. */
const FUNDER = "tb1q4w46h2at4w46h2at4w46h2at4w46h2atqjldwr";

const setup = async (opts: { store?: WalletStore } = {}) => {
    const chain = new FakeEsplora();
    vi.stubGlobal("fetch", chain.fetch);
    const accounts = await mockAccounts();
    const bdk = await testBdk();
    const open = () => Coins.open({ bdk, network: net, accounts, ...opts });
    const coins = await open();
    return { chain, accounts, coins, open, sync: () => coins.sync([chain.base]) };
};

const lookups = (chain: FakeEsplora) =>
    chain.requests.filter((r) => r.includes("/scripthash/")).length;

/** Sign with the test keys, hand each transaction to the network, tell the wallet. */
const send = async (coins: Coins, chain: FakeEsplora, draft: Draft) => {
    const signed = await signDraft(draft, mockKeys);
    for (const tx of signed.txs) {
        expect(witnessesValid(tx.hex, chain)).toBe(true);
        expect(chain.accept(tx.hex)).toBe(tx.txid);
    }
    await coins.sent(signed, draft);
    return signed;
};

const spendError = (fn: () => unknown): SpendError => {
    try {
        fn();
    } catch (e) {
        if (e instanceof SpendError) return e;
        throw e;
    }
    throw new Error("expected a SpendError");
};

afterEach(() => {
    vi.unstubAllGlobals();
    vi.useRealTimers();
});

describe("following the chain", () => {
    it("finds nothing in an unused wallet after the look-ahead on every chain, a few requests at a time, and then watches only the address in use", async () => {
        const { chain, coins, sync } = await setup();
        await sync();
        // Two wallets, a receive and a change chain each: BDK asks about
        // 20 addresses and one more.
        expect(lookups(chain)).toBe(84);
        expect(chain.maxInFlight).toBeLessThanOrEqual(3);
        const scan = coins.snapshot();
        expect(scan.balance).toEqual({ confirmed: 0n, pending: 0n, total: 0n });
        expect(scan.utxos).toEqual([]);
        expect(scan.history).toEqual([]);
        expect(scan.next).toEqual({
            segwit: { receive: 0, change: 0 },
            taproot: { receive: 0, change: 0 },
        });
        expect(scan.tipHeight).toBe(1000);

        chain.requests.length = 0;
        await sync();
        // The first receive address of each kind.
        expect(lookups(chain)).toBe(2);
    });

    it("finds both kinds' coins as one balance and one history, past gaps within the limit", async () => {
        const { chain, accounts, coins, sync } = await setup();
        const { segwit, taproot } = accounts;
        chain.fund([{ script: segwit.address(0, 0).script, value: 100_000n }], { height: 900 });
        chain.fund([{ script: segwit.address(0, 19).script, value: 20_000n }], { height: 950 });
        const pending = chain.fund([{ script: segwit.address(0, 38).script, value: 5_000n }]);
        // Unused addresses 39 to 59 end the search: this one is past the limit.
        chain.fund([{ script: segwit.address(0, 60).script, value: 1_000n }], { height: 960 });
        const tap = chain.fund([{ script: taproot.address(0, 3).script, value: 70_000n }], { height: 990 });
        await sync();

        const scan = coins.snapshot();
        expect(scan.balance).toEqual({ confirmed: 190_000n, pending: 5_000n, total: 195_000n });
        expect(scan.utxos.length).toBe(4);
        const coin = scan.utxos.find((u) => u.txid === tap)!;
        expect(coin).toMatchObject({ vout: 0, value: 70_000n, confirmed: true });
        expect(coin.address).toBe(taproot.address(0, 3));
        expect(scan.utxos.find((u) => u.txid === pending)!.confirmed).toBe(false);

        expect(scan.history.map((t) => [t.direction, t.amount, t.confirmations])).toEqual([
            ["received", 5_000n, 0],
            ["received", 70_000n, 11],
            ["received", 20_000n, 51],
            ["received", 100_000n, 101],
        ]);
        expect(scan.history[1]).toMatchObject({
            txid: tap,
            net: 70_000n,
            fee: 500n,
            feePaidByUs: false,
            confirmed: true,
            height: 990,
            counterparty: FUNDER,
            rbf: true,
        });
        expect(scan.history[1].outputs[0].mine).toBe(taproot.address(0, 3));
        expect(scan.history[1].inputs[0]).toMatchObject({ address: FUNDER, value: 70_500n });
        expect(scan.history[0].time).toBeGreaterThan(1_700_000_000);

        // The next fresh address of each kind is the first never used.
        expect(scan.next.segwit).toEqual({ receive: 1, change: 0 });
        expect(scan.next.taproot).toEqual({ receive: 0, change: 0 });
    });

    it("tells what each kind's search found as it finishes, and is not searched until both have", async () => {
        const store = memoryStore();
        const { chain, accounts, coins, open } = await setup({ store });
        chain.fund([{ script: accounts.segwit.address(0, 0).script, value: 10_000n }], { height: 900 });
        chain.fund([{ script: accounts.taproot.address(0, 0).script, value: 20_000n }], { height: 900 });
        expect(coins.searched).toBe(false);
        const seen: [number, number, bigint, boolean][] = [];
        await coins.sync([chain.base], {
            onProgress: (done, total) =>
                seen.push([done, total, coins.snapshot().balance.total, coins.searched]),
        });
        expect(seen).toEqual([
            [1, 2, 10_000n, false],
            [2, 2, 30_000n, true],
        ]);
        expect(coins.searched).toBe(true);

        // A search that stops half way keeps what it found, here and in the
        // record, and is still not a search of the whole wallet.
        const other = memoryStore();
        const half = await Coins.open({ bdk: await testBdk(), network: net, accounts, store: other });
        await expect(
            half.sync([chain.base], {
                onProgress: () => {
                    chain.down = true;
                },
            }),
        ).rejects.toThrow(EsploraUnavailable);
        expect(half.searched).toBe(false);
        expect(half.snapshot().balance.total).toBe(10_000n);
        const reopened = await Coins.open({ bdk: await testBdk(), network: net, accounts, store: other });
        expect(reopened.searched).toBe(false);
        expect(reopened.snapshot().balance.total).toBe(10_000n);
        chain.down = false;
        await reopened.sync([chain.base]);
        expect(reopened.searched).toBe(true);
        expect(reopened.snapshot().balance.total).toBe(30_000n);
        expect((await open()).searched).toBe(true);
    });

    it("watches an address that has been shown, and finds what is further on at the next full search", async () => {
        const { chain, accounts, coins } = await setup();
        await coins.sync([chain.base]);
        await coins.sync([chain.base], { shown: { taproot: 5 } });
        chain.fund([{ script: accounts.taproot.address(0, 5).script, value: 9_000n }]);
        chain.fund([{ script: accounts.segwit.address(0, 7).script, value: 4_000n }]);
        chain.requests.length = 0;
        await coins.sync([chain.base]);
        expect(lookups(chain)).toBeLessThan(10);
        expect(coins.snapshot().balance.total).toBe(9_000n);
        await coins.sync([chain.base], { full: true });
        expect(coins.snapshot().balance.total).toBe(13_000n);
    });

    it("goes to the next endpoint when one does not answer, and says so when none does", async () => {
        const { chain, accounts, coins } = await setup();
        chain.fund([{ script: accounts.segwit.address(0, 0).script, value: 10_000n }], { height: 900 });
        await coins.sync(["https://down.test/api", chain.base]);
        expect(coins.snapshot().balance.total).toBe(10_000n);
        chain.down = true;
        await expect(coins.sync(["https://down.test/api", chain.base])).rejects.toThrow(
            EsploraUnavailable,
        );
        // What was known stays known.
        expect(coins.snapshot().balance.total).toBe(10_000n);
    });

    it("follows a reorganisation, and forgets an unconfirmed payment that is dropped", async () => {
        const { chain, accounts, coins, sync } = await setup();
        const txid = chain.fund([{ script: accounts.segwit.address(0, 0).script, value: 50_000n }], {
            height: 996,
        });
        await sync();
        expect(coins.snapshot().history[0]).toMatchObject({ txid, confirmed: true, height: 996 });

        // The block is replaced by another chain that does not hold it.
        chain.reorg(995);
        await sync();
        let scan = coins.snapshot();
        expect(scan.history[0]).toMatchObject({ txid, confirmed: false, confirmations: 0 });
        expect(scan.balance).toEqual({ confirmed: 0n, pending: 50_000n, total: 50_000n });

        chain.confirm(txid, 1001);
        await sync();
        scan = coins.snapshot();
        expect(scan.history[0]).toMatchObject({ txid, confirmed: true, height: 1001, confirmations: 1 });
        expect(scan.tipHeight).toBe(1001);

        const other = chain.fund([{ script: accounts.segwit.address(0, 1).script, value: 7_000n }]);
        await sync();
        expect(coins.snapshot().balance.pending).toBe(7_000n);
        chain.drop(other);
        await sync();
        scan = coins.snapshot();
        expect(scan.balance).toEqual({ confirmed: 50_000n, pending: 0n, total: 50_000n });
        expect(scan.history.map((t) => t.txid)).toEqual([txid]);
    });
});

describe("the record kept between visits", () => {
    it("opens with what was known, per network, without asking again", async () => {
        const store = memoryStore();
        const { chain, accounts, coins, open, sync } = await setup({ store });
        expect(coins.searched).toBe(false);
        chain.fund([{ script: accounts.segwit.address(0, 2).script, value: 100_000n }], { height: 900 });
        chain.fund([{ script: accounts.taproot.address(0, 0).script, value: 30_000n }]);
        await sync();
        const before = coins.snapshot();

        chain.requests.length = 0;
        const again = await open();
        expect(again.searched).toBe(true);
        expect(again.snapshot()).toEqual(before);
        expect(chain.requests).toEqual([]);

        // The next look asks about the addresses in use, not the whole look-ahead.
        await again.sync([chain.base]);
        expect(lookups(chain)).toBeLessThan(10);
        expect(again.snapshot().balance).toEqual(before.balance);

        // Signet's accounts have the same keys (coin type 1): another record.
        const signet = await Coins.open({
            bdk: await testBdk(),
            network: NETWORKS.signet,
            accounts: await mockAccounts("signet"),
            store,
        });
        expect(signet.searched).toBe(false);
        expect(signet.snapshot().balance.total).toBe(0n);
    });

    it("starts afresh from a record it cannot read", async () => {
        const garbage: WalletStore = { get: async () => "{not json", set: async () => undefined };
        const { chain, accounts, coins, sync } = await setup({ store: garbage });
        expect(coins.searched).toBe(false);
        chain.fund([{ script: accounts.segwit.address(0, 0).script, value: 1_000n }], { height: 900 });
        await sync();
        expect(coins.snapshot().balance.total).toBe(1_000n);
    });
});

describe("building payments", () => {
    it("pays from the kind of address in use, with change back to it, replaceable, at the fee rate", async () => {
        const { chain, accounts, coins, sync } = await setup();
        const funding = chain.fund([{ script: accounts.segwit.address(0, 0).script, value: 100_000n }], {
            height: 900,
        });
        await sync();
        const params = { recipient: payee, amount: 30_000n, feeRate: 3000n, changeType: "segwit" } as const;
        const draft = coins.draftPayment(params);
        expect(draft.steps.length).toBe(1);
        expect(draft.steps[0].signers).toEqual([accounts.segwit.address(0, 0)]);
        expect(draft.outputs.map((o) => [o.address, o.amount])).toEqual([
            [payee.address, 30_000n],
            [accounts.segwit.address(1, 0).address, 70_000n - draft.fee],
        ]);
        expect(draft.outputs[1].change).toBe(accounts.segwit.address(1, 0));
        // A draft is only a proposal: the next one has the same change address.
        expect(coins.draftPayment(params).outputs[1].change).toBe(accounts.segwit.address(1, 0));

        const signed = await send(coins, chain, draft);
        const facts = spendFacts(signed.hex, chain);
        expect(facts.inputs.map((i) => [i.txid, i.sequence])).toEqual([[funding, RBF_SEQUENCE]]);
        expect(signed.fee).toBe(draft.fee);
        expect(signed.vsize).toBeLessThanOrEqual(draft.vsize);
        // 3 sat/vB, which BDK reckons on the weight (a quarter of a
        // virtual byte finer than the size a node rounds up to).
        expect(signed.fee).toBeGreaterThanOrEqual(3n * BigInt(signed.vsize - 1));
        expect(signed.fee).toBeLessThanOrEqual(3n * BigInt(draft.vsize) + 3n);

        // The wallet knows its own payment at once, and the change is used.
        const scan = coins.snapshot();
        expect(scan.balance).toEqual({
            confirmed: 0n,
            pending: 70_000n - draft.fee,
            total: 70_000n - draft.fee,
        });
        expect(scan.history[0]).toMatchObject({
            txid: signed.txid,
            direction: "sent",
            amount: 30_000n,
            net: -(30_000n + draft.fee),
            fee: draft.fee,
            feePaidByUs: true,
            confirmed: false,
            counterparty: payee.address,
        });
        expect(scan.next.segwit.change).toBe(1);
        expect(coins.draftPayment({ ...params, amount: 1_000n }).outputs[1].change).toBe(
            accounts.segwit.address(1, 1),
        );
        await sync();
        expect(coins.snapshot().balance.total).toBe(70_000n - draft.fee);
    });

    it("builds at the next whole sat/vB for a rate between two", async () => {
        const { chain, accounts, coins, sync } = await setup();
        chain.fund([{ script: accounts.segwit.address(0, 0).script, value: 100_000n }], { height: 900 });
        await sync();
        const at = (feeRate: bigint) =>
            coins.draftPayment({ recipient: payee, amount: 30_000n, feeRate, changeType: "segwit" }).fee;
        expect(at(1500n)).toBe(at(2000n));
        expect(at(1500n)).toBeGreaterThan(at(1000n));
    });

    it("signs Taproot coins by the key path", async () => {
        const { chain, accounts, coins, sync } = await setup();
        chain.fund([{ script: accounts.taproot.address(0, 0).script, value: 70_000n }], { height: 900 });
        await sync();
        const draft = coins.draftPayment({
            recipient: payee,
            amount: 20_000n,
            feeRate: 2000n,
            changeType: "taproot",
        });
        expect(draft.steps[0].signers).toEqual([accounts.taproot.address(0, 0)]);
        expect(draft.outputs[1].change).toBe(accounts.taproot.address(1, 0));
        const signed = await send(coins, chain, draft);
        const [input] = spendFacts(signed.hex, chain).inputs;
        expect(input.witness.map((w) => w.length)).toEqual([64]);
        expect(signed.vsize).toBeLessThanOrEqual(draft.vsize);
    });

    it("pays from the other kind, in one transaction, when the kind in use has too little", async () => {
        const { chain, accounts, coins, sync } = await setup();
        chain.fund([{ script: accounts.taproot.address(0, 0).script, value: 10_000n }], { height: 900 });
        chain.fund([{ script: accounts.segwit.address(0, 0).script, value: 100_000n }], { height: 900 });
        await sync();
        const draft = coins.draftPayment({
            recipient: payee,
            amount: 50_000n,
            feeRate: 2000n,
            changeType: "taproot",
        });
        expect(draft.steps.length).toBe(1);
        expect(draft.steps[0].signers).toEqual([accounts.segwit.address(0, 0)]);
        expect(draft.outputs[1].change).toBe(accounts.segwit.address(1, 0));
        await send(coins, chain, draft);
        expect(coins.snapshot().balance.total).toBe(60_000n - draft.fee);
    });

    it("needing both kinds' coins, moves one kind to the other and pays from there: two transactions, one request to the keys", async () => {
        const { chain, accounts, coins, sync } = await setup();
        chain.fund([{ script: accounts.segwit.address(0, 0).script, value: 60_000n }], { height: 900 });
        chain.fund([{ script: accounts.taproot.address(0, 0).script, value: 70_000n }], { height: 900 });
        await sync();
        const before = coins.snapshot();
        const draft = coins.draftPayment({
            recipient: payee,
            amount: 100_000n,
            feeRate: 2000n,
            changeType: "segwit",
        });
        expect(draft.steps.length).toBe(2);
        const [move, pay] = draft.steps;
        // The Taproot coins go, whole, to a SegWit change address…
        expect(move.signers).toEqual([accounts.taproot.address(0, 0)]);
        const landing = accounts.segwit.address(1, 0);
        // …and the payment spends that and the SegWit coin.
        expect(pay.signers.length).toBe(2);
        expect(pay.signers).toContain(landing);
        expect(pay.signers).toContain(accounts.segwit.address(0, 0));
        expect(draft.fee).toBe(move.fee + pay.fee);
        expect(draft.outputs.map((o) => [o.address, o.amount])).toEqual([
            [payee.address, 100_000n],
            [accounts.segwit.address(1, 1).address, 30_000n - draft.fee],
        ]);
        // Drafting told the wallets nothing.
        expect(coins.snapshot()).toEqual(before);

        const asked: number[] = [];
        const keys = {
            sign: (requests: Parameters<typeof mockKeys.sign>[0]) => {
                asked.push(requests.length);
                for (const r of requests)
                    expect((r.kind === "ecdsa" ? r.digest : r.message).length).toBe(32);
                return mockKeys.sign(requests);
            },
        };
        const signed = await signDraft(draft, keys);
        expect(asked).toEqual([3]);
        expect(signed.txs.length).toBe(2);
        expect(signed.txid).toBe(signed.txs[1].txid);
        for (const tx of signed.txs) {
            expect(witnessesValid(tx.hex, chain)).toBe(true);
            chain.accept(tx.hex);
        }
        expect(spendFacts(signed.txs[0].hex, chain).outputs).toEqual([
            { script: landing.script, amount: 70_000n - move.fee },
        ]);
        await coins.sent(signed, draft);

        const check = () => {
            const scan = coins.snapshot();
            expect(scan.balance.total).toBe(30_000n - draft.fee);
            expect(scan.history.map((t) => [t.txid, t.direction, t.net])).toEqual(
                expect.arrayContaining([
                    [signed.txs[1].txid, "sent", -(100_000n + pay.fee)],
                    [signed.txs[0].txid, "self", -move.fee],
                ]),
            );
            expect(scan.history.length).toBe(4);
            // Replacing the transfer would undo the payment built on it.
            const [transfer] = scan.history.filter((t) => t.txid === signed.txs[0].txid);
            const [payment] = scan.history.filter((t) => t.txid === signed.txs[1].txid);
            expect(canBump(transfer)).toBe(false);
            expect(canBump(payment)).toBe(true);
        };
        check();
        await sync();
        check();
    });

    it("sends everything, from one kind or from both, leaving nothing", async () => {
        const { chain, accounts, coins, sync } = await setup();
        chain.fund([{ script: accounts.segwit.address(0, 0).script, value: 60_000n }], { height: 900 });
        chain.fund([{ script: accounts.segwit.address(0, 1).script, value: 15_000n }]);
        await sync();
        const one = coins.draftPayment({ recipient: payee, amount: "max", feeRate: 2000n, changeType: "taproot" });
        expect(one.steps.length).toBe(1);
        expect(one.outputs.map((o) => [o.address, o.amount])).toEqual([
            [payee.address, 75_000n - one.fee],
        ]);

        chain.fund([{ script: accounts.taproot.address(0, 0).script, value: 70_000n }], { height: 950 });
        await sync();
        const both = coins.draftPayment({ recipient: payee, amount: "max", feeRate: 2000n, changeType: "taproot" });
        expect(both.steps.length).toBe(2);
        expect(both.outputs.map((o) => [o.address, o.amount])).toEqual([
            [payee.address, 145_000n - both.fee],
        ]);
        await send(coins, chain, both);
        expect(coins.snapshot().balance.total).toBe(0n);
        expect(coins.snapshot().utxos).toEqual([]);
    });

    it("lists a payment between the wallet's two kinds of address once, as its own", async () => {
        const { chain, accounts, coins, sync } = await setup();
        chain.fund([{ script: accounts.segwit.address(0, 0).script, value: 60_000n }], { height: 900 });
        await sync();
        const own = accounts.taproot.address(0, 0);
        const draft = coins.draftPayment({
            recipient: parseRecipient(own.address, net),
            amount: 25_000n,
            feeRate: 1000n,
            changeType: "segwit",
        });
        expect(draft.outputs[0].change).toBe(own);
        const signed = await send(coins, chain, draft);
        await sync();
        const scan = coins.snapshot();
        expect(scan.history.length).toBe(2);
        expect(scan.history[0]).toMatchObject({
            txid: signed.txid,
            direction: "self",
            amount: 25_000n,
            net: -draft.fee,
            counterparty: own.address,
        });
        expect(scan.balance.total).toBe(60_000n - draft.fee);
        expect(scan.next.taproot.receive).toBe(1);
    });

    it("explains why a payment cannot be made", async () => {
        const { chain, accounts, coins, sync } = await setup();
        const pay = (amount: bigint | "max", feeRate = 2000n) =>
            spendError(() =>
                coins.draftPayment({ recipient: payee, amount, feeRate, changeType: "segwit" }),
            );
        await sync();
        expect(pay(1_000n).code).toBe("no-funds");

        chain.fund([{ script: accounts.segwit.address(0, 0).script, value: 60_000n }], { height: 900 });
        chain.fund([{ script: accounts.taproot.address(0, 0).script, value: 40_000n }], { height: 900 });
        await sync();
        expect(pay(0n).code).toBe("zero");
        expect(pay(100n)).toMatchObject({ code: "dust", figures: { dust: 294n } });

        const short = pay(99_900n);
        expect(short.code).toBe("insufficient");
        expect(short.figures.available).toBe(100_000n);
        expect(short.figures.needed!).toBeGreaterThan(100_000n);
        expect(short.figures.fee).toBe(short.figures.needed! - 99_900n);
        // Almost everything can still be sent, by both kinds together.
        expect(
            coins.draftPayment({ recipient: payee, amount: 99_000n, feeRate: 1000n, changeType: "segwit" })
                .steps.length,
        ).toBe(2);
    });

    it("refuses to send everything when the fee would leave too little", async () => {
        const { chain, accounts, coins, sync } = await setup();
        chain.fund([{ script: accounts.segwit.address(0, 0).script, value: 400n }], { height: 900 });
        await sync();
        const why = spendError(() =>
            coins.draftPayment({ recipient: payee, amount: "max", feeRate: 5000n, changeType: "segwit" }),
        );
        expect(why.code).toBe("dust");
    });

    it("keeps a payment it just sent while the server has yet to show it, and not for ever", async () => {
        const { chain, accounts, coins, sync } = await setup();
        chain.fund([{ script: accounts.segwit.address(0, 0).script, value: 100_000n }], { height: 900 });
        await sync();
        const draft = coins.draftPayment({ recipient: payee, amount: 30_000n, feeRate: 2000n, changeType: "segwit" });
        const signed = await signDraft(draft, mockKeys);
        // Broadcast, but the server's index has not caught up.
        await coins.sent(signed, draft);
        await sync();
        let scan = coins.snapshot();
        expect(scan.history[0].txid).toBe(signed.txid);
        expect(scan.balance.total).toBe(70_000n - draft.fee);
        // The coin it spends is not offered again.
        expect(scan.utxos.map((u) => u.txid)).toEqual([signed.txid]);

        // Minutes later the network still does not have it: it never arrived.
        vi.useFakeTimers({ toFake: ["Date"], now: Date.now() + 6 * 60 * 1000 });
        await sync();
        scan = coins.snapshot();
        expect(scan.history.map((t) => t.txid)).not.toContain(signed.txid);
        expect(scan.balance.total).toBe(100_000n);
    });

    it("raises the fee of a waiting payment by replacing it", async () => {
        const { chain, accounts, coins, sync } = await setup();
        chain.fund([{ script: accounts.segwit.address(0, 0).script, value: 100_000n }], { height: 900 });
        await sync();
        const first = coins.draftPayment({ recipient: payee, amount: 30_000n, feeRate: 2000n, changeType: "segwit" });
        const original = await send(coins, chain, first);
        await sync();
        const waiting = coins.snapshot().history[0];
        expect(waiting.txid).toBe(original.txid);
        expect(canBump(waiting)).toBe(true);
        expect(minBumpRate(waiting)).toBeGreaterThanOrEqual(3000n);
        expect(minBumpRate(waiting) % 1000n).toBe(0n);

        const low = spendError(() => coins.draftBump(waiting, 1000n));
        expect(low.code).toBe("bump-too-low");
        expect(low.figures.rate!).toBeGreaterThan(2000n);

        const bump = coins.draftBump(waiting, 10_000n);
        expect(bump.replaces).toBe(original.txid);
        expect(bump.steps.length).toBe(1);
        expect(bump.fee).toBeGreaterThan(first.fee);
        // The same payee and amount; the difference comes out of the change.
        expect(bump.outputs.map((o) => [o.address, o.amount])).toEqual([
            [payee.address, 30_000n],
            [expect.any(String), 70_000n - bump.fee],
        ]);
        expect(bump.outputs[1].change).toMatchObject({ type: "segwit", chain: 1 });
        expect(bump.steps[0].signers).toEqual([accounts.segwit.address(0, 0)]);
        const replacement = await send(coins, chain, bump);
        expect(chain.has(original.txid)).toBe(false);

        const check = () => {
            const scan = coins.snapshot();
            expect(scan.history.map((t) => t.txid)).toEqual([
                replacement.txid,
                expect.any(String),
            ]);
            expect(scan.balance.total).toBe(70_000n - bump.fee);
        };
        check();
        await sync();
        check();

        chain.confirm(replacement.txid);
        await sync();
        const done = coins.snapshot().history[0];
        expect(done).toMatchObject({ txid: replacement.txid, confirmed: true });
        expect(canBump(done)).toBe(false);
        expect(spendError(() => coins.draftBump(done, 20_000n)).code).toBe("bump-unavailable");
    });
});
