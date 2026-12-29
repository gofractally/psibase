import { type ModuleFault, ModuleError, compileSealed, runOnce } from "./module";

export const MAX_KEPT = 8;

export type ToRunner = { n: number; op: "prepare"; hash: string; module?: Uint8Array } | { n: number; op: "run"; hash: string; method: string; input: Uint8Array };

export type FromRunner = { ready: true } | { n: number; ok: true; output?: Uint8Array } | { n: number; ok: false; reason: ModuleFault; message: string; code?: number };

export interface RunnerPort {
    postMessage(message: FromRunner, transfer?: Transferable[]): void;
    onmessage: ((event: MessageEvent) => void) | null;
}

const RANDOM_AT_ONCE = 65536;

export const fillRandom = (into: Uint8Array) => {
    for (let at = 0; at < into.length; at += RANDOM_AT_ONCE) crypto.getRandomValues(into.subarray(at, Math.min(into.length, at + RANDOM_AT_ONCE)));
};

/** Safety: a compiled module is kept under the hash the vault's worker computed for its bytes, and nothing a module does can reach that table. */
export const serveRunner = (port: RunnerPort, random: (into: Uint8Array) => void) => {
    const kept = new Map<string, WebAssembly.Module>();
    const held = (hash: string) => {
        const module = kept.get(hash);
        if (!module) throw new ModuleError("module-needed", "the runner does not hold this module: send its bytes");
        kept.delete(hash);
        kept.set(hash, module);
        return module;
    };
    const answer = async (asked: ToRunner): Promise<Uint8Array | undefined> => {
        if (asked.op === "prepare") {
            if (asked.module) {
                const module = await compileSealed(asked.module);
                kept.delete(asked.hash);
                kept.set(asked.hash, module);
                for (const oldest of kept.keys()) {
                    if (kept.size <= MAX_KEPT) break;
                    kept.delete(oldest);
                }
            }
            held(asked.hash);
            return undefined;
        }
        try {
            return await runOnce(held(asked.hash), asked.method, asked.input, random);
        } finally {
            asked.input.fill(0);
        }
    };
    const serve = async (asked: ToRunner) => {
        try {
            const output = await answer(asked);
            port.postMessage({ n: asked.n, ok: true, output }, output ? [output.buffer] : []);
        } catch (e) {
            const fault = e instanceof ModuleError ? e : new ModuleError("module-failed", "the module could not be run");
            port.postMessage({ n: asked.n, ok: false, reason: fault.reason, message: fault.message, code: fault.code });
        }
    };
    port.onmessage = (event) => void serve(event.data as ToRunner);
    port.postMessage({ ready: true });
};
