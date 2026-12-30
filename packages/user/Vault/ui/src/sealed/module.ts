import { appNamePattern } from "../../../../../shared-ui/lib/account-form.ts";

export const INTERFACE_VERSION = 1;
export const MAX_LIBRARIES = 4;
export const MAX_MODULE = 8 * 1024 * 1024;
export const MAX_PAGES = 256;
export const MAX_RECORDS = 4096;
export const MAX_INPUT = 4 * 1024 * 1024;
export const MAX_OUTPUT = 4 * 1024 * 1024;

const METHOD = /^[a-z][a-z0-9_]{0,63}$/;
export const isMethod = (method: unknown): method is string => typeof method === "string" && METHOD.test(method);

export type ModuleFault = "module-needed" | "library-needed" | "module-refused" | "module-failed" | "module-declined";

export interface LibraryNamed {
    name: string;
    package: string;
    module: string;
    hash: string;
}

export class ModuleError extends Error {
    constructor(
        public reason: ModuleFault,
        message: string,
        public code?: number,
        public library?: LibraryNamed,
    ) {
        super(message);
    }
}

const LIBRARY = /^lib:([^/@]+)\/([a-z0-9][a-z0-9._-]{0,63})@([0-9a-f]{64})$/;

const libraryNamed = (name: string): LibraryNamed | undefined => {
    const [, from, module, hash] = LIBRARY.exec(name) ?? [];
    return from !== undefined && appNamePattern.test(from) ? { name, package: from, module, hash } : undefined;
};

export const librariesOf = (module: WebAssembly.Module): LibraryNamed[] => {
    const named = new Map<string, LibraryNamed>();
    for (const asked of WebAssembly.Module.imports(module)) {
        const library = libraryNamed(asked.module);
        if (library) named.set(asked.module, library);
    }
    return [...named.values()];
};

const u32le = (value: number) => {
    const out = new Uint8Array(4);
    new DataView(out.buffer).setUint32(0, value, true);
    return out;
};

export const pack = (records: Uint8Array[], rest: Uint8Array): Uint8Array => {
    const out = new Uint8Array(4 + records.reduce((sum, record) => sum + 4 + record.length, 0) + rest.length);
    out.set(u32le(records.length), 0);
    let at = 4;
    for (const record of records) {
        out.set(u32le(record.length), at);
        out.set(record, at + 4);
        at += 4 + record.length;
    }
    out.set(rest, at);
    return out;
};

export const unpack = (bytes: Uint8Array): { records: Uint8Array[]; rest: Uint8Array } | undefined => {
    const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
    if (bytes.length < 4) return undefined;
    const count = view.getUint32(0, true);
    if (count > MAX_RECORDS) return undefined;
    const records: Uint8Array[] = [];
    let at = 4;
    for (let i = 0; i < count; i++) {
        if (at + 4 > bytes.length) return undefined;
        const length = view.getUint32(at, true);
        at += 4;
        if (length > bytes.length - at) return undefined;
        records.push(bytes.slice(at, at + length));
        at += length;
    }
    return { records, rest: bytes.slice(at) };
};

const leb = (bytes: Uint8Array, at: number): [value: number, next: number] | undefined => {
    let value = 0;
    for (let i = 0; i < 5 && at + i < bytes.length; i++) {
        const byte = bytes[at + i];
        value += (byte & 0x7f) * 2 ** (7 * i);
        if (!(byte & 0x80)) return value < 2 ** 32 ? [value, at + i + 1] : undefined;
    }
    return undefined;
};

const START_SECTION = 8;
const MEMORY_SECTION = 5;
const HAS_MOST = 1;
const NOT_WASM = "not a WebAssembly module";

