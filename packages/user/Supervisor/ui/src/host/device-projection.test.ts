import { describe, expect, it, vi } from "vitest";
import { deviceProjections, Handler, Projected, type Run } from "./device-projection";
import { reduce } from "./device-reducer";
import { createSharedTables } from "./shared-sync";
import { memoryBackend } from "./tables";

const name = "shared/v1/Score",
    program = "device-handler/v1/Score",
    view = "device-view/v1/Score";
function setup(run: Run) {
    const backend = memoryBackend();
    const store = createSharedTables({ backend, user: "alice", chain: "test", shared: {} });
    const jobs = deviceProjections("alice", backend, run);
    const write = async (table: string, value: Uint8Array | null, key = Uint8Array.of(1)) => {
        expect(await store.tables.apply("scores", [{ table, key, value, check: false, expect: null }])).toBe(true);
        jobs.changed("scores", [table], new Map([[table, [key]]]));
    };
    return {
        write,
        jobs,
        install: (version = 1n) => write(program, Handler.encodeChecked({ version, wasm: Uint8Array.of(7) }), Uint8Array.of(0)),
        async read() {
            const row = await store.tables.get("scores", view, Uint8Array.of(1));
            return row && Projected.decode(row);
        },
        close() {
            jobs.stop();
            store.close();
        },
    };
}
describe("device-local Wasm projections", () => {
    it("ignores data as code, tracks each key version, catches up on local install and resets on upgrade", async () => {
        const run = vi.fn<Run>(async ({ incoming }) => incoming);
        const h = setup(run);
        try {
            await h.jobs.start();
            await h.write(name, Uint8Array.of(10));
            await h.write("shared/v1/Handler", Handler.encodeChecked({ version: 1n, wasm: Uint8Array.of(7) }), Uint8Array.of(0));
            expect(run).not.toHaveBeenCalled();
            await h.install();
            await vi.waitFor(async () => expect(await h.read()).toMatchObject({ version: 1n, value: Uint8Array.of(10) }));
            await h.install();
            await h.write(name, Uint8Array.of(11));
            await vi.waitFor(async () => expect(await h.read()).toMatchObject({ version: 1n, value: Uint8Array.of(11) }));
            expect(run).toHaveBeenCalledTimes(2);
            expect(run.mock.calls[1][0].current).toEqual(Uint8Array.of(10));
            expect(run.mock.calls[1][0].current?.buffer.byteLength).toBe(1);
            expect(run.mock.calls[1][0].code.buffer.byteLength).toBe(1);
            await h.install(2n);
            await vi.waitFor(async () => expect(await h.read()).toMatchObject({ version: 2n }));
            expect(run.mock.calls[2][0].current).toBeNull();
            await h.write(name, null);
            await vi.waitFor(async () => expect(await h.read()).toMatchObject({ value: null }));
        } finally {
            h.close();
        }
    });
    it("drops results raced by a new edit or session shutdown", async () => {
        let answer: (v: Uint8Array) => void = () => {};
        const run = vi.fn<Run>(
            () =>
                new Promise((r) => {
                    answer = r;
                }),
        );
        const h = setup(run);
        try {
            await h.install();
            await h.write(name, Uint8Array.of(1));
            await h.jobs.start();
            await vi.waitFor(() => expect(run).toHaveBeenCalledTimes(1));
            await h.write(name, Uint8Array.of(2));
            answer(Uint8Array.of(1));
            await vi.waitFor(() => expect(run).toHaveBeenCalledTimes(2));
            expect(await h.read()).toBeNull();
            h.jobs.stop();
            expect(run.mock.calls[1][1].aborted).toBe(true);
            answer(Uint8Array.of(2));
            await Promise.resolve();
            expect(await h.read()).toBeNull();
        } finally {
            h.close();
        }
    });
    it("refuses extra memories, tables and other imports before instantiating", () => {
        const execute = (...sections: number[]) =>
            reduce({
                code: Uint8Array.of(0, 97, 115, 109, 1, 0, 0, 0, ...sections),
                key: new Uint8Array(), current: null, incoming: null,
            });
        expect(() => execute(5, 3, 1, 0, 1)).toThrow(/memory/);
        expect(() => execute(4, 4, 1, 112, 0, 0)).toThrow(/table/);
        expect(() => execute()).toThrow(/env.memory/);
        expect(() => execute(0, 255)).toThrow(/section/);
    });
});
