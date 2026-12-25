// CLI agents get the same worker and test-only controller, without a DOM.
// Only the installed worker module is imported. No project JavaScript runs here.
import { Worker, parentPort, workerData } from "node:worker_threads";
import { createAgentChain } from "./ai-chain.mjs";
if (parentPort && workerData?.psideAgent) {
  globalThis.onmessage = null;
  globalThis.postMessage = (data) => parentPort.postMessage(data);
  await import("./worker.mjs");
  parentPort.on("message", (data) => globalThis.onmessage({ data }));
}

export function nodeChain(progress) {
  return createAgentChain(progress, spawnDebugWorker);
}

export function spawnDebugWorker() {
  const w = new Worker(new URL(import.meta.url), {
    workerData: { psideAgent: true },
    env: { PSIDE_CACHE_DIR: process.env.PSIDE_CACHE_DIR || "" },
  });
  const port = {
    postMessage: (data) => w.postMessage(data),
    terminate: () => w.terminate(),
  };
  w.on("message", (data) => port.onmessage?.({ data }));
  w.on("error", (err) => port.onerror?.(err));
  w.on("messageerror", (err) => port.onmessageerror?.(err));
  return port;
}
