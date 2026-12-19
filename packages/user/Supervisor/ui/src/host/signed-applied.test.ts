// @vitest-environment node
// NO SURPRISES (signed-applied.ts): the chain's word that a transaction was applied as the account, held against the
// log of what this browser sent. That a transaction this browser sent is never called another's, that one it did not
// send is said once for a browser whatever number of hosts hear of it, and that the event is written on the row.
// What the node's event really is, is pinned from one a node sent (`FROM_A_NODE`); the rest is made here.
import { describe, expect, it } from "vitest";

import * as psio from "../../../../../../external/psio/js/src/index";
import { accountNumber } from "../../../../CommonApi/common/packages/common-lib/src/account-number";
import { BLOCK_EVENT_BIT, KIND_HISTORY, KIND_UI } from "./codec";
import { fakeIndexedDb } from "./idb-fake";
import { APPLIED_BIT, ASK_MS, type Elsewhere, LAST_MS, OWN_MS, SETTLE_MS, type SaidChannel, appliedOf, appliedReader } from "./signed-applied";
import { type Note, type SignedSaid, toBase64 } from "./signed-log";
import { type SignedRow, type SignedStore, idbSigned, memorySigned, readSent, rowOf, stateOf } from "./signed-rows";
import { HOST_SIGNED_DB, HOST_SIGNED_STORE } from "./storage-keys";
import { packSignedTransaction, packTransaction } from "./transaction";

const { record, field, list, tuple, bool, bytes, u64, fixedBytes } = psio;

const CHAIN = "c0ffee";
const ALICE = accountNumber("alice");
const BOB = accountNumber("bob");
const TRANSACT = accountNumber("transact");

// As the node packs them (psibase/UiEvent.hpp; services/system/Transact.hpp `applied(Audience who, Checksum256 id)`).
const UiEventBody = record("UiEventBody", { service: u64, type: u64, data: field(bytes, { max: 2048 }) });
const Audience = record("Audience", { readers: list(u64), everyone: bool });
const Args = tuple(Audience, fixedBytes(32));
const hex = (text: string) => Uint8Array.from(text.match(/../g) ?? [], (h) => parseInt(h, 16));
const u64le = (n: bigint) => {
    const b = new Uint8Array(8);
    new DataView(b.buffer).setBigUint64(0, n, true);
    return b;
};
/** An event's body as the node hands it: `applied` of `id` to `readers`, unless another kind, bit or name is given. */
const event = (id: string, readers: bigint[], kind = KIND_HISTORY, bit = APPLIED_BIT, name = "applied", service = TRANSACT) => {
    const args = Args.encode([{ readers, everyone: false }, hex(id)]);
    const data = new Uint8Array(8 + args.length);
    data.set(u64le(psio.methodToNumber(name)));
    data.set(args, 8);
    return UiEventBody.encode({ service, type: (BigInt(kind) << 56n) | bit, data });
};

/** A signed transaction of `sender`: one action whose data makes it its own. */
const signed = (data: number, sender = "alice") => {
    const tx = packTransaction([{ sender, service: "tokens", method: "transfer", data: Uint8Array.of(data) }], { expiration: 1_800_000_000n, refBlockSuffix: 0xdeadbeef, flags: 0, refBlockIndex: 7 }, []);
    const sent = packSignedTransaction(tx, [Uint8Array.of(4, 5, 6)]);
    return { bytes: sent, id: readSent(sent).id };
};
const noteOf = (sent: Uint8Array, at: number): Note => ({ v: 1, at, to: "https://transact.net.example", size: sent.length, path: "plugin", app: "wallet", bytes: toBase64(sent) });

/** A clock and its timers, moved by the test. */
const clock = (start = 1_000_000) => {
    let now = start;
    let timers: { at: number; run: () => void }[] = [];
    const turn = async () => {
        for (let i = 0; i < 20; ++i) await Promise.resolve();
    };
    return {
        now: () => now,
        setTimeout: (run: () => void, ms: number) => void timers.push({ at: now + ms, run }),
        /** Time passes: every timer due by then runs, in order, each given the turns its work takes. */
        pass: async (ms: number) => {
            const end = now + ms;
            await turn();
            for (;;) {
                const due = timers.filter((t) => t.at <= end).sort((a, b) => a.at - b.at)[0];
                if (!due) break;
                timers = timers.filter((t) => t !== due);
                now = Math.max(now, due.at);
                due.run();
                await turn();
            }
            now = end;
            await turn();
        },
    };
};

