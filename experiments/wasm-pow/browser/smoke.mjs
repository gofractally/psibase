// Run from any directory: node experiments/wasm-pow/browser/smoke.mjs
// Pass --write-fixture or --write-gate-zero-fixture after deliberately
// changing the generator or the corresponding experiment transcript.
import assert from 'node:assert/strict';
import { readFile, writeFile } from 'node:fs/promises';
import { fileURLToPath } from 'node:url';
import {
  DEFAULT_GENERATOR_URL, hex, LIMITS, loadGenerator, mint,
  preparePuzzle, u64le, validateChallenge, verifyProof, wasmCodeSectionBytes,
} from './protocol.mjs';

const challenge = {
  seedHex: '00'.repeat(32),
  round: '123456',
  network: 'psibase-fixture',
  recipient: 'inbox-a',
  message: 'Cross-engine proof fixture v1',
  gateBits: 3,
  finalBits: 3,
};

const generatorBytes = new Uint8Array(await readFile(fileURLToPath(DEFAULT_GENERATOR_URL)));
const generator = await loadGenerator(generatorBytes);
let checkpoints = 0;
const puzzle = await preparePuzzle(challenge, {
  ...generator,
  checkpoint(...args) {
    checkpoints++;
    generator.checkpoint(...args);
  },
});
assert.ok(puzzle.codeSectionBytes >= LIMITS.minCodeSectionBytes);
assert.ok(puzzle.codeSectionBytes <= LIMITS.maxCodeSectionBytes);
assert.ok(puzzle.moduleBytes > puzzle.codeSectionBytes);
assert.ok(puzzle.moduleBytes <= LIMITS.maxModuleBytes);
assert.throws(() => wasmCodeSectionBytes(Uint8Array.of(0, 97, 115, 109, 1, 0, 0, 0, 10, 128)));

const imports = WebAssembly.Module.imports(puzzle.module);
if (imports.length) {
  assert.deepEqual(imports, [{ module: 'env', name: 'sha256', kind: 'function' }]);
  // Compare with WebCrypto independently of the generator's synchronous
  // implementation, including overlapping slots at both ends of the page.
  const memory = new WebAssembly.Memory({ initial: 1, maximum: 1 });
  const page = new Uint8Array(memory.buffer).fill(0xa5);
  const reference = page.slice();
  for (const out of [0, 32, 65_504]) {
    const digest = await crypto.subtle.digest('SHA-256', reference);
    reference.set(new Uint8Array(digest), out);
    generator.checkpoint(memory, 0, 65_536, out);
    assert.deepEqual(page, reference);
  }
  for (const args of [[1, 65_536, 0], [0, 65_535, 0], [0, 65_536, -32],
    [0, 65_536, 1], [0, 65_536, 65_536]]) {
    assert.throws(() => generator.checkpoint(memory, ...args), /checkpoint bounds/);
  }
  assert.deepEqual(page, reference);
}

// An exhausted fuel allowance must leave the call incomplete. Subsequent
// full-budget calls on the same instance must reset metering and vary by input.
const wasm = puzzle.miningInstance.exports;
wasm.run(0n, 0);
assert.equal(wasm.completed(), 0);
assert.equal(wasm.gas_used(), 0);
const measuredGas = new Set();
for (let index = 0n; index < 64n; index++) {
  const input = BigInt.asIntN(64, index * 0x9e3779b97f4a7c15n);
  const before = checkpoints;
  wasm.run(input, puzzle.gasLimit);
  assert.equal(wasm.completed(), 1);
  assert.equal(checkpoints - before, imports.length ? 2 : 0);
  const used = wasm.gas_used();
  assert.ok(used > 0 && used <= puzzle.gasLimit);
  measuredGas.add(used);
}
assert.ok(measuredGas.size > 1, 'actual gas did not vary across 64 distinct inputs');

// A short budget must not poison the next run's memory, gas or result.
const fresh = puzzle.instantiate().exports;
const expected = fresh.run(0n, puzzle.gasLimit);
const exact = fresh.gas_used();
wasm.run(0n, exact - 1);
assert.equal(wasm.completed(), 0);
assert.ok(wasm.gas_used() >= 0 && wasm.gas_used() < exact);
assert.equal(wasm.run(0n, exact), expected);
assert.equal(wasm.completed(), 1);
assert.equal(wasm.output_hi(), fresh.output_hi());
assert.equal(wasm.gas_used(), exact);

const mined = await mint(puzzle, {
  startNonce: '0', maxAttempts: 1000, maxDurationMs: 30_000,
});
assert.equal(mined.status, 'found', `mint: ${JSON.stringify(mined)}`);
assert.ok(mined.proof);
assert.equal(mined.moduleBytes, puzzle.moduleBytes);
assert.equal(mined.codeSectionBytes, puzzle.codeSectionBytes);
assert.ok(mined.completedRuns > 0 && mined.completedRuns <= mined.wasmRuns);
assert.ok(mined.gasMin > 0 && mined.gasMin <= mined.gasAverage);
assert.ok(mined.gasAverage <= mined.gasMax && mined.gasMax <= puzzle.gasLimit);
assert.equal(mined.proof.gasUsed, String(BigInt(mined.proof.gasUsed)));

// Regenerate and recompile the module for verification, so the test does not
// accidentally pass through a mining worker's cached instance.
const verifierGenerator = await loadGenerator(generatorBytes);
assert.equal((await verifyProof(challenge, mined.proof, verifierGenerator)).ok, true);

