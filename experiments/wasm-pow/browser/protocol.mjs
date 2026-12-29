// Browser-facing v1 experiment. All integer fields hashed below use little endian.
// The challenge must come from the network; local wall time is only a demo default.

const encoder = new TextEncoder();
const CONTEXT_DOMAIN = encoder.encode('psibase-wasm-pow/context/v1\0');
const GATE_DOMAIN = encoder.encode('psibase-wasm-pow/gate/v1\0');
const FINAL_DOMAIN = encoder.encode('psibase-wasm-pow/final/v1\0');
const U64_MAX = (1n << 64n) - 1n;
const PAGE_BYTES = 65_536;
const DIGEST_BYTES = 32;
const CHALLENGE_KEYS = ['finalBits', 'gateBits', 'message', 'network', 'recipient', 'round', 'seedHex'];
const PROOF_KEYS = ['gasUsed', 'hash', 'nonce', 'outputHi', 'outputLo'];

export const DEFAULT_GENERATOR_URL = new URL(
  '../target/wasm32-unknown-unknown/release/pow.wasm',
  import.meta.url,
);

// These are deliberately small experiment limits, not network difficulty settings.
export const LIMITS = Object.freeze({
  maxModuleBytes: 34 * 1024,
  minCodeSectionBytes: 16 * 1024,
  maxCodeSectionBytes: 32 * 1024,
  maxGeneratorBytes: 512 * 1024,
  maxGas: 2_000_000,
  maxGateBits: 12,
  maxFinalBits: 12,
  maxCombinedBits: 20,
  maxAttempts: 200_000,
  maxDurationMs: 30_000,
  maxMessageBytes: 4096,
  maxRecipientBytes: 256,
  maxNetworkBytes: 128,
});

function assert(condition, message) {
  if (!condition) throw new Error(message);
}

function concat(...parts) {
  const result = new Uint8Array(parts.reduce((sum, part) => sum + part.length, 0));
  let offset = 0;
  for (const part of parts) {
    result.set(part, offset);
    offset += part.length;
  }
  return result;
}

function u8(value) {
  return Uint8Array.of(value);
}

function u16le(value) {
  const bytes = new Uint8Array(2);
  new DataView(bytes.buffer).setUint16(0, value, true);
  return bytes;
}

function u32le(value) {
  const bytes = new Uint8Array(4);
  new DataView(bytes.buffer).setUint32(0, value, true);
  return bytes;
}

export function u64le(value) {
  const number = BigInt(value);
  assert(number >= 0n && number <= U64_MAX, 'u64 out of range');
  const bytes = new Uint8Array(8);
  new DataView(bytes.buffer).setBigUint64(0, number, true);
  return bytes;
}

export function hex(bytes) {
  return Array.from(bytes, (byte) => byte.toString(16).padStart(2, '0')).join('');
}

function parseHex(value, size, name) {
  assert(typeof value === 'string' && new RegExp(`^[0-9a-f]{${size * 2}}$`).test(value),
    `${name} must be ${size} bytes of lowercase hex`);
  return Uint8Array.from(value.match(/../g), (pair) => Number.parseInt(pair, 16));
}

function parseU64(value, name) {
  assert(typeof value === 'string' && value.length <= 20 && /^(0|[1-9][0-9]*)$/.test(value),
    `${name} must be a canonical unsigned decimal string`);
  const number = BigInt(value);
  assert(number <= U64_MAX, `${name} exceeds u64`);
  return number;
}

function boundedInteger(value, min, max, name) {
  assert(Number.isSafeInteger(value) && value >= min && value <= max,
    `${name} must be an integer from ${min} to ${max}`);
  return value;
}

function boundedText(value, min, max, name) {
  assert(typeof value === 'string', `${name} must be text`);
  assert(value.length <= max, `${name} exceeds ${max} characters`);
  for (let i = 0; i < value.length; i++) {
    const code = value.charCodeAt(i);
    if (code >= 0xd800 && code <= 0xdbff) {
      assert(i + 1 < value.length && value.charCodeAt(i + 1) >= 0xdc00 &&
        value.charCodeAt(i + 1) <= 0xdfff, `${name} contains an unpaired surrogate`);
      i++;
    } else {
      assert(code < 0xdc00 || code > 0xdfff, `${name} contains an unpaired surrogate`);
    }
  }
  const bytes = encoder.encode(value);
  assert(bytes.length >= min && bytes.length <= max,
    `${name} must be ${min} to ${max} UTF-8 bytes`);
  return bytes;
}

