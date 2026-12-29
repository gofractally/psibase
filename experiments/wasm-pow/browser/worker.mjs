import {
  loadGenerator,
  mint,
  preparePuzzle,
  verifyProof,
} from './protocol.mjs';

let active = null;

self.onmessage = async ({ data }) => {
  if (data?.type === 'cancel') {
    active?.controller.abort();
    return;
  }
  if (data?.type !== 'start') return;
  if (active) {
    self.postMessage({ type: 'error', message: 'A proof is already running.' });
    return;
  }
  const controller = new AbortController();
  active = { controller };
  try {
    self.postMessage({ type: 'status', message: 'Loading deterministic generator…' });
    const generator = await loadGenerator();
    if (controller.signal.aborted) {
      self.postMessage({ type: 'result', result: { status: 'cancelled' } });
      return;
    }
    self.postMessage({ type: 'status', message: 'Generating and compiling module…' });
    const puzzle = await preparePuzzle(data.challenge, generator);
    if (controller.signal.aborted) {
      self.postMessage({ type: 'result', result: { status: 'cancelled' } });
      return;
    }
    self.postMessage({ type: 'status', message: 'Searching nonces…' });
    self.postMessage({ type: 'progress', progress: {
      attempts: 0, wasmRuns: 0, completedRuns: 0, elapsedMs: 0,
      moduleBytes: puzzle.moduleBytes, codeSectionBytes: puzzle.codeSectionBytes,
      gasAverage: null, gasMin: null, gasMax: null,
    } });
    const result = await mint(puzzle, {
      signal: controller.signal,
      maxAttempts: data.maxAttempts,
      maxDurationMs: data.maxDurationMs,
      onProgress: (progress) => self.postMessage({ type: 'progress', progress }),
    });
    if (result.proof) {
      // Check the candidate through the same public verifier API used by
      // another process. It also checks the claimed output and gas.
      const verification = await verifyProof(data.challenge, result.proof, generator, puzzle);
      self.postMessage({ type: 'result', result, verification });
    } else {
      self.postMessage({ type: 'result', result });
    }
  } catch (error) {
    self.postMessage({ type: 'error', message: error?.message ?? String(error) });
  } finally {
    active = null;
  }
};
