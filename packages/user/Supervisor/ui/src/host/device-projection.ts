// Optional, per-device application merge logic. Registered only in the
// app's *private* namespace. A sync message can never supply a handler.
import { fromHex, toHex } from "../../../../../../external/psio/js/src/hex";
import { boundedBytes, fixedBytes, optional, record, u64 } from "../../../../../../external/psio/js/src/types";
import { handlerPrefix as prefix, isLocalHandler, isSharedTable, sharedPrefix } from "./device-policy";
import type { Invocation } from "./device-reducer";
import { meta, dataTable, type SharedTableOptions } from "./shared-store";
import { createTableStore, webLocks } from "./tables";

const data = boundedBytes(65536);
export const Handler = record("DeviceHandler", { version: u64, wasm: data });
export const Projected = record("DeviceProjection", { version: u64, source: fixedBytes(24), value: optional(data) });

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
    type Job = { app: string; name: string; keys: Set<string>; scan: boolean };
    const pending = new Map<string, Job>();
    const installed = new Set<string>();
    let draining = false;

    async function project(job: Job, signal: AbortSignal) {
        const { app, name, keys } = job;
        const table = sharedPrefix + name;
        const program = prefix + name;
        const view = "device-view/v1/" + name;
        const stamp = meta(table);
        const definition = await raw.get(app, program, "00");
        if (!definition || definition.length > 132000) return;
        const bytes = fromHex(definition);
        if (!Handler.validate(bytes).ok) throw Error("invalid handler");
        const { version, wasm } = Handler.decode(bytes);
        if (!version || !wasm.length) return;
        const apply = async (key: string) => {
            if (signal.aborted) return;
            const [source, old] = await Promise.all([raw.get(app, stamp, key), raw.get(app, view, key)]);
            if (!source || signal.aborted) return;
            const prev = old && Projected.validate(fromHex(old)).ok ? Projected.decode(fromHex(old)) : undefined;
            if (prev?.version === version && toHex(prev.source).toUpperCase() === source.toUpperCase()) return;
            const row = await raw.get(app, dataTable(app, table), key);
            const value = await run(
                {
                    code: wasm.slice(),
                    key: fromHex(key),
                    current: prev?.version === version ? prev.value : null,
                    incoming: row === null ? null : fromHex(row),
                },
                signal,
            );
            if (signal.aborted) return;
            // If another tab edited the row, the view or the registration
            // during execution, discard this result. A later pass catches up.
            await raw.apply(app, [
                { table: program, key: "00", check: true, expect: definition, value: definition },
                { table: stamp, key, check: true, expect: source, value: source },
                {
                    table: view,
                    key,
                    check: true,
                    expect: old,
                    value: toHex(Projected.encodeChecked({ version, source: fromHex(source), value })).toUpperCase(),
                },
            ]);
        };
        if (job.scan) {
            let after: string | null = null;
            while (!signal.aborted) {
                const page = await raw.range(app, stamp, { after, before: null, first: 64, last: null });
                for (const { cursor } of page.edges) await apply(cursor);
                if (!page.pageInfo.hasNextPage) break;
                after = page.pageInfo.endCursor;
            }
        } else for (const key of keys) await apply(key);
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
    function queue(app: string, table: string, keys?: string[]) {
        if (!controller || !isSharedTable(app, table)) return;
        const name = table.slice(sharedPrefix.length);
        const id = app + "/" + name;
        if (!installed.has(id) || paused.has(id)) return;
        const job = pending.get(id) ?? { app, name, keys: new Set<string>(), scan: false };
        if (!keys || job.keys.size + keys.length > 1024) {
            job.scan = true;
            job.keys.clear();
        } else if (!job.scan) for (const k of keys) job.keys.add(k);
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
        changed(app: string, tables: string[], keys: ReadonlyMap<string, string[]>) {
            for (const table of tables) {
                if (isLocalHandler(app, table)) activate(app, table);
                else queue(app, table, keys.get(table));
            }
        },
        stop,
    };
}
