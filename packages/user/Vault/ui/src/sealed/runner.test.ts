// @vitest-environment node
import { sha256 } from "@noble/hashes/sha256";
import { bytesToHex } from "@noble/hashes/utils";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { pack, unpack } from "./module";
import { type FromRunner, MAX_KEPT, type RunnerPort, type ToRunner, fillRandom, serveRunner } from "./runner-core";
import { RUN, sealedModule } from "./wasm.testkit";

let client: typeof import("./runner-client");
let made: number;
let dropped: number;
let ports: MessagePort[];

const inProcess = () => ({
    make: (port: MessagePort) => {
        made++;
        ports.push(port);
        serveRunner(port, fillRandom);
    },
    drop: () => void dropped++,
});

beforeEach(async () => {
    vi.resetModules();
    client = await import("./runner-client");
    made = 0;
    dropped = 0;
    ports = [];
    client.setRunnerDoor(inProcess());
});
afterEach(() => {
    client.setRunnerDoor(undefined);
    ports.forEach((port) => port.close());
    vi.useRealTimers();
});

const named = (shape: Parameters<typeof sealedModule>[0] = {}) => {
    const module = sealedModule(shape);
    return { module, hash: bytesToHex(sha256(module)) };
};
const refusal = (asked: Promise<unknown>) => asked.then(
    () => undefined,
    (e: { code?: string; detail?: Record<string, unknown>; message: string }) => ({ said: e.code, ...e.detail }),
);
const text = (value: string) => new TextEncoder().encode(value);

describe("the runner, asked by the vault's worker", () => {
    it("is made at the first need and kept: one runner serves every call after", async () => {
        expect(made).toBe(0);
        const { module, hash } = named();
        await client.prepareModule(hash, module.slice());
        const input = pack([text("one")], text("args"));
        expect(await client.runModule(hash, "echo", input.slice())).toEqual(input);
        expect(unpack(await client.runModule(hash, "reveal", input.slice()))!.rest).toEqual(input);
        expect([made, dropped]).toEqual([1, 0]);
    });

    it("says it needs a module's bytes where it holds none for the hash, and runs none", async () => {
        const { module, hash } = named();
        expect(await refusal(client.prepareModule(hash))).toEqual({ said: "invalid-input", reason: "module-needed" });
        expect(await refusal(client.runModule(hash, "echo", pack([], text(""))))).toEqual({ said: "invalid-input", reason: "module-needed" });
        await client.prepareModule(hash, module.slice());
        await client.prepareModule(hash);
    });

    it("refuses bytes that are no sealed module, and holds nothing for their hash", async () => {
        const { module, hash } = named({ start: true });
        expect(await refusal(client.prepareModule(hash, module.slice()))).toEqual({ said: "invalid-input", reason: "module-refused" });
        expect(await refusal(client.prepareModule(hash))).toEqual({ said: "invalid-input", reason: "module-needed" });
    });

    it("says a module's own refusal with its code, and a module that stopped as failed", async () => {
        const declines = named({ run: RUN.declines(42) });
        await client.prepareModule(declines.hash, declines.module.slice());
        expect(await refusal(client.runModule(declines.hash, "sum", pack([], text(""))))).toEqual({ said: "invalid-input", reason: "module-declined", code: 42 });
        const traps = named({ run: RUN.traps });
        await client.prepareModule(traps.hash, traps.module.slice());
        expect(await refusal(client.runModule(traps.hash, "sum", pack([], text(""))))).toEqual({ said: "invalid-input", reason: "module-failed" });
    });

    it(`keeps the ${MAX_KEPT} modules used last: the one unused longest is asked for again`, async () => {
        const modules = Array.from({ length: MAX_KEPT + 1 }, (_, i) => named({ onlyChangesTheHash: i }));
        for (const { module, hash } of modules.slice(0, MAX_KEPT)) await client.prepareModule(hash, module.slice());
        await client.prepareModule(modules[0].hash);
        await client.prepareModule(modules[MAX_KEPT].hash, modules[MAX_KEPT].module.slice());
        expect(await refusal(client.prepareModule(modules[1].hash))).toEqual({ said: "invalid-input", reason: "module-needed" });
        await client.prepareModule(modules[0].hash);
        await client.prepareModule(modules[2].hash);
    });

    it("is destroyed when dropped: the next call makes another, which holds no module", async () => {
        const { module, hash } = named();
        await client.prepareModule(hash, module.slice());
        client.dropRunner();
        expect([made, dropped]).toEqual([1, 1]);
        expect(await refusal(client.prepareModule(hash))).toEqual({ said: "invalid-input", reason: "module-needed" });
        expect([made, dropped]).toEqual([2, 1]);
    });

    it("has one request at a time: a second waits for the first one's answer", async () => {
        const { module, hash } = named();
        const sent: string[] = [];
        client.setRunnerDoor({
            make: (port) => {
                const inner = new MessageChannel();
                ports.push(port, inner.port1, inner.port2);
                serveRunner(inner.port2, fillRandom);
                inner.port1.onmessage = (event) => port.postMessage(event.data);
                port.onmessage = (event) => {
                    sent.push(`${event.data.op} ${event.data.n}`);
                    setTimeout(() => inner.port1.postMessage(event.data), 20);
                };
            },
            drop: () => undefined,
        });
        const first = client.prepareModule(hash, module.slice());
        const second = client.runModule(hash, "echo", pack([], text("x")));
        await new Promise((r) => setTimeout(r, 10));
        expect(sent).toEqual(["prepare 1"]);
        await first;
        await second;
        expect(sent).toEqual(["prepare 1", "run 2"]);
    });
});

