// node --test checks/replay-chain.test.mjs
import assert from 'node:assert/strict';
import {spawnSync} from 'node:child_process';
import {test} from 'node:test';
import {fileURLToPath} from 'node:url';

// Two locally mined v3 shares for owner 10, with a gap between nonempty rounds.
// Nonces exceed Number.MAX_SAFE_INTEGER and must round-trip exactly.
const cli = fileURLToPath(new URL('./replay-chain.mjs', import.meta.url));
const chainId = 'ab'.repeat(32);
const first = {
  height: '1', round: '60000001', chainId, anchor: 'bc'.repeat(32), parent: '00'.repeat(32),
  seed: '9eb99700851b488f2c8ff0ff6ce47d5db7e20df6ad09082c3684dc2c12b76fd8',
  difficulty: 4, nonce: '9223372036854775824',
  digest: '0a321df96df66050b0f059927a27732415bd7abc4d6cdf1dd4a47696dae217f4',
};
first.ticket = first.seed + '04' + '0a00000000000000' + '0000000000000000';
const second = {
  height: '2', round: '60000010', chainId, anchor: 'ef'.repeat(32), parent: first.digest,
  seed: '2d146f309dfd4d0c028bbd2019de475ffacb00be8c22804cd2ae2e884ab8ddac',
  difficulty: 4, nonce: '9223372036854775816',
  digest: '0f41b2478b5bbd589d1e7f0f97e4db8bfe179d4b2d678995978c722526d48176',
};
second.ticket = second.seed + '04' + '0a00000000000000' + '0100000000000000';

function replay(blocks) {
  return spawnSync(process.execPath, [cli, '-'], {input: JSON.stringify(blocks), encoding: 'utf8'});
}

test('replays both linked proofs and allows empty rounds', () => {
  const result = replay([first, second]);
  assert.equal(result.status, 0, result.stderr);
  assert.deepEqual(JSON.parse(result.stdout), {replayed: 2, chainId, tip: second.digest});
});

test('a complete proof history cannot be relabeled with another chain ID or opening anchor', () => {
  const other = 'de'.repeat(32);
  for (const blocks of [
    [first, second].map(block => ({...block, chainId: other})),
    [{...first, anchor: other}, second],
  ]) {
    const result = replay(blocks);
    assert.equal(result.status, 1);
    assert.match(result.stderr, /Block 1: wrong round seed/);
  }
});

test('rejects missing genesis and broken links', () => {
  for (const blocks of [[], [second], [{...first, parent: chainId}]]) {
    assert.equal(replay(blocks).status, 1);
  }
});

test('rejects tampering and a correct digest that misses the target', () => {
  for (const [change, reason] of [
    [{height: '3'}, 'noncontiguous height'],
    [{round: first.round}, 'round did not increase'],
    [{chainId: first.anchor}, 'chain ID changed'],
    [{parent: first.parent}, 'wrong parent'],
    [{anchor: first.anchor}, 'wrong round seed'],
    [{seed: first.seed}, 'wrong round seed'],
    [{ticket: first.ticket}, 'wrong ticket seed'],
    [{ticket: second.ticket.slice(0, 66) + '00'.repeat(16)}, 'empty ticket owner'],
    [{ticket: second.ticket.toUpperCase()}, 'lowercase hex'],
    [{difficulty: 5}, 'invalid difficulty'],
    [{nonce: '18446744073709551616'}, 'decimal u64'],
    [{nonce: 1}, 'decimal u64'],
    [{nonce: first.nonce}, 'wrong work digest'],
    [{digest: first.digest}, 'wrong work digest'],
    [{nonce: '9223372036854775811', digest: '8a3c24bff8e820be6bc28a3e1a773624365b054e18f86a7d2895ed9712b0fcdf'},
      'work missed its stated target'],
  ]) {
    const result = replay([first, {...second, ...change}]);
    assert.equal(result.status, 1, JSON.stringify(change));
    assert(result.stderr.includes('Block 2: ') && result.stderr.includes(reason), result.stderr);
  }
});
