// node checks/replay-chain.mjs blocks.json [path/to/pow.wasm]
// Input is a JSON array of GraphQL powBlock objects, oldest first. Use - for stdin.
// Check the work and links only. Psibase determines canonical anchors, eligible
// submissions, actual round difficulty and which submitted digest was lowest.
import assert from 'node:assert/strict';
import {readFile} from 'node:fs/promises';
import {text} from 'node:stream/consumers';
import {DEFAULT_GENERATOR_URL, loadGenerator} from '../browser/protocol.mjs';
import {evaluate, instantiate, sha256, u64} from './app-work.mjs';

const seedDomain = Buffer.from('psibase-wasmpow/seed/v2\0');

function unsigned(value, field) {
  assert(typeof value === 'string' && /^(0|[1-9][0-9]{0,19})$/.test(value)
    && BigInt(value) < (1n << 64n), field + ' must be a decimal u64 string');
  return BigInt(value);
}

function hex(value, bytes, field) {
  assert(typeof value === 'string' && value.length === 2 * bytes && /^[a-f0-9]+$/.test(value),
    field + ' must be ' + bytes + ' bytes of lowercase hex');
  return Buffer.from(value, 'hex');
}

function replay(blocks, generator) {
  assert(Array.isArray(blocks) && blocks.length, 'expected a nonempty array of powBlock objects');
  let previousRound = -1n;
  let parent = '00'.repeat(32);
  for (const [i, block] of blocks.entries()) {
    try {
      assert(block && typeof block === 'object' && !Array.isArray(block), 'missing block');
      assert.equal(unsigned(block.height, 'height'), BigInt(i + 1), 'noncontiguous height');
      const round = unsigned(block.round, 'round');
      const nonce = unsigned(block.nonce, 'nonce');
      assert(round > previousRound, 'round did not increase');
      assert.equal(block.chainId, blocks[0].chainId, 'chain ID changed');
      assert.equal(block.parent, parent, 'wrong parent');
      const seed = sha256(seedDomain, hex(block.chainId, 32, 'chainId'), hex(block.anchor, 32, 'anchor'),
        u64(round), Buffer.from(parent, 'hex'));
      assert(seed.some(byte => byte !== 0) && block.seed === seed.toString('hex'), 'wrong round seed');

      const ticket = hex(block.ticket, 49, 'ticket');
      assert(ticket.subarray(0, 32).equals(seed), 'wrong ticket seed');
      assert(ticket[32] === block.difficulty && ticket[32] >= 4 && ticket[32] <= 24, 'invalid difficulty');
      assert(ticket.readBigUInt64LE(33) !== 0n, 'empty ticket owner');
      const wasm = instantiate(new WebAssembly.Module(generator.generate(seed)));
      const result = evaluate(wasm, ticket, nonce);
      assert.equal(block.digest, result.digest, 'wrong work digest');
      assert(result.bits >= block.difficulty, 'work missed its stated target');

      parent = result.digest;
      previousRound = round;
    } catch (error) {
      throw new Error('Block ' + (i + 1) + ': ' + error.message);
    }
  }
  return {replayed: blocks.length, chainId: blocks[0].chainId, tip: parent};
}

try {
  const [file, source = DEFAULT_GENERATOR_URL] = process.argv.slice(2);
  assert(file && process.argv.length <= 4, 'Usage: node checks/replay-chain.mjs <blocks.json|-> [pow.wasm]');
  const blocks = JSON.parse(await (file === '-' ? text(process.stdin) : readFile(file, 'utf8')));
  const generator = await loadGenerator(await readFile(source));
  console.log(JSON.stringify(replay(blocks, generator)));
} catch (error) {
  console.error(error.message);
  process.exitCode = 1;
}
