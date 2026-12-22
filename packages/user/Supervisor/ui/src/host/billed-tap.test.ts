// @vitest-environment node
// THE NETWORK'S BILL, READ FROM THE EVENTS THE HOST HEARS (billed-tap.ts), and the one line of the socket that hands
// them over (events.ts). What is read here is said to whoever listens (billed.ts); how it reaches a page's log is
// remote-billed.test.ts, and what the log does with it signed-billed.test.ts.
import { readFileSync } from "node:fs";

import { afterEach, describe, expect, it, vi } from "vitest";

import * as psio from "../../../../../../external/psio/js/src/index";
import { accountName, accountNumber } from "../../../../CommonApi/common/packages/common-lib/src/account-number";
import { type BilledGroup, billedListeners, offBilled, onBilled, sayBilled } from "./billed";
import { BILLED_BYTES, BILLED_TYPE, BILLING_APP, readBilled, tapBilled } from "./billed-tap";
import { FUEL_APP } from "./consent";
import { type SocketLike, createEventSocket } from "./events";

const { record, field, bytes, u64 } = psio;
/** An event's body as the node packs one (psibase/UiEvent.hpp; codec.ts declares the same). */
const UiEventBody = record("UiEventBody", { service: u64, type: u64, data: field(bytes, { max: 2048 }) });
const body = (data: Uint8Array, type: bigint = BILLED_TYPE, service: bigint = accountNumber("vserver")) => UiEventBody.encodeChecked({ service, type, data });

/**
 * THE FIELDS OF A `Billed`, IN THE ORDER AND SIZES OF packages/system/VirtualServer/INTERFACE.md (its table; the
 * Rust is `psibase::services::virtual_server::Billed::pack`): written one after the other, so that where a figure
 * sits is worked out here and not copied from the reader.
 */
const FIELDS: [string, 1 | 8][] = [
    ["account", 8],
    ["reserve", 1],
    ["net_bytes", 8],
    ["cpu_ns", 8],
    ["disk_bytes", 8],
    ["net_cost", 8],
    ["cpu_cost", 8],
    ["disk_cost", 8],
    ["cost", 8],
    ["credit", 8],
    ["disk_added", 8],
    ["disk_removed", 8],
    ["write_only_bytes", 8],
    ["disk_from_reserve", 8],
    ["disk_from_market", 8],
    ["disk_bought", 8],
    ["disk_sold", 8],
    ["disk_freed", 8],
    ["disk_pooled", 8],
    ["disk_redeemed", 8],
    ["disk_curve", 8],
    ["disk_surge", 8],
    ["reserved", 8],
    ["paid", 8],
    ["cost_basis", 8],
    ["cost_in_use", 8],
];
/** A `Billed`'s data: every field a number of its own (1000 and its place in the list), but those given. */
const billedData = (given: Record<string, bigint> = {}) => {
    const data = new Uint8Array(FIELDS.reduce((sum, [, size]) => sum + size, 0));
    const view = new DataView(data.buffer);
    let at = 0;
    FIELDS.forEach(([name, size], i) => {
        const value = given[name] ?? (name === "account" ? accountNumber("alice") : name === "reserve" ? 0n : 1000n + BigInt(i));
        if (size === 1) view.setUint8(at, Number(value));
        else view.setBigUint64(at, BigInt.asUintN(64, value), true);
        at += size;
    });
    return data;
};
/** What the reader is to make of `billedData()` as it is. */
const PLAIN = { cpuNs: "1003", netBytes: "1002", diskAdded: "1010", diskRemoved: "1011", cost: "1008" };

const heard: BilledGroup[] = [];
const ear = (group: BilledGroup) => void heard.push(group);
const listen = () => {
    heard.length = 0;
    onBilled(ear);
};
afterEach(() => {
    offBilled(ear);
    vi.restoreAllMocks();
});