/** This origin's channel, as far as hosts and pages use it: what one end posts, every other end hears, a turn later. */
const origin = () => {
    const ends: { heard: ((what: unknown) => void)[] }[] = [];
    const posted: SignedSaid[] = [];
    const end = (): SaidChannel => {
        const me = { heard: [] as ((what: unknown) => void)[] };
        ends.push(me);
        return {
            post: (what) => {
                posted.push(what);
                for (const other of ends) if (other !== me) queueMicrotask(() => other.heard.forEach((hear) => hear(structuredClone(what))));
            },
            listen: (heard) => void me.heard.push(heard),
            close: () => void ends.splice(ends.indexOf(me), 1),
        };
    };
    return { end, posted };
};

/** A host of alice's on `store`, with its end of `net`: what it told, and what it logged. */
const host = (store: SignedStore, time: ReturnType<typeof clock>, net?: ReturnType<typeof origin>, account = "alice") => {
    const told: Elsewhere[] = [];
    const log: string[] = [];
    const reader = appliedReader({ chain: CHAIN, account, number: accountNumber(account), store, now: time.now, setTimeout: time.setTimeout, channel: net?.end(), elsewhere: (found) => void told.push(found), log: (line) => void log.push(line) });
    return { told, log, reader, hear: (block: number, body: Uint8Array) => reader.listener.event(block, body) };
};
/** A page of this origin: says what it sends, and moves what was said to the rows when asked (or holds its answer back). */
const page = (store: SignedStore, net: ReturnType<typeof origin>, answers = true) => {
    const mine = net.end();
    const noted: { name: string; note: Note; bytes: Uint8Array }[] = [];
    const fold = async () => {
        for (const each of noted.splice(0)) await store.put(CHAIN, rowOf(each.name, each.note, each.bytes));
    };
    mine.listen((what) => {
        const which = (what as { fold?: unknown }).fold;
        if (typeof which === "number" && answers) void fold().then(() => mine.post({ folded: which }));
    });
    return {
        /** As `noteSending`: written down (here: held) and said. */
        sends: (name: string, sent: Uint8Array, at: number, say = true) => {
            const note = noteOf(sent, at);
            noted.push({ name, note, bytes: sent });
            if (say) mine.post({ sending: name, note });
        },
        fold,
    };
};
const rowsOf = async (store: SignedStore, account = "alice") => (await store.list(CHAIN, account)).map((row) => ({ path: row.path, id: row.id, applied: row.applied?.block, state: stateOf(row) }));

describe("`applied` is read from the node's bytes", () => {
    it("the id and whom it was applied as; no other event of transact, and no bytes that are not it", () => {
        const id = "ab".repeat(32);
        expect(appliedOf(event(id, [ALICE, BOB]))).toEqual({ id, readers: [ALICE, BOB] });
        // The block event, a UI event with the same bit, a history event with another bit, another name, cut bytes.
        expect(appliedOf(event(id, [ALICE], KIND_UI, BLOCK_EVENT_BIT))).toBeUndefined();
        expect(appliedOf(event(id, [ALICE], KIND_UI))).toBeUndefined();
        expect(appliedOf(event(id, [ALICE], KIND_HISTORY, 1n))).toBeUndefined();
        expect(appliedOf(event(id, [ALICE], KIND_HISTORY, APPLIED_BIT, "blockstart"))).toBeUndefined();
        const whole = event(id, [ALICE]);
        expect(appliedOf(whole.subarray(0, whole.length - 3))).toBeUndefined();
        expect(appliedOf(new Uint8Array(0))).toBeUndefined();
    });
    it("FROM A NODE: the bytes a node sent to the event connection of the account that sent a transfer", () => {
        // A scratch chain of head with long names (train/10, 0e403fc8e2: that head's own node and packages, this
        // branch's Supervisor over them), 19 Dec 2026: a new account sent 1.5 psi, the node answered the push with
        // this id in block 144, and this is the one history event its connection was handed in that block. (Another
        // account's connection, the one paid, was handed none.) Nothing here made these bytes. (A node from before
        // long names writes the event's name and the accounts as other numbers: its bytes are not read by this code.)
        const FROM_A_NODE = hex(
            "1200000000b8f5f1d21f0200000000000002120000000000d12aa6012400000024000000" +
                "153206678ec0b6ce227a96aecf34601800a86921113291e303ff1155bdbf9a30" +
                "050000000500000000000024b7df89260c",
        );
        const SENT = "153206678ec0b6ce227a96aecf34601800a86921113291e303ff1155bdbf9a30";
        const SENDER = 875538771513442304n; // The sender's number, as the page's `accountNumber` gave it for its name ("apaareia1").
        expect(appliedOf(FROM_A_NODE)).toEqual({ id: SENT, readers: [SENDER] });
        // And this file's own `event` makes the same bytes for the same id and reader: the tests below are of the node's event.
        expect(Array.from(event(SENT, [SENDER]))).toEqual(Array.from(FROM_A_NODE));
        expect(accountNumber("apaareia1")).toBe(SENDER);
    });
    it("the listener is for transact's history event of that bit, and no other", () => {
        const { reader } = host(memorySigned(), clock());
        expect({ service: reader.listener.service, bits: reader.listener.bits, kinds: reader.listener.kinds }).toEqual({ service: "transact", bits: 2n, kinds: KIND_HISTORY });
    });
});

