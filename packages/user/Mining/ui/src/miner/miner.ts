// The miner: background threads of WebAssembly, or the graphics
// processor, over one job at a time. It knows nothing of the chain: a job
// is a header and a target, and what it finds is a header.

import { GpuMiner, type GpuReport } from "./gpu";
import { withTime } from "./header";

export type Engine = "threads" | "gpu";

export type Settings = {
    engine: Engine;
    /** Background threads (the engine "threads"). */
    threads: number;
    /** The part of each thread's time, or of the graphics processor's, spent hashing: 0.05 to 1. */
    effort: number;
};

export type Job = { id: number; header: Uint8Array; target: Uint8Array };

type Events = {
    hashes(count: number): void;
    found(jobId: number, header: Uint8Array): void;
    failed(why: string): void;
};

/** The time fields the graphics processor uses: apart from the threads'. */
const GPU_TIMES = 0x4000_0000;

export class Miner {
    private workers: Worker[] = [];
    private ready = 0;
    private job: Job | undefined;
    private settings: Settings | undefined;
    private gpu: GpuMiner | undefined;
    private gpuRun = 0;

    constructor(private events: Events) {}

    /** What the browser offers to compute on. */
    static async graphics(): Promise<GpuMiner | GpuReport> {
        try {
            return await GpuMiner.create();
        } catch (error) {
            return { adapter: null, why: error instanceof Error ? error.message : String(error) };
        }
    }

    useGraphics(gpu: GpuMiner | undefined) {
        this.gpu = gpu;
    }

    get running(): boolean {
        return this.settings !== undefined;
    }

    start(settings: Settings, job: Job) {
        this.stop();
        this.settings = settings;
        this.job = job;
        if (settings.engine === "gpu" && this.gpu) {
            void this.graphicsLoop(++this.gpuRun);
            return;
        }
        for (let i = 0; i < settings.threads; i++) {
            const worker = new Worker(new URL("./worker.ts", import.meta.url), { type: "module" });
            worker.onmessage = (event: MessageEvent) => {
                const message = event.data as { kind: string; id: number; count: number; header: Uint8Array };
                if (message.kind === "ready") {
                    this.ready++;
                    this.give(worker, i);
                } else if (message.kind === "hashes") {
                    this.events.hashes(message.count);
                } else if (message.kind === "found") {
                    this.events.found(message.id, message.header);
                }
            };
            worker.onerror = (event) => this.events.failed(event.message || "a background thread could not start");
            this.workers.push(worker);
        }
    }

    /** Another header and target: every thread leaves the old one at once. */
    setJob(job: Job) {
        this.job = job;
        this.workers.forEach((worker, i) => this.give(worker, i));
    }

    /** Another level of effort, without starting again. */
    setEffort(effort: number) {
        if (!this.settings) return;
        this.settings = { ...this.settings, effort };
        this.workers.forEach((worker, i) => this.give(worker, i));
    }

    stop() {
        this.gpuRun++;
        this.workers.forEach((worker) => worker.terminate());
        this.workers = [];
        this.ready = 0;
        this.settings = undefined;
    }

    private give(worker: Worker, index: number) {
        if (!this.job || !this.settings) return;
        worker.postMessage({
            kind: "work",
            id: this.job.id,
            header: this.job.header,
            target: this.job.target,
            time: index,
            timeStep: this.settings.threads,
            effort: this.settings.effort,
        });
    }

    private async graphicsLoop(run: number) {
        const gpu = this.gpu!;
        let time = GPU_TIMES;
        let start = 0;
        /** Rows of 65536 nonces a dispatch: adjusted towards dispatches of about 100 ms. */
        let rows = 16;
        try {
            while (run === this.gpuRun && this.job && this.settings) {
                const job = this.job;
                const header = withTime(job.header, time);
                const count = Math.min(rows, Math.floor((2 ** 32 - start) / GpuMiner.width));
                const began = performance.now();
                const result = await gpu.scan(header, job.target, start, count);
                const took = performance.now() - began;
                if (run !== this.gpuRun) return;
                this.events.hashes(result.tried);
                if (result.count > 0 && job === this.job) {
                    const found = header.slice();
                    new DataView(found.buffer).setUint32(76, result.nonce, true);
                    this.events.found(job.id, found);
                }
                start += result.tried;
                if (start >= 2 ** 32) {
                    start = 0;
                    time = (time + 1) >>> 0;
                }
                if (took > 0) rows = Math.max(1, Math.min(4096, Math.round((rows * 100) / took)));
                const effort = this.settings.effort;
                const idle = effort >= 1 ? 0 : took * (1 / Math.max(effort, 0.05) - 1);
                await new Promise((resume) => setTimeout(resume, idle));
            }
        } catch (error) {
            if (run === this.gpuRun) this.events.failed(error instanceof Error ? error.message : String(error));
        }
    }
}

/**
 * Whether the graphics processor's hash is the WebAssembly module's: the
 * same 65,536 nonces of one header at a target one hash in 64 meets,
 * counted by both. A graphics processor that disagrees is not used.
 */
export async function graphicsAgrees(gpu: GpuMiner): Promise<{ agrees: boolean; gpu: number; wasm: number }> {
    const header = new Uint8Array(80);
    for (let i = 0; i < 80; i++) header[i] = (i * 31 + 7) & 0xff;
    const target = new Uint8Array(32).fill(0xff);
    target[0] = 0x03;
    const { instance } = await WebAssembly.instantiateStreaming(fetch("/miner.wasm"), {});
    const wasm = instance.exports as unknown as { memory: WebAssembly.Memory; buffer(): number; prepare(): void; scan(start: number, count: number): bigint };
    const bytes = new Uint8Array(wasm.memory.buffer, wasm.buffer(), 112);
    bytes.set(header, 0);
    bytes.set(target, 80);
    wasm.prepare();
    const first = 0xffff_8000; // the run wraps past 2^32
    let met = 0;
    let last = -1;
    for (let done = 0; done < GpuMiner.width; ) {
        const found = wasm.scan((first + done) >>> 0, GpuMiner.width - done);
        if (found < 0n) break;
        met++;
        last = Number(found);
        done = ((Number(found) - first) >>> 0) + 1;
    }
    const result = await gpu.scan(header, target, first, 1);
    // The graphics processor names one of those that met it: it must be one the module finds too.
    let named = result.count === 0;
    if (!named) {
        bytes.set(header, 0);
        wasm.prepare();
        named = wasm.scan(result.nonce, 1) === BigInt(result.nonce);
    }
    void last;
    return { agrees: result.count === met && named, gpu: result.count, wasm: met };
}