export const binaryFault = (bytes: Uint8Array): string | undefined => {
    if (bytes.length > MAX_MODULE) return `a sealed module is at most ${MAX_MODULE} bytes`;
    if (bytes.length < 8 || [0x00, 0x61, 0x73, 0x6d, 0x01, 0x00, 0x00, 0x00].some((byte, i) => bytes[i] !== byte)) return NOT_WASM;
    let memories = 0;
    let at = 8;
    while (at < bytes.length) {
        const id = bytes[at];
        const size = leb(bytes, at + 1);
        if (!size || size[0] > bytes.length - size[1]) return NOT_WASM;
        const [length, body] = size;
        if (id === START_SECTION) return "a sealed module has no start function";
        if (id === MEMORY_SECTION) {
            const count = leb(bytes, body);
            if (!count) return NOT_WASM;
            let next = count[1];
            for (let i = 0; i < count[0]; i++) {
                const flags = bytes[next];
                const least = leb(bytes, next + 1);
                if (!least) return NOT_WASM;
                if (flags !== HAS_MOST) return "a sealed module's memory states its most pages, and is neither shared nor 64-bit";
                const most = leb(bytes, least[1]);
                if (!most) return NOT_WASM;
                if (most[0] > MAX_PAGES) return `a sealed module's memory is at most ${MAX_PAGES} pages`;
                next = most[1];
                memories++;
            }
            if (next > body + length) return NOT_WASM;
        }
        at = body + length;
    }
    return memories === 1 ? undefined : "a sealed module has one memory of its own";
};

export const interfaceFault = (module: WebAssembly.Module): string | undefined => {
    for (const asked of WebAssembly.Module.imports(module)) {
        const taken = asked.kind === "function" && (asked.module === "sealed" ? asked.name === "random" : asked.name === "run" && libraryNamed(asked.module));
        if (!taken) return `a sealed module imports nothing but sealed.random and the \`run\` of a library (lib:<package>/<module>@<hash>), and this one imports ${asked.module}.${asked.name}`;
    }
    if (librariesOf(module).length > MAX_LIBRARIES) return `a sealed module calls at most ${MAX_LIBRARIES} libraries`;
    const exported = new Map(WebAssembly.Module.exports(module).map((e) => [e.name, e.kind]));
    if (exported.get("memory") !== "memory") return "a sealed module exports its memory as `memory`";
    for (const name of ["alloc", "version", "run"]) if (exported.get(name) !== "function") return `a sealed module exports the function \`${name}\``;
    return undefined;
};

export const compileSealed = async (bytes: Uint8Array): Promise<WebAssembly.Module> => {
    const fault = binaryFault(bytes);
    if (fault) throw new ModuleError("module-refused", fault);
    let module: WebAssembly.Module;
    try {
        module = await WebAssembly.compile(bytes as BufferSource);
    } catch {
        throw new ModuleError("module-refused", NOT_WASM);
    }
    const missing = interfaceFault(module);
    if (missing) throw new ModuleError("module-refused", missing);
    return module;
};

type Exports = {
    memory: WebAssembly.Memory;
    alloc: (length: number) => number;
    version: () => number;
    run: (method: number, methodLength: number, input: number, inputLength: number) => bigint;
};

const EMPTY_ANSWER = 1n << 32n;
const failed = (why: string) => new ModuleError("module-failed", why);
const within = (memory: WebAssembly.Memory, at: number, length: number) => at + length <= memory.buffer.byteLength;
const room = (wasm: Exports, length: number, why: string) => {
    const at = wasm.alloc(length) >>> 0;
    if (at === 0 || !within(wasm.memory, at, length)) throw failed(why);
    return at;
};

/**
 * Safety: each call runs in an instance of its own, and so does each library it calls, once for the call. A library
 * is handed only the bytes the module names within its own memory, and answers into the module's memory. Every
 * instance's memory is wiped when the call is over.
 */