function exactKeys(value, keys, name) {
  assert(Object.keys(value).sort().join(',') === keys.join(','),
    `${name} must have exactly ${keys.join(', ')}`);
}

export function validateChallenge(raw) {
  assert(raw && typeof raw === 'object', 'challenge must be an object');
  exactKeys(raw, CHALLENGE_KEYS, 'challenge');
  const seed = parseHex(raw.seedHex, 32, 'seedHex');
  const round = parseU64(raw.round, 'round');
  const network = boundedText(raw.network, 1, LIMITS.maxNetworkBytes, 'network');
  const recipient = boundedText(raw.recipient, 1, LIMITS.maxRecipientBytes, 'recipient');
  const message = boundedText(raw.message, 1, LIMITS.maxMessageBytes, 'message');
  const gateBits = boundedInteger(raw.gateBits, 0, LIMITS.maxGateBits, 'gateBits');
  const finalBits = boundedInteger(raw.finalBits, 1, LIMITS.maxFinalBits, 'finalBits');
  assert(gateBits + finalBits <= LIMITS.maxCombinedBits,
    `combined difficulty exceeds ${LIMITS.maxCombinedBits} bits`);
  return {
    public: {
      seedHex: raw.seedHex,
      round: raw.round,
      network: raw.network,
      recipient: raw.recipient,
      message: raw.message,
      gateBits,
      finalBits,
    },
    seed, round, network, recipient, message, gateBits, finalBits,
  };
}

function cryptoApi() {
  assert(globalThis.crypto?.subtle, 'WebCrypto SHA-256 is required (use HTTPS or localhost)');
  return globalThis.crypto;
}

async function sha256(bytes) {
  return new Uint8Array(await cryptoApi().subtle.digest('SHA-256', bytes));
}

export function hasLeadingZeroBits(digest, bits) {
  let remaining = bits;
  for (const byte of digest) {
    if (remaining === 0) return true;
    const count = Math.min(8, remaining);
    if ((byte >>> (8 - count)) !== 0) return false;
    remaining -= count;
  }
  return remaining === 0;
}

async function contextOf(raw) {
  const challenge = validateChallenge(raw);
  const canonical = concat(
    u8(1),
    challenge.seed,
    u64le(challenge.round),
    u16le(challenge.network.length), challenge.network,
    u16le(challenge.recipient.length), challenge.recipient,
    u32le(challenge.message.length), challenge.message,
    u8(challenge.gateBits), u8(challenge.finalBits),
  );
  const contextHash = await sha256(concat(CONTEXT_DOMAIN, canonical));
  return { challenge, contextHash };
}

// A gate hash binds the exact claim and round. Its last eight bytes are the
// program input, disjoint from the leading difficulty bits used by the gate.
async function gateHash(contextHash, nonce) {
  return sha256(concat(GATE_DOMAIN, contextHash, u64le(nonce)));
}

function inputFromGate(gate) {
  return new DataView(gate.buffer, gate.byteOffset + 24, 8).getBigUint64(0, true);
}

function checkedMemorySlice(memory, offset, length, name) {
  assert(Number.isSafeInteger(offset) && offset >= 0, `${name} pointer is invalid`);
  assert(Number.isSafeInteger(length) && length >= 0, `${name} length is invalid`);
  assert(offset + length <= memory.buffer.byteLength, `${name} lies outside generator memory`);
  return new Uint8Array(memory.buffer, offset, length);
}

// Section sizes are unsigned LEB128. Bound both the encoding and every skip so
// malformed generator output cannot make the parser read past the module.
function readSectionSize(bytes, offset) {
  let size = 0;
  for (let i = 0; i < 5; i++) {
    assert(offset < bytes.length, 'truncated Wasm section size');
    const byte = bytes[offset++];
    assert(i < 4 || byte <= 0x0f, 'Wasm section size exceeds u32');
    size += (byte & 0x7f) * 2 ** (7 * i);
    if ((byte & 0x80) === 0) return { size, offset };
  }
  throw new Error('Wasm section size exceeds five bytes');
}

