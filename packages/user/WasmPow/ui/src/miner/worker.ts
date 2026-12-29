import { toHex, type PowExports } from "./pow";
import { bindWorkload, type CheckpointHost } from "./host";
import { mine } from "./search";
import type { QueuePractice, WorkerReply, WorkerRequest } from "./spin";

type Generator = CheckpointHost & {
    seed_ptr(): number;
    generate(): number;
    module_ptr(): number;
};

let generatorPromise: Promise<Generator> | undefined;
let cachedSeed = "";
let cachedModule: PowExports | undefined;

const post = (message: WorkerReply) => (self as unknown as Worker).postMessage(message);

const generator = () => {
    generatorPromise ??= (async () => {
        const response = await fetch("/pow.wasm", { cache: "no-cache" });
        if (!response.ok) throw new Error(`pow.wasm: ${response.status}`);
        const { instance } = await WebAssembly.instantiate(await response.arrayBuffer(), {});
        return instance.exports as unknown as Generator;
    })().catch((error) => {
        generatorPromise = undefined;
        throw error;
    });
    return generatorPromise;
};

const moduleFor = async (ticket: Uint8Array): Promise<PowExports> => {
    const seed = ticket.slice(0, 32);
    const seedHex = toHex(seed);
    if (cachedModule && cachedSeed === seedHex) return cachedModule;
    const gen = await generator();
    const pointer = gen.seed_ptr();
    if (pointer < 0 || pointer + 32 > gen.memory.buffer.byteLength) throw new Error("bad generator seed pointer");
    new Uint8Array(gen.memory.buffer, pointer, 32).set(seed);
    const length = gen.generate();
    const modulePointer = gen.module_ptr();
    if (length < 8 || length > 1024 * 1024 || modulePointer < 0 || modulePointer + length > gen.memory.buffer.byteLength) {
        throw new Error("bad generated module length");
    }
    const bytes = new Uint8Array(gen.memory.buffer, modulePointer, length).slice();
    const module = bindWorkload(await WebAssembly.compile(bytes), gen);
    cachedSeed = seedHex;
    cachedModule = module;
    return cachedModule;
};

// Cache the generator while the page is online. Loading it performs no mining.
// Retain the worker across stops so the next spin also works disconnected.
void generator().catch(() => {});
// Some engines can resolve the entire WebCrypto loop as microtasks. Take
// a worker task periodically so stop and next-ticket messages can run.
// A single search owns the channel. There is no timer or sleep.
const commands = new MessageChannel();
const pollCommands = () => new Promise<void>(resolve => {
    commands.port1.onmessage = () => resolve();
    commands.port2.postMessage(null);
});

let current = 0;
let queued: QueuePractice["next"] = null;
let idle = Promise.resolve();
self.onmessage = ({ data }: MessageEvent<WorkerRequest | QueuePractice | "stop">) => {
    if (data !== "stop" && "after" in data) {
        if (data.after === current) queued = data.next;
        return;
    }
    queued = null;
    current = data === "stop" ? 0 : data.id;
    if (data === "stop") return;
    // JSPI may still be unwinding a cancelled call. Never overlap calls on
    // the cached module's single memory.
    idle = idle.then(async () => {
        let request: WorkerRequest = data;
        while (current === request.id) {
            const { id, practice } = request;
            try {
                await mine(request, moduleFor, reply => {
                    if (current !== id) return;
                    if (reply.kind === "complete" && practice && queued) {
                        post({ ...reply, nextId: queued.id });
                    } else {
                        post(reply);
                    }
                }, undefined, () => current !== id, pollCommands);
            } catch (error) {
                if (current === id) post({ kind: "error", id, message: error instanceof Error ? error.message : String(error) });
                return;
            }
            // Consume at most one reservation. The UI must renew it for each
            // released coin. Live work always ends at its original deadline.
            if (current !== id || !practice || !queued) return;
            const next = queued;
            queued = null;
            current = next.id;
            request = {
                id: next.id, ticket: next.ticket, practice: true,
                deadline: performance.timeOrigin + performance.now() + next.durationMs,
            };
        }
    });
};
