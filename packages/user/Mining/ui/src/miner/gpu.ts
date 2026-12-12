// The miner on the graphics processor (WebGPU compute), where the
// browser offers one. The same hash as the WebAssembly miner, a grid of
// nonces a dispatch.

import shader from "./sha256d.wgsl?raw";

const K = new Uint32Array([
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
    0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
    0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
    0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
    0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
]);
const INIT = [0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19];
const rotr = (x: number, n: number) => (x >>> n) | (x << (32 - n));

/** The state after a header's first 64 bytes: one compression, done once a commitment. */
export function midstate(header: Uint8Array): Uint32Array {
    const view = new DataView(header.buffer, header.byteOffset, 80);
    const w = new Uint32Array(64);
    for (let i = 0; i < 16; i++) w[i] = view.getUint32(4 * i, false);
    for (let i = 16; i < 64; i++) {
        const s0 = rotr(w[i - 15]!, 7) ^ rotr(w[i - 15]!, 18) ^ (w[i - 15]! >>> 3);
        const s1 = rotr(w[i - 2]!, 17) ^ rotr(w[i - 2]!, 19) ^ (w[i - 2]! >>> 10);
        w[i] = (w[i - 16]! + s0 + w[i - 7]! + s1) | 0;
    }
    let [a, b, c, d, e, f, g, h] = INIT as [number, number, number, number, number, number, number, number];
    for (let i = 0; i < 64; i++) {
        const t1 = (h + (rotr(e, 6) ^ rotr(e, 11) ^ rotr(e, 25)) + ((e & f) ^ (~e & g)) + K[i]! + w[i]!) | 0;
        const t2 = ((rotr(a, 2) ^ rotr(a, 13) ^ rotr(a, 22)) + ((a & b) ^ (a & c) ^ (b & c))) | 0;
        h = g;
        g = f;
        f = e;
        e = (d + t1) | 0;
        d = c;
        c = b;
        b = a;
        a = (t1 + t2) | 0;
    }
    return Uint32Array.from([a, b, c, d, e, f, g, h].map((v, i) => (v + INIT[i]!) >>> 0));
}

export type GpuReport = { adapter: string | null; why?: string };

/** A grid of nonces a dispatch: 64 a group, `GROUPS` groups a row, `rows` rows. */
const GROUPS = 1024;
const WIDTH = GROUPS * 64;

export class GpuMiner {
    private constructor(
        private device: GPUDevice,
        private pipeline: GPUComputePipeline,
        private work: GPUBuffer,
        private found: GPUBuffer,
        private read: GPUBuffer,
        private bind: GPUBindGroup,
        readonly adapter: string,
    ) {}

    /** The miner, or why there is none: what `navigator.gpu.requestAdapter()` answered. */
    static async create(): Promise<GpuMiner | GpuReport> {
        const gpu = (navigator as Navigator & { gpu?: GPU }).gpu;
        if (!gpu) return { adapter: null, why: "this browser has no navigator.gpu" };
        const adapter = await gpu.requestAdapter();
        if (!adapter) return { adapter: null, why: "navigator.gpu.requestAdapter() answered null" };
        const device = await adapter.requestDevice();
        const info = adapter.info;
        const name = [info?.vendor, info?.architecture, info?.device, info?.description].filter(Boolean).join(" ") || "an adapter that does not name itself";
        const module = device.createShaderModule({ code: shader });
        const compiled = await module.getCompilationInfo();
        const errors = compiled.messages.filter((m) => m.type === "error");
        if (errors.length) return { adapter: name, why: `the shader did not compile: ${errors[0]!.message}` };
        const pipeline = await device.createComputePipelineAsync({ layout: "auto", compute: { module, entryPoint: "main" } });
        const work = device.createBuffer({ size: 96, usage: GPUBufferUsage.STORAGE | GPUBufferUsage.COPY_DST });
        const found = device.createBuffer({ size: 8, usage: GPUBufferUsage.STORAGE | GPUBufferUsage.COPY_SRC | GPUBufferUsage.COPY_DST });
        const read = device.createBuffer({ size: 8, usage: GPUBufferUsage.MAP_READ | GPUBufferUsage.COPY_DST });
        const bind = device.createBindGroup({
            layout: pipeline.getBindGroupLayout(0),
            entries: [
                { binding: 0, resource: { buffer: work } },
                { binding: 1, resource: { buffer: found } },
            ],
        });
        return new GpuMiner(device, pipeline, work, found, read, bind, name);
    }

    /**
     * Tries `rows * 65536` nonces from `start` of a header (its time field as given).
     * Answers how many met the target and one of them.
     */
    async scan(header: Uint8Array, target: Uint8Array, start: number, rows: number): Promise<{ count: number; nonce: number; tried: number }> {
        const words = new Uint32Array(24);
        words.set(midstate(header), 0);
        const view = new DataView(header.buffer, header.byteOffset, 80);
        words[8] = view.getUint32(64, false);
        words[9] = view.getUint32(68, false);
        words[10] = view.getUint32(72, false);
        words[11] = start >>> 0;
        const t = new DataView(target.buffer, target.byteOffset, 32);
        for (let i = 0; i < 8; i++) words[12 + i] = t.getUint32(4 * i, false);
        words[20] = WIDTH;
        this.device.queue.writeBuffer(this.work, 0, words);
        this.device.queue.writeBuffer(this.found, 0, new Uint32Array(2));
        const encoder = this.device.createCommandEncoder();
        const pass = encoder.beginComputePass();
        pass.setPipeline(this.pipeline);
        pass.setBindGroup(0, this.bind);
        pass.dispatchWorkgroups(GROUPS, rows);
        pass.end();
        encoder.copyBufferToBuffer(this.found, 0, this.read, 0, 8);
        this.device.queue.submit([encoder.finish()]);
        await this.read.mapAsync(GPUMapMode.READ);
        const out = new Uint32Array(this.read.getMappedRange().slice(0));
        this.read.unmap();
        return { count: out[0]!, nonce: out[1]!, tried: rows * WIDTH };
    }

    static readonly width = WIDTH;
}
