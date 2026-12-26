// The contract's version (module.ts `CONTRACT`): a module says which one it was built for, the shell is told, and
// one this client does not run is refused in words before anything of it runs. As the supervisor's host checks its
// own (packages/user/Supervisor/ui/src/host/wasm-module.test.ts) and clpsi its own (rust/clpsi/src/wasm.rs).
import { describe, expect, it } from "vitest";

import { BUILT_FOR_NEWER, BUILT_FOR_OLDER, ModuleRefused, startModule } from "./module";

/** A smallest module: memory, alloc, deliver, schema, and `contract() -> said` if `said` is given. `runs`: whether its `_initialize` returns (it traps otherwise). */
const moduleSaying = (said: number | undefined, runs: boolean): Uint8Array => {
    const text = (s: string) => [s.length, ...new TextEncoder().encode(s)];
    const section = (id: number, body: number[]) => [id, body.length, ...body];
    const exported = (name: string, kind: number, index: number) => [...text(name), kind, index];
    const exports = [
        exported("memory", 2, 0),
        exported("alloc", 0, 1),
        exported("deliver", 0, 2),
        exported("schema", 0, 3),
        ...(said === undefined ? [] : [exported("contract", 0, 0)]),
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
            // `unreachable`, or nothing
            ...(runs ? [2, 0, 0x0b] : [3, 0, 0x00, 0x0b]),
        ]),
    ]);
};
const start = (said: number | undefined, runs = true) => startModule("app/view", moduleSaying(said, runs), () => undefined);
const refusal = (said: number) =>
    start(said, false).then(
        () => undefined,
        (e) => e,
    );

describe("the contract a view was built for", () => {
    it("a module that says nothing is of version 1 and is run", async () => {
        expect((await start(undefined)).contract).toBe(1);
    });
    it("a module of contract 2, the one that is answered more than once, is run, and what it said is kept for the shell", async () => {
        expect((await start(2)).contract).toBe(2);
        expect((await start(1)).contract).toBe(1);
    });
    it("a module built for a newer contract is refused in words, before it runs", async () => {
        const refused = await refusal(3);
        expect(refused).toBeInstanceOf(ModuleRefused);
        expect(refused.message).toBe(`app/view: ${BUILT_FOR_NEWER}`);
    });
    it("a module built for a contract older than any this client runs is refused in words, before it runs", async () => {
        const refused = await refusal(0);
        expect(refused).toBeInstanceOf(ModuleRefused);
        expect(refused.message).toBe(`app/view: ${BUILT_FOR_OLDER}`);
    });
    it("a module that is run is set up first (what the refused never are)", async () => {
        await expect(start(2, false)).rejects.toThrow(WebAssembly.RuntimeError);
    });
});
