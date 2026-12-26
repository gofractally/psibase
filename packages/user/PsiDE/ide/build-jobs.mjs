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

// clpsi grants worker startup only to SDKs that implement this restricted host.
export const compilerWorkerProtocol = 1;

// The browser setting stays capped at four. A trusted CLI launcher computes
// its own CPU and memory budget and passes a canonical positive integer.
export function cliThreadLimit(value) {
  return /^[1-9][0-9]{0,2}$/.test(String(value)) && Number(value) <= 256
    ? Number(value) : 1;
}

let requested;
export function setBuildThreads(value) { requested = threadLimit(value); }
export function buildThreads() {
  const cli = globalThis.process?.versions?.node;
  return requested ?? (cli
    ? cliThreadLimit(globalThis.process.env.PSIDE_BUILD_THREADS)
    : threadLimit("auto"));
}

// Resolve local crate edges before issuing any commands. No closure may read
// another job's temporary directory. Return results in declared order.
export async function schedule(items, width, needs, start) {
  const pending = new Map(items.map((item, i) => [item, i]));
  if (pending.size !== items.length) throw Error("Duplicate compiler target");
  const edges = items.map(item => needs(item).filter(dep => pending.has(dep)));
  const done = new Set(), running = new Set(), results = new Array(items.length);
  width = cliThreadLimit(width);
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

// Each CLI invocation has one build. Report actual concurrently dispatched
// compiler calls, excluding cache hits, waiting dependencies and idle slots.
let active = 0, peak = 0, fallbacks = 0;
export function compilerJobs() {
  return {limit:buildThreads(), peak, fallbacks};
}
export async function compilerTask(run) {
  peak = Math.max(peak, ++active);
  try { return await run(); }
  finally { --active; }
}

async function restrictedWorker(url) {
  const { Worker } = await import("node:worker_threads");
  const { fileURLToPath } = await import("node:url");
  const sdk = fileURLToPath(new URL(".", url));
  if (sdk.includes("*")) throw Error("Unsupported SDK directory");
  // execArgv: [] drops Node's permission model. Workers only read the
  // installed SDK. Project inputs arrive by message, outputs return the
  // same way. Never inherit the parent's write grants or environment.
  const execArgv = globalThis.process.permission
    ? ["--permission", "--allow-fs-read=" + sdk] : [];
  return new Worker(url, {env:{}, execArgv});
}

export async function isolatedJob(job) {
  const node = !!globalThis.process?.versions?.node;
  let worker;
  try {
    const url = new URL("./rustc-job.mjs", import.meta.url);
    worker = node ? await restrictedWorker(url) : new Worker(url, {type:"module"});
    return await new Promise((resolve, reject) => {
      if (node) {
        worker.once("message",resolve);
        worker.once("messageerror", reject);
        worker.once("error",reject);
        worker.once("exit", () => reject(Error("Compiler worker exited")));
      } else {
        worker.onmessage = e => resolve(e.data);
        worker.onmessageerror = worker.onerror = () => reject(Error("Compiler worker unavailable"));
      }
      worker.postMessage(job);
    });
  } catch (error) {
    // Never hide a CLI configuration error behind a successful serial build.
    if (node && globalThis.process.permission)
      throw Error("Could not start restricted compiler worker: " + error.message, {cause:error});
    ++fallbacks;
    return null;
  } finally {
    await worker?.terminate();
  }
}

// SDK inputs live in a synchronous virtual filesystem. Preserve lazy
// mounts and trace actual reads in the worker, not during structured clone.
export async function isolatedRustc(module, job, args, env, output, attempt, tracing) {
  const entries = new Map(), deferred = [], observed = [];
  for (const [path, entry] of job.entries) {
    const desc = Object.getOwnPropertyDescriptor(entry,"data");
    if (desc?.get && entry.deferredSize !== undefined) {
      deferred.push({path, size:entry.deferredSize});
    } else if (desc?.get) {
      const data = tracing?.snapshot(path);
      if (!data) { ++fallbacks; return null; }
      observed.push(path);
      entries.set(path, {kind:"file", data, mtime_ns:entry.mtime_ns});
    } else entries.set(path,entry);
  }
  const response = await isolatedJob({kind:"rust",module,entries,deferred,observed,args,env,output});
  if (!response) return null;
  if (response.missing) attempt.missing ??= response.missing;
  if (response.error) throw Error(response.error);
  if (tracing) tracing.report(response.reads, response.stats);
  return response.data;
}
