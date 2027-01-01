// A client plugin, instantiated: a plain wasm module behind the four-function
// boundary. This is rust/psicl/src/wasm.rs for a browser; the rules are the
// same and are checked the same way.
//
//   imports (module "psi"):  send(ptr, len)   log(ptr, len)   now_ms() -> u64
//   exports:                 alloc(len) -> ptr   deliver(ptr, len)   schema(out) -> len   memory
//
// A module that imports anything else is refused, with one allowance: a
// module built for wasm32-wasip1 carries a handful of imports of Rust's
// standard library. They are satisfied by inert stand-ins: there is no file,
// no socket, no argument and no environment variable behind them.
//
// `send` takes an envelope only within the mosts of what a module sends
// (`MAX_ENVELOPE`, `MAX_DELIVERY`), which it asks before it copies.

const WASI = "wasi_snapshot_preview1";
const WASI_ALLOWED = [
    "fd_write",
    "environ_get",
    "environ_sizes_get",
    "clock_time_get",
    "proc_exit",
    "random_get",
];
const PSI_ALLOWED = ["send", "log", "now_ms"];
const REQUIRED_EXPORTS = ["memory", "alloc", "deliver", "schema"];

export class ModuleRefused extends Error {}

/**
 * THE CONTRACTS THIS HOST RUNS, between a module and its client: from
 * `OLDEST_CONTRACT` up to `CONTRACT`, the newest. They are the library's two
 * (rust/psibase_client_plugin/src/lib.rs, which says what makes the number
 * change and what changed at each): its `CONTRACT` is the oldest run here
 * and its `CONTRACT_STREAMS` the newest. rust/psicl/src/wasm.rs (`CONTRACTS`)
 * runs the same two. A module says the one it was built for with its export
 * `contract() -> u32`; a module without one is of version 1, which is older
 * than any run here. Which module answers a request more than once (one of
 * the newest) is the broker's to decide, from the number this host hands it
 * for each module (broker.ts `addPlugin`): nothing here reads it.
 */
export const CONTRACT = 6;
/** The oldest contract this host still runs (`psibase_client_plugin::CONTRACT`). */
const OLDEST_CONTRACT = 5;
// The words of rust/psicl/src/wasm.rs (`BUILT_FOR_NEWER`, `BUILT_FOR_OLDER`), for this host.
export const BUILT_FOR_NEWER = "it was built for a newer supervisor than the network's supervisor: the network's supervisor must be updated";
export const BUILT_FOR_OLDER = "it was built for an older contract than the network's supervisor runs: ask the app's author for a new build";

/** Why a module of this contract version is not run here, if it is not. */
export const contractRefusal = (contract: number): string | undefined =>
    contract > CONTRACT ? BUILT_FOR_NEWER : contract < OLDEST_CONTRACT ? BUILT_FOR_OLDER : undefined;

/**
 * THE MOSTS OF WHAT A MODULE SENDS: the bytes of one packed envelope, and of the envelopes one delivery leaves,
 * together, which is two envelopes of the most. rust/psibase_broker/src/send_bounds.rs states them and says why they
 * are these. THIS IS THEIR ONE DECLARATION IN TYPESCRIPT, held to the broker's by its cases
 * (rust/psibase_broker/tests/data/send-mosts.json, which wasm-module.test.ts reads).
 */
export const MAX_ENVELOPE = 33 * 1024 * 1024;
export const MAX_DELIVERY = 2 * MAX_ENVELOPE;

/**
 * WHY `send` DOES NOT TAKE AN ENVELOPE OF `length` BYTES in a delivery that has left `left` bytes of envelopes so
 * far; undefined: it is taken. Asked before anything is copied, by the lengths alone. The words are the broker's
 * (`send_bounds::refusal`).
 */
export const sendRefusal = (length: number, left: number): string | undefined => {
    if (length > MAX_ENVELOPE) return `an envelope is at most ${MAX_ENVELOPE} bytes`;
    if (left + length > MAX_DELIVERY) return `the envelopes of one delivery are together at most ${MAX_DELIVERY} bytes`;
    return undefined;
};

/** What one delivery gave: the envelopes the module sent, packed. */
export type Delivered = { sent: Uint8Array[]; trapped: boolean };

export interface PluginModule {
    readonly name: string;
    /** The contract the module said it was built for (its export `contract`; none: 1). The broker is told before the module is added. */
    readonly contract: number;
    /** The module's packed schema: its methods, events and tables. */
    schema(): Uint8Array;
    /** One packed envelope in; what the module sent meanwhile. */
    deliver(envelope: Uint8Array): Delivered;
}

/** Compiles as it arrives where the server says it is wasm; otherwise from its bytes. */
export const compileResponse = async (response: Response | Promise<Response>): Promise<WebAssembly.Module> => {
    const res = await response;
    if (WebAssembly.compileStreaming && res.headers.get("Content-Type")?.startsWith("application/wasm"))
        return WebAssembly.compileStreaming(res);
    return WebAssembly.compile(await res.arrayBuffer());
};

/** Compiles `wasm` and refuses what is not a client plugin. */
export const compilePlugin = async (
    name: string,
    wasm: BufferSource | Response | Promise<Response>,
): Promise<WebAssembly.Module> => {
    let module: WebAssembly.Module;
    if (wasm instanceof Response || wasm instanceof Promise) module = await compileResponse(wasm);
    else module = await WebAssembly.compile(wasm);
    for (const { module: from, name: what } of WebAssembly.Module.imports(module)) {
        const allowed =
            (from === "psi" && PSI_ALLOWED.includes(what)) ||
            (from === WASI && WASI_ALLOWED.includes(what));
        if (!allowed)
            throw new ModuleRefused(
                `${name} imports ${from}.${what}: a client plugin imports only psi.send, psi.log and psi.now_ms`,
            );
    }
    const exported = WebAssembly.Module.exports(module).map((e) => e.name);
    for (const required of REQUIRED_EXPORTS)
        if (!exported.includes(required))
            throw new ModuleRefused(`${name} does not export \`${required}\``);
    return module;
};

