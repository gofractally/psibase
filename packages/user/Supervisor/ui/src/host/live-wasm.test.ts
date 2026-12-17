// @vitest-environment node
// A PAGE'S LIVE QUERY THROUGH THE REAL `supervisor.wasm` AND A REAL CLIENT PLUGIN OF CONTRACT 2, driven by the host
// (host.ts) as a page's frame drives it. No node and no chain: the plugin (rust/psibase_broker/tests/live-plugin)
// keeps one text in memory and answers a live query with the query's bytes and that text.
//
// It runs where both modules are built, and is skipped where they are not:
//
//   (cd rust && cargo build --release -p psibase_broker --target wasm32-unknown-unknown)
//   (cd rust/psibase_broker/tests/live-plugin && cargo build --release --target wasm32-unknown-unknown \
//      && cargo build --release --target wasm32-unknown-unknown --features contract-1 --target-dir target/contract-1)
import { existsSync, readFileSync } from "node:fs";
import { resolve } from "node:path";
import { describe, expect, it } from "vitest";

import { type Channel, ClientHost, type HostDeps, type Payload } from "./host";
import { memorySubscribed } from "./subscribed";

const ROOT = resolve(import.meta.dirname, "../../../../../..");
// A build names its own files (the ctest entry `Supervisor-live-wasm-test` of rust/CMakeLists.txt: the
// `supervisor.wasm` the build ships, and the plugin as that entry's two set-up entries build it). Where a file
// is named, nothing is skipped: a named file that is not there fails the test.
const NAMED = [process.env.LIVE_WASM_SUPERVISOR, process.env.LIVE_WASM_PLUGIN, process.env.LIVE_WASM_PLUGIN_OF_CONTRACT_1];
const SUPERVISOR = NAMED[0] ?? `${ROOT}/rust/target/wasm32-unknown-unknown/release/psibase_broker.wasm`;
const PLUGIN = NAMED[1] ?? `${ROOT}/rust/psibase_broker/tests/live-plugin/target/wasm32-unknown-unknown/release/live_plugin.wasm`;
const PLUGIN_OF_CONTRACT_1 =
    NAMED[2] ?? `${ROOT}/rust/psibase_broker/tests/live-plugin/target/contract-1/wasm32-unknown-unknown/release/live_plugin.wasm`;
const built = NAMED.some((file) => file !== undefined) || [SUPERVISOR, PLUGIN, PLUGIN_OF_CONTRACT_1].every((file) => existsSync(file));

const turns = (ms = 30) => new Promise((r) => setTimeout(r, ms));
/** A query that is no text, and what the board answers it with while its text is `text`. */
const QUERY = new Uint8Array([0, 0xff, 0x80, 0xc3, 0x28]);
const answerOf = (text: string) => new Uint8Array([...QUERY, ...new TextEncoder().encode(text)]);

/** A host for nobody (no fuel, no socket) whose app `board` has the plugin at `plugin`. */
const made = (plugin: string) => {
    const host = new ClientHost({
        user: "",
        chain: "c0ffee",
        token: () => undefined,
        session: 1,
        broker: () => WebAssembly.compile(readFileSync(SUPERVISOR)),
        loadPlugin: async (app: string) => (app === "board" ? WebAssembly.compile(readFileSync(plugin)) : undefined),
        subscribed: memorySubscribed(),
        now: () => Date.now(),
        setTimeout: (run: () => void, ms: number) => setTimeout(run, ms),
        clearTimeout: (handle: unknown) => clearTimeout(handle as ReturnType<typeof setTimeout>),
        log: () => undefined,
    } as unknown as HostDeps);
    const page = async () => {
        const got: Payload[] = [];
        const channel: Channel = { app: "board", send: (payload) => void got.push(payload) };
        host.attach(channel);
        for (let i = 0; i < 100 && !got.some((p) => p.kind === "state" && p.state.status === "live"); ++i) await turns();
        const of = <K extends Payload["kind"]>(kind: K) => got.filter((p): p is Extract<Payload, { kind: K }> => p.kind === kind);
        let last = 100;
        /** A plain call of the page's, answered. */
        const call = async (method: string, args: object = {}) => {
            const id = ++last;
            host.call(channel, id, method, JSON.stringify(args));
            await turns();
            const reply = of("reply").find((r) => r.id === id);
            if (!reply?.ok) throw new Error(`${method}: ${JSON.stringify(reply)}`);
            return JSON.parse(reply.json) as unknown;
        };
        return { channel, got, of, call };
    };
    return { host, page };
};

