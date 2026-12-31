// The contract's version (wasm-module.ts, `CONTRACT`): a module says which
// it was built for, and one this host does not run is refused in words
// before anything of it runs. And what "the contract grows by adding" rests
// on: a packed record with a member this reader does not know still reads.
// And the mosts of what a module sends, at this host's `send`.
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { describe, expect, it, vi } from "vitest";

import * as psio from "../../../../../../external/psio/js/src/index";
import { socketCodec } from "./codec";
import { BUILT_FOR_NEWER, BUILT_FOR_OLDER, CONTRACT, MAX_DELIVERY, MAX_ENVELOPE, ModuleRefused, compilePlugin, sendRefusal, startPlugin } from "./wasm-module";

/** The contracts this host runs: the library's `CONTRACT` and its `CONTRACT_STREAMS`. */
const RUN = [5, 6];
/** A smallest client plugin: memory, alloc, deliver, schema, and `contract() -> said` if `said` is given. */
const moduleSaying = (said: number | undefined): Uint8Array => {
    const text = (s: string) => [s.length, ...new TextEncoder().encode(s)];
    const section = (id: number, body: number[]) => [id, body.length, ...body];
    const exported = (name: string, kind: number, index: number) => [...text(name), kind, index];
    const exports = [
        exported("memory", 2, 0),
        exported("alloc", 0, 1),
        exported("deliver", 0, 2),
        exported("schema", 0, 3),
        ...(said === undefined ? [] : [exported("contract", 0, 0)]),
        // Traps if it is ever run: a refused module is not initialized.
        exported("_initialize", 0, 4),
    ];
    return Uint8Array.from([
        0x00, 0x61, 0x73, 0x6d, 0x01, 0x00, 0x00, 0x00,
        // types: () -> i32, (i32) -> i32, (i32, i32) -> (), () -> ()
        ...section(1, [4, 0x60, 0, 1, 0x7f, 0x60, 1, 0x7f, 1, 0x7f, 0x60, 2, 0x7f, 0x7f, 0, 0x60, 0, 0]),
        // functions: contract, alloc, deliver, schema, _initialize
        ...section(3, [5, 0, 1, 2, 1, 3]),
        ...section(5, [1, 0, 1]),
        ...section(7, [exports.length, ...exports.flat()]),
        ...section(10, [
            5,
            ...[4, 0, 0x41, said ?? 1, 0x0b],
            ...[4, 0, 0x41, 0, 0x0b],
            ...[2, 0, 0x0b],
            ...[4, 0, 0x41, 0, 0x0b],
            // unreachable, for the refused; a module that is run gets a no-op instead (below)
            ...(said !== undefined && RUN.includes(said) ? [2, 0, 0x0b] : [3, 0, 0x00, 0x0b]),
        ]),
    ]);
};
const start = async (said: number | undefined) => startPlugin("app", await compilePlugin("app", moduleSaying(said) as BufferSource), () => undefined);
/** What the start of a module saying `said` is refused with; undefined: it was started. */
const refusal = (said: number | undefined) =>
    start(said).then(
        () => undefined,
        (e) => e,
    );

describe("the contract's version", () => {
    it("the newest contract this host runs is the one a module answers more than once from", () => expect(CONTRACT).toBe(6));
    it("a module that says nothing is of version 1, older than any this host runs: refused in words, before it runs", async () => {
        const refused = await refusal(undefined);
        expect(refused).toBeInstanceOf(ModuleRefused);
        expect(refused.message).toBe(`app: ${BUILT_FOR_OLDER}`);
    });
    it("a module of a contract this host runs is run, and what it said is kept for the broker", async () => {
        const running = await start(CONTRACT);
        expect(running.name).toBe("app");
        expect(running.contract).toBe(6);
        expect((await start(5)).contract).toBe(5);
    });
    it("a module built for a newer contract is refused in words, before it runs", async () => {
        const refused = await refusal(CONTRACT + 1);
        expect(refused).toBeInstanceOf(ModuleRefused);
        expect(refused.message).toBe(`app: ${BUILT_FOR_NEWER}`);
    });
    it("a module built for a contract older than any this host runs is refused in words, before it runs: 4, 3, 2, 1 and 0", async () => {
        for (const said of [4, 3, 2, 1, 0]) {
            const refused = await refusal(said);
            expect(refused, `contract ${said}`).toBeInstanceOf(ModuleRefused);
            expect(refused.message, `contract ${said}`).toBe(`app: ${BUILT_FOR_OLDER}`);
        }
    });
});

