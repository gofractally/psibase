// One background thread of the miner: the WebAssembly module
// (packages/user/Mining/miner, served as this site's /miner.wasm) over runs of nonces. It owns one time
// field at a time, so no two threads try the same header; plain workers,
// no shared memory.
//
// In:  { kind: "work", id, header: Uint8Array(80), target: Uint8Array(32), time, timeStep, effort }
//      { kind: "stop" }
// Out: { kind: "ready" } once the module is loaded
//      { kind: "hashes", id, count }            after each run
//      { kind: "found", id, header: Uint8Array(80) }

type Exports = {
    memory: WebAssembly.Memory;
    buffer(): number;
    prepare(): void;
    scan(start: number, count: number): bigint;
};

type Work = { id: number; header: Uint8Array; target: Uint8Array; time: number; timeStep: number; effort: number };

let wasm: Exports | undefined;
let current: Work | undefined;
let generation = 0;
/** Nonces a run: adjusted towards runs of about 50 ms. */
let run = 20_000;

const post = (message: unknown, transfer: Transferable[] = []) => (self as unknown as Worker).postMessage(message, transfer);

function load(work: Work) {
    const bytes = new Uint8Array(wasm!.memory.buffer, wasm!.buffer(), 112);
    bytes.set(work.header, 0);
    new DataView(bytes.buffer, bytes.byteOffset, 112).setUint32(68, work.time >>> 0, true);
    bytes.set(work.target, 80);
    wasm!.prepare();
}

async function mine(mine: number) {
    const work = current!;
    load(work);
    let nonce = 0;
    while (mine === generation) {
        const began = performance.now();
        const count = Math.min(run, 2 ** 32 - nonce);
        const found = wasm!.scan(nonce, count);
        const took = performance.now() - began;
        if (found >= 0n) {
            const header = work.header.slice();
            const view = new DataView(header.buffer);
            view.setUint32(68, work.time >>> 0, true);
            view.setUint32(76, Number(found), true);
            post({ kind: "hashes", id: work.id, count: Number(found) - nonce + 1 });
            post({ kind: "found", id: work.id, header }, [header.buffer]);
            nonce = Number(found) + 1;
        } else {
            post({ kind: "hashes", id: work.id, count });
            nonce += count;
        }
        if (nonce >= 2 ** 32) {
            // This time field is used up: the next one that is this thread's.
            work.time = (work.time + work.timeStep) >>> 0;
            load(work);
            nonce = 0;
        }
        if (took > 0) run = Math.max(1000, Math.min(5_000_000, Math.round((run * 50) / took)));
        // THE LEVEL OF EFFORT: the part of this thread's time spent hashing.
        // The rest is slept; and the thread always yields, so that a stop is heard.
        const idle = work.effort >= 1 ? 0 : took * (1 / Math.max(work.effort, 0.05) - 1);
        await new Promise((resume) => setTimeout(resume, idle));
    }
}

self.onmessage = (event: MessageEvent) => {
    const message = event.data;
    generation++;
    if (message.kind === "work" && wasm) {
        current = message as Work;
        void mine(generation);
    }
};

void (async () => {
    const { instance } = await WebAssembly.instantiateStreaming(fetch("/miner.wasm"), {});
    wasm = instance.exports as unknown as Exports;
    post({ kind: "ready" });
})();