export const runOnce = async (
    module: WebAssembly.Module,
    method: string,
    input: Uint8Array,
    random: (into: Uint8Array) => void,
    libraries: ReadonlyMap<string, WebAssembly.Module> = new Map(),
): Promise<Uint8Array> => {
    const memories: WebAssembly.Memory[] = [];
    const randomFor = (memory: () => WebAssembly.Memory) => ({ random: (at: number, length: number) => random(new Uint8Array(memory().buffer, at >>> 0, length >>> 0)) });
    const made = new Map<string, Exports>();
    let wasm!: Exports;
    const library = (name: string): Exports => {
        let lib = made.get(name);
        if (!lib) {
            const instance = new WebAssembly.Instance(libraries.get(name)!, { sealed: randomFor(() => lib!.memory) });
            lib = instance.exports as Exports;
            made.set(name, lib);
            memories.push(lib.memory);
            if (lib.version() !== INTERFACE_VERSION) throw new ModuleError("module-refused", `a sealed module's version is ${INTERFACE_VERSION}`);
        }
        return lib;
    };
    const call = (name: string) => (methodAt: number, methodLength: number, inputAt: number, inputLength: number): bigint => {
        [methodAt, methodLength, inputAt, inputLength] = [methodAt >>> 0, methodLength >>> 0, inputAt >>> 0, inputLength >>> 0];
        if (!within(wasm.memory, methodAt, methodLength) || !within(wasm.memory, inputAt, inputLength)) throw failed("the module handed a library what is not within its memory");
        if (!isMethod(new TextDecoder().decode(new Uint8Array(wasm.memory.buffer, methodAt, methodLength)))) throw failed("the module asked a library for what is no method");
        if (inputLength > MAX_INPUT) throw failed("the module handed a library more than a call takes");
        const lib = library(name);
        const methodThere = room(lib, methodLength, "the library had no room for what it was handed");
        new Uint8Array(lib.memory.buffer, methodThere, methodLength).set(new Uint8Array(wasm.memory.buffer, methodAt, methodLength));
        const inputThere = room(lib, inputLength, "the library had no room for what it was handed");
        new Uint8Array(lib.memory.buffer, inputThere, inputLength).set(new Uint8Array(wasm.memory.buffer, inputAt, inputLength));
        const said = BigInt.asUintN(64, lib.run(methodThere, methodLength, inputThere, inputLength));
        const at = Number(said >> 32n);
        const length = Number(said & 0xffffffffn);
        if (at === 0 && length === 0) throw failed("the library refused without a code of its own");
        if (at === 0) return said;
        if (length > MAX_OUTPUT || !within(lib.memory, at, length)) throw failed("the library's answer is not within its memory, or is too large");
        if (length === 0) return EMPTY_ANSWER;
        const here = room(wasm, length, "the module had no room for the library's answer");
        new Uint8Array(wasm.memory.buffer, here, length).set(new Uint8Array(lib.memory.buffer, at, length));
        return (BigInt(here) << 32n) | BigInt(length);
    };
    const imports: WebAssembly.Imports = { sealed: randomFor(() => wasm.memory) };
    for (const name of libraries.keys()) imports[name] = { run: call(name) };
    try {
        const instance = await WebAssembly.instantiate(module, imports);
        wasm = instance.exports as Exports;
        memories.push(wasm.memory);
        if (wasm.version() !== INTERFACE_VERSION) throw new ModuleError("module-refused", `a sealed module's version is ${INTERFACE_VERSION}`);
        const name = new TextEncoder().encode(method);
        const nameAt = room(wasm, name.length, "the module had no room for what it was handed");
        new Uint8Array(wasm.memory.buffer, nameAt, name.length).set(name);
        const inputAt = room(wasm, input.length, "the module had no room for what it was handed");
        new Uint8Array(wasm.memory.buffer, inputAt, input.length).set(input);
        const said = BigInt.asUintN(64, wasm.run(nameAt, name.length, inputAt, input.length));
        const at = Number(said >> 32n);
        const length = Number(said & 0xffffffffn);
        if (at === 0 && length === 0) throw failed("the module refused without a code of its own");
        if (at === 0) throw new ModuleError("module-declined", `the module refused, with its code ${length}`, length);
        if (length > MAX_OUTPUT || !within(wasm.memory, at, length)) throw failed("the module's answer is not within its memory, or is too large");
        return new Uint8Array(wasm.memory.buffer.slice(at, at + length));
    } catch (e) {
        if (e instanceof ModuleError) throw e;
        throw failed("the module stopped before it answered");
    } finally {
        for (const memory of memories) new Uint8Array(memory.buffer).fill(0);
    }
};
