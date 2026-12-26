// Only the trusted compiler runs in this disposable worker. Its inputs and
// outputs are bytes in an isolated MemFS, never executable project scripts.
import { execute, volume, mountInput } from "./cargo-driver.mjs";

function compile({module, entries, deferred, args, env, output}, send) {
  const attempt = {};
  try {
    const fs = volume();
    fs.entries = entries;
    for (const input of deferred) mountInput(fs, input, null, attempt);
    execute(module, fs, args, env, true);
    const data = fs.readFile(output)?.slice();
    if (!data?.length || attempt.missing) throw Error("Missing compiler output " + output);
    send({data},[data.buffer]);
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