/**
 * THE INERT STAND-INS for the imports of Rust's standard library in a module built for wasm32-wasip1: no file, no
 * socket, no argument and no environment variable is behind them. `made.memory`: the module's memory, set once it
 * is instantiated (its imports run only after). `log` is told what the module writes to its standard output and
 * error, which is what a panic writes.
 */
export const inertWasi = (made: { memory?: WebAssembly.Memory }, log: (line: string) => void, nowMs: () => number = Date.now): WebAssembly.Imports => {
    const view = () => new Uint8Array(made.memory!.buffer);
    const data = () => new DataView(made.memory!.buffer);
    const text = (ptr: number, len: number) => new TextDecoder().decode(view().slice(ptr >>> 0, (ptr >>> 0) + (len >>> 0)));
    return {
        [WASI]: {
            // Only what a panic writes: standard output and error, to the log.
            fd_write: (fd: number, iovs: number, count: number, written: number) => {
                if (fd !== 1 && fd !== 2) return 8;
                let out = "";
                let total = 0;
                for (let i = 0; i < count; ++i) {
                    const ptr = data().getUint32(iovs + i * 8, true);
                    const len = data().getUint32(iovs + i * 8 + 4, true);
                    out += text(ptr, len);
                    total += len;
                }
                data().setUint32(written, total, true);
                out = out.trimEnd();
                if (out) log(out);
                return 0;
            },
            environ_get: () => 0,
            environ_sizes_get: (count: number, size: number) => {
                data().setUint32(count, 0, true);
                data().setUint32(size, 0, true);
                return 0;
            },
            clock_time_get: (_id: number, _precision: bigint, time: number) => {
                data().setBigUint64(time, BigInt(Math.floor(nowMs())) * 1_000_000n, true);
                return 0;
            },
            proc_exit: (code: number) => {
                throw new Error(`the module exited (${code})`);
            },
            random_get: (ptr: number, len: number) => {
                // getRandomValues fills at most 65536 bytes at a time and
                // not a view of a resizable buffer in every browser.
                const random = new Uint8Array(len);
                for (let at = 0; at < len; at += 65536)
                    crypto.getRandomValues(random.subarray(at, Math.min(len, at + 65536)));
                view().set(random, ptr);
                return 0;
            },
        },
    };
};

/** One start of a compiled module. `log` is told what it writes. */
export const startPlugin = async (
    name: string,
    module: WebAssembly.Module,
    log: (line: string) => void,
    nowMs: () => number = Date.now,
): Promise<PluginModule> => {
    // Set once the module is instantiated; its imports run only after.
    const made: { memory?: WebAssembly.Memory } = {};
    let outbox: Uint8Array[] = [];
    /** The bytes of the envelopes this delivery has left so far. */
    let left = 0;
    const view = () => new Uint8Array(made.memory!.buffer);
    const copy = (ptr: number, len: number) => view().slice(ptr >>> 0, (ptr >>> 0) + (len >>> 0));
    const text = (ptr: number, len: number) => new TextDecoder().decode(copy(ptr, len));

    const imports: WebAssembly.Imports = {
        psi: {
            // THE MOSTS OF WHAT A MODULE SENDS ARE ASKED BEFORE THE COPY (`sendRefusal`). A refusal is thrown into the
            // module's `deliver`: the delivery fails (`deliver` below says so, with the words in the log), and the
            // broker ends the instance.
            send: (ptr: number, len: number) => {
                const why = sendRefusal(len >>> 0, left);
                if (why) throw new Error(why);
                const envelope = copy(ptr, len);
                left += envelope.length;
                outbox.push(envelope);
            },
            log: (ptr: number, len: number) => log(text(ptr, len)),
            now_ms: () => BigInt(Math.floor(nowMs())),
        },
        ...inertWasi(made, log, nowMs),
    };
    const instance = await WebAssembly.instantiate(module, imports);
    const exports = instance.exports as {
        memory: WebAssembly.Memory;
        alloc(len: number): number;
        deliver(ptr: number, len: number): void;
        schema(out: number): number;
        _initialize?: () => void;
        contract?: unknown;
    };
    made.memory = exports.memory;
    // The contract the module was built for, before anything else of it is
    // run and before it is logged in (psicl does the same, in the same
    // place). One this host does not know is not run: it is refused in words.
    const contract = typeof exports.contract === "function" ? Number(exports.contract()) >>> 0 : 1;
    const why = contractRefusal(contract);
    if (why) throw new ModuleRefused(`${name}: ${why}`);
    // A wasm32-wasip1 library sets itself up here.
    exports._initialize?.();

    return {
        name,
        contract,
        schema() {
            const len = exports.schema(0);
            const ptr = exports.alloc(len);
            exports.schema(ptr);
            return copy(ptr, len);
        },
        deliver(envelope) {
            outbox = [];
            left = 0;
            let trapped = false;
            try {
                const ptr = exports.alloc(envelope.length);
                view().set(envelope, ptr);
                exports.deliver(ptr, envelope.length);
            } catch (e) {
                trapped = true;
                log(`trapped: ${(e as Error)?.message ?? e}`);
            }
            const sent = outbox;
            outbox = [];
            return { sent, trapped };
        },
    };
};
