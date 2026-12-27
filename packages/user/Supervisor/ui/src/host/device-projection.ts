// Optional, per-device application merge logic. Registered only in the
// app's *private* namespace. A sync message can never supply a handler.
import { boundedBytes, fixedBytes, optional, record, u64 } from "../../../../../../external/psio/js/src/types";
import { handlerPrefix as prefix, isLocalHandler, isSharedTable, sharedPrefix } from "./device-policy";
import type { Invocation } from "./device-reducer";
import { meta, dataTable, type SharedTableOptions } from "./shared-store";
import { BytesMap, createTableStore, equalBytes, webLocks } from "./tables";

const data = boundedBytes(65536);
export const Handler = record("DeviceHandler", { version: u64, wasm: data });
export const Projected = record("DeviceProjection", { version: u64, source: fixedBytes(24), value: optional(data) });

function previousProjection(bytes: Uint8Array | null) {
    if (!bytes) return undefined;
    try {
        const row = Projected.view(bytes);
        const version = row.get("version"), source = row.get("source"), value = row.get("value");
        // An absent trailing optional must have been pruned.
        if (value === null && !Projected.validate(bytes).ok) return undefined;
        return { version, source, value };
    } catch {
        return undefined;
    }
}

export type Run = (input: Invocation, signal: AbortSignal) => Promise<Uint8Array | null>;
export const runIsolated: Run = (input, signal) =>
    new Promise((resolve, reject) => {
        if (signal.aborted) return reject(Error("stopped"));
        const worker = new Worker(new URL("./device-reducer.worker.ts", import.meta.url), { type: "module" });
        const stop = () => {
            worker.terminate();
            clearTimeout(timeout);
            signal.removeEventListener("abort", fail);
        };
        const fail = () => {
            stop();
            reject(Error("device handler stopped"));
        };
        const timeout = setTimeout(fail, 1500);
        signal.addEventListener("abort", fail, { once: true });
        worker.onmessage = ({ data }) => {
            if (data.value !== null && !(data.value instanceof Uint8Array)) return fail();
            stop();
            resolve(data.value);
        };
        worker.onerror = fail;
        worker.onmessageerror = fail;
        worker.postMessage(input);
    });

// One worker at a time per elected, unlocked Home. A view is purely local.
// Authoritative shared rows are committed independently of all handler work.
export function deviceProjections(user: string, backend: SharedTableOptions["backend"], run: Run = runIsolated) {
    const raw = createTableStore(user, backend, webLocks, "host");
    const paused = new Set<string>();
    let controller: AbortController | undefined;
    type Job = { app: string; name: string; keys: BytesMap<true>; scan: boolean };
    const pending = new Map<string, Job>();
    const installed = new Set<string>();
    let draining = false;

    async function project(job: Job, signal: AbortSignal) {
        const { app, name, keys } = job;
        const table = sharedPrefix + name;
        const program = prefix + name;
        const view = "device-view/v1/" + name;
        const stamp = meta(table);
        const definition = await raw.get(app, program, Uint8Array.of(0));
        if (!definition || definition.length > 66000) return;
        const handler = Handler.view(definition);
        const version = handler.get("version"), wasm = handler.get("wasm");
        if (!version || !wasm.length) return;
        const apply = async (key: Uint8Array) => {
            if (signal.aborted) return;
            const [source, old] = await Promise.all([raw.get(app, stamp, key), raw.get(app, view, key)]);
            if (!source || signal.aborted) return;
            const prev = previousProjection(old);
            if (prev?.version === version && equalBytes(prev.source, source)) return;
            const row = await raw.get(app, dataTable(app, table), key);
            const value = await run(
                {
                    // Keep the worker's buffers separate from both compare-and-swap records.
                    code: new Uint8Array(wasm),
                    key,
                    current: prev?.version === version && prev.value !== null ? new Uint8Array(prev.value) : null,
                    incoming: row,
                },
                signal,
            );
            if (signal.aborted) return;
            // If another tab edited the row, the view or the registration
            // during execution, discard this result. A later pass catches up.
            await raw.apply(app, [
                { table: program, key: Uint8Array.of(0), check: true, expect: definition, value: definition },
                { table: stamp, key, check: true, expect: source, value: source },
                {
                    table: view,
                    key,
                    check: true,
                    expect: old,
                    value: Projected.encodeChecked({ version, source, value }),
                },
            ]);
        };
        if (job.scan) {
            let after: Uint8Array | null = null;
            while (!signal.aborted) {
                const page = await raw.range(app, stamp, { after, before: null, first: 64, last: null });
                for (const { cursor } of page.edges) await apply(cursor);
                if (!page.pageInfo.hasNextPage) break;
                after = page.pageInfo.endCursor;
            }
        } else for (const key of keys.keys()) await apply(key);
    }

    async function drain() {
        if (draining) return;
        draining = true;
        while (controller && pending.size) {
            const [id, job] = pending.entries().next().value!;
            pending.delete(id);
            const signal = controller.signal;
            try {
                await project(job, signal);
            } catch {
                if (!signal.aborted) {
                    paused.add(id);
                    pending.delete(id);
                }
            }
        }
        draining = false;
    }
    function queue(app: string, table: string, keys?: Uint8Array[]) {
        if (!controller || !isSharedTable(app, table)) return;
        const name = table.slice(sharedPrefix.length);
        const id = app + "/" + name;
        if (!installed.has(id) || paused.has(id)) return;
        const job = pending.get(id) ?? { app, name, keys: new BytesMap<true>(), scan: false };
        if (!keys || job.keys.size + keys.length > 1024) {
            job.scan = true;
            job.keys.clear();
        } else if (!job.scan) for (const k of keys) job.keys.set(k, true);
        pending.set(id, job);
        void drain();
    }
    function stop() {
        controller?.abort();
        controller = undefined;
        installed.clear();
        pending.clear();
        paused.clear();
    }
    function activate(app: string, table: string) {
        if (!controller || !isLocalHandler(app, table)) return;
        const name = table.slice(prefix.length);
        installed.add(app + "/" + name);
        paused.delete(app + "/" + name);
        queue(app, sharedPrefix + name);
    }
    return {
        async start() {
            if (controller || !backend.tableNames) return;
            const { signal } = (controller = new AbortController());
            try {
                for (const { app, table } of await backend.tableNames(prefix)) {
                    if (signal.aborted) return;
                    activate(app, table);
                }
            } catch {
                if (!signal.aborted) stop();
            }
        },
        changed(app: string, tables: string[], keys: ReadonlyMap<string, Uint8Array[]>) {
            for (const table of tables) {
                if (isLocalHandler(app, table)) activate(app, table);
                else queue(app, table, keys.get(table));
            }
        },
        stop,
    };
}