/** The broker's cases of the mosts of what a module sends: rust/psibase_broker/src/send_bounds.rs writes the file and holds it whole. A number is text there. */
const MOSTS = JSON.parse(readFileSync(resolve(import.meta.dirname, "../../../../../../rust/psibase_broker/tests/data/send-mosts.json"), "utf8")) as {
    maxEnvelope: string;
    maxDelivery: string;
    cases: { name: string; length: string; left: string; refused: string | null }[];
};
/** The bytes of one page of a module's memory. */
const PAGE = 65536;
/** A table call's arguments at their most (rust/psibase_broker/src/table_bounds.rs). */
const A_TABLE_CALL = 32 * 1024 * 1024;
/** Memory that holds one envelope of a byte over the most. */
const PAGES = MAX_ENVELOPE / PAGE + 1;
/**
 * A module of `PAGES` pages of memory whose `deliver` hands the host each of `sends` (where in its memory, how many
 * bytes) by the import `send`, in that order, whatever it is delivered.
 */
const sender = (sends: [number, number][]): Uint8Array => {
    const unsigned = (n: number): number[] => (n < 0x80 ? [n] : [(n & 0x7f) | 0x80, ...unsigned(n >>> 7)]);
    // `i32.const n`: the number is a signed LEB128.
    const constant = (n: number): number[] => {
        const out = [0x41];
        for (let rest = n | 0; ; ) {
            const byte = rest & 0x7f;
            rest >>= 7;
            if ((rest === 0 && !(byte & 0x40)) || (rest === -1 && byte & 0x40)) return [...out, byte];
            out.push(byte | 0x80);
        }
    };
    const text = (s: string) => [s.length, ...new TextEncoder().encode(s)];
    const section = (id: number, body: number[]) => [id, ...unsigned(body.length), ...body];
    const exported = (name: string, kind: number, index: number) => [...text(name), kind, index];
    const exports = [exported("memory", 2, 0), exported("contract", 0, 1), exported("alloc", 0, 2), exported("deliver", 0, 3), exported("schema", 0, 4)];
    const deliver = [0, ...sends.flatMap(([ptr, len]) => [...constant(ptr), ...constant(len), 0x10, 0]), 0x0b];
    return Uint8Array.from([
        0x00, 0x61, 0x73, 0x6d, 0x01, 0x00, 0x00, 0x00,
        // types: () -> i32, (i32) -> i32, (i32, i32) -> ()
        ...section(1, [3, 0x60, 0, 1, 0x7f, 0x60, 1, 0x7f, 1, 0x7f, 0x60, 2, 0x7f, 0x7f, 0]),
        // the import `psi.send` is function 0
        ...section(2, [1, ...text("psi"), ...text("send"), 0, 2]),
        // functions 1 to 4: contract, alloc, deliver, schema
        ...section(3, [4, 0, 1, 2, 1]),
        ...section(5, [1, 0, ...unsigned(PAGES)]),
        ...section(7, [exports.length, ...exports.flat()]),
        ...section(10, [4, ...[4, 0, 0x41, CONTRACT, 0x0b], ...[4, 0, 0x41, 0, 0x0b], ...unsigned(deliver.length), ...deliver, ...[4, 0, 0x41, 0, 0x0b]]),
    ]);
};
/**
 * What `sends` leave at each of `deliveries` deliveries to one start of such a module: the lengths of the envelopes
 * the host took, whether the delivery failed, and how many copies of bytes the host made meanwhile; and the log.
 */
const leftBy = async (sends: [number, number][], deliveries = 1) => {
    const log: string[] = [];
    const module = await startPlugin("app", await compilePlugin("app", sender(sends) as BufferSource), (line) => log.push(line));
    const each: { sent: number[]; trapped: boolean; copies: number }[] = [];
    for (let i = 0; i < deliveries; ++i) {
        const copied = vi.spyOn(Uint8Array.prototype, "slice");
        const { sent, trapped } = module.deliver(Uint8Array.of(1));
        const copies = copied.mock.calls.length;
        copied.mockRestore();
        each.push({ sent: sent.map((envelope) => envelope.length), trapped, copies });
    }
    return { each, log };
};

