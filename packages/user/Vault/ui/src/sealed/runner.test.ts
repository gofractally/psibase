// @vitest-environment node
import { sha256 } from "@noble/hashes/sha256";
import { bytesToHex } from "@noble/hashes/utils";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { pack, unpack } from "./module";
import { type FromRunner, MAX_KEPT, type RunnerPort, type ToRunner, fillRandom, serveRunner } from "./runner-core";
import { CALLS, RUN, libraryName, sealedModule } from "./wasm.testkit";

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

describe("WHAT THE VAULT'S WORKER POSTS TO THE RUNNER (a walled frame that runs an app's module): the walked message, and nothing is moved", () => {
    /** What lies beside the bytes in a buffer they were cut out of. */
    const BESIDE = 0xee;
    /** `length` bytes, each different from the one before it and none of them `ee`. */
    const some = (length: number, from: number) => Uint8Array.from({ length }, (_, i) => (from + i * 7) % 0xe0);
    /** `bytes` as an array that is a window onto a larger buffer: 16 other bytes before it and 8 after. */
    const cutOut = (bytes: Uint8Array): Uint8Array => {
        const whole = new Uint8Array(bytes.length + 24).fill(BESIDE);
        whole.set(bytes, 16);
        return whole.subarray(16, 16 + bytes.length);
    };
    const [HASH, LIBRARY] = ["aa".repeat(32), "bb".repeat(32)];
    type Prepare = Extract<ToRunner, { op: "prepare" }>;
    type Run = Extract<ToRunner, { op: "run" }>;

    /** A runner that keeps what reaches its port, and answers a request only when told. */
    const standIn = () => {
        const reached: ToRunner[] = [];
        let theirs: MessagePort | undefined;
        client.setRunnerDoor({
            make: (port) => {
                theirs = port;
                ports.push(port);
                port.onmessage = (event) => void reached.push(event.data as ToRunner);
                port.postMessage({ ready: true });
            },
            drop: () => undefined,
        });
        const arrives = (count: number) => vi.waitFor(() => expect(reached.length).toBe(count));
        return { reached, arrives, port: () => theirs, answer: (n: number, output?: Uint8Array) => theirs!.postMessage({ n, ok: true, output }) };
    };
    /** What the worker's side handed its port, in order: the message and whether anything came with it. (The runner's own posts are left out.) */
    const byTheWorker = (posts: { mock: { calls: unknown[][]; contexts: unknown[] } }, runner: ReturnType<typeof standIn>) => posts.mock.calls.filter((_, at) => posts.mock.contexts[at] !== runner.port());

    it("A CUT-OUT VIEW IN EACH OF THE THREE BYTE MEMBERS (a module, a library, the input) REACHES THE RUNNER'S PORT AS AN ARRAY OF EXACTLY ITS OWN SIZE: nothing that lay beside it crosses", async () => {
        const runner = standIn();
        const [module, library, input] = [some(40, 1), some(24, 3), some(32, 5)];
        const prepared = client.prepareModule(HASH, cutOut(module), [{ hash: LIBRARY, module: cutOut(library) }]);
        await runner.arrives(1);
        runner.answer(runner.reached[0].n);
        await prepared;
        const ran = client.runModule(HASH, "echo", cutOut(input));
        await runner.arrives(2);
        runner.answer(runner.reached[1].n, new Uint8Array([1]));
        await ran;
        const [first, second] = runner.reached as [Prepare, Run];
        const arrived = [first.module!, first.libraries![0].module, second.input];
        expect(arrived.map((array) => bytesToHex(array))).toEqual([module, library, input].map((array) => bytesToHex(array)));
        // THE WHOLE BUFFER that came with each: its own bytes and no other.
        expect(arrived.map((array) => [array.byteOffset, array.buffer.byteLength])).toEqual([[0, 40], [0, 24], [0, 32]]);
        expect(arrived.map((array) => new Uint8Array(array.buffer).includes(BESIDE))).toEqual([false, false, false]);
    });

    it("NO TRANSFER LIST IS PASSED, so nothing is moved: the worker's own arrays of a module and a library are whole after the post", async () => {
        const posts = vi.spyOn(MessagePort.prototype, "postMessage");
        try {
            const runner = standIn();
            const [module, library] = [some(40, 1), some(24, 3)];
            const [mine, lent] = [module.slice(), library.slice()];
            const prepared = client.prepareModule(HASH, mine, [{ hash: LIBRARY, module: lent }]);
            await runner.arrives(1);
            runner.answer(runner.reached[0].n);
            await prepared;
            const ran = client.runModule(HASH, "echo", some(32, 5));
            await runner.arrives(2);
            runner.answer(runner.reached[1].n, new Uint8Array([1]));
            await ran;
            // (One argument each: the message, and no list of what to move.)
            expect(byTheWorker(posts, runner).map((handed) => handed.length)).toEqual([1, 1]);
            expect([bytesToHex(mine), bytesToHex(lent)]).toEqual([bytesToHex(module), bytesToHex(library)]);
        } finally {
            posts.mockRestore();
        }
    });

    it("THE OPENED RECORDS STAY NOWHERE IN THE WORKER ONCE THEY ARE POSTED: its own array of the input and the copy it posted are zeros of their whole size BEFORE the runner answers, and the runner has the bytes", async () => {
        const posts = vi.spyOn(MessagePort.prototype, "postMessage");
        try {
            const runner = standIn();
            const opened = some(32, 5);
            const input = opened.slice();
            const ran = client.runModule(HASH, "echo", input);
            await runner.arrives(1);
            // (Nothing is answered yet.)
            const posted = byTheWorker(posts, runner).map(([message]) => message as Run);
            expect(posted.length).toBe(1);
            expect({ own: bytesToHex(input), posted: bytesToHex(posted[0].input), reached: bytesToHex((runner.reached[0] as Run).input) }).toEqual({
                own: "00".repeat(32),
                posted: "00".repeat(32),
                reached: bytesToHex(opened),
            });
            runner.answer(runner.reached[0].n, new Uint8Array([1]));
            await ran;
        } finally {
            posts.mockRestore();
        }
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

describe("THE OPENED RECORDS OF A RUN THAT NEVER REACHES THE RUNNER are wiped all the same: the array the run was handed is zeros of its whole size once the run has failed", () => {
    /** Opened records as a run is handed them (a record's text and the arguments), and whether any byte of them is left. */
    const opened = () => {
        const input = pack([text("amount 250")], text("args"));
        return { input, left: () => input.some((byte) => byte !== 0) };
    };

    it("where no runner can be made", async () => {
        client.setRunnerDoor(undefined);
        const { input, left } = opened();
        expect(await refusal(client.runModule("00".repeat(32), "echo", input))).toEqual({ said: undefined });
        expect(left()).toBe(false);
    });

    it("where the runner never starts", async () => {
        vi.useFakeTimers();
        client.setRunnerDoor({ make: () => void made++, drop: () => void dropped++ });
        const { input, left } = opened();
        const ran = refusal(client.runModule("00".repeat(32), "echo", input));
        await vi.advanceTimersByTimeAsync(client.READY_MS + 1);
        expect(await ran).toEqual({ said: undefined });
        expect([made, left()]).toEqual([1, false]);
    });

    it("where the runner is dropped before it started (the person left meanwhile)", async () => {
        client.setRunnerDoor({ make: () => void made++, drop: () => void dropped++ });
        const { input, left } = opened();
        const ran = refusal(client.runModule("00".repeat(32), "echo", input));
        await vi.waitFor(() => expect(made).toBe(1));
        client.dropRunner();
        expect(await ran).toEqual({ said: undefined });
        expect([dropped, left()]).toEqual([1, false]);
    });
});

describe("the libraries of a module, in the runner", () => {
    const library = named({ onlyChangesTheHash: 200 });
    const calling = (mark: number, of = library.hash, from = "tools", module = "prove") => named({ imports: [{ library: libraryName(of, from, module) }], run: CALLS.andAnswersWhatItSaid(0), onlyChangesTheHash: mark });
    const offered = (one: { module: Uint8Array; hash: string }) => ({ hash: one.hash, module: one.module.slice() });
    const lacks = (one: { hash: string }, from = "tools", module = "prove") => ({ said: "invalid-input", reason: "library-needed", package: from, module, hash: one.hash });
    const input = pack([text("one")], text("args"));

    it("says which library it lacks, by the package, the module and the hash the import names, and runs nothing until it holds it", async () => {
        const caller = calling(1);
        expect(await refusal(client.prepareModule(caller.hash, caller.module.slice()))).toEqual(lacks(library));
        expect(await refusal(client.runModule(caller.hash, "wrap", input.slice()))).toEqual(lacks(library));
        await client.prepareModule(caller.hash, undefined, [offered(library)]);
        expect(unpack(await client.runModule(caller.hash, "wrap", input.slice()))).toEqual({ records: [input], rest: text("") });
    });

    it("takes for a library the module kept under the hash the import names, and no other that was offered", async () => {
        const caller = calling(2);
        const other = named({ onlyChangesTheHash: 201 });
        expect(await refusal(client.prepareModule(caller.hash, caller.module.slice(), [offered(other)]))).toEqual(lacks(library));
        await client.prepareModule(caller.hash, undefined, [offered(other), offered(library)]);
    });

    it("keeps one compiled copy of a library for every module that names it", async () => {
        const [first, second] = [calling(3), calling(4, library.hash, "range-proof", "prove.v2")];
        await client.prepareModule(first.hash, first.module.slice(), [offered(library)]);
        await client.prepareModule(second.hash, second.module.slice());
        expect(unpack(await client.runModule(second.hash, "reveal", input.slice()))!.rest).toEqual(input);
    });

    it("refuses a library that calls a library, which runs as a module all the same", async () => {
        const middle = calling(5);
        const top = calling(6, middle.hash, "tools", "middle");
        expect(await refusal(client.prepareModule(top.hash, top.module.slice(), [offered(middle), offered(library)]))).toEqual({ said: "invalid-input", reason: "module-refused" });
        expect(await refusal(client.runModule(top.hash, "wrap", input.slice()))).toEqual({ said: "invalid-input", reason: "module-refused" });
        await client.prepareModule(middle.hash);
        expect(unpack(await client.runModule(middle.hash, "reveal", input.slice()))!.rest).toEqual(input);
    });

    it("keeps a library as it keeps a module: one unused longest is asked for again, and one a run used is not", async () => {
        const caller = calling(7);
        await client.prepareModule(caller.hash, caller.module.slice(), [offered(library)]);
        const others = Array.from({ length: MAX_KEPT - 2 }, (_, i) => named({ onlyChangesTheHash: 100 + i }));
        for (const { module, hash } of others) await client.prepareModule(hash, module.slice());
        await client.runModule(caller.hash, "wrap", input.slice());
        for (const { module, hash } of [named({ onlyChangesTheHash: 150 }), named({ onlyChangesTheHash: 151 })]) await client.prepareModule(hash, module.slice());
        await client.prepareModule(caller.hash);
        for (const { module, hash } of Array.from({ length: MAX_KEPT - 1 }, (_, i) => named({ onlyChangesTheHash: 160 + i }))) await client.prepareModule(hash, module.slice());
        expect(await refusal(client.prepareModule(caller.hash))).toEqual({ said: "invalid-input", reason: "module-needed" });
        expect(await refusal(client.prepareModule(caller.hash, caller.module.slice()))).toEqual(lacks(library));
    });
});
