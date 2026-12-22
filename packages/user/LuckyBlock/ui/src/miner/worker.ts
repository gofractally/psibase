// One background thread of LuckyBlock's page: it loads the miner module (this site's /miner.wasm), makes
// the miner of a round when first asked to spin in it, and runs one spin at a time.
//
// In:  a WorkerRequest (spin.ts), or "stop"
// Out: WorkerReply: progress while it spins, then complete; or error
import { toHex } from "./bytes";
import { type Engine, engineFor } from "./engine";
import { mine } from "./search";
import type { WorkerReply, WorkerRequest } from "./spin";

let modulePromise: Promise<WebAssembly.Module> | undefined;
let cachedSeed = "";
let cachedEngine: Engine | undefined;

const post = (message: WorkerReply) => (self as unknown as Worker).postMessage(message);

const minerModule = () => {
    modulePromise ??= (async () => {
        const response = await fetch("/miner.wasm", { cache: "no-cache" });
        if (!response.ok) throw new Error(`miner.wasm: ${response.status}`);
        return WebAssembly.compile(await response.arrayBuffer());
    })().catch((error) => {
        modulePromise = undefined;
        throw error;
    });
    return modulePromise;
};

// A round's miner is made once and kept for the round's spins.
const roundEngine = async (seed: Uint8Array, program: Uint8Array | undefined): Promise<Engine> => {
    const key = toHex(seed) + (program ? toHex(program) : "");
    if (cachedEngine && cachedSeed === key) return cachedEngine;
    const engine = await engineFor(await minerModule(), seed, program);
    cachedSeed = key;
    cachedEngine = engine;
    return engine;
};

// Fetch the module while the page is online. Loading it tries nothing.
void minerModule().catch(() => {});

// A run of tries is one call into WebAssembly. Between runs the thread takes a task of its own, so a
// "stop" or the next request that arrived meanwhile is read. No timer and no sleep.
const commands = new MessageChannel();
const pollCommands = () =>
    new Promise<void>((resolve) => {
        commands.port1.onmessage = () => resolve();
        commands.port2.postMessage(null);
    });

let current = 0;
let idle = Promise.resolve();
self.onmessage = ({ data }: MessageEvent<WorkerRequest | "stop">) => {
    current = data === "stop" ? 0 : data.id;
    if (data === "stop") return;
    // One spin at a time: the round's miner has one memory.
    idle = idle.then(async () => {
        const { id } = data;
        if (current !== id) return;
        try {
            await mine(data, roundEngine, (reply) => current === id && post(reply), undefined, () => current !== id, pollCommands);
        } catch (error) {
            if (current === id) post({ kind: "error", id, message: error instanceof Error ? error.message : String(error) });
        }
    });
};