describe("the mosts of what a module sends", () => {
    it("the two figures are the broker's, and each of its cases is taken or refused here in the broker's words", () => {
        expect(String(MAX_ENVELOPE)).toBe(MOSTS.maxEnvelope);
        expect(String(MAX_DELIVERY)).toBe(MOSTS.maxDelivery);
        expect([MOSTS.cases.filter((c) => c.refused === null).length, MOSTS.cases.filter((c) => c.refused !== null).length]).toEqual([3, 4]);
        for (const c of MOSTS.cases) expect(sendRefusal(Number(c.length), Number(c.left)) ?? null, c.name).toBe(c.refused);
    });
    it("`send` takes an envelope of exactly the most", async () => {
        expect(await leftBy([[0, MAX_ENVELOPE]])).toEqual({ each: [{ sent: [MAX_ENVELOPE], trapped: false, copies: 1 }], log: [] });
    });
    it("`send` refuses an envelope of one byte more before it copies it: the delivery fails in the most's words, and what it left before is as it was", async () => {
        expect(
            await leftBy([
                [0, 7],
                [0, MAX_ENVELOPE + 1],
            ]),
        ).toEqual({ each: [{ sent: [7], trapped: true, copies: 1 }], log: ["trapped: an envelope is at most 34603008 bytes"] });
    });
    it("a length is a count of bytes: the import's number read as unsigned, so the largest is refused and not copied", async () => {
        expect(await leftBy([[0, -1]])).toEqual({ each: [{ sent: [], trapped: true, copies: 0 }], log: ["trapped: an envelope is at most 34603008 bytes"] });
    });
    it("the envelopes of one delivery are taken up to the most together: two table calls of the most are, and one byte after them is refused before its copy", async () => {
        const two: [number, number][] = [
            [0, A_TABLE_CALL],
            [0, A_TABLE_CALL],
        ];
        expect(await leftBy(two)).toEqual({ each: [{ sent: [A_TABLE_CALL, A_TABLE_CALL], trapped: false, copies: 2 }], log: [] });
        expect(await leftBy([...two, [0, 1]])).toEqual({
            each: [{ sent: [A_TABLE_CALL, A_TABLE_CALL], trapped: true, copies: 2 }],
            log: ["trapped: the envelopes of one delivery are together at most 67108864 bytes"],
        });
    });
    it("of two envelopes of the most in one delivery the second is refused before its copy", async () => {
        expect(
            await leftBy([
                [0, MAX_ENVELOPE],
                [0, MAX_ENVELOPE],
            ]),
        ).toEqual({
            each: [{ sent: [MAX_ENVELOPE], trapped: true, copies: 1 }],
            log: ["trapped: the envelopes of one delivery are together at most 67108864 bytes"],
        });
    });
    it("the most together is of one delivery: the next one starts from nothing", async () => {
        const whole = { sent: [A_TABLE_CALL, A_TABLE_CALL], trapped: false, copies: 2 };
        expect(
            await leftBy(
                [
                    [0, A_TABLE_CALL],
                    [0, A_TABLE_CALL],
                ],
                2,
            ),
        ).toEqual({ each: [whole, whole], log: [] });
    });
});

describe("a record grows by adding", () => {
    const { record, optional, variant, utf8, u16, u32, u64, bytes, list, nested, field } = psio;
    it("a packed record with an unknown trailing member appended still decodes (the socket's messages)", () => {
        // The node's messages as a LATER node might send them: each record with one more member at its end.
        const UiEventBody = record("UiEventBody", { service: u64, type: u64, data: field(bytes, { max: 2048 }), added: optional(utf8) });
        const Later = variant({
            EventsSubscribed: record("EventsSubscribed", { block: u32, added: optional(u32) }),
            EventsOfBlock: record("EventsOfBlock", { block: u32, sub: u32, events: list(nested(UiEventBody)), added: optional(u64) }),
            EventsReset: record("EventsReset", { block: u32, added: optional(u64) }),
            QueryResult: record("QueryResult", { sub: u32, block: u32, status: u16, body: bytes, added: optional(utf8) }),
            EventsGap: record("EventsGap", { sub: u32, oldest: u32, added: optional(u32) }),
        });
        const sent = (type: string, value: object) => {
            const packed = Later.encodeChecked({ type, value } as never) as Uint8Array;
            return socketCodec.unpack(packed.buffer.slice(packed.byteOffset, packed.byteOffset + packed.byteLength) as ArrayBuffer);
        };
        expect(sent("EventsSubscribed", { block: 7, added: 1 })).toEqual({ type: "subscribed", block: 7 });
        expect(sent("EventsReset", { block: 8, added: 1n })).toEqual({ type: "reset", block: 8 });
        expect(sent("EventsGap", { sub: 2, oldest: 5, added: 9 })).toEqual({ type: "gap", sub: 2, oldest: 5 });
        expect(sent("QueryResult", { sub: 3, block: 9, status: 200, body: Uint8Array.of(1, 2, 3), added: "new" })).toEqual({
            type: "result",
            sub: 3,
            block: 9,
            status: 200,
            body: Uint8Array.of(1, 2, 3),
        });
        const events = sent("EventsOfBlock", {
            block: 10,
            sub: 4,
            events: [{ service: 5n, type: 1n, data: Uint8Array.of(9), added: "new" }],
            added: 1n,
        });
        expect(events.type === "events" && events.block === 10 && events.sub === 4 && events.bodies.length === 1).toBe(true);
    });
    it("but NOT any member: a record of bounded size has offsets as wide as its bound, so a member of unbounded size appended to one is not readable by who knew the record before", () => {
        // EventsSubscribed is { block: u32 }: bounded, so its header is one byte wide.
        // With text appended the writer's record is unbounded and its header four bytes wide.
        // (An addition to such a record must itself be bounded, or the contract's number changes.)
        const Later = variant({ EventsSubscribed: record("EventsSubscribed", { block: u32, added: optional(utf8) }) });
        const packed = Later.encodeChecked({ type: "EventsSubscribed", value: { block: 7, added: "new" } } as never) as Uint8Array;
        expect(() => socketCodec.unpack(packed.slice().buffer as ArrayBuffer)).toThrow(/pssz/);
    });
});