describe("a bill, read from an event's body", () => {
    it("is 201 bytes as the billing service's interface lists them, and the service is the one fuel is bought of", () => {
        expect(billedData().length).toBe(BILLED_BYTES);
        expect(BILLING_APP).toBe(FUEL_APP);
    });
    it("THE PAYER AND THE FIVE FIGURES KEPT, each from its own place, as digits: the time it ran, its size, the bytes added and removed, the cost", () => {
        expect(readBilled(body(billedData()))).toEqual({ account: "alice", bill: PLAIN });
        // (Numbers of 64 bits lose no digit, and the cost has a sign.)
        const large = billedData({ cpu_ns: 18446744073709551615n, net_bytes: 9007199254740993n, disk_added: 0n, disk_removed: 2n ** 63n, cost: -42n });
        expect(readBilled(body(large))?.bill).toEqual({ cpuNs: "18446744073709551615", netBytes: "9007199254740993", diskAdded: "0", diskRemoved: "9223372036854775808", cost: "-42" });
        // (Charged to one of the payer's named reserves: the same bill. An account with no spelling is named as a row names it.)
        expect(readBilled(body(billedData({ reserve: 1n })))).toEqual({ account: "alice", bill: PLAIN });
        expect(readBilled(body(billedData({ account: accountNumber("alice") | 3n })))?.account).toBe("alice+3");
    });
    it("THE BYTES THE RUST SIDE ITSELF MAKES (`Billed::pack`, held by its own test `a_billing_event_is_these_bytes`) read as the figures that test packed", () => {
        // (The offsets above are written from the interface's table, in TypeScript. These bytes are the encoder's
        // own, read from its test with the figures it packed: a field that moves there, or two places taken for
        // each other here, fails this.)
        const source = readFileSync(new URL("../../../../../../rust/psibase/src/services/virtual_server.rs", import.meta.url), "utf8");
        const test = source.slice(source.indexOf("fn a_billing_event_is_these_bytes()"));
        const packed = test.slice(0, test.indexOf("event.pack()"));
        const figure = (name: string) => {
            const found = new RegExp(`\\b${name}: (-?[0-9_]+),`).exec(packed);
            expect(found, name).not.toBeNull();
            return found![1].replaceAll("_", "");
        };
        const account = /\baccount: crate::AccountNumber::new\(0x([0-9a-f]{16})\)/.exec(packed);
        const hex = new RegExp(`"([0-9a-f]{${2 * BILLED_BYTES}})"`).exec(test);
        expect(account, "the account the test packed").not.toBeNull();
        expect(hex, "the bytes the test holds").not.toBeNull();
        const figures = { cpuNs: figure("cpu_ns"), netBytes: figure("net_bytes"), diskAdded: figure("disk_added"), diskRemoved: figure("disk_removed"), cost: figure("cost") };
        // (Five figures that are five different numbers, or two places taken for each other would not show.)
        expect(new Set(Object.values(figures)).size).toBe(5);
        const data = Uint8Array.from(hex![1].match(/../g)!, (pair) => parseInt(pair, 16));
        expect(readBilled(body(data))).toEqual({ account: accountName(BigInt(`0x${account![1]}`)), bill: figures });
    });
    it("NOTHING ELSE IS A BILL: another service's event, another event of the billing service, another kind, another length, a reserve's mark that is none, no payer, bytes that are no event", () => {
        const data = billedData();
        const not: [string, Uint8Array][] = [
            ["of tokens", body(data, BILLED_TYPE, accountNumber("tokens"))],
            ["the block's summary (bit 2)", body(data, (1n << 56n) | 2n)],
            ["bits 1 and 2", body(data, (1n << 56n) | 3n)],
            ["bit 1 of another kind", body(data, (2n << 56n) | 1n)],
            ["bit 1 of no kind", body(data, 1n)],
            ["200 bytes", body(data.slice(0, 200))],
            ["202 bytes", body(Uint8Array.of(...data, 0))],
            ["the 97 bytes it once was", body(data.slice(0, 97))],
            ["no data", body(new Uint8Array(0))],
            ["a reserve's mark of 2", body(billedData({ reserve: 2n }))],
            ["no payer", body(billedData({ account: 0n }))],
            ["three bytes", Uint8Array.of(1, 2, 3)],
            ["nothing", new Uint8Array(0)],
        ];
        for (const [what, bytes] of not) expect([what, readBilled(bytes)]).toEqual([what, undefined]);
    });
});

