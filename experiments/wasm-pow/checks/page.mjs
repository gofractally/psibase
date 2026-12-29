// Run after building pow.wasm. Requires Node and WABT's wasm2wat and wat2wasm.
// Only the test copies have instrumentation. Production modules export one fixed page to the SHA-256 host.
import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { execFileSync } from 'node:child_process';
import { readFile } from 'node:fs/promises';
import { DEFAULT_GENERATOR_URL } from '../browser/protocol.mjs';

const WORDS = 8192;
const ROUNDS = 48;
const binary = await readFile(process.argv[2] ?? DEFAULT_GENERATOR_URL);
const instantiate = (bytes, imports) => new WebAssembly.Instance(new WebAssembly.Module(bytes), imports).exports;
const generator = instantiate(binary);

function bind(bytes, imports = {}, onDigest = () => {}) {
  const m = instantiate(bytes, { ...imports, env: {
    sha256(ptr, length, dest) {
      assert.equal(ptr, 0);
      assert.equal(length, 65536);
      assert(dest >= 0 && dest <= 65504 && dest % 32 === 0);
      const page = new Uint8Array(m.memory.buffer);
      const digest = createHash('sha256').update(page).digest();
      onDigest(dest, digest, m.gas_used());
      page.set(digest, dest);
    },
  } });
  return m;
}
const assemble = text => execFileSync('wat2wasm', ['-', '-o', '-'], { input: text });
const run = (m, x, fuel = m.gas_limit()) => [m.run(x, fuel), m.output_hi(), m.gas_used(), m.completed()];

