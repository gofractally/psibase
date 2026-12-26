import { buildThreads } from "./build-jobs.mjs";
// The test runner gets a disposable worker, with no broker or signer.
export function runChain(script, signal) {
  return new Promise((resolve, reject) => {
    signal?.throwIfAborted();
    const worker = globalThis.startPsiWorker?.() ??
      new Worker(new URL("./worker.mjs", import.meta.url), { type: "module" });
    const stop = () => {
      worker.terminate();
      clearTimeout(timer);
      signal?.removeEventListener("abort", cancel);
    };
    const cancel = () => { stop(); reject(new DOMException("Run cancelled", "AbortError")); };
    const timer = setTimeout(() => {
      stop(); reject(Error("Local chain exceeded 90 seconds. Try a shorter script."));
    }, 90000);
    signal?.addEventListener("abort", cancel, {once: true});
    worker.onmessage = ({data}) => {
      if (data.chainReport === undefined && !data.error) return;
      stop();
      if (data.error) reject(Error(data.error));
      else resolve(data.chainReport);
    };
    worker.onerror = e => { stop(); reject(Error(e.message || "Unable to start test worker")); };
    worker.postMessage({runChain: true, script, buildThreads: buildThreads()});
  });
}