describe("a block's events of a subscription", () => {
    it("OF THE BILLING SERVICE: its bills are said payer by payer, with the block: one bill with its figures, several as their number alone", () => {
        listen();
        const bob = billedData({ account: accountNumber("bob"), cpu_ns: 7n });
        tapBilled("vserver", 379, [body(billedData()), body(bob)]);
        expect(heard).toEqual([
            { account: "alice", block: 379, count: 1, bill: PLAIN },
            { account: "bob", block: 379, count: 1, bill: { ...PLAIN, cpuNs: "7" } },
        ]);
        heard.length = 0;
        tapBilled("vserver", 380, [body(billedData()), body(bob), body(billedData({ cpu_ns: 9n })), body(billedData())]);
        expect(heard).toEqual([
            { account: "alice", block: 380, count: 3 },
            { account: "bob", block: 380, count: 1, bill: { ...PLAIN, cpuNs: "7" } },
        ]);
    });
    it("what is no bill among them is passed over, and a block with none says nothing", () => {
        listen();
        const summary = body(billedData(), (1n << 56n) | 2n);
        tapBilled("vserver", 379, [summary, Uint8Array.of(1, 2, 3), body(billedData()), summary]);
        expect(heard).toEqual([{ account: "alice", block: 379, count: 1, bill: PLAIN }]);
        heard.length = 0;
        tapBilled("vserver", 380, [summary, Uint8Array.of(1, 2, 3)]);
        tapBilled("vserver", 381, []);
        expect(heard).toEqual([]);
    });
    it("OF ANOTHER SERVICE: nothing is read, though a body in it reads as a bill", () => {
        listen();
        for (const service of ["tokens", "", "vserver2", "Vserver"]) tapBilled(service, 379, [body(billedData())]);
        expect(heard).toEqual([]);
    });
    it("NEVER THROWS, whatever is among them and whoever listens: the rest of the block's bills are still said", () => {
        listen();
        const bad = () => {
            throw new Error("a listener of its own mind");
        };
        onBilled(bad);
        const quiet = vi.spyOn(console, "error").mockImplementation(() => undefined);
        try {
            expect(() => tapBilled("vserver", 379, [undefined as never, null as never, "text" as never, { length: 3 } as never, body(billedData())])).not.toThrow();
            expect(heard).toEqual([{ account: "alice", block: 379, count: 1, bill: PLAIN }]);
            expect(quiet).toHaveBeenCalledTimes(1);
            // (A body the codec itself fails on: a reader that throws stands for it. The bodies after it are read.)
            heard.length = 0;
            const [bad, good] = [body(billedData()), body(billedData({ cpu_ns: 7n }))];
            const failing = (bytes: Uint8Array) => {
                if (bytes === bad) throw new Error("the codec failed");
                return readBilled(bytes);
            };
            expect(() => tapBilled("vserver", 380, [bad, good], failing)).not.toThrow();
            expect(heard).toEqual([{ account: "alice", block: 380, count: 1, bill: { ...PLAIN, cpuNs: "7" } }]);
        } finally {
            offBilled(bad);
        }
    });
});

