import { describe, expect, it, vi } from "vitest";
import { fromHex, toHex } from "../../../../../../external/psio/js/src/hex";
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
    const write = async (table: string, value: string | null, key = "01") => {
        expect(await store.tables.apply("scores", [{ table, key, value, check: false, expect: null }])).toBe(true);
        jobs.changed("scores", [table], new Map([[table, [key]]]));
    };
    return {
        write,
        jobs,
        install: (version = 1n) => write(program, toHex(Handler.encodeChecked({ version, wasm: Uint8Array.of(7) })), "00"),
        async read() {
            const row = await store.tables.get("scores", view, "01");
            return row && Projected.decode(fromHex(row));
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
            await h.write(name, "0a");
            await h.write("shared/v1/Handler", toHex(Handler.encodeChecked({ version: 1n, wasm: Uint8Array.of(7) })), "00");
            expect(run).not.toHaveBeenCalled();
            await h.install();
            await vi.waitFor(async () => expect(await h.read()).toMatchObject({ version: 1n, value: Uint8Array.of(10) }));
            await h.install();
            await h.write(name, "0b");
            await vi.waitFor(async () => expect(await h.read()).toMatchObject({ version: 1n, value: Uint8Array.of(11) }));
            expect(run).toHaveBeenCalledTimes(2);
            expect(run.mock.calls[1][0].current).toEqual(Uint8Array.of(10));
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
            await h.write(name, "01");
            await h.jobs.start();
            await vi.waitFor(() => expect(run).toHaveBeenCalledTimes(1));
            await h.write(name, "02");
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
        const execute = (body: string) =>
            reduce({ code: fromHex("0061736d01000000" + body).slice(), key: new Uint8Array(), current: null, incoming: null });
        expect(() => execute("0503010001")).toThrow(/memory/);
        expect(() => execute("040401700000")).toThrow(/table/);
        expect(() => execute("")).toThrow(/env.memory/);
        expect(() => execute("00ff")).toThrow(/section/);
    });
});
