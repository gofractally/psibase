// Device hints are optional and deliberately coarse. Budget full Wasm
// instances, rather than treating the logical CPU count as free memory.
export function threadLimit(value, device = globalThis.navigator) {
  if (/^[1-4]$/.test(String(value))) return Number(value);
  const cores = Number(device?.hardwareConcurrency) || 1;
  const memory = Number(device?.deviceMemory) || 0;
  if (cores < 4 || (memory && memory < 4) || device?.userAgentData?.mobile ||
      /Android|iPhone|iPad|Mobile/i.test(device?.userAgent ?? "")) return 1;
  if (memory >= 8 && cores >= 8) return 3;
  return memory >= 4 || cores >= 8 ? 2 : 1;
}

let requested;
export function setBuildThreads(value) { requested = threadLimit(value); }
export function buildThreads() {
  const cli = globalThis.process?.versions?.node;
  return requested ?? threadLimit(cli ? globalThis.process.env.PSIDE_BUILD_THREADS ?? "1" : "auto");
}

// Resolve local crate edges before issuing any commands. No closure may read
// another job's temporary directory. Return results in declared order.
export async function schedule(items, width, needs, start) {
  const pending = new Map(items.map((item, i) => [item, i]));
  if (pending.size !== items.length) throw Error("Duplicate compiler target");
  const edges = items.map(item => needs(item).filter(dep => pending.has(dep)));
  const done = new Set(), running = new Set(), results = new Array(items.length);
  width = threadLimit(width);
  while (pending.size || running.size) {
    for (const [item, index] of pending) {
      if (running.size >= width) break;
      if (!edges[index].every(dep => done.has(dep))) continue;
      pending.delete(item);
      const task = Promise.resolve().then(() => start(item)).then(
        value => ({ task, item, index, value }),
        error => ({ task, item, index, error, failed:true }),
      );
      running.add(task);
    }
    if (!running.size) throw Error("Dependency cycle in compiler targets");
    const next = await Promise.race(running);
    running.delete(next.task);
    if (next.failed) {
      await Promise.all(running);
      throw next.error;
    }
    results[next.index] = next.value;
    done.add(next.item);
  }
  return results;
}

// SDK inputs live in a synchronous virtual filesystem. Send only plain
// entries. Recreate lazy files inside the worker without reading their data.
export async function isolatedRustc(module, job, args, env, output, attempt) {
  const entries = new Map(), deferred = [];
  for (const [path, entry] of job.entries) {
    const desc = Object.getOwnPropertyDescriptor(entry,"data");
    if (desc?.get) {
      if (entry.deferredSize === undefined) return null;
      deferred.push({path, size:entry.deferredSize});
    } else entries.set(path,entry);
  }
  const node = !!globalThis.process?.versions?.node;
  let worker, response;
  try {
    const url = new URL("./rustc-job.mjs", import.meta.url);
    if (node) {
      const { Worker } = await import("node:worker_threads");
      worker = new Worker(url, {execArgv:[]});
    } else {
      worker = new Worker(url, {type:"module"});
    }
    response = await new Promise((resolve, reject) => {
      const url = new URL("./rustc-job.mjs", import.meta.url);
    if (node) {
        worker.once("message",resolve);
        worker.once("error",reject);
        worker.once("exit", () => reject(Error("Compiler worker exited")));
      } else {
        worker.onmessage = e => resolve(e.data);
        worker.onmessageerror = worker.onerror = () => reject(Error("Compiler worker unavailable"));
      }
      worker.postMessage({module,entries,deferred,args,env,output});
    });
  } catch {
    // Some engines lack nested workers or cannot clone a Wasm module.
    return null;
  } finally {
    worker?.terminate();
  }
  if (response.missing) attempt.missing ??= response.missing;
  if (response.error) throw Error(response.error);
  return response.data;
}