describe("the runner, of what it was handed", () => {
    it("wipes the opened input once the call is over, whether the module answered or stopped", async () => {
        const said: FromRunner[] = [];
        const port: RunnerPort = { postMessage: (message) => void said.push(message), onmessage: null };
        serveRunner(port, fillRandom);
        const answered = async (asked: ToRunner) => {
            port.onmessage!({ data: asked } as MessageEvent);
            await vi.waitFor(() => expect(said.some((one) => "n" in one && one.n === asked.n)).toBe(true));
            return said.at(-1);
        };
        const good = named();
        const stops = named({ run: RUN.traps });
        await answered({ n: 1, op: "prepare", hash: good.hash, module: good.module });
        await answered({ n: 2, op: "prepare", hash: stops.hash, module: stops.module });
        const input = pack([text("amount 250")], text("args"));
        expect(await answered({ n: 3, op: "run", hash: good.hash, method: "echo", input })).toMatchObject({ n: 3, ok: true });
        expect(input.some((byte) => byte !== 0)).toBe(false);
        const again = pack([text("amount 250")], text("args"));
        expect(await answered({ n: 4, op: "run", hash: stops.hash, method: "echo", input: again })).toMatchObject({ n: 4, ok: false, reason: "module-failed" });
        expect(again.some((byte) => byte !== 0)).toBe(false);
    });
});

describe("a runner that does not answer", () => {
    it("that never starts is given up on, and the next call makes another", async () => {
        vi.useFakeTimers();
        client.setRunnerDoor({ make: () => void made++, drop: () => void dropped++ });
        const asked = refusal(client.prepareModule("00".repeat(32)));
        await vi.advanceTimersByTimeAsync(client.READY_MS + 1);
        expect(await asked).toEqual({ said: undefined });
        expect([made, dropped]).toEqual([1, 1]);
        const again = refusal(client.prepareModule("00".repeat(32)));
        await vi.advanceTimersByTimeAsync(client.READY_MS + 1);
        await again;
        expect([made, dropped]).toEqual([2, 2]);
    });

    it("that does not answer a call in time is destroyed, the call has failed, and the call waiting behind it is served by a new one", async () => {
        vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout"] });
        const { module, hash } = named();
        let silent = true;
        client.setRunnerDoor({
            make: (port) => {
                made++;
                ports.push(port);
                if (silent) port.postMessage({ ready: true });
                else serveRunner(port, fillRandom);
                silent = false;
            },
            drop: () => void dropped++,
        });
        const stuck = refusal(client.runModule(hash, "echo", pack([], text("x"))));
        const behind = refusal(client.prepareModule(hash, module.slice()));
        for (let turns = 0; turns < 5; turns++) await new Promise((r) => setImmediate(r));
        await vi.advanceTimersByTimeAsync(client.ANSWER_MS - 1);
        expect([made, dropped]).toEqual([1, 0]);
        await vi.advanceTimersByTimeAsync(2);
        expect(await stuck).toEqual({ said: "invalid-input", reason: "module-failed" });
        expect(await behind).toBeUndefined();
        expect([made, dropped]).toEqual([2, 1]);
    });
});

describe("where no runner can be made", () => {
    it("a call fails, and not as the caller's input", async () => {
        client.setRunnerDoor(undefined);
        expect(await refusal(client.prepareModule("00".repeat(32)))).toEqual({ said: undefined });
    });
});