export function wasmCodeSectionBytes(bytes) {
  assert(bytes instanceof Uint8Array && bytes.length >= 8, 'invalid Wasm module header');
  const header = [0, 97, 115, 109, 1, 0, 0, 0];
  assert(header.every((byte, index) => bytes[index] === byte), 'invalid Wasm module header');
  let offset = 8;
  let codeBytes;
  while (offset < bytes.length) {
    const id = bytes[offset++];
    const section = readSectionSize(bytes, offset);
    offset = section.offset;
    assert(section.size <= bytes.length - offset, 'truncated Wasm section');
    if (id === 10) {
      assert(codeBytes === undefined, 'duplicate Wasm code section');
      codeBytes = section.size;
    }
    offset += section.size;
  }
  assert(codeBytes !== undefined, 'Wasm code section missing');
  return codeBytes;
}

export async function loadGenerator(source = DEFAULT_GENERATOR_URL) {
  let bytes;
  if (source instanceof Uint8Array) {
    bytes = source;
  } else if (source instanceof ArrayBuffer) {
    bytes = new Uint8Array(source);
  } else {
    const response = await fetch(source);
    assert(response.ok, `cannot fetch generator: HTTP ${response.status}`);
    bytes = new Uint8Array(await response.arrayBuffer());
  }
  assert(bytes.length > 0 && bytes.length <= LIMITS.maxGeneratorBytes,
    'generator size exceeds experiment bound');
  const instantiated = await WebAssembly.instantiate(bytes, {});
  const exports = (instantiated.instance ?? instantiated).exports;
  assert(exports.memory instanceof WebAssembly.Memory, 'generator memory export missing');
  for (const name of ['seed_ptr', 'generate', 'module_ptr']) {
    assert(typeof exports[name] === 'function', `generator ${name} export missing`);
  }
  return {
    generate(seed) {
      assert(seed instanceof Uint8Array && seed.length === 32, 'seed must be 32 bytes');
      checkedMemorySlice(exports.memory, exports.seed_ptr(), 32, 'seed').set(seed);
      const length = exports.generate();
      assert(Number.isSafeInteger(length) && length > 0 && length <= LIMITS.maxModuleBytes,
        'generated module size exceeds experiment bound');
      return checkedMemorySlice(exports.memory, exports.module_ptr(), length, 'module').slice();
    },
    checkpoint(memory, ptr, length, out) {
      assert(memory instanceof WebAssembly.Memory && memory.buffer.byteLength === PAGE_BYTES,
        'checkpoint needs one exported memory page');
      assert(ptr === 0 && length === PAGE_BYTES && Number.isInteger(out) &&
        out >= 0 && out <= PAGE_BYTES - DIGEST_BYTES && out % DIGEST_BYTES === 0,
      'invalid SHA-256 checkpoint bounds');
      assert(typeof exports.checkpoint_ptr === 'function' && typeof exports.checkpoint_hash === 'function',
        'generator lacks the synchronous SHA-256 checkpoint exports');
      // The destination overlaps the input. Copy and hash the entire original
      // page before writing the digest. The generator owns a separate buffer.
      const page = new Uint8Array(memory.buffer);
      const buffer = exports.checkpoint_ptr();
      checkedMemorySlice(exports.memory, buffer, PAGE_BYTES, 'checkpoint').set(page);
      exports.checkpoint_hash();
      page.set(checkedMemorySlice(exports.memory, buffer, DIGEST_BYTES, 'digest'), out);
    },
  };
}

// Each instance's import must address its own memory. Older workloads with
// no imports can be instantiated with the same adapter.
function instantiateWorkload(module, generator) {
  let memory;
  const instance = new WebAssembly.Instance(module, {
    env: { sha256(ptr, length, out) { generator.checkpoint(memory, ptr, length, out); } },
  });
  memory = instance.exports.memory;
  return instance;
}

