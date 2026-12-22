import type { PowExports } from "./pow";

const PAGE_BYTES = 65536;
const DIGEST_BYTES = 32;

export type CheckpointHost = {
    memory: WebAssembly.Memory;
    checkpoint_ptr(): number;
    checkpoint_hash(): void;
};

type Run = (input: bigint, fuel: number) => bigint;
type HashCall = (ptr: number, length: number, dest: number) => Promise<void>;
type PromiseIntegration = {
    Suspending?: new (func: HashCall) => WebAssembly.ImportValue;
    promising?: (func: Run) => (input: bigint, fuel: number) => Promise<bigint>;
};

// The destination overlaps the input. Always finish hashing the complete
// original page before writing any digest bytes back into it.
export function checkPageCall(ptr: number, length: number, dest: number) {
    if (ptr !== 0 || length !== PAGE_BYTES || dest < 0 || dest > PAGE_BYTES - DIGEST_BYTES ||
        !Number.isInteger(dest) || dest % DIGEST_BYTES !== 0) {
        throw new Error("Invalid SHA-256 checkpoint span.");
    }
}

export function bindWorkload(compiled: WebAssembly.Module, generator: CheckpointHost, allowAsync = true) {
    const imports = WebAssembly.Module.imports(compiled);
    if (imports.length !== 1 || imports[0].module !== "env" || imports[0].name !== "sha256" ||
        imports[0].kind !== "function") throw new Error("Expected one env.sha256 import. Reload the miner.");

    const { Suspending, promising } = WebAssembly as unknown as PromiseIntegration;
    const suspend = allowAsync && Suspending && promising;
    let calls = 0;
    function check(ptr: number, length: number, dest: number) {
        checkPageCall(ptr, length, dest);
        if (++calls > 2) throw new Error("Unexpected extra SHA-256 checkpoint.");
    }

    // JSPI suspends the Wasm stack while WebCrypto runs. Engines without
    // JSPI use the generator's RustCrypto SHA-256 in a separate instance.
    const staging = suspend ? null : new Uint8Array(generator.memory.buffer, generator.checkpoint_ptr(), PAGE_BYTES);
    const sha256 = suspend ? new Suspending(async (ptr, length, dest) => {
        check(ptr, length, dest);
        const digest = await crypto.subtle.digest("SHA-256", page);
        page.set(new Uint8Array(digest), dest);
    }) : (ptr: number, length: number, dest: number) => {
        check(ptr, length, dest);
        staging!.set(page);
        generator.checkpoint_hash();
        page.set(staging!.subarray(0, DIGEST_BYTES), dest);
    };

    const instance = new WebAssembly.Instance(compiled, { env: { sha256 } });
    const wasm = instance.exports as unknown as PowExports & { run: Run; memory: WebAssembly.Memory };
    const page = new Uint8Array(wasm.memory.buffer);
    if (page.length !== PAGE_BYTES) throw new Error("Expected one Wasm memory page.");
    const run = suspend ? promising(wasm.run) : wasm.run;
    let busy = false;
    return {
        backend: suspend ? "WebCrypto" : "RustCrypto",
        gas_limit: wasm.gas_limit,
        gas_used: wasm.gas_used,
        output_hi: wasm.output_hi,
        completed: wasm.completed,
        async run(input: bigint, fuel: number) {
            if (busy) throw new Error("Mining instance already in use.");
            busy = true;
            calls = 0;
            try {
                const low = await run(input, fuel);
                if (wasm.completed() && calls !== 2) throw new Error("Missing SHA-256 checkpoint.");
                return low;
            } finally {
                busy = false;
            }
        },
    };
}
