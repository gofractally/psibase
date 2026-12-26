import { buildThreads } from "./build-jobs.mjs";
// A debugger owns one disposable worker and a single immutable project.
// Its only executable input is compiler output produced within that worker.
const start = () =>
  globalThis.startPsiWorker
    ? globalThis.startPsiWorker()
    : new Worker(new URL("./worker.mjs", import.meta.url), { type: "module" });

export function createDebugger(progress = () => {}, spawn = start) {
  let worker,
    source,
    serial = 0,
    pending;
  function dispose() {
    const active = pending;
    worker?.terminate();
    worker = source = undefined;
    active?.(Error("Debug session stopped."));
  }
  function run(tree, request, signal) {
    const { action, path, method, user, args, steps, breakpoints } = request;
    if (action === "stop") {
      dispose();
      return Promise.resolve({ state: "stopped", frames: [] });
    }
    if (tree !== source || action === "launch") dispose();
    if (pending) throw Error("Another debug command is running.");
    signal?.throwIfAborted();
    if (!worker) {
      if (action !== "launch")
        throw Error("Launch the debugger on this revision first.");
      source = tree;
      worker = spawn();
    }
    const seq = ++serial;
    return new Promise((resolve, reject) => {
      function done(err, value) {
        clearTimeout(timer);
        signal?.removeEventListener("abort", abort);
        pending = undefined;
        if (err) reject(err);
        else resolve(value);
      }
      function fail(err) {
        done(err);
        dispose();
      }
      function abort() {
        fail(signal.reason ?? Error("Stopped"));
      }
      const timer = setTimeout(
        () => fail(Error("Debug run exceeded its time limit.")),
        action === "launch" ? 480000 : 30000,
      );
      signal?.addEventListener("abort", abort, { once: true });
      pending = done;
      worker.onerror = (e) =>
        fail(Error(e.message || "Debugger worker failed."));
      worker.onmessageerror = () =>
        fail(Error("Unreadable debugger response."));
      worker.onmessage = ({ data }) => {
        if (data.seq !== seq) return;
        if (data.line) return progress(data.line);
        if (data.error) return fail(Error(data.error));
        if (data.debug) done(null, data.debug);
      };
      try {
        worker.postMessage({
          seq,
          debug: { action, path, method, user, args, steps, breakpoints },
          files: action === "launch" ? tree : undefined,
          buildThreads: buildThreads(),
        });
      } catch (e) {
        fail(e);
      }
    });
  }
  return { run, dispose };
}
