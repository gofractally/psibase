// @vitest-environment node
import { afterEach, describe, expect, it, vi } from "vitest";

import { MAX_INPUT, MAX_LIBRARIES, MAX_MODULE, MAX_OUTPUT, MAX_PAGES, MAX_RECORDS, ModuleError, binaryFault, compileSealed, isMethod, librariesOf, pack, runOnce, unpack } from "./module";
import { fillRandom } from "./runner-core";
import { CALLS, RUN, type Shape, answerAt, libraryName, sealedModule } from "./wasm.testkit";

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

const HASH = "5e".repeat(32);
const LIBRARY = libraryName(HASH);
const LARGE = [0x01, ...[0x80, 0x01], ...[0x80, 0x02]];

describe("the libraries a sealed module names", () => {
    it("are imports of `run` from `lib:<package>/<module>@<hash>`: up to four of them, beside the randomness or without it", async () => {
        const four = Array.from({ length: MAX_LIBRARIES }, (_, i) => ({ library: libraryName(HASH, "tools", `part${i}`) }));
        expect(await refusedAs(sealedModule({ imports: [{ library: LIBRARY }] }))).toBeUndefined();
        expect(await refusedAs(sealedModule({ imports: ["random", ...four] }))).toBeUndefined();
        expect(await refusedAs(sealedModule({ imports: [...four, four[0], four[3]] }))).toBeUndefined();
        expect(librariesOf(await compileSealed(sealedModule({ imports: ["random", { library: libraryName(HASH, "range-proof", "prove.v2") }, { library: LIBRARY }, { library: LIBRARY }] })))).toEqual([
            { name: libraryName(HASH, "range-proof", "prove.v2"), package: "range-proof", module: "prove.v2", hash: HASH },
            { name: LIBRARY, package: "tools", module: "prove", hash: HASH },
        ]);
        expect(librariesOf(await compileSealed(sealedModule()))).toEqual([]);
    });

    it.each([
        ["another prefix", { library: `libs:tools/prove@${HASH}` }],
        ["no package", { library: `lib:prove@${HASH}` }],
        ["a package that is no app's name", { library: libraryName(HASH, "Tools") }],
        ["a package with a path in it", { library: `lib:tools/more/prove@${HASH}` }],
        ["a module's name that is none", { library: libraryName(HASH, "tools", "Prove") }],
        ["no hash", { library: "lib:tools/prove" }],
        ["a hash cut short", { library: libraryName(HASH.slice(1)) }],
        ["a hash in capitals", { library: libraryName(HASH.toUpperCase()) }],
        ["something after the hash", { library: `${LIBRARY}0` }],
        ["a field other than `run`", { library: LIBRARY, field: "alloc" }],
        ["a library's table", { library: LIBRARY, table: true as const }],
    ])("an import with %s is refused before anything runs", async (_what, wrong) => {
        const said = await refusedAs(sealedModule({ imports: [wrong] }));
        expect(said).toMatch(/^module-refused: /);
        expect(said).toContain("imports nothing but sealed.random and the `run` of a library");
    });

    it("a fifth library is refused", async () => {
        const five = Array.from({ length: MAX_LIBRARIES + 1 }, (_, i) => ({ library: libraryName(HASH, "tools", `part${i}`) }));
        expect(await refusedAs(sealedModule({ imports: five }))).toBe(`module-refused: a sealed module calls at most ${MAX_LIBRARIES} libraries`);
    });
});

