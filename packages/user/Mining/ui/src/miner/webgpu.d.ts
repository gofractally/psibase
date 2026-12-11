// The little of WebGPU the miner uses (gpu.ts), declared here: the tree
// has no package of its types.

interface GPUAdapterInfo {
    vendor?: string;
    architecture?: string;
    device?: string;
    description?: string;
}
interface GPUAdapter {
    readonly info?: GPUAdapterInfo;
    requestDevice(): Promise<GPUDevice>;
}
interface GPU {
    requestAdapter(): Promise<GPUAdapter | null>;
}
interface GPUBuffer {
    mapAsync(mode: number): Promise<void>;
    getMappedRange(): ArrayBuffer;
    unmap(): void;
}
interface GPUShaderModule {
    getCompilationInfo(): Promise<{ messages: { type: string; message: string }[] }>;
}
interface GPUBindGroupLayout {
    readonly __brand?: "layout";
}
interface GPUBindGroup {
    readonly __brand?: "group";
}
interface GPUComputePipeline {
    getBindGroupLayout(index: number): GPUBindGroupLayout;
}
interface GPUComputePass {
    setPipeline(pipeline: GPUComputePipeline): void;
    setBindGroup(index: number, group: GPUBindGroup): void;
    dispatchWorkgroups(x: number, y?: number): void;
    end(): void;
}
interface GPUCommandEncoder {
    beginComputePass(): GPUComputePass;
    copyBufferToBuffer(from: GPUBuffer, fromAt: number, to: GPUBuffer, toAt: number, size: number): void;
    finish(): unknown;
}
interface GPUDevice {
    readonly queue: {
        writeBuffer(buffer: GPUBuffer, at: number, data: ArrayBufferView): void;
        submit(commands: unknown[]): void;
    };
    createShaderModule(descriptor: { code: string }): GPUShaderModule;
    createComputePipelineAsync(descriptor: { layout: "auto"; compute: { module: GPUShaderModule; entryPoint: string } }): Promise<GPUComputePipeline>;
    createBuffer(descriptor: { size: number; usage: number }): GPUBuffer;
    createBindGroup(descriptor: { layout: GPUBindGroupLayout; entries: { binding: number; resource: { buffer: GPUBuffer } }[] }): GPUBindGroup;
    createCommandEncoder(): GPUCommandEncoder;
}
declare const GPUBufferUsage: { STORAGE: number; COPY_DST: number; COPY_SRC: number; MAP_READ: number };
declare const GPUMapMode: { READ: number };