const badOutput = {
  ...mined.proof,
  outputLo: ((BigInt(mined.proof.outputLo) + 1n) & ((1n << 64n) - 1n)).toString(),
};
assert.deepEqual(
  (await verifyProof(challenge, badOutput, verifierGenerator)).stage,
  'wasm',
);
const badGas = {
  ...mined.proof,
  gasUsed: (BigInt(mined.proof.gasUsed) === 1n
    ? 2n : BigInt(mined.proof.gasUsed) - 1n).toString(),
};
assert.equal((await verifyProof(challenge, badGas, verifierGenerator)).stage, 'wasm');
assert.equal((await verifyProof({ ...challenge, message: 'changed' }, mined.proof, verifierGenerator)).ok, false);

// A gate failure must stop before generating or compiling a module.
const noGenerator = { generate() { throw new Error('gate failure reached generator'); } };
const blankProof = { nonce: '0', outputLo: '0', outputHi: '0', gasUsed: '0', hash: '00'.repeat(32) };
let rejectedAtGate = false;
for (let nonce = 0; nonce < 32; nonce++) {
  const result = await verifyProof(challenge, { ...blankProof, nonce: String(nonce) }, noGenerator);
  if (result.stage === 'gate') {
    rejectedAtGate = true;
    break;
  }
}
assert.ok(rejectedAtGate, 'could not find an invalid-gate nonce');

const controller = new AbortController();
controller.abort();
const cancelled = await mint(puzzle, { signal: controller.signal, startNonce: '0', maxAttempts: 1 });
assert.equal(cancelled.status, 'cancelled');
assert.equal(cancelled.attempts, 0);
assert.equal(cancelled.completedRuns, 0);
assert.equal(cancelled.gasAverage, null);
assert.throws(() => validateChallenge({ ...challenge, gateBits: LIMITS.maxGateBits + 1 }));
assert.throws(() => validateChallenge({ ...challenge, message: '\ud800' }));
await assert.rejects(mint(puzzle, { maxAttempts: LIMITS.maxAttempts + 1 }));

async function fixtureFor(rawChallenge, prepared, proof) {
  const gateBytes = new Uint8Array([
    ...new TextEncoder().encode('psibase-wasm-pow/gate/v1\0'),
    ...prepared.contextHash,
    ...u64le(BigInt(proof.nonce)),
  ]);
  const gateHash = new Uint8Array(await crypto.subtle.digest('SHA-256', gateBytes));
  const programInput = new DataView(gateHash.buffer, gateHash.byteOffset + 24, 8)
    .getBigUint64(0, true);
  return {
    challenge: rawChallenge,
    proof,
    contextHash: hex(prepared.contextHash),
    gateHash: hex(gateHash),
    programInput: programInput.toString(),
    moduleHash: hex(prepared.moduleHash),
    gasLimit: prepared.gasLimit,
    finalHash: proof.hash,
  };
}

const fixture = await fixtureFor(challenge, puzzle, mined.proof);
const fixturePath = new URL('./fixture.json', import.meta.url);
if (process.argv.includes('--write-fixture')) {
  await writeFile(fixturePath, `${JSON.stringify(fixture, null, 2)}\n`);
} else {
  const committed = JSON.parse(await readFile(fixturePath, 'utf8'));
  assert.deepEqual(fixture, committed, 'wire transcript changed');
}

// In zero-gate mode the bound gate digest still supplies the Wasm input, but
// its threshold accepts every nonce. The winning nonce depends on the module.
const zeroGateChallenge = { ...challenge, gateBits: 0, finalBits: 1 };
const zeroGatePuzzle = await preparePuzzle(zeroGateChallenge, generator);
const zeroGateMined = await mint(zeroGatePuzzle, {
  startNonce: '1', maxAttempts: 1000, maxDurationMs: 30_000,
});
assert.equal(zeroGateMined.status, 'found');
assert.equal(zeroGateMined.wasmRuns, zeroGateMined.attempts);
assert.equal(zeroGateMined.completedRuns, zeroGateMined.attempts);
assert.equal(zeroGateMined.proof.nonce, String(zeroGateMined.attempts));
assert.equal((await verifyProof(zeroGateChallenge, zeroGateMined.proof, verifierGenerator)).ok, true);
const badZeroGateProof = {
  ...zeroGateMined.proof,
  gasUsed: String(Number(zeroGateMined.proof.gasUsed) + 1),
};
assert.equal((await verifyProof(zeroGateChallenge, badZeroGateProof, verifierGenerator)).stage, 'wasm');
const zeroGateFixture = await fixtureFor(zeroGateChallenge, zeroGatePuzzle, zeroGateMined.proof);
const zeroGateFixturePath = new URL('./fixture-gate-zero.json', import.meta.url);
if (process.argv.includes('--write-gate-zero-fixture')) {
  await writeFile(zeroGateFixturePath, `${JSON.stringify(zeroGateFixture, null, 2)}\n`);
} else {
  const committed = JSON.parse(await readFile(zeroGateFixturePath, 'utf8'));
  assert.deepEqual(zeroGateFixture, committed, 'zero-gate wire transcript changed');
}
for (const result of [mined, zeroGateMined]) {
  console.log(`Browser fixture passed with nonce ${result.proof.nonce}, hashes=${result.attempts}, Wasm runs=${result.wasmRuns}`);
}