describe("a module's call of a library", () => {
    const input = pack([text("one"), text("two")], text("args"));
    const calling = async (caller: Shape, library: Shape, method: string, given: Uint8Array) =>
        runOnce(await compileSealed(sealedModule({ ...caller, imports: [...(caller.imports ?? []), { library: LIBRARY }] })), method, given, fillRandom, new Map([[LIBRARY, await compileSealed(sealedModule(library))]]));
    const said = (running: Promise<unknown>) => running.then(
        () => undefined,
        (e: ModuleError) => `${e.reason}: ${e.message}`,
    );

    it("hands the library the method and the bytes the module names, and puts the library's answer into the module's memory", async () => {
        expect(unpack(await calling({ run: CALLS.andAnswersWhatItSaid(0) }, {}, "wrap", input.slice()))).toEqual({ records: [input], rest: bytes() });
        expect(unpack(await calling({ run: CALLS.andAnswersWhatItSaid(0) }, {}, "reveal", input.slice()))).toEqual({ records: [], rest: input });
        expect(unpack(await calling({ imports: ["random"], run: CALLS.andAnswersWhatItSaid(1) }, {}, "wrap", input.slice()))).toEqual({ records: [input], rest: bytes() });
        expect(await calling({ run: CALLS.withItsInputAsTheMethod(0) }, {}, "any", text("sum"))).toEqual(text("sum"));
    });

    it("gives the library randomness in the library's own memory, and nothing else", async () => {
        const random = async () => unpack(await calling({ run: CALLS.andAnswersWhatItSaid(0) }, { imports: ["random"], run: RUN.answersEightRandomBytes }, "any", pack([], bytes())))!.rest;
        const [first, second] = [await random(), await random()];
        expect([first.length, second.length]).toEqual([8, 8]);
        expect(first).not.toEqual(second);
    });

    it("has one instance of the library for the run, made new for every run", async () => {
        const counted = async (run: number[]) => new DataView(unpack(await calling({ run }, { run: RUN.answersHowOftenItsInstanceRan }, "count", pack([], bytes())))!.rest.buffer).getUint32(0, true);
        expect([await counted(CALLS.twiceAndAnswersWhatItSaidLast(0)), await counted(CALLS.twiceAndAnswersWhatItSaidLast(0)), await counted(CALLS.andAnswersWhatItSaid(0))]).toEqual([2, 2, 1]);
    });

    it("makes no instance of a library the run does not call", async () => {
        const made = vi.spyOn(WebAssembly, "Instance");
        expect(await calling({}, { run: RUN.traps }, "echo", input.slice())).toEqual(input);
        expect(made).not.toHaveBeenCalled();
    });

    it("hands the library's own refusal to the module with its code, and an answer of no bytes as at 1 and length 0", async () => {
        expect(await failedAs(calling({ run: CALLS.andAnswersWhatItSaid(0) }, { run: RUN.declines(9) }, "sum", input.slice()))).toEqual({ reason: "module-declined", code: 9 });
        expect(await calling({ run: CALLS.andAnswersNothingOfIt(0) }, { run: RUN.declines(9) }, "sum", input.slice())).toEqual(pack([], bytes()));
        expect(await calling({ run: CALLS.andAnswersWhatItSaid(0) }, { run: RUN.answersNothingAtAll }, "sum", input.slice())).toEqual(bytes());
        const number = async (library: Shape) => new DataView(unpack(await calling({ run: CALLS.andAnswersTheNumberItGot(0) }, library, "sum", input.slice()))!.rest.buffer).getBigUint64(0, true);
        expect([await number({ run: RUN.answersNothingAtAll }), await number({ run: RUN.declines(9) })]).toEqual([1n << 32n, 9n]);
    });

    it.each([
        ["a library that stops in a trap", {}, { run: RUN.traps }, "the module stopped before it answered"],
        ["a library that answers outside its memory", {}, { run: RUN.answersOutsideItsMemory }, "the library's answer is not within its memory, or is too large"],
        ["a library that answers more than a call gives back", { memory: LARGE }, { memory: LARGE, run: answerAt(1024, MAX_OUTPUT + 1) }, "the library's answer is not within its memory, or is too large"],
        ["a library that has no room for what it is handed", {}, { noRoom: true }, "the library had no room for what it was handed"],
        ["a library that refuses without a code of its own", {}, { run: RUN.declines(0) }, "the library refused without a code of its own"],
        ["an answer the module has no room for", { memory: [0x01, 1, 1] }, { memory: [0x01, 2, 2], run: answerAt(8, 100_000) }, "the module had no room for the library's answer"],
    ])("%s fails the whole run", async (_what, caller, library, why) => {
        expect(await said(calling({ ...caller, run: CALLS.andAnswersNothingOfIt(0) }, library, "echo", input.slice()))).toBe(`module-failed: ${why}`);
    });

    it("takes the most a call gives back from a library, and the most a call takes for one", async () => {
        expect(await calling({ memory: LARGE, run: CALLS.andAnswersNothingOfIt(0) }, { memory: LARGE, run: answerAt(1024, MAX_OUTPUT) }, "echo", input.slice())).toEqual(pack([], bytes()));
        expect(await calling({ memory: LARGE, run: CALLS.withInputAt(0, 0, MAX_INPUT) }, { memory: LARGE }, "echo", input.slice())).toEqual(pack([], bytes()));
    });

    it.each([
        ["input that is not within its memory", CALLS.withInputAt(0, 0x7fff0000, 16), "the module handed a library what is not within its memory"],
        ["input that ends after its memory", CALLS.withInputAt(0, 128 * 65536 - 8, 16), "the module handed a library what is not within its memory"],
        ["a method that is not within its memory", CALLS.withMethodAt(0, 0x7fff0000, 4), "the module handed a library what is not within its memory"],
        ["a method that ends after its memory", CALLS.withMethodAt(0, 128 * 65536 - 2, 4), "the module handed a library what is not within its memory"],
        ["more input than a call takes", CALLS.withInputAt(0, 0, MAX_INPUT + 1), "the module handed a library more than a call takes"],
    ])("a module that hands a library %s has failed", async (_what, run, why) => {
        expect(await said(calling({ memory: LARGE, run }, { memory: LARGE }, "echo", input.slice()))).toBe(`module-failed: ${why}`);
    });

    it("a module that asks a library for what is no method has failed", async () => {
        for (const method of ["Sum", "2sum", "", "a".repeat(65)])
            expect(await said(calling({ run: CALLS.withItsInputAsTheMethod(0) }, {}, "any", text(method)))).toBe("module-failed: the module asked a library for what is no method");
    });

    it("a library of another version is refused", async () => {
        expect(await failedAs(calling({ run: CALLS.andAnswersWhatItSaid(0) }, { version: 2 }, "echo", input.slice()))).toEqual({ reason: "module-refused", code: undefined });
    });

    it("leaves the module's memory and the library's wiped, whether the library answered or stopped", async () => {
        const Real = WebAssembly.Instance;
        const made: WebAssembly.Instance[] = [];
        vi.spyOn(WebAssembly, "Instance").mockImplementation(function (this: unknown, ...given: ConstructorParameters<typeof Real>) {
            const instance = new Real(...given);
            made.push(instance);
            return instance;
        } as never);
        const instantiate = vi.spyOn(WebAssembly, "instantiate");
        const notWiped = async () => {
            const memories = [...made, (await instantiate.mock.results.at(-1)!.value) as WebAssembly.Instance].map((instance) => new Uint8Array((instance.exports.memory as WebAssembly.Memory).buffer));
            return [memories.length, memories.filter((memory) => memory.some((byte) => byte !== 0)).length];
        };
        await calling({ run: CALLS.andAnswersWhatItSaid(0) }, {}, "wrap", input.slice());
        expect(await notWiped()).toEqual([2, 0]);
        await said(calling({ run: CALLS.andAnswersWhatItSaid(0) }, { run: RUN.answersOutsideItsMemory }, "wrap", input.slice()));
        expect(await notWiped()).toEqual([3, 0]);
    });
});
