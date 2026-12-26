// Only the SDK's compiler tools run in this disposable worker. Data from
// the project is never evaluated as host JavaScript.
import { execute, volume, mountInput } from "./cargo-driver.mjs";

async function compile(job, send) {
  const attempt = {};
  try {
    let data, report;
    const messages = [];
    if (job.kind === "cpp") {
      const { runCppService } = await import("./cpp-service.mjs");
      data = await runCppService(job, line => messages.push(line));
    } else if (job.kind === "optimize") {
      const { optimizeService } = await import("./cargo-opt.mjs");
      data = await optimizeService(job.input);
    } else {
      const {module, entries, deferred, observed, args, env, output} = job;
      const fs = volume();
      fs.entries = entries;
      for (const input of deferred) mountInput(fs, input, null, attempt);
      if (observed?.length) {
        const { observeWorkerFiles } = await import("./compiler-cache.mjs");
        report = observeWorkerFiles(fs, observed);
      }
      execute(module, fs, args, env, true);
      data = fs.readFile(output)?.slice();
      if (!data?.length || attempt.missing) throw Error("Missing compiler output " + output);
    }
    send({data, messages, ...report?.()}, [data.buffer]);
  } catch (err) {
    send({error:String(err.message || err),missing:attempt.missing});
  }
}
if (globalThis.process?.versions?.node) {
  const { parentPort } = await import("node:worker_threads");
  parentPort.once("message", data => compile(data, (...args) => parentPort.postMessage(...args)));
} else {
  globalThis.onmessage = e => compile(e.data, (...args) => globalThis.postMessage(...args));
}
