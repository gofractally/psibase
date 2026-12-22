// From experiments/wasm-pow: node bench/verify-batches.mjs [pow.wasm|WasmPow.psi] [samples]
// The Rust harness calls the same dynamic engine as verify-wsm. This measures
// only the computation, excluding the outer verification service and node.
import assert from 'node:assert/strict';
import {execFileSync} from 'node:child_process';
import {mkdtempSync, readFileSync, rmSync, writeFileSync} from 'node:fs';
import {cpus, tmpdir} from 'node:os';
import {join} from 'node:path';
import {fileURLToPath} from 'node:url';
import {loadGenerator, wasmCodeSectionBytes} from '../browser/protocol.mjs';
import {evaluate, instantiate, sha256, u64} from '../checks/app-work.mjs';

const local = path => fileURLToPath(new URL(path, import.meta.url));
const source = process.argv[2] ?? local('../target/wasm32-unknown-unknown/release/pow.wasm');
const samples = Number(process.argv[3] ?? 3);
assert(Number.isSafeInteger(samples) && samples > 0 && samples <= 100, 'expected 1–100 samples');
const sizes = [1, 2, 4, 8, 16, 32, 100];
const bytes = source.endsWith('.psi')
  ? execFileSync('unzip', ['-p', source, 'data/wasmpow/pow.wasm'], {maxBuffer: 4 * 1024 * 1024})
  : readFileSync(source);
const generator = await loadGenerator(bytes);

// Mine once outside the measurements. Each batch is a prefix of the same
// ascending nonce list for the public 63-helper, difficulty-four fixture.
const seed = Buffer.alloc(32, 1);
const ticket = Buffer.concat([seed, Buffer.of(4), u64(1), u64(7)]);
const code = generator.generate(seed);
const miner = instantiate(new WebAssembly.Module(code));
const winners = [];
for (let nonce = 0; winners.length < sizes.at(-1); ++nonce) {
  assert(nonce < 20_000, 'too few winners');
  const share = evaluate(miner, ticket, nonce);
  if (share.units) winners.push(share);
}

function expected(shares, workTicket = ticket) {
  const best = shares.reduce((a, b) => a.digest <= b.digest ? a : b);
  const weight = Buffer.alloc(4);
  weight.writeUInt32LE(shares.reduce((sum, share) => sum + share.units, 0));
  return Buffer.concat([workTicket, Buffer.of(shares.length), weight, u64(best.nonce), Buffer.from(best.digest, 'hex')]);
}

// Pick one seed per code size and every seed with the largest code section.
// Rust independently checks the actual number of helpers via admission.
function sweep() {
  const sizes = new Map();
  for (let i = 0; i <= 255; ++i) {
    const seed = Buffer.alloc(32);
    seed[0] = i;
    const size = wasmCodeSectionBytes(generator.generate(seed));
    if (!sizes.has(size)) sizes.set(size, []);
    sizes.get(size).push(seed);
  }
  const max = Math.max(...sizes.keys());
  const records = [];
  for (const [size, seeds] of sizes) {
    for (const seed of size === max ? seeds : seeds.slice(0, 1)) {
      const sample = Buffer.concat([seed, ticket.subarray(32)]);
      const guest = instantiate(new WebAssembly.Module(generator.generate(seed)));
      for (let nonce = 0; ; ++nonce) {
        assert(nonce < 20_000, 'no winner for size ' + size);
        const share = evaluate(guest, sample, nonce);
        if (share.units) {
          records.push(sample, u64(nonce), expected([share], sample));
          break;
        }
      }
    }
  }
  return Buffer.concat(records);
}

const target = local('../target/psizam');
execFileSync('cargo', ['build', '--release', '--locked', '--target-dir', target,
  '--manifest-path', local('psizam/Cargo.toml')], {cwd: local('..'), stdio: 'inherit'});
const dir = mkdtempSync(join(tmpdir(), 'wasmpow-verify-'));
try {
  const write = (name, data) => writeFileSync(join(dir, name), data);
  const nonces = winners.map(s => u64(s.nonce));
  const batch = Buffer.concat([ticket, ...nonces]);
  write('batch.bin', batch);
  write('sweep.bin', sweep());
  write('singles.bin', Buffer.concat(winners.map(s => expected([s]))));
  for (const n of sizes) write(n + '.out', expected(winners.slice(0, n)));

  const first = Buffer.concat([ticket, nonces[0]]);
  const badSeed = Buffer.from(first);
  badSeed[0] ^= 1;
  write('bad-seed', badSeed);
  write('truncated', batch.subarray(0, -1));
  write('duplicate', Buffer.concat([ticket, nonces[0], nonces[0]]));
  write('descending', Buffer.concat([ticket, nonces[1], nonces[0]]));
  write('too-many', Buffer.concat([batch, u64(winners.at(-1).nonce + 1)]));
  write('empty', ticket);
  write('bad-owner', Buffer.from(first).fill(0, 33, 41));
  write('bad-difficulty', Buffer.from(first).fill(25, 32, 33));
  // A legal but harder target, and a single-bit change to the nonce.
  // Confirm independently that both are losing proofs for this fixture.
  const harder = Buffer.from(ticket).fill(24, 32, 33);
  assert.equal(evaluate(miner, harder, winners[0].nonce).units, 0);
  write('missed-target', Buffer.concat([harder, nonces[0]]));
  const badNonce = winners[0].nonce ^ 1;
  assert.equal(evaluate(miner, ticket, badNonce).units, 0);
  write('bad-nonce', Buffer.concat([ticket, u64(badNonce)]));

  console.log(cpus()[0].model, 'browser generator SHA-256', sha256(bytes).toString('hex'));
  console.log('Ticket', ticket.toString('hex'), 'browser code bytes', wasmCodeSectionBytes(code));
  execFileSync(join(target, 'release', 'wasmpow-psizam-bench'), [String(samples), ...sizes.map(String)],
    {cwd: dir, stdio: 'inherit'});
} finally {
  rmSync(dir, {recursive: true, force: true});
}