describe("a transaction this browser sent is never called another's", () => {
    it("its row is there: the event is written on it, and a push with no answer recorded is in a block", async () => {
        const store = memorySigned();
        const time = clock();
        const tx = signed(1);
        await store.put(CHAIN, rowOf("aa11", noteOf(tx.bytes, time.now() - 500), tx.bytes));
        expect(await rowsOf(store)).toEqual([{ path: "plugin", id: tx.id, applied: undefined, state: "sent" }]);
        const h = host(store, time);
        h.hear(379, event(tx.id, [ALICE]));
        await h.reader.settled();
        expect(await rowsOf(store)).toEqual([{ path: "plugin", id: tx.id, applied: 379, state: "in-block" }]);
        expect(h.told).toEqual([]);
    });
    it("A PAGE SAID IT IS SENDING IT, and waits in its push: nobody is told, however long the row takes; the event is written on it when it comes", async () => {
        const store = memorySigned();
        const time = clock();
        const net = origin();
        const h = host(store, time, net);
        // (The page cannot answer a host's asking while it waits for the node: it only said what it sends.)
        const sender = page(store, net, false);
        const tx = signed(2);
        sender.sends("bb22", tx.bytes, time.now());
        await time.pass(0);
        h.hear(380, event(tx.id, [ALICE]));
        await time.pass(LAST_MS + 1000);
        expect(h.told).toEqual([]);
        expect(await rowsOf(store)).toEqual([]);
        // Its answer came: it writes its row down. The next time the host looks, the event goes on it.
        await sender.fold();
        await time.pass(OWN_MS[OWN_MS.length - 1]);
        await h.reader.settled();
        expect(await rowsOf(store)).toEqual([{ path: "plugin", id: tx.id, applied: 380, state: "in-block" }]);
        expect(h.told).toEqual([]);
        expect(h.log).toEqual([]);
    });
    it("said, and its row never written (the page ended): said in the log, and still nobody is told", async () => {
        const store = memorySigned();
        const time = clock();
        const net = origin();
        const h = host(store, time, net);
        const tx = signed(3);
        page(store, net, false).sends("cc33", tx.bytes, time.now());
        await time.pass(0);
        h.hear(381, event(tx.id, [ALICE]));
        await time.pass(60_000);
        await h.reader.settled();
        expect(h.told).toEqual([]);
        expect(await rowsOf(store)).toEqual([]);
        expect(h.log).toEqual([`transaction ${tx.id} was applied in block 381; this browser sent it, and its row was not written in time for that to be said on it`]);
    });
    it("SENT BEFORE THIS HOST LISTENED (nothing was said to it): the pages are asked to write their notes down, one does, and it is found", async () => {
        const store = memorySigned();
        const time = clock();
        const net = origin();
        const sender = page(store, net);
        const tx = signed(4);
        sender.sends("dd44", tx.bytes, time.now(), false);
        const h = host(store, time, net);
        h.hear(382, event(tx.id, [ALICE]));
        await time.pass(SETTLE_MS + 10);
        await h.reader.settled();
        expect(net.posted.filter((said) => "fold" in said)).toHaveLength(1);
        expect(await rowsOf(store)).toEqual([{ path: "plugin", id: tx.id, applied: 382, state: "in-block" }]);
        expect(h.told).toEqual([]);
    });
    it("a transaction larger than a note holds is said with its bytes, and known by them", async () => {
        const store = memorySigned();
        const time = clock();
        const net = origin();
        const h = host(store, time, net);
        const tx = signed(5);
        // (As `noteSending` says one above `NOTED_BYTES`: the note without bytes, the bytes beside it.)
        const { bytes: _none, ...note } = noteOf(tx.bytes, time.now());
        net.end().post({ sending: "ee55", note, bytes: tx.bytes });
        await time.pass(0);
        h.hear(383, event(tx.id, [ALICE]));
        await time.pass(LAST_MS + 1000);
        expect(h.told).toEqual([]);
    });
});