async function compilePuzzle(context, generator) {
  assert(generator && typeof generator.generate === 'function', 'generator is required');
  const moduleBytes = generator.generate(context.challenge.seed);
  assert(moduleBytes instanceof Uint8Array && moduleBytes.length > 0 &&
    moduleBytes.length <= LIMITS.maxModuleBytes, 'generated module is invalid or too large');
  const codeSectionBytes = wasmCodeSectionBytes(moduleBytes);
  assert(codeSectionBytes >= LIMITS.minCodeSectionBytes &&
    codeSectionBytes <= LIMITS.maxCodeSectionBytes,
  'generated code section is outside the 16–32 KiB range');
  const moduleHash = await sha256(moduleBytes);
  const module = await WebAssembly.compile(moduleBytes);
  const instantiate = () => instantiateWorkload(module, generator);
  const miningInstance = instantiate();
  const exports = miningInstance.exports;
  for (const name of ['run', 'output_hi', 'gas_used', 'completed', 'gas_limit']) {
    assert(typeof exports[name] === 'function', `generated module ${name} export missing`);
  }
  const gasLimit = boundedInteger(exports.gas_limit(), 1, LIMITS.maxGas, 'generated gas_limit');
  return {
    ...context, module, moduleHash, gasLimit, miningInstance, instantiate,
    moduleBytes: moduleBytes.length, codeSectionBytes,
  };
}

export async function preparePuzzle(rawChallenge, generator) {
  return compilePuzzle(await contextOf(rawChallenge), generator);
}

function runCandidate(puzzle, gate, instance = puzzle.instantiate()) {
  const exports = instance.exports;
  const input = inputFromGate(gate);
  // The generated run() resets its metering globals and writes scratch
  // before reading it. Mining reuses one instance to exercise JIT tiers;
  // verification gets a fresh instance by default.
  const low = exports.run(BigInt.asIntN(64, input), puzzle.gasLimit);
  const high = exports.output_hi();
  const gasUsed = exports.gas_used();
  const completed = exports.completed();
  assert(typeof low === 'bigint' && typeof high === 'bigint', 'run/output_hi must return i64');
  assert(completed === 1 && Number.isSafeInteger(gasUsed) &&
    gasUsed > 0 && gasUsed <= puzzle.gasLimit,
  'candidate did not complete within the gas limit');
  return {
    outputLo: BigInt.asUintN(64, low),
    outputHi: BigInt.asUintN(64, high),
    gasUsed,
  };
}

async function finalHash(puzzle, nonce, result) {
  return sha256(concat(
    FINAL_DOMAIN,
    puzzle.contextHash,
    puzzle.moduleHash,
    u64le(nonce),
    u64le(result.outputLo),
    u64le(result.outputHi),
    u32le(puzzle.gasLimit),
    u64le(BigInt(result.gasUsed)),
  ));
}

function elapsedMs(start) {
  return Math.round(performance.now() - start);
}

function randomNonce() {
  const words = new Uint32Array(2);
  cryptoApi().getRandomValues(words);
  return BigInt(words[0]) | (BigInt(words[1]) << 32n);
}

function validateMintOptions(options) {
  const maxAttempts = boundedInteger(
    options.maxAttempts ?? 25_000, 1, LIMITS.maxAttempts, 'maxAttempts');
  const maxDurationMs = boundedInteger(
    options.maxDurationMs ?? 15_000, 1, LIMITS.maxDurationMs, 'maxDurationMs');
  const startNonce = options.startNonce === undefined
    ? randomNonce() : parseU64(options.startNonce, 'startNonce');
  assert(options.onProgress === undefined || typeof options.onProgress === 'function',
    'onProgress must be a function');
  return { maxAttempts, maxDurationMs, startNonce };
}