function workload(prefix) {
  const seed = new Uint8Array(generator.memory.buffer, generator.seed_ptr(), 32);
  seed.fill(0);
  seed[0] = prefix;
  const length = generator.generate();
  const bytes = new Uint8Array(generator.memory.buffer, generator.module_ptr(), length).slice();
  const wat = execFileSync('wasm2wat', ['--generate-names', '-'], { input: bytes, encoding: 'utf8' });
  assert.match(wat, /\(memory \$memory 1 1\)/);
  const helpers = wat.match(/^  \(func \$f[0-9]+ /gm).length;
  return { original: bind(bytes), wat, helpers, bytes };
}

function traceModule(wat, events) {
  // Log effective byte addresses. Include the static offsets on the
  // four reads of the checkpoint digest. Named calls preserve
  // the original targets when the extra imports are introduced.
  const body = wat.replace(/^( +)i64\.load(16_u|32_s)?(?: offset=(\d+))?$/gm, (insn, indent, suffix, offset) =>
    indent + 'i32.const ' + (suffix === '16_u' ? 2 : suffix === '32_s' ? 4 : 8) +
    '\n' + indent + 'i32.const ' + (offset ?? 0) + '\n' + indent + 'call $read\n' + insn)
    .replace(/^( +)i64\.store$/gm, '$1call $write')
    .replace('  (func ', `  (import "trace" "read" (func $read (param i32 i32 i32) (result i32)))
  (import "trace" "store" (func $store (param i32)))
  (func $write (param i32 i64)
    local.get 0 call $store
    local.get 0 local.get 1 i64.store)
  (func `);
  return bind(assemble(body), { trace: {
    read(addr, width, offset) { events.push([addr + offset, width]); return addr; },
    store(addr) { events.push([addr, -8]); },
  } }, dest => events.push([dest, -32]));
}

function checkTrace(events, helpers) {
  let i = 0;
  function take(width) {
    const [addr, actual] = events[i++];
    assert.equal(addr & 7, 0);
    assert(addr >= 0 && addr < 65536);
    if (width) assert.equal(actual, width);
    else assert([2, 4, 8].includes(actual));
    return addr / 8;
  }
  for (let j = 0; j < WORDS; ++j) assert.equal(take(-8), j);
  const orders = [], stores = [], lookups = [], checkpoints = [];
  for (let pass = 0; pass < 2; ++pass) {
    const written = new Map();
    let laterRound = 0;
    for (let round = 0; round < ROUNDS; ++round) {
      for (let h = 0; h < helpers; ++h) {
        // One lookup and one read/modify/write in shuffled order.
        const firstIsUpdate = events[i + 1][1] === -8;
        if (!firstIsUpdate) lookups.push(take());
        const index = take(8);
        if (written.has(index) && written.get(index) < round) laterRound++;
        assert.equal(take(-8), index);
        written.set(index, round);
        stores.push(index);
        if (firstIsUpdate) lookups.push(take());
      }
      if (events[i][1] === -32) {
        const dest = take(-32);
        for (let word = 0; word < 4; ++word) assert.equal(take(8), dest + word);
        checkpoints.push({ round: pass * ROUNDS + round + 1, dest: dest * 8 });
      }
    }
    assert.equal(checkpoints.length, pass + 1, 'expected exactly one SHA-256 call in this pass');
    assert(laterRound > 0, 'helpers did not consume prior-round writes');
    const order = [];
    for (let j = 0; j < WORDS; ++j) {
      const index = take(8);
      lookups.push(take(8));
      assert.equal(take(-8), index);
      order.push(index);
    }
    assert.equal(new Set(order).size, WORDS, 'every word must be updated in each sweep');
    orders.push(order);
  }
  for (let j = 0; j < WORDS; ++j) assert.equal(take(8), j);
  assert.equal(i, events.length);
  return { orders, stores, lookups, checkpoints };
}

function checkBudget(bytes, nonce) {
  const calls = [];
  const m = bind(bytes, {}, (_, __, gas) => calls.push(gas));
  const full = run(m, nonce);
  assert.equal(calls.length, 2);
  const charges = calls.slice();
  for (let checkpoint = 0; checkpoint < 2; checkpoint++) {
    const budget = charges[checkpoint];
    calls.length = 0;
    const short = run(m, nonce, budget - 1);
    assert.equal(short[3], 0);
    assert.equal(calls.length, checkpoint, 'host ran before checkpoint prepayment');
    assert.equal(budget - short[2], 65_560);
    calls.length = 0;
    assert.equal(run(m, nonce, budget)[3], 0);
    assert.equal(calls.length, checkpoint + 1);
  }
  assert.deepEqual(run(m, nonce), full);
}

function checkFold(wat, original) {
  // Modify the low bit of one chosen word just before the final loop.
  const pos = wat.lastIndexOf('    loop ');
  assert(pos > 0);
  const modified = wat.slice(0, pos) + `
    global.get $flip i32.const -1 i32.ne
    if
      global.get $flip global.get $flip i64.load i64.const 1 i64.xor i64.store
    end
` + wat.slice(pos);
  const patch = bind(assemble(modified.replace('(memory $memory 1 1)',
    '(memory $memory 1 1) (global $flip (export "flip") (mut i32) (i32.const -1))')));
  const expected = run(original, 123n);
  assert.deepEqual(run(patch, 123n), expected);
  for (let i = 0; i < WORDS; ++i) {
    patch.flip.value = 8 * i;
    const [lo, hi, gas, complete] = run(patch, 123n);
    assert.equal(complete, 1);
    assert.equal(gas, expected[2]);
    assert(lo !== expected[0] || hi !== expected[1], 'fold ignored word ' + i);
  }
}

for (const prefix of [0x1d, 0x16, 0x15]) {
  const { original, wat, helpers, bytes } = workload(prefix);
  const events = [], m = traceModule(wat, events);
  let prior;
  const schedules = [], destinations = [];
  for (const nonce of [0n, 1n, -1n, 0x123456789abcdefn]) {
    checkBudget(bytes, nonce);
    new Uint8Array(m.memory.buffer).fill(0xa5);
    events.length = 0;
    const result = run(original, nonce);
    assert.equal(result[3], 1);
    assert.deepEqual(run(m, nonce), result);
    const t = checkTrace(events, helpers);
    schedules.push(t.checkpoints.map(c => c.round));
    destinations.push(t.checkpoints.map(c => c.dest));
    // Both digest values affect the result. Fail if a callback's output
    // can be discarded while keeping these two lanes unchanged.
    for (const call of [1, 2]) {
      let seen = 0;
      const wrong = bind(bytes, {}, (_, digest) => {
        if (++seen === call) digest[0] ^= 1;
      });
      assert.notDeepEqual(run(wrong, nonce).slice(0, 2), result.slice(0, 2));
      assert.equal(seen, 2);
    }
    if (prior) {
      assert.notDeepEqual(t.stores, prior.stores);
      assert.notDeepEqual(t.lookups, prior.lookups);
      assert.notDeepEqual(t.orders, prior.orders);
    }
    prior = t;
    const short = run(original, nonce, result[2] - 1);
    assert.equal(short[3], 0);
    assert(short[2] < result[2]);
    assert.deepEqual(run(original, nonce, result[2]), result);
  }
  for (const pass of [0, 1]) {
    assert(new Set(schedules.map(pair => pair[pass])).size > 1);
    assert(new Set(destinations.map(pair => pair[pass])).size > 1);
  }
  console.log('checkpoint rounds', schedules);
  checkFold(wat, original);
  console.log(helpers + ' helpers, 4 full traces, 8192/8192 word changes affected output');
}
