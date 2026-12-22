// Independent Node implementation of WasmPow ticket evaluation.
import assert from 'node:assert/strict';
import {createHash} from 'node:crypto';
import {LIMITS} from '../browser/protocol.mjs';

export const sha256 = (...parts) => createHash('sha256').update(Buffer.concat(parts)).digest();
const inputDomain = Buffer.from('psibase-wasm-pow/share-input/v1\0');
const finalDomain = Buffer.from('psibase-wasm-pow/share-final/v1\0');

export function u64(value) {
  const bytes = Buffer.alloc(8);
  bytes.writeBigUInt64LE(BigInt(value));
  return bytes;
}

// The synchronous Node host observes the same page as the browser worker.
// Finish the digest before replacing the overlapping destination.
export function instantiate(module) {
  assert.deepEqual(WebAssembly.Module.imports(module), [{module: 'env', name: 'sha256', kind: 'function'}]);
  let remaining = 0;
  function hashPage(ptr, len, out) {
    assert(remaining > 0, 'unexpected sha256 call');
    const page = new Uint8Array(wasm.memory.buffer);
    assert(ptr === 0 && len === 65_536 && page.length === len, 'invalid sha256 input');
    assert(out >= 0 && out <= len - 32 && out % 32 === 0, 'invalid sha256 output');
    page.set(createHash('sha256').update(page).digest(), out);
    --remaining;
  }
  const wasm = new WebAssembly.Instance(module, {env: {sha256: hashPage}}).exports;
  function run(input, limit) {
    remaining = 2;
    const result = wasm.run(input, limit);
    assert.equal(remaining, 0, 'missing sha256 call');
    return result;
  }
  return {...wasm, run};
}

export function evaluate(wasm, ticket, nonce) {
  const input = sha256(inputDomain, ticket, u64(nonce)).readBigUInt64LE(24);
  const gasLimit = wasm.gas_limit();
  assert(gasLimit > 0 && gasLimit <= LIMITS.maxGas, 'invalid work gas limit');
  const low = BigInt.asUintN(64, wasm.run(input, gasLimit));
  const high = BigInt.asUintN(64, wasm.output_hi());
  const gas = wasm.gas_used();
  assert(wasm.completed() === 1 && gas > 0 && gas <= gasLimit, 'invalid metered run');
  const used = Buffer.alloc(4);
  used.writeUInt32LE(gas);
  const digest = sha256(finalDomain, ticket, u64(nonce), u64(low), u64(high), used).toString('hex');
  const hash = BigInt('0x' + digest);
  const target = 1n << BigInt(256 - ticket[32]);
  const units = hash >= target ? 0 : Math.min(10_000_000, Number(target * 10_000n / (hash + 1n)));
  const bits = hash === 0n ? 256 : 256 - hash.toString(2).length;
  return {nonce, input: String(input), low: String(low), high: String(high), gasLimit, gas, digest, bits, units};
}
