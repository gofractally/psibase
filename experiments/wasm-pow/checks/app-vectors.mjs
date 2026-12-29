// node experiments/wasm-pow/checks/app-vectors.mjs [path/to/pow.wasm]
// Independent V8 vectors for WasmPow's 49-byte ticket, two SHA-256
// transcripts and fixed-point weights. Keep u64 values exact in JSON.
import assert from 'node:assert/strict';
import {readFile} from 'node:fs/promises';
import {DEFAULT_GENERATOR_URL, loadGenerator, wasmCodeSectionBytes} from '../browser/protocol.mjs';
import {evaluate, instantiate, sha256, u64} from './app-work.mjs';

const source = await readFile(process.argv[2] ?? DEFAULT_GENERATOR_URL);
const generator = await loadGenerator(source);

function collect(seedByte, difficulty, count) {
  const seed = Buffer.alloc(32, seedByte);
  const ticket = Buffer.concat([seed, Buffer.of(difficulty), u64(1), u64(7)]);
  const bytes = generator.generate(seed);
  const module = new WebAssembly.Module(bytes);
  const miner = instantiate(module);
  const winners = [];
  let miss;
  for (let nonce = 0; winners.length < count || (count > 1 && !miss); ++nonce) {
    assert(nonce < 4096, 'too few qualifying results for a test ticket');
    const share = evaluate(miner, ticket, nonce);
    if (share.units === 0) {
      miss ??= share;
      continue;
    }
    // Workers reuse the instance. Wasmi starts each nonce with fresh state.
    assert.deepEqual(evaluate(instantiate(module), ticket, nonce), share);
    if (winners.length < count) winners.push(share);
  }
  return {ticket: ticket.toString('hex'), codeBytes: wasmCodeSectionBytes(bytes), winners, miss};
}

const lowDifficulty = collect(0, 1, 1);
const batch = collect(1, 4, 32);
const [a, b, c] = batch.winners;
const units = a.units + b.units + c.units;
const total = batch.winners.reduce((sum, w) => sum + w.units, 0);
// Keep the declared weight in range so the negative test reaches the miss.
const pair = batch.winners.slice(1).find(w => a.units + w.units >= 30_000);
assert(pair, 'need two valid shares worth at least three shares combined');
const summary = {
  nonces: batch.winners.map(w => w.nonce),
  weights: batch.winners.map(w => w.units),
  total, firstThree: units, lastTwoOfThree: b.units + c.units,
  withMiss: {
    nonces: [a.nonce, pair.nonce, batch.miss.nonce].sort((x, y) => x - y),
    units: a.units + pair.units,
  },
  duplicate: 2 * a.units + c.units,
  additionalPowUnits: Number(1_000_000n * BigInt(units) / (100_000_000n + BigInt(units))),
};
console.log(JSON.stringify({
  generatorSha256: sha256(source).toString('hex'), lowDifficulty,
  publicTicket: {...batch, winners: [a, b, c]}, summary,
}, null, 2));
