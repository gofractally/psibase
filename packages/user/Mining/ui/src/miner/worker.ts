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
/**
 * HOW LONG A BATCH IS, AND WHY IT MATTERS. A batch is one call into the
 * module, and the browser does not end a terminated thread in the middle
 * of one: it waits for the call to return (Chromium gives it 2 s before it
 * forces it). So after the page's Stop this thread goes on hashing for
 * the rest of the batch it is in, and the length of a batch is the bound
 * on that. Batches are aimed at `BATCH_MS` of this thread's time and are
 * never asked to be more than twice what the last measurement says that
 * is: at most about 100 ms.
 */
const BATCH_MS = 50;
/** Nonces a batch: adjusted towards batches of `BATCH_MS`. */
let run = 20_000;

/**
 * The next batch's size, from what the last one tried and how long that
 * took. FROM WHAT IT TRIED, not from what it was asked: a scan that finds
 * a proof returns early, and reading its short time as the time of the
 * whole batch made the next one many times too long (at a faucet's easy
 * target, where most scans end with a proof, batches of over half a
 * second). A scan that found a proof in under a millisecond is no
 * measurement; and a batch never grows to more than twice the last.
 */
function nextRun(run: number, tried: number, took: number): number {
    // (Too short to time: a whole batch that took under a millisecond is too small, and is doubled.)
    if (took < 1) return Math.min(5_000_000, tried >= run ? run * 2 : run);
    const aimed = Math.round((tried / took) * BATCH_MS);
    return Math.max(1000, Math.min(5_000_000, run * 2, aimed));
}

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
        let tried = count;
        if (found >= 0n) {
            const header = work.header.slice();
            const view = new DataView(header.buffer);
            view.setUint32(68, work.time >>> 0, true);
            view.setUint32(76, Number(found), true);
            tried = Number(found) - nonce + 1;
            post({ kind: "hashes", id: work.id, count: tried });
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
        run = nextRun(run, tried, took);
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