describe("a transaction applied as the account that this browser did not send", () => {
    it("NOBODY HERE SENT IT: a page says it has written everything down, and it is not there: a row says so and the person is told, about half a second after the event", async () => {
        const store = memorySigned();
        const time = clock();
        const net = origin();
        page(store, net);
        const h = host(store, time, net);
        const id = "5e".repeat(32);
        const heard = time.now();
        h.hear(400, event(id, [ALICE]));
        await time.pass(SETTLE_MS - 10);
        expect(h.told).toEqual([]);
        await time.pass(20);
        await h.reader.settled();
        // (`at` and `name` are the row's place: what a page reads that one row by.)
        expect(h.told).toEqual([{ account: "alice", id, block: 400, at: heard, name: id.slice(0, 24) }]);
        expect(await store.list(CHAIN, "alice")).toEqual([{ v: 1, name: id.slice(0, 24), at: heard, path: "elsewhere", app: "", account: "alice", to: "", id, actions: [], actionCount: 0, claims: 0, proofs: 0, size: 0, applied: { block: 400, at: heard } }]);
        expect(stateOf((await store.list(CHAIN, "alice"))[0])).toBe("in-block");
    });
    it("no page answers (the only one waits in a push of its own): it is said `LAST_MS` after the event, and not before", async () => {
        const store = memorySigned();
        const time = clock();
        const net = origin();
        page(store, net, false);
        const h = host(store, time, net);
        const id = "6f".repeat(32);
        h.hear(401, event(id, [ALICE]));
        await time.pass(LAST_MS - 10);
        expect(h.told).toEqual([]);
        await time.pass(20);
        await h.reader.settled();
        expect(h.told.map((found) => found.id)).toEqual([id]);
        expect(ASK_MS).toBeLessThan(LAST_MS);
    });
    it("a context with no channel at all: the same, by the clock", async () => {
        const store = memorySigned();
        const time = clock();
        const h = host(store, time);
        const id = "70".repeat(32);
        h.hear(402, event(id, [ALICE]));
        await time.pass(LAST_MS + 10);
        await h.reader.settled();
        expect(h.told.map((found) => found.id)).toEqual([id]);
    });
    it("THE SAME EVENT HANDED TWICE (the node says again what it sent of a block) tells once and writes one row", async () => {
        const store = memorySigned();
        const time = clock();
        const h = host(store, time);
        const id = "71".repeat(32);
        h.hear(403, event(id, [ALICE]));
        h.hear(403, event(id, [ALICE]));
        await time.pass(LAST_MS + 10);
        h.hear(403, event(id, [ALICE]));
        await time.pass(LAST_MS + 10);
        await h.reader.settled();
        expect(h.told).toHaveLength(1);
        expect(await rowsOf(store)).toEqual([{ path: "elsewhere", id, applied: 403, state: "in-block" }]);
    });
    it("SEVERAL HOSTS HEAR IT (one for each role, or one in each frame): one row, and exactly one of them tells", async () => {
        const store = memorySigned();
        const time = clock();
        const hosts = [host(store, time), host(store, time), host(store, time)];
        const id = "72".repeat(32);
        for (const each of hosts) each.hear(404, event(id, [ALICE]));
        await time.pass(LAST_MS + 10);
        await Promise.all(hosts.map((each) => each.reader.settled()));
        expect(hosts.map((each) => each.told.length).sort()).toEqual([0, 0, 1]);
        expect(await rowsOf(store)).toHaveLength(1);
        // A host started later, that hears of it again (the socket came back): the row says it already.
        const late = host(store, time);
        late.hear(404, event(id, [ALICE]));
        await time.pass(LAST_MS + 10);
        await late.reader.settled();
        expect(late.told).toEqual([]);
    });
    it("applied again in another block (the chain switched forks): the row says the block it is in now, and nobody is told twice", async () => {
        const store = memorySigned();
        const time = clock();
        const h = host(store, time);
        const id = "73".repeat(32);
        h.hear(405, event(id, [ALICE]));
        await time.pass(LAST_MS + 10);
        h.hear(407, event(id, [ALICE]));
        await time.pass(LAST_MS + 10);
        await h.reader.settled();
        expect(h.told).toHaveLength(1);
        expect(await rowsOf(store)).toEqual([{ path: "elsewhere", id, applied: 407, state: "in-block" }]);
    });
    it("MORE THAN 64 SENDERS: the chain says it in several events of ONE id, each sender in exactly one of them (gofractally/psibase#2720): the one that names this account is dealt with, once, whichever comes first", async () => {
        /** The first 64 senders, none of them alice; alice is the 65th and is named in the second event. */
        const others = Array.from({ length: 64 }, (_, i) => 5000n + BigInt(i));
        for (const order of ["the others' first", "this account's first"]) {
            // One nobody here sent.
            const store = memorySigned();
            const time = clock();
            const net = origin();
            page(store, net);
            const h = host(store, time, net);
            const id = "c4".repeat(32);
            const heard = time.now();
            const events = [event(id, others), event(id, [ALICE])];
            for (const body of order === "the others' first" ? events : events.reverse()) h.hear(410, body);
            await time.pass(LAST_MS + 10);
            await h.reader.settled();
            expect(h.told, order).toEqual([{ account: "alice", id, block: 410, at: heard, name: id.slice(0, 24) }]);
            expect(await rowsOf(store), order).toEqual([{ path: "elsewhere", id, applied: 410, state: "in-block" }]);
            // One this browser sent: the event is written on its row, and nobody is told.
            const own = memorySigned();
            const tx = signed(65);
            await own.put(CHAIN, rowOf("cc65", noteOf(tx.bytes, time.now() - 500), tx.bytes));
            const mine = host(own, time);
            const said = [event(tx.id, others), event(tx.id, [ALICE])];
            for (const body of order === "the others' first" ? said : said.reverse()) mine.hear(411, body);
            await mine.reader.settled();
            expect(mine.told, order).toEqual([]);
            expect(await rowsOf(own), order).toEqual([{ path: "plugin", id: tx.id, applied: 411, state: "in-block" }]);
        }
    });
    it("an event of that id that does NOT name this account (the other senders' part of it) is not this account's, though this browser has the row", async () => {
        const store = memorySigned();
        const time = clock();
        const tx = signed(66);
        await store.put(CHAIN, rowOf("cc66", noteOf(tx.bytes, time.now() - 500), tx.bytes));
        const h = host(store, time);
        h.hear(412, event(tx.id, [BOB]));
        await time.pass(LAST_MS + 10);
        await h.reader.settled();
        expect(h.told).toEqual([]);
        expect(await rowsOf(store)).toEqual([{ path: "plugin", id: tx.id, applied: undefined, state: "sent" }]);
    });
    it("what was applied as ANOTHER account is not this one's: nothing is written and nobody is told", async () => {
        const store = memorySigned();
        const time = clock();
        const h = host(store, time);
        h.hear(406, event("74".repeat(32), [BOB]));
        await time.pass(LAST_MS + 10);
        await h.reader.settled();
        expect(h.told).toEqual([]);
        expect(await rowsOf(store)).toEqual([]);
        expect(await rowsOf(store, "bob")).toEqual([]);
    });
    it("a host that ended tells nobody", async () => {
        const store = memorySigned();
        const time = clock();
        const h = host(store, time);
        h.hear(408, event("75".repeat(32), [ALICE]));
        h.reader.end();
        h.hear(408, event("76".repeat(32), [ALICE]));
        await time.pass(LAST_MS + 10);
        await h.reader.settled();
        expect(h.told).toEqual([]);
        expect(await rowsOf(store)).toEqual([]);
    });
    it("a log that cannot be written is said, and the next event is still dealt with", async () => {
        const store = memorySigned();
        const time = clock();
        let broken = true;
        const failing: SignedStore = { ...store, sawApplied: (...args) => (broken ? Promise.reject(new Error("the disk is full")) : store.sawApplied(...args)) };
        const h = host(failing, time);
        const [first, second] = ["77".repeat(32), "78".repeat(32)];
        h.hear(409, event(first, [ALICE]));
        await time.pass(LAST_MS + 10);
        await h.reader.settled();
        expect(h.log).toEqual([`transaction ${first}, applied in block 409, could not be held against the log of what this browser sent: the disk is full`]);
        broken = false;
        h.hear(410, event(second, [ALICE]));
        await time.pass(LAST_MS + 10);
        await h.reader.settled();
        expect(h.told.map((found) => found.id)).toEqual([second]);
    });
});

