// One pure invocation. No JS imports, credentials, plugin calls or network.
// The client supplies an explicitly bounded memory. Refuse additional
// memories or tables before compilation, including excessive initial sizes.
export type Invocation = {
    code: Uint8Array<ArrayBuffer>;
    key: Uint8Array;
    current: Uint8Array | null;
    incoming: Uint8Array | null;
};
export function reduce({ code, key, current, incoming }: Invocation) {
    if (code.length > 65536 || key.length > 512 || (current?.length ?? 0) > 65536 || (incoming?.length ?? 0) > 2097152)
        throw Error("oversized reducer input");
    for (let i = 8; i < code.length;) {
        const section = code[i++];
        if (section === 4 || section === 5) throw Error("extra table or memory");
        let size = 0;
        for (let shift = 0; ; shift += 7) {
            if (shift > 28 || i >= code.length) throw Error("invalid section");
            const b = code[i++];
            size += (b & 127) * 2 ** shift;
            if (b < 128) break;
        }
        i += size;
    }
    const module = new WebAssembly.Module(code);
    const imports = WebAssembly.Module.imports(module);
    if (imports.length !== 1 || imports[0].kind !== "memory" || imports[0].module !== "env" || imports[0].name !== "memory")
        throw Error("expected env.memory only");
    const memory = new WebAssembly.Memory({ initial: 64, maximum: 64 });
    const instance = new WebAssembly.Instance(module, { env: { memory } });
    // The first MiB is private scratch (including globals and stack).
    const start = 1 << 20;
    const bytes = new Uint8Array(memory.buffer);
    bytes.set(key, start);
    if (current) bytes.set(current, start + key.length);
    if (incoming) bytes.set(incoming, start + key.length + (current?.length ?? 0));
    const merge = instance.exports.merge;
    if (typeof merge !== "function") throw Error("missing merge");
    const length = merge(start, key.length, current?.length ?? -1, incoming?.length ?? -1);
    if (!Number.isInteger(length) || length < -1 || length > 65536) throw Error("invalid result");
    return length === -1 ? null : bytes.slice(start, start + length);
}