export async function mint(puzzle, options = {}) {
  const { maxAttempts, maxDurationMs, startNonce } = validateMintOptions(options);
  const start = performance.now();
  let attempts = 0;
  let wasmRuns = 0;
  let completedRuns = 0;
  let gasTotal = 0;
  let gasMin = null;
  let gasMax = null;
  const metrics = () => ({
    attempts, wasmRuns, completedRuns, elapsedMs: elapsedMs(start),
    moduleBytes: puzzle.moduleBytes, codeSectionBytes: puzzle.codeSectionBytes,
    gasAverage: completedRuns ? gasTotal / completedRuns : null,
    gasMin, gasMax,
  });
  const summary = (status, proof = undefined) => ({
    status, proof, ...metrics(),
    moduleHash: hex(puzzle.moduleHash),
    gasLimit: puzzle.gasLimit,
  });
  for (let i = 0; i < maxAttempts; i++) {
    if (options.signal?.aborted) return summary('cancelled');
    if (performance.now() - start >= maxDurationMs) return summary('timed-out');
    const nonce = (startNonce + BigInt(i)) & U64_MAX;
    const gate = await gateHash(puzzle.contextHash, nonce);
    attempts++;
    if (hasLeadingZeroBits(gate, puzzle.challenge.gateBits)) {
      wasmRuns++;
      let result;
      try {
        result = runCandidate(puzzle, gate, puzzle.miningInstance);
      } catch (error) {
        if (!(error instanceof WebAssembly.RuntimeError)) throw error;
        // A trapping candidate cannot satisfy the final proof.
        result = undefined;
      }
      if (result) {
        completedRuns++;
        gasTotal += result.gasUsed;
        gasMin = gasMin === null ? result.gasUsed : Math.min(gasMin, result.gasUsed);
        gasMax = gasMax === null ? result.gasUsed : Math.max(gasMax, result.gasUsed);
        const digest = await finalHash(puzzle, nonce, result);
        if (hasLeadingZeroBits(digest, puzzle.challenge.finalBits)) {
          const proof = {
            nonce: nonce.toString(),
            outputLo: result.outputLo.toString(),
            outputHi: result.outputHi.toString(),
            gasUsed: String(result.gasUsed),
            hash: hex(digest),
          };
          return summary('found', proof);
        }
      }
    }
    if (attempts % 128 === 0) {
      options.onProgress?.(metrics());
      // Let the worker receive a cancellation message between batches.
      await new Promise((resolve) => setTimeout(resolve, 0));
    }
  }
  return summary('exhausted');
}

export async function verifyProof(rawChallenge, proof, generator, preparedPuzzle = undefined) {
  const context = await contextOf(rawChallenge);
  let nonce, outputLo, outputHi, gasUsed, claimedHash;
  try {
    assert(proof && typeof proof === 'object', 'proof must be an object');
    exactKeys(proof, PROOF_KEYS, 'proof');
    nonce = parseU64(proof.nonce, 'nonce');
    outputLo = parseU64(proof.outputLo, 'outputLo');
    outputHi = parseU64(proof.outputHi, 'outputHi');
    gasUsed = parseU64(proof.gasUsed, 'gasUsed');
    claimedHash = parseHex(proof.hash, 32, 'hash');
  } catch (error) {
    return { ok: false, reason: `malformed proof: ${error.message}`, stage: 'format' };
  }
  const gate = await gateHash(context.contextHash, nonce);
  if (!hasLeadingZeroBits(gate, context.challenge.gateBits)) {
    return { ok: false, reason: 'prefilter threshold not met', stage: 'gate' };
  }
  let puzzle = preparedPuzzle;
  if (puzzle) {
    if (hex(puzzle.contextHash) !== hex(context.contextHash)) {
      return { ok: false, reason: 'cached puzzle has a different challenge', stage: 'context' };
    }
  } else {
    puzzle = await compilePuzzle(context, generator);
  }
  let result;
  try {
    result = runCandidate(puzzle, gate);
  } catch (error) {
    return { ok: false, reason: `Wasm failed: ${error.message}`, stage: 'wasm' };
  }
  if (result.outputLo !== outputLo || result.outputHi !== outputHi || BigInt(result.gasUsed) !== gasUsed) {
    return { ok: false, reason: 'claimed output or gas does not match execution', stage: 'wasm' };
  }
  const digest = await finalHash(puzzle, nonce, result);
  if (hex(digest) !== hex(claimedHash)) {
    return { ok: false, reason: 'claimed final hash does not match', stage: 'hash' };
  }
  if (!hasLeadingZeroBits(digest, context.challenge.finalBits)) {
    return { ok: false, reason: 'final threshold not met', stage: 'target' };
  }
  return { ok: true, reason: 'valid proof', stage: 'complete', moduleHash: hex(puzzle.moduleHash) };
}
