import { type LibraryNamed, type ModuleFault, ModuleError, compileSealed, librariesOf, runOnce } from "./module";

export const MAX_KEPT = 16;

/** Safety: `hash` is made by the vault's worker from `module`, for a module and for a library alike. */
export type Offered = { hash: string; module: Uint8Array };
export type ToRunner = { n: number; op: "prepare"; hash: string; module?: Uint8Array; libraries?: Offered[] } | { n: number; op: "run"; hash: string; method: string; input: Uint8Array };

export type FromRunner =
    | { ready: true }
    | { n: number; ok: true; output?: Uint8Array }
    | { n: number; ok: false; reason: ModuleFault; message: string; code?: number; library?: Omit<LibraryNamed, "name"> };

export interface RunnerPort {
    postMessage(message: FromRunner, transfer?: Transferable[]): void;
    onmessage: ((event: MessageEvent) => void) | null;
}

const RANDOM_AT_ONCE = 65536;

export const fillRandom = (into: Uint8Array) => {
    for (let at = 0; at < into.length; at += RANDOM_AT_ONCE) crypto.getRandomValues(into.subarray(at, Math.min(into.length, at + RANDOM_AT_ONCE)));
};

/**
 * Safety: a compiled module is kept under the hash the vault's worker computed for its bytes, and nothing a module does
 * can reach that table. A library is the module kept under the hash the calling module's import names, and calls no
 * library itself.
 */
export const serveRunner = (port: RunnerPort, random: (into: Uint8Array) => void) => {
    const kept = new Map<string, { module: WebAssembly.Module; libraries: LibraryNamed[] }>();
    const keep = async ({ hash, module: bytes }: Offered) => {
        const module = await compileSealed(bytes);
        kept.delete(hash);
        kept.set(hash, { module, libraries: librariesOf(module) });
        for (const oldest of kept.keys()) {
            if (kept.size <= MAX_KEPT) break;
            kept.delete(oldest);
        }
    };
    const held = (hash: string, lacking: () => ModuleError) => {
        const found = kept.get(hash);
        if (!found) throw lacking();
        kept.delete(hash);
        kept.set(hash, found);
        return found;
    };
    const linked = (hash: string) => {
        const { module, libraries } = held(hash, () => new ModuleError("module-needed", "the runner does not hold this module: send its bytes"));
        const called = new Map<string, WebAssembly.Module>();
        for (const { name, ...library } of libraries) {
            const found = held(library.hash, () => new ModuleError("library-needed", `the runner does not hold the library ${library.package}/${library.module}: send its bytes`, undefined, { name, ...library }));
            if (found.libraries.length) throw new ModuleError("module-refused", `a library calls no library, and ${library.package}/${library.module} does`);
            called.set(name, found.module);
        }
        return { module, called };
    };
    const answer = async (asked: ToRunner): Promise<Uint8Array | undefined> => {
        if (asked.op === "prepare") {
            for (const library of asked.libraries ?? []) await keep(library);
            if (asked.module) await keep({ hash: asked.hash, module: asked.module });
            linked(asked.hash);
            return undefined;
        }
        try {
            const { module, called } = linked(asked.hash);
            return await runOnce(module, asked.method, asked.input, random, called);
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
            const library = fault.library && { package: fault.library.package, module: fault.library.module, hash: fault.library.hash };
            port.postMessage({ n: asked.n, ok: false, reason: fault.reason, message: fault.message, code: fault.code, library });
        }
    };
    port.onmessage = (event) => void serve(event.data as ToRunner);
    port.postMessage({ ready: true });
};
