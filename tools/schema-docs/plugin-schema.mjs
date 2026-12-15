// The schema a client plugin module publishes, as JSON: calls the module's `schema` export (no chain, no
// host: the three `psi` imports and WASI are answered inertly) and decodes the packed Schema IR it returns.
//
//   node plugin-schema.mjs <psio-js/index.js> <client-plugin.wasm>      (Node 22)
//
// <psio-js/index.js> is the built JavaScript PSIO library (external/psio/js, compiled: see README.md).
// Prints one JSON document on standard output: the `psio::Schema` (interfaces with their functions,
// and the named types). Exit 1, with the reason on standard error, when the module has no `schema` export.
import { readFileSync } from 'node:fs';
import { pathToFileURL } from 'node:url';
const [, , lib, wasmPath] = process.argv;
if (!lib || !wasmPath) {
    console.error('usage: node plugin-schema.mjs <psio-js/index.js> <client-plugin.wasm>');
    process.exit(2);
}
const { PsszSchema } = await import(pathToFileURL(lib).href);
let inst;
const stub = () => 0;
const wasi = new Proxy({}, {
    get: (_, name) => (name === 'environ_sizes_get'
        ? (a, b) => {
            const view = new DataView(inst.exports.memory.buffer);
            view.setUint32(a, 0, true);
            view.setUint32(b, 0, true);
            return 0;
        }
        : stub),
});
inst = await WebAssembly.instantiate(await WebAssembly.compile(readFileSync(wasmPath)), {
    psi: { send: () => {}, log: () => {}, now_ms: () => 0n },
    wasi_snapshot_preview1: wasi,
});
if (typeof inst.exports.schema !== 'function' || typeof inst.exports.alloc !== 'function') {
    console.error('the module has no `schema` export');
    process.exit(1);
}
if (inst.exports._initialize) inst.exports._initialize();
const size = inst.exports.schema(0);
const at = inst.exports.alloc(size);
const got = inst.exports.schema(at);
const bytes = new Uint8Array(inst.exports.memory.buffer, at, got).slice();
console.log(JSON.stringify(PsszSchema.decode(bytes).ir, (_, v) => (typeof v === 'bigint' ? (v <= BigInt(Number.MAX_SAFE_INTEGER) && v >= -BigInt(Number.MAX_SAFE_INTEGER) ? Number(v) : v.toString()) : v)));