describe("who is told (billed.ts)", () => {
    it("everybody listening in this context, each until it stops; with nobody listening nothing happens", () => {
        const [a, b]: BilledGroup[][] = [[], []];
        const [earA, earB] = [(g: BilledGroup) => void a.push(g), (g: BilledGroup) => void b.push(g)];
        const group = { account: "alice", block: 7, count: 2 };
        expect(billedListeners()).toBe(0);
        expect(() => sayBilled(group)).not.toThrow();
        onBilled(earA);
        onBilled(earB);
        // (One that says twice that it listens is told once.)
        onBilled(earA);
        expect(billedListeners()).toBe(2);
        sayBilled(group);
        offBilled(earA);
        sayBilled({ ...group, block: 8 });
        offBilled(earB);
        sayBilled({ ...group, block: 9 });
        expect([a.map((g) => g.block), b.map((g) => g.block)]).toEqual([[7], [7, 8]]);
        expect(billedListeners()).toBe(0);
    });
});

describe("the socket hands a block's events over (events.ts)", () => {
    type Fake = SocketLike & { sent: unknown[] };
    const setup = () => {
        const made: Fake[] = [];
        const messages = new WeakMap<object, unknown>();
        const passed: string[] = [];
        const socket = createEventSocket(
            {
                // (As events-reconnect.test.ts: the packing is the codec's own test; bytes that stand for nothing are the node's word that the socket is subscribed.)
                codec: { pack: (request: unknown) => request, unpack: (data: ArrayBuffer) => messages.get(data) ?? { type: "subscribed", block: 0 }, blockEvent: () => undefined } as never,
                accountNumber: () => 1n,
                connect: () => {
                    const fake = { binaryType: "", onopen: null, onmessage: null, onclose: null, onerror: null, sent: [], send: (data: unknown) => void fake.sent.push(data), close: () => undefined } as unknown as Fake;
                    made.push(fake);
                    return fake;
                },
                token: () => "t",
                setTimeout: () => undefined,
                now: () => 0,
            },
            { state: () => undefined, head: () => undefined, answer: () => undefined, events: (sub, block, bodies) => void passed.push(`${sub} at ${block}: ${bodies.length}${heard.length ? " (after the bill was said)" : ""}`), ended: () => undefined },
        );
        const say = (message: unknown) => {
            const data = new ArrayBuffer(1);
            messages.set(data, message);
            made[0].onmessage!({ data });
        };
        return { socket, made, say, passed };
    };
    it("THE BILLING SERVICE'S SUBSCRIPTION: its bills of the block are said, and its plugin is handed the same events as ever", () => {
        listen();
        const s = setup();
        s.socket.subscribe(5, "vserver", "{ q }");
        s.socket.subscribe(6, "tokens", "{ q }");
        s.made[0].onopen!({});
        s.made[0].onmessage!({ data: new ArrayBuffer(1) });
        const bodies = [body(billedData()), body(billedData(), (1n << 56n) | 2n)];
        s.say({ type: "events", sub: 5, block: 379, bodies });
        expect(heard).toEqual([{ account: "alice", block: 379, count: 1, bill: PLAIN }]);
        expect(s.passed).toEqual(["5 at 379: 2 (after the bill was said)"]);
    });
    it("ANOTHER SERVICE'S SUBSCRIPTION, the block's own, and one that is not there: nothing is said of a bill", () => {
        listen();
        const s = setup();
        s.socket.subscribe(5, "vserver", "{ q }");
        s.socket.subscribe(6, "tokens", "{ q }");
        s.made[0].onopen!({});
        s.made[0].onmessage!({ data: new ArrayBuffer(1) });
        const bodies = [body(billedData())];
        s.say({ type: "events", sub: 6, block: 379, bodies });
        s.say({ type: "events", sub: 0, block: 379, bodies });
        s.say({ type: "events", sub: 9, block: 379, bodies });
        s.socket.unsubscribe(5);
        s.say({ type: "events", sub: 5, block: 380, bodies });
        expect(heard).toEqual([]);
        expect(s.passed).toEqual(["6 at 379: 1"]);
    });
});
