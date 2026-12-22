import { hex, LIMITS, validateChallenge } from './protocol.mjs';

const form = document.querySelector('#puzzle-form');
const startButton = document.querySelector('#start');
const cancelButton = document.querySelector('#cancel');
const newSeedButton = document.querySelector('#new-seed');
const status = document.querySelector('#status');
const metrics = document.querySelector('#metrics');
const result = document.querySelector('#result');
let worker = null;

const field = (name) => form.elements.namedItem(name);

function showStatus(message) {
  status.textContent = message;
}

function showMetrics(data) {
  const gas = data.completedRuns
    ? `${data.gasAverage.toFixed(1)} / ${data.gasMin} / ${data.gasMax}`
    : '— / — / —';
  metrics.textContent = `Module: ${data.moduleBytes} bytes total, ${data.codeSectionBytes} bytes code. ` +
    `Completed Wasm runs: ${data.completedRuns}. Gas avg / min / max: ${gas}.`;
}

function setRunning(running) {
  startButton.disabled = running;
  cancelButton.disabled = !running;
  for (const element of form.querySelectorAll('input, textarea')) element.disabled = running;
  newSeedButton.disabled = running;
}

function freshSeed() {
  field('seedHex').value = hex(crypto.getRandomValues(new Uint8Array(32)));
}

function readChallenge() {
  const raw = {
    seedHex: field('seedHex').value.trim(),
    round: field('round').value.trim(),
    network: field('network').value,
    recipient: field('recipient').value,
    message: field('message').value,
    gateBits: Number(field('gateBits').value),
    finalBits: Number(field('finalBits').value),
  };
  // Validate before any worker or Wasm module is started.
  validateChallenge(raw);
  return raw;
}

function stopWorker() {
  worker?.terminate();
  worker = null;
  setRunning(false);
}

freshSeed();
field('round').value = String(Math.floor(Date.now() / 30_000));
newSeedButton.addEventListener('click', freshSeed);

form.addEventListener('submit', (event) => {
  event.preventDefault();
  if (worker) return;
  try {
    const challenge = readChallenge();
    const maxAttempts = Number(field('maxAttempts').value);
    const maxDurationMs = Number(field('maxDurationMs').value);
    if (!Number.isSafeInteger(maxAttempts) || maxAttempts < 1 || maxAttempts > LIMITS.maxAttempts) {
      throw new Error(`maxAttempts must be 1–${LIMITS.maxAttempts}`);
    }
    if (!Number.isSafeInteger(maxDurationMs) || maxDurationMs < 1 || maxDurationMs > LIMITS.maxDurationMs) {
      throw new Error(`maxDurationMs must be 1–${LIMITS.maxDurationMs}`);
    }
    result.textContent = '';
    metrics.textContent = '';
    worker = new Worker(new URL('./worker.mjs', import.meta.url), { type: 'module' });
    setRunning(true);
    showStatus('Starting worker…');
    worker.onmessage = ({ data }) => {
      if (data.type === 'status') {
        showStatus(data.message);
      } else if (data.type === 'progress') {
        const { attempts, wasmRuns, elapsedMs } = data.progress;
        showStatus(`Searching: ${attempts} gate hashes, ${wasmRuns} Wasm runs, ${elapsedMs} ms`);
        showMetrics(data.progress);
      } else if (data.type === 'result') {
        const { status: outcome, attempts, wasmRuns, elapsedMs } = data.result;
        showStatus(`${outcome}: ${attempts ?? 0} gate hashes, ${wasmRuns ?? 0} Wasm runs, ${elapsedMs ?? 0} ms`);
        if (data.result.moduleBytes !== undefined) showMetrics(data.result);
        result.textContent = JSON.stringify({ challenge, ...data.result, verification: data.verification }, null, 2);
        stopWorker();
      } else if (data.type === 'error') {
        showStatus(`Error: ${data.message}`);
        stopWorker();
      }
    };
    worker.onerror = (error) => {
      showStatus(`Worker error: ${error.message}`);
      stopWorker();
    };
    worker.postMessage({ type: 'start', challenge, maxAttempts, maxDurationMs });
  } catch (error) {
    showStatus(`Error: ${error.message}`);
  }
});

cancelButton.addEventListener('click', () => {
  if (!worker) return;
  worker.postMessage({ type: 'cancel' });
  showStatus('Cancelling after the current bounded Wasm call…');
});
