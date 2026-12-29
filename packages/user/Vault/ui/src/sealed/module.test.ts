// @vitest-environment node
import { afterEach, describe, expect, it, vi } from "vitest";

import { MAX_MODULE, MAX_OUTPUT, MAX_PAGES, MAX_RECORDS, ModuleError, binaryFault, compileSealed, isMethod, pack, runOnce, unpack } from "./module";
import { fillRandom } from "./runner-core";
import { RUN, answerAt, sealedModule } from "./wasm.testkit";

const bytes = (...values: number[]) => Uint8Array.from(values);
const text = (value: string) => new TextEncoder().encode(value);
const refusedAs = async (module: Uint8Array) => compileSealed(module).then(
    () => undefined,
    (e: ModuleError) => `${e.reason}: ${e.message}`,
);
const run = async (shape: Parameters<typeof sealedModule>[0], method: string, input: Uint8Array) => runOnce(await compileSealed(sealedModule(shape)), method, input, fillRandom);
const failedAs = (running: Promise<unknown>) => running.then(
    () => undefined,
    (e: ModuleError) => ({ reason: e.reason, code: e.code }),
);

afterEach(() => vi.restoreAllMocks());

describe("the packing of records beside the rest", () => {
    it("is a count, each record after its length, then the rest, and reads back as it was written", () => {
        const packed = pack([bytes(1, 2, 3), bytes(), bytes(9)], bytes(7, 7));
        expect(Array.from(packed)).toEqual([3, 0, 0, 0, 3, 0, 0, 0, 1, 2, 3, 0, 0, 0, 0, 1, 0, 0, 0, 9, 7, 7]);
        expect(unpack(packed)).toEqual({ records: [bytes(1, 2, 3), bytes(), bytes(9)], rest: bytes(7, 7) });
        expect(unpack(pack([], bytes()))).toEqual({ records: [], rest: bytes() });
    });

    it("is not read where a count or a length says more than there is, or more records than a call takes", () => {
        expect(unpack(bytes(1, 0, 0))).toBeUndefined();
        expect(unpack(bytes(1, 0, 0, 0))).toBeUndefined();
        expect(unpack(bytes(1, 0, 0, 0, 2, 0, 0, 0, 5))).toBeUndefined();
        const many = new Uint8Array(4);
        new DataView(many.buffer).setUint32(0, MAX_RECORDS + 1, true);
        expect(unpack(many)).toBeUndefined();
    });

    it("reads from a view that begins inside its buffer", () => {
        const packed = pack([bytes(5, 6)], bytes(8));
        const inside = new Uint8Array(packed.length + 3);
        inside.set(packed, 3);
        expect(unpack(inside.subarray(3))).toEqual({ records: [bytes(5, 6)], rest: bytes(8) });
    });
});

describe("a method's name", () => {
    it("is 1 to 64 of a-z, 0-9 and '_', beginning with a letter", () => {
        expect(["sum", "put_amount2", "a".repeat(64)].map(isMethod)).toEqual([true, true, true]);
        expect(["", "Sum", "2sum", "sum-all", "a".repeat(65), 7, undefined].map(isMethod)).toEqual([false, false, false, false, false, false, false]);
    });
});

describe("what is taken for a sealed module", () => {
    it("the module of the interface is taken, with or without the randomness import", async () => {
        expect(await refusedAs(sealedModule())).toBeUndefined();
        expect(await refusedAs(sealedModule({ imports: ["random"] }))).toBeUndefined();
        expect(MAX_PAGES).toBe(256);
        expect(await refusedAs(sealedModule({ memory: [0x01, 1, ...[0x80, 0x02]] }))).toBeUndefined();
    });

    it.each([
        ["bytes that are no module", text("not a module at all"), "not a WebAssembly module"],
        ["a module cut short", sealedModule().subarray(0, 40), "not a WebAssembly module"],
        ["a start function", sealedModule({ start: true }), "no start function"],
        ["an import that is not randomness", sealedModule({ imports: ["random", "clock"] }), "imports nothing but sealed.random"],
        ["a memory that is imported", sealedModule({ imports: ["memory"], memory: null }), "one memory of its own"],
        ["a memory with no stated most", sealedModule({ memory: [0x00, 1] }), "states its most pages"],
        ["a shared memory", sealedModule({ memory: [0x03, 1, 16] }), "states its most pages"],
        ["a memory of more pages than are allowed", sealedModule({ memory: [0x01, 1, ...[0x81, 0x02]] }), `at most ${MAX_PAGES} pages`],
        ["no memory exported", sealedModule({ without: "memory" }), "exports its memory"],
        ["no allocator", sealedModule({ without: "alloc" }), "`alloc`"],
        ["no version", sealedModule({ without: "version" }), "`version`"],
        ["no entry", sealedModule({ without: "run" }), "`run`"],
    ])("%s is refused before anything of it runs", async (_what, module, why) => {
        const said = await refusedAs(module as Uint8Array);
        expect(said).toMatch(/^module-refused: /);
        expect(said).toContain(why);
    });

    it("a module larger than the most is refused unread", () => {
        const large = new Uint8Array(MAX_MODULE + 1);
        large.set(sealedModule());
        expect(binaryFault(large)).toContain(`at most ${MAX_MODULE} bytes`);
    });
});