describe("IT WAS THIS BROWSER'S AFTER ALL: the page that sent it writes it down after it was called another's", () => {
    const cases: [string, () => { store: SignedStore; keys?: () => unknown[] }][] = [
        ["in memory", () => ({ store: memorySigned() })],
        [
            "in IndexedDB",
            () => {
                const fake = fakeIndexedDb();
                return { store: idbSigned(fake.idb, () => undefined), keys: () => fake.keys(HOST_SIGNED_DB, HOST_SIGNED_STORE) ?? [] };
            },
        ],
    ];
    for (const [where, make] of cases)
        it(`${where}: the row "elsewhere" goes, and what it heard is on the row that was sent`, async () => {
            const { store, keys } = make();
            const tx = signed(9);
            const seen = { block: 500, at: 2000 };
            expect(await store.sawApplied(CHAIN, "alice", tx.id, seen, false)).toBe("missing");
            expect(await store.sawApplied(CHAIN, "alice", tx.id, seen, true)).toBe("inserted");
            expect(await store.sawApplied(CHAIN, "alice", tx.id, seen, true)).toBe("elsewhere");
            const sent: SignedRow = rowOf("ff66", noteOf(tx.bytes, 1500), tx.bytes);
            await store.put(CHAIN, sent);
            // One row for that id: the one that was sent, with the event on it; and the event finds it from now on.
            expect(await store.get(CHAIN, "alice", 2000, tx.id.slice(0, 24))).toBeUndefined();
            expect(await store.get(CHAIN, "alice", 1500, "ff66")).toMatchObject({ path: "plugin", id: tx.id, applied: seen });
            expect(await store.sawApplied(CHAIN, "alice", tx.id, { block: 500, at: 9000 }, true)).toBe("known");
            // The note folded again with its answer (the page that waited): the event stays on the row.
            await store.put(CHAIN, { ...sent, answer: { at: 2500, status: 200, level: "block", outcome: "ok" } });
            expect(await store.get(CHAIN, "alice", 1500, "ff66")).toMatchObject({ applied: seen, answer: { status: 200 } });
            if (keys)
                expect(keys()).toEqual([
                    [CHAIN, ":alice", tx.id],
                    [CHAIN, "alice", 1500, "ff66"],
                ]);
        });
    for (const [where, make] of cases)
        it(`${where}: the same transaction pushed twice is two rows; the event is written on the first, and neither is called another's`, async () => {
            const { store } = make();
            const tx = signed(10);
            await store.put(CHAIN, rowOf("a1", noteOf(tx.bytes, 1000), tx.bytes));
            await store.put(CHAIN, rowOf("a2", noteOf(tx.bytes, 1100), tx.bytes));
            expect(await store.sawApplied(CHAIN, "alice", tx.id, { block: 501, at: 1200 }, true)).toBe("known");
            expect((await store.get(CHAIN, "alice", 1000, "a1"))?.applied).toEqual({ block: 501, at: 1200 });
            expect((await store.get(CHAIN, "alice", 1100, "a2"))?.path).toBe("plugin");
            // Another account's transaction of the same id is another account's.
            expect(await store.sawApplied(CHAIN, "bob", tx.id, { block: 501, at: 1200 }, false)).toBe("missing");
        });
    it("the oldest rows go with their marks: an id whose row is gone is not known any more", async () => {
        const store = memorySigned();
        const [old, kept] = [signed(11), signed(12)];
        await store.put(CHAIN, rowOf("b1", noteOf(old.bytes, 1000), old.bytes));
        await store.put(CHAIN, rowOf("b2", noteOf(kept.bytes, 2000), kept.bytes));
        expect(await store.trim(CHAIN, "alice", 1)).toBe(1);
        expect(await store.sawApplied(CHAIN, "alice", old.id, { block: 502, at: 3000 }, false)).toBe("missing");
        expect(await store.sawApplied(CHAIN, "alice", kept.id, { block: 502, at: 3000 }, false)).toBe("known");
    });
});
