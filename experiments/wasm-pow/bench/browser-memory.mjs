// Node 22.13+, playwright-core on NODE_PATH, and an installed Chrome.
// node bench/browser-memory.mjs [--baseline old.wasm] [--generator new.wasm] [--smoke] [--all-sizes] [--sync-host] [--out report.json]
import { createHash } from 'node:crypto';
import { once } from 'node:events';
import { mkdir, readFile, writeFile } from 'node:fs/promises';
import { createServer } from 'node:http';
import { createRequire, stripTypeScriptTypes } from 'node:module';
import { cpus } from 'node:os';
import { dirname, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { parseArgs } from 'node:util';

const { chromium } = createRequire(import.meta.url)('playwright-core');
const root = fileURLToPath(new URL('../', import.meta.url));
const { values: options } = parseArgs({ options: {
  baseline: { type: 'string' },
  generator: { type: 'string', default: resolve(root, 'target/wasm32-unknown-unknown/release/pow.wasm') },
  smoke: { type: 'boolean', default: false },
  'sync-host': { type: 'boolean', default: false },
  'all-sizes': { type: 'boolean', default: false },
  out: { type: 'string', default: resolve(root, 'target/browser-memory-' + Date.now() + '.json') },
} });
const sha = bytes => createHash('sha256').update(bytes).digest('hex');

// All functions before run are imported hosts or helpers. Read the export
// index and code payload length without compiling anything in the browser.
function describe(bytes) {
  let at = 8, helpers, codeBytes, imports = 0;
  function u32() {
    let value = 0;
    for (let shift = 0; shift < 35; shift += 7) {
      const byte = bytes[at++];
      value += (byte & 127) * 2 ** shift;
      if (byte < 128) return value;
    }
    throw Error('Invalid section length');
  }
  while (at < bytes.length) {
    const id = bytes[at++], size = u32(), end = at + size;
    if (id === 2) imports = u32(); // v3 imports just env.sha256
    if (id === 7) {
      for (let count = u32(); count > 0; count--) {
        const n = u32(), name = bytes.toString('utf8', at, at + n);
        at += n;
        const kind = bytes[at++], index = u32();
        if (name === 'run' && kind === 0) helpers = index - imports;
      }
    }
    if (id === 10) codeBytes = size;
    at = end;
  }
  if (!helpers || !codeBytes) throw Error('Missing run export or code');
  return { helpers, codeBytes };
}

// Recipe versions can map the same seed to different helper counts. Pick
// the extremes and the nearest to 47, breaking ties by lowest first byte.
async function select(bytes) {
  const { instance: { exports: gen } } = await WebAssembly.instantiate(bytes);
  const bySize = new Map();
  for (let i = 0; i < 256; i++) {
    const seed = Buffer.alloc(32);
    seed[0] = i;
    new Uint8Array(gen.memory.buffer, gen.seed_ptr(), 32).set(seed);
    const length = gen.generate();
    const module = Buffer.from(gen.memory.buffer, gen.module_ptr(), length);
    const info = describe(module);
    if (!bySize.has(info.helpers))
      bySize.set(info.helpers, { ...info, seed: seed.toString('hex'), moduleBytes: length, sha256: sha(module) });
  }
  const sizes = [...bySize.keys()].sort((a, b) => a - b);
  if (options['all-sizes']) return sizes.map(n => bySize.get(n));
  const middle = sizes.reduce((a, b) => Math.abs(a - 47) <= Math.abs(b - 47) ? a : b);
  return [...new Set([sizes[0], middle, sizes.at(-1)])].map(n => bySize.get(n));
}

// This function is served as a module worker with the actual app transcript.
// Only warmup uses a wrapper, to capture the exact inputs for raw run timing.
async function measure({ url, seed, sha256, chunkSize, chunks, syncHost }) {
  const bytes = await (await fetch(url)).arrayBuffer();
  const { instance: { exports: gen } } = await WebAssembly.instantiate(bytes);
  const ticket = new Uint8Array(TICKET_BYTES);
  ticket.set(fromHex(seed));
  ticket[32] = 14;
  new DataView(ticket.buffer).setBigUint64(33, 1n, true);
  const now = () => performance.now();
  function generate() {
    new Uint8Array(gen.memory.buffer, gen.seed_ptr(), 32).set(ticket.subarray(0, 32));
    const length = gen.generate();
    return new Uint8Array(gen.memory.buffer, gen.module_ptr(), length).slice();
  }
  let start = now();
  const code = generate();
  const firstGenerationMs = now() - start;
  if (toHex(new Uint8Array(await crypto.subtle.digest('SHA-256', code))) !== sha256)
    throw Error('Node and Chrome generated different modules');
  const generationMs = [];
  for (let i = 0; i < 8; i++) {
    start = now();
    for (let j = 0; j < 8; j++) generate();
    generationMs.push((now() - start) / 8);
  }

  // Time the unmodified module once. Compiling copies of it can hit V8's cache.
  start = now();
  const compiled = await WebAssembly.compile(code);
  const compileMs = now() - start;
  start = now();
  const checkpointed = WebAssembly.Module.imports(compiled).length !== 0;
  const wasm = checkpointed ? bindWorkload(compiled, gen, !syncHost) : (await WebAssembly.instantiate(compiled)).exports;
  const instantiateMs = now() - start;
  const budget = wasm.gas_limit();
  start = now();
  await wasm.run(0n, budget);
  const firstRunMs = now() - start;

  const inputs = [], expected = [], nonces = Array.from({ length: chunks * chunkSize }, (_, i) => BigInt(i));
  const capture = { ...wasm, run(input, fuel) {
    inputs.push(input);
    return wasm.run(input, fuel);
  } };
  for (const nonce of nonces) expected.push(await evaluate(capture, ticket, nonce));

  const rawSingle = [], attemptSingle = [];
  const rawMs = [], attemptMs = [], actual = new Array(nonces.length);
  async function raw(begin, end) {
    let low;
    const t = now();
    for (let i = begin; i < end; i++) {
      const before = now();
      low = await wasm.run(inputs[i], budget);
      rawSingle.push(now() - before);
    }
    rawMs.push((now() - t) / chunkSize);
    if (low !== expected[end - 1].low || !wasm.completed()) throw Error('Raw run mismatch');
  }
  async function full(begin, end) {
    const t = now();
    for (let i = begin; i < end; i++) {
      const before = now();
      actual[i] = await evaluate(wasm, ticket, nonces[i]);
      attemptSingle.push(now() - before);
    }
    attemptMs.push((now() - t) / chunkSize);
  }
  for (let i = 0; i < chunks; i++) {
    const begin = i * chunkSize, end = begin + chunkSize;
    if (i % 2 === 0) await raw(begin, end);
    await full(begin, end);
    if (i % 2 === 1) await raw(begin, end);
  }
  const gas = actual.map(({ digest, gas }, i) => {
    if (gas !== expected[i].gas || toHex(digest) !== toHex(expected[i].digest))
      throw Error('Inconsistent proof on reused instance at nonce ' + i);
    return gas;
  });
  if (checkpointed && !syncHost) {
    // Check all three observable values as well as the final digest against
    // the portable host. Keep these additional calls outside timed samples.
    const fallback = bindWorkload(compiled, gen, false);
    for (const i of [0, Math.floor(nonces.length / 2), nonces.length - 1]) {
      const check = await evaluate(fallback, ticket, nonces[i]);
      if (check.low !== actual[i].low || check.high !== actual[i].high || check.gas !== actual[i].gas ||
          toHex(check.digest) !== toHex(actual[i].digest)) throw Error('SHA-256 host mismatch');
    }
  }
  return { backend: wasm.backend ?? "none", isolated: crossOriginIsolated, ticket: toHex(ticket), firstDigest: toHex(actual[0].digest),
    firstGenerationMs, generationMs, compileMs, instantiateMs, firstRunMs, rawMs, attemptMs, rawSingle, attemptSingle, gas, budget };
}

function stats(samples) {
  const sorted = samples.toSorted((a, b) => a - b);
  const rank = p => sorted[Math.ceil(sorted.length * p) - 1];
  return { min: sorted[0], mean: samples.reduce((a, b) => a + b, 0) / samples.length,
    median: rank(.5), p95: rank(.95), p99: rank(.99), max: sorted.at(-1) };
}

const app = await readFile(resolve(root, '../../packages/user/WasmPow/ui/src/miner/pow.ts'), 'utf8');
const host = await readFile(resolve(root, '../../packages/user/WasmPow/ui/src/miner/host.ts'), 'utf8');
const worker = `
import { bindWorkload } from '/host.mjs';
import { fromHex, toHex, evaluate, TICKET_BYTES } from '/pow.mjs';
${measure}
onmessage = event => measure(event.data).then(result => postMessage({ result }),
  error => postMessage({ error: error.stack || String(error) }));
`;
const routes = new Map([
  ['/', ['text/html', '<!doctype html><title>WasmPow benchmark</title>']],
  ['/worker.mjs', ['text/javascript', worker]],
  ['/host.mjs', ['text/javascript', stripTypeScriptTypes(host)]],
  ['/pow.mjs', ['text/javascript', stripTypeScriptTypes(app)]],
]);
const config = { syncHost: options['sync-host'], ...(options.smoke ? { chunks: 2, chunkSize: 8 } : { chunks: 32, chunkSize: 16 }) };
const report = {
  started: new Date().toISOString(), cpu: cpus()[0].model, platform: process.platform,
  node: process.version, appSha256: sha(app), hostSha256: sha(host), ...config,
  timing: 'Each worker compiles one untouched module. One untimed full pass captures inputs. ' +
    'Warm samples are milliseconds per call averaged over consecutive nonce chunks, starting at zero. ' +
    'rawSingle and attemptSingle measure individual calls with the isolated worker timer. Generation averages eight calls including the byte copy. Gas is per attempt.',
  generators: [],
};
for (const label of ['baseline', 'generator']) {
  if (!options[label]) continue;
  const path = resolve(options[label]), bytes = await readFile(path), url = '/' + label + '.wasm';
  if (report.generators.some(g => g.sha256 === sha(bytes))) throw Error('Generator files are identical');
  routes.set(url, ['application/wasm', bytes]);
  report.generators.push({ label, path, url, sha256: sha(bytes), seeds: await select(bytes) });
}

const server = createServer((req, res) => {
  const route = routes.get(req.url);
  if (!route) return res.writeHead(404).end();
  res.writeHead(200, { 'Content-Type': route[0], 'Cross-Origin-Opener-Policy': 'same-origin',
    'Cross-Origin-Embedder-Policy': 'require-corp' });
  res.end(route[1]);
});
const browser = await chromium.launch({ channel: 'chrome', headless: true });
try {
  server.listen(0, '127.0.0.1');
  await once(server, 'listening');
  report.chrome = browser.version();
  const page = await browser.newPage();
  await page.goto('http://127.0.0.1:' + server.address().port);
  const rows = [];
  for (const { label, url, seeds } of report.generators) {
    for (const sample of seeds) {
      const raw = await page.evaluate(request => new Promise((resolve, reject) => {
        const worker = new Worker('/worker.mjs', { type: 'module' });
        worker.onerror = event => { worker.terminate(); reject(Error(event.message)); };
        worker.onmessage = ({ data }) => {
          worker.terminate();
          if (data.error) reject(Error(data.error));
          else resolve(data.result);
        };
        worker.postMessage(request);
      }), { ...config, ...sample, url });
      sample.raw = raw;
      const gen = stats(raw.generationMs), run = stats(raw.rawMs), attempt = stats(raw.attemptMs), gas = stats(raw.gas);
      const rawSingle = stats(raw.rawSingle), attemptSingle = stats(raw.attemptSingle);
      sample.stats = { generationMs: gen, rawMs: run, attemptMs: attempt, rawSingle, attemptSingle, gas };
      const ms = n => n.toFixed(4);
      rows.push({ label, backend: raw.backend, seed: sample.seed.slice(0, 2), helpers: sample.helpers, codeB: sample.codeBytes,
        moduleB: sample.moduleBytes, generate: ms(gen.mean), compile: ms(raw.compileMs),
        run: ms(run.mean), runP95: ms(rawSingle.p95), full: ms(attempt.mean), fullP95: ms(attemptSingle.p95),
        gasMin: gas.min, gasMean: gas.mean.toFixed(1), gasMax: gas.max });
    }
  }
  await mkdir(dirname(options.out), { recursive: true });
  await writeFile(options.out, JSON.stringify(report, null, 2) + '\n');
  console.log('Chrome', report.chrome, '· Times in ms · First compile per seed · Individual p95 and warm means over',
    config.chunks, 'chunks of', config.chunkSize, 'calls to reduce clock quantization');
  console.table(rows);
  console.log('Raw samples saved to', resolve(options.out));
} finally {
  await browser.close();
  server.close();
}