describe.skipIf(!built)("a page's live query through the real supervisor.wasm and a plugin of contract 2", () => {
    it("is answered at once and again after a change, in the plugin's own bytes; stopped, the plugin evaluates no more; a page that goes is stopped at the plugin too", async () => {
        const h = made(PLUGIN);
        const board = await h.page();
        h.host.live(board.channel, 1, QUERY);
        await turns();
        expect(board.of("live")).toEqual([{ kind: "live", id: 1, block: 1, pending: false, answer: answerOf("first") }]);
        expect(board.of("live")[0].answer).toBeInstanceOf(Uint8Array);
        // What the plugin reads changes: the next answer, unasked. (`pending`: the board says so of a text that ends in `?`.)
        await board.call("write", { text: "second?" });
        expect(board.of("live")).toHaveLength(2);
        expect(board.of("live")[1]).toEqual({ kind: "live", id: 1, block: 2, pending: true, answer: answerOf("second?") });
        expect(await board.call("evaluated")).toBe(2);
        // The page stops it: nothing more comes, and the plugin evaluates for nobody.
        h.host.liveStop(board.channel, 1);
        await board.call("write", { text: "third" });
        expect(board.of("live")).toHaveLength(2);
        expect(board.of("live-end")).toEqual([]);
        expect(await board.call("evaluated")).toBe(2);
        // Opened again it is answered as of now; then the page goes away.
        h.host.live(board.channel, 2, QUERY);
        await turns();
        expect(board.of("live")[2]).toEqual({ kind: "live", id: 2, block: 3, pending: false, answer: answerOf("third") });
        h.host.detach(board.channel);
        const next = await h.page();
        expect(await next.call("evaluated")).toBe(3);
        await next.call("write", { text: "fourth" });
        expect(await next.call("evaluated")).toBe(3);
        expect(board.of("live")).toHaveLength(3);
        h.host.end();
    });

    it("stays open, with nothing said, for as long as what it reads does not change: past the time a request has", async () => {
        let now = 1_000_000;
        const h = made(PLUGIN);
        (h.host as unknown as { deps: { now(): number } }).deps.now = () => now;
        const board = await h.page();
        h.host.live(board.channel, 1, QUERY);
        await turns();
        expect(board.of("live")).toHaveLength(1);
        // Ten times a request's time later the broker is told the time, and the query is as it was.
        now += 10 * 120_000;
        const inner = h.host as unknown as { broker: { tick(now: number): unknown }; process(outcome: unknown): void };
        inner.process(inner.broker.tick(now));
        expect(board.of("live-end")).toEqual([]);
        await board.call("write", { text: "later" });
        expect(board.of("live").at(-1)).toEqual({ kind: "live", id: 1, block: 2, pending: false, answer: answerOf("later") });
        h.host.end();
    });

    it("ends in words when the plugin's answer is more than a stream carries", async () => {
        const h = made(PLUGIN);
        const board = await h.page();
        h.host.live(board.channel, 1, new TextEncoder().encode("big"));
        await turns(200);
        expect(board.of("live")).toEqual([]);
        const ends = board.of("live-end");
        expect(ends).toHaveLength(1);
        expect(ends[0].message).toMatch(/ bytes is more than a stream carries \(8388608 bytes\)$/);
        h.host.end();
    });

    it("of a plugin exported without a contract is refused in words, and the plugin is not asked; its calls are answered as ever", async () => {
        const h = made(PLUGIN_OF_CONTRACT_1);
        const board = await h.page();
        h.host.live(board.channel, 1, QUERY);
        await turns();
        expect(board.of("live-end")).toEqual([
            { kind: "live-end", id: 1, message: "board's client plugin answers no live query: it is of contract 1, and only a module of contract 2 answers more than once" },
        ]);
        expect(await board.call("evaluated")).toBe(0);
        h.host.end();
    });
});
