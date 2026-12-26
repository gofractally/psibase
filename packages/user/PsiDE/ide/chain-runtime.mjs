import { bytes } from "./sdk/input.mjs";

// One browser invocation of the shared Rust test harness. The Wasm interpreter
// only exposes the Psibase host ABI to inner services. These are the limited
// Rust standard-library imports of the outer harness.
export async function createRuntime(get = bytes, observer) {
  const wasm = await get(observer?"debug-service.wasm":"test-chain.wasm");
  const { instance } = await WebAssembly.instantiate(wasm, {
    pside: {observe(site, reg, bits, ptr, len) {
      observer(site,reg,bits,new DataView(instance.exports.memory.buffer, ptr>>>0, len>>>0));
    }},
    wasi_snapshot_preview1: {
      // The Wasm Rust standard library probes for preopened directories.
      // This runner has no filesystem. Return WASI EBADF for every fd.
      fd_prestat_get: () => 8,
      fd_prestat_dir_name: () => 8,
      fd_write: () => 8,
      environ_sizes_get(a, b) {
        const v = new DataView(instance.exports.memory.buffer);
        v.setUint32(a, 0, true);
        v.setUint32(b, 0, true);
        return 0;
      },
      environ_get: () => 0,
      clock_time_get(_id, _precision, ptr) {
        new DataView(instance.exports.memory.buffer).setBigUint64(
          ptr,
          0n,
          true,
        );
        return 0;
      },
      // Rust's hash table seed; never exposed to the chain or used to sign.
      random_get(ptr, n) {
        crypto.getRandomValues(
          new Uint8Array(instance.exports.memory.buffer, ptr, n),
        );
        return 0;
      },
      proc_exit(code) {
        throw Error("Chain runner exited with " + code);
      },
    },
  });
  const x = instance.exports;
  const run = (entry, script) => {
    const data =
      script == null ? new Uint8Array() : new TextEncoder().encode(script);
    if (script != null && !data.length)
      throw Error("The chain script is empty.");
    if (data.length > 2097152) throw Error("The chain script exceeds 2 MiB.");
    const p = x.chain_input(data.length);
    if (!p) throw Error("Invalid chain script size.");
    new Uint8Array(x.memory.buffer, p, data.length).set(data);
    const answer = x[entry]();
    const reply = new Uint8Array(
      x.memory.buffer,
      Number(answer & 0xffffffffn),
      Number(answer >> 32n),
    );
    const report = JSON.parse(
      new TextDecoder("utf-8", { fatal: true }).decode(reply),
    );
    if (entry === "chain_test" && !report.results.length && report.error)
      throw Error(report.error);
    return report;
  };
  // Raw service code never travels through the scenario JSON parser. Every
  // slot has a separate size limit. Boot binds the staged bytes to their hashes.
  run.stageServices = (modules, account = "tickets") => {
    const tickets = account === "tickets";
    if (!Array.isArray(modules) || modules.length !== (tickets ? 3 : 2))
      throw Error(
        tickets
          ? "Expected the three Tickets service modules."
          : "Expected both the application and query service modules.",
      );
    for (const [slot, code] of modules.entries()) {
      if (!(code instanceof Uint8Array))
        throw Error("Missing project service Wasm.");
      const address = x.chain_stage_input(slot, code.length);
      if (!address) throw Error("Invalid service Wasm size (maximum 8 MiB).");
      new Uint8Array(x.memory.buffer, address, code.length).set(code);
    }
  };
  return run;
}
