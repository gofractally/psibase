// The contract's version (wasm-module.ts, `CONTRACT`): a module says which
// it was built for, and one this host does not run is refused in words
// before anything of it runs. And what "the contract grows by adding" rests
// on: a packed record with a member this reader does not know still reads.
import { describe, expect, it } from "vitest";

import * as psio from "../../../../../../external/psio/js/src/index";
import { socketCodec } from "./codec";
import { BUILT_FOR_NEWER, BUILT_FOR_OLDER, CONTRACT, ModuleRefused, compilePlugin, startPlugin } from "./wasm-module";

/** The contracts this host runs: the library's `CONTRACT` and its `CONTRACT_STREAMS`. */
const RUN = [3, 4];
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
    it("the newest contract this host runs is the one a module answers more than once from", () => expect(CONTRACT).toBe(4));
    it("a module that says nothing is of version 1, older than any this host runs: refused in words, before it runs", async () => {
        const refused = await refusal(undefined);
        expect(refused).toBeInstanceOf(ModuleRefused);
        expect(refused.message).toBe(`app: ${BUILT_FOR_OLDER}`);
    });
    it("a module of a contract this host runs is run, and what it said is kept for the broker", async () => {
        const running = await start(CONTRACT);
        expect(running.name).toBe("app");
        expect(running.contract).toBe(4);
        expect((await start(3)).contract).toBe(3);
    });
    it("a module built for a newer contract is refused in words, before it runs", async () => {
        const refused = await refusal(CONTRACT + 1);
        expect(refused).toBeInstanceOf(ModuleRefused);
        expect(refused.message).toBe(`app: ${BUILT_FOR_NEWER}`);
    });
    it("a module built for a contract older than any this host runs is refused in words, before it runs: 2, 1 and 0", async () => {
        for (const said of [2, 1, 0]) {
            const refused = await refusal(said);
            expect(refused, `contract ${said}`).toBeInstanceOf(ModuleRefused);
            expect(refused.message, `contract ${said}`).toBe(`app: ${BUILT_FOR_OLDER}`);
        }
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
