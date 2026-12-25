// A terminal view (or, for its schema only, a client plugin) as a module:
// rust/clpsi/src/wasm.rs for a page. The rules are the same and are
// checked the same way, so that the file clpsi runs is the file this runs.
//
//   imports (module "psi"):  send(ptr, len)   log(ptr, len)   now_ms() -> u64
//   exports:                 alloc(len) -> ptr   deliver(ptr, len)   schema(out) -> len   memory
//
// A module that imports anything else is refused, with one allowance: a
// module built for wasm32-wasip1 carries a handful of imports of Rust's
// standard library. They get inert stand-ins: no file, no socket, no
// argument and no environment variable is behind them. A module has no
// other way out: it cannot reach the page, the network or another module.

const WASI = "wasi_snapshot_preview1";
const WASI_ALLOWED = ["fd_write", "environ_get", "environ_sizes_get", "clock_time_get", "proc_exit", "random_get"];
const PSI_ALLOWED = ["send", "log", "now_ms"];
const REQUIRED_EXPORTS = ["memory", "alloc", "deliver", "schema"];

/**
 * The newest contract between a module and its client that this client runs: the one from which a module is answered
 * a request more than once (`psibase_client_plugin::CONTRACT_STREAMS`; a view's live query). clpsi runs the same ones
 * (rust/clpsi/src/wasm.rs `CONTRACTS`). A module says the one it was built for with its export `contract() -> u32`;
 * a module without one is of version 1.
 */
export const CONTRACT = 2;
/** The oldest contract this client still runs. */
const OLDEST_CONTRACT = 1;
export const BUILT_FOR_NEWER = "it was built for a newer terminal than this one: the network's terminal page must be updated";
export const BUILT_FOR_OLDER = "it was built for an older contract than this terminal runs: ask the app's author for a new build";

export class ModuleRefused extends Error {}

export interface Module {
    readonly name: string;
    /** The contract the module said it was built for: the shell is told (a view of contract 1 is answered once only). */
    readonly contract: number;
    /** The module's packed schema. */
    schema(): Uint8Array;
    /** One packed envelope in; the packed envelopes the module sent meanwhile. Throws if it trapped. */
    deliver(envelope: Uint8Array): Uint8Array[];
}

/** Whether these are the bytes of a wasm module (and not, say, a site's page answered for a missing file). */
export const isWasm = (bytes: Uint8Array) => bytes.length >= 8 && bytes[0] === 0 && bytes[1] === 0x61 && bytes[2] === 0x73 && bytes[3] === 0x6d;

/** Compiles `wasm`, refuses what is not a module of the interface above, and starts it. */
export const startModule = async (name: string, wasm: Uint8Array, log: (line: string) => void, now: () => number = Date.now): Promise<Module> => {
    if (!isWasm(wasm)) throw new ModuleRefused(`${name} is not a wasm module`);
    const module = await WebAssembly.compile(wasm as BufferSource);
    for (const { module: from, name: what } of WebAssembly.Module.imports(module)) {
        const allowed = (from === "psi" && PSI_ALLOWED.includes(what)) || (from === WASI && WASI_ALLOWED.includes(what));
        if (!allowed) throw new ModuleRefused(`${name} imports ${from}.${what}: a client plugin or view imports only psi.send, psi.log and psi.now_ms`);
    }
    const exported = WebAssembly.Module.exports(module).map((e) => e.name);
    for (const required of REQUIRED_EXPORTS) if (!exported.includes(required)) throw new ModuleRefused(`${name} does not export \`${required}\``);

    // (Set once the module is instantiated: its imports read it only when it runs.)
    // eslint-disable-next-line prefer-const
    let memory: WebAssembly.Memory;
    let outbox: Uint8Array[] = [];
    const bytes = (ptr: number, len: number) => new Uint8Array(memory.buffer, ptr >>> 0, len >>> 0).slice();
    const view = () => new DataView(memory.buffer);
    const instance = await WebAssembly.instantiate(module, {
        psi: {
            send: (ptr: number, len: number) => void outbox.push(bytes(ptr, len)),
            log: (ptr: number, len: number) => log(new TextDecoder().decode(bytes(ptr, len))),
            now_ms: () => BigInt(now()),
        },
        [WASI]: {
            // Only what a panic writes: standard output and error, to the log.
            fd_write: (fd: number, iovs: number, count: number, written: number) => {
                if (fd !== 1 && fd !== 2) return 8;
                const parts: Uint8Array[] = [];
                let total = 0;
                for (let i = 0; i < count; ++i) {
                    const part = bytes(view().getUint32(iovs + i * 8, true), view().getUint32(iovs + i * 8 + 4, true));
                    parts.push(part);
                    total += part.length;
                }
                view().setUint32(written, total, true);
                const text = parts.map((p) => new TextDecoder().decode(p)).join("").trimEnd();
                if (text) log(text);
                return 0;
            },
            environ_get: () => 0,
            environ_sizes_get: (count: number, size: number) => {
                view().setUint32(count, 0, true);
                view().setUint32(size, 0, true);
                return 0;
            },
            clock_time_get: (_id: number, _precision: bigint, time: number) => {
                view().setBigUint64(time, BigInt(now()) * 1_000_000n, true);
                return 0;
            },
            proc_exit: (code: number) => {
                throw new Error(`the module exited (${code})`);
            },
            random_get: (ptr: number, len: number) => {
                const random = new Uint8Array(len);
                for (let at = 0; at < len; at += 65536) crypto.getRandomValues(random.subarray(at, Math.min(len, at + 65536)));
                new Uint8Array(memory.buffer, ptr, len).set(random);
                return 0;
            },
        },
    });
    const exports = instance.exports as {
        memory: WebAssembly.Memory;
        alloc(len: number): number;
        deliver(ptr: number, len: number): void;
        schema(out: number): number;
        contract?(): number;
        _initialize?(): void;
    };
    memory = exports.memory;
    // The contract the module was built for (a module without the export is of version 1): one this client does
    // not run is refused before anything of it runs.
    const contract = exports.contract ? exports.contract() >>> 0 : 1;
    if (contract > CONTRACT) throw new ModuleRefused(`${name}: ${BUILT_FOR_NEWER}`);
    if (contract < OLDEST_CONTRACT) throw new ModuleRefused(`${name}: ${BUILT_FOR_OLDER}`);
    // A wasm32-wasip1 library sets itself up here.
    exports._initialize?.();
    return {
        name,
        contract,
        schema() {
            const len = exports.schema(0);
            const ptr = exports.alloc(len);
            exports.schema(ptr);
            return bytes(ptr, len);
        },
        deliver(envelope) {
            outbox = [];
            const ptr = exports.alloc(envelope.length);
            new Uint8Array(memory.buffer, ptr, envelope.length).set(envelope);
            exports.deliver(ptr, envelope.length);
            const sent = outbox;
            outbox = [];
            return sent;
        },
    };
};

export const toHex = (bytes: Uint8Array) => {
    let out = "";
    for (const b of bytes) out += (b < 16 ? "0" : "") + b.toString(16);
    return out;
};
export const fromHex = (hex: string) => {
    const out = new Uint8Array(hex.length >> 1);
    for (let i = 0; i < out.length; ++i) out[i] = parseInt(hex.substr(i * 2, 2), 16);
    return out;
};