describe("one run of a module", () => {
    const input = pack([text("one"), text("two")], text("args"));

    it("hands the method and the input in, and takes the answer out of the module's memory", async () => {
        expect(await run({}, "echo", input.slice())).toEqual(input);
        expect(unpack(await run({}, "wrap", input.slice()))).toEqual({ records: [input], rest: bytes() });
        expect(unpack(await run({}, "reveal", input.slice()))).toEqual({ records: [], rest: input });
    });

    it("gives the module randomness and nothing else", async () => {
        const first = unpack(await run({ imports: ["random"], run: RUN.answersEightRandomBytes }, "any", pack([], bytes())))!.rest;
        const second = unpack(await run({ imports: ["random"], run: RUN.answersEightRandomBytes }, "any", pack([], bytes())))!.rest;
        expect([first.length, second.length]).toEqual([8, 8]);
        expect(first).not.toEqual(second);
    });

    it("is in an instance of its own: nothing of one call is there in the next", async () => {
        const module = await compileSealed(sealedModule({ run: RUN.answersHowOftenItsInstanceRan }));
        const counted = async () => new DataView(unpack(await runOnce(module, "count", pack([], bytes()), fillRandom))!.rest.buffer).getUint32(0, true);
        expect([await counted(), await counted(), await counted()]).toEqual([1, 1, 1]);
    });

    it("leaves the instance's memory wiped, whether the module answered or stopped", async () => {
        const instantiate = vi.spyOn(WebAssembly, "instantiate");
        const memoryOfLast = async () => new Uint8Array((((await instantiate.mock.results.at(-1)!.value) as WebAssembly.Instance).exports.memory as WebAssembly.Memory).buffer);
        await run({}, "echo", input.slice());
        expect((await memoryOfLast()).some((byte) => byte !== 0)).toBe(false);
        await failedAs(run({ run: RUN.traps }, "echo", input.slice()));
        expect((await memoryOfLast()).some((byte) => byte !== 0)).toBe(false);
    });

    it("a module's own refusal is said with its code", async () => {
        expect(await failedAs(run({ run: RUN.declines(7) }, "sum", input.slice()))).toEqual({ reason: "module-declined", code: 7 });
    });

    it.each([
        ["stops in a trap", { run: RUN.traps }],
        ["answers outside its memory", { run: RUN.answersOutsideItsMemory }],
        ["answers more than a call gives back", { memory: [0x01, ...[0x80, 0x01], ...[0x80, 0x01]], run: answerAt(1024, MAX_OUTPUT + 1) }],
        ["has no room for the input", { noRoom: true }],
        ["refuses without a code of its own", { run: RUN.declines(0) }],
        ["asks for randomness outside its memory", { imports: ["random" as const], run: [0x41, 0x7f, 0x41, 0x08, 0x10, 0x00, ...RUN.declines(1)] }],
    ])("a module that %s has failed, and nothing of it is answered", async (_what, shape) => {
        expect(await failedAs(run(shape, "echo", input.slice()))).toEqual({ reason: "module-failed", code: undefined });
    });

    it("a module of another version is refused", async () => {
        expect(await failedAs(run({ version: 2 }, "echo", input.slice()))).toEqual({ reason: "module-refused", code: undefined });
    });
});
