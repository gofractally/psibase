import { auditInput, reviewFiles } from "./ai-audit.mjs";
export function reviewBatch(input) {
    return reviewFiles(input, 10000);
}
// The CLI runs in process. A browser keeps a single module worker for the
// duration of this scan. No project source is evaluated, imported or uploaded.
function reviewer(signal) {
    let worker;
    if (typeof Worker !== "undefined" && !import.meta.url?.startsWith("data:")) {
        try {
            worker = new Worker(new URL("./audit-worker.mjs", import.meta.url), { type: "module", name: "PsiDE project review" });
        }
        catch { /* Module workers unavailable in this browser. */ }
    }
    const close = () => { worker?.terminate(); worker = undefined; };
    const run = async (input) => {
        signal?.throwIfAborted();
        if (!worker)
            return reviewBatch(input);
        const active = worker;
        return new Promise((resolve, reject) => {
            const timer = setTimeout(() => {
                clear();
                reject(Error("The source review timed out. Run pside audit in a terminal to check this project."));
            }, 15000);
            const cancel = () => { clear(); reject(signal?.reason); };
            const clear = () => {
                clearTimeout(timer);
                signal?.removeEventListener("abort", cancel);
                active.onmessage = active.onerror = null;
            };
            signal?.addEventListener("abort", cancel, { once: true });
            active.onmessage = (event) => { clear(); resolve(event.data); };
            active.onerror = event => {
                event.preventDefault();
                clear();
                close();
                try {
                    resolve(reviewBatch(input));
                }
                catch (error) {
                    reject(error);
                }
            };
            try {
                active.postMessage({ project: input });
            }
            catch (error) {
                clear();
                reject(error);
            }
        });
    };
    return { run, close };
}
// An empty baseline asks what would be flagged if the entire project were
// proposed now. Keep the complete tree for role resolution, but never pass
// pside.json as a *changed* path (that would expand the scope of each batch).
export async function auditProject(tree, options = {}) {
    const { signal, progress } = options;
    signal?.throwIfAborted();
    const manifest = tree.get("pside.json");
    if (!manifest || manifest.length > 128 * 1024)
        throw Error("Choose a project with pside.json at its root (up to 128 KiB).");
    let config;
    try {
        config = JSON.parse(new TextDecoder("utf-8", { fatal: true }).decode(manifest));
    }
    catch {
        throw Error("Invalid pside.json. Check the project manifest.");
    }
    if (!config || typeof config !== "object" || Array.isArray(config))
        throw Error("Expected an object in pside.json.");
    const files = [...tree.keys()].filter(path => path !== "pside.json").sort();
    const result = {
        count: 0, checked: 0, skipped: 0, warnings: 0, blocking: 0, omitted: 0, findings: [],
        mode: options.migrate === true ? "migration" : "development",
    };
    const base = new Map();
    const { run, close } = reviewer(signal);
    try {
        for (let i = 0; i < files.length;) {
            signal?.throwIfAborted();
            const start = i;
            let size = 0;
            // Respect the worker's 4 MiB and 64-file caps without losing files
            // just because the project is larger than a single agent edit.
            while (i < files.length && i - start < 64) {
                const bytes = tree.get(files[i]).length;
                if (i > start && size + bytes > 4 * 1024 * 1024)
                    break;
                size += bytes;
                i++;
            }
            const input = auditInput(base, tree, files.slice(start, i), options.migrate);
            if (!input.files.length) {
                result.skipped += input.skipped;
                continue;
            }
            const batch = await run(input);
            result.count += batch.count;
            result.blocking += batch.blocking;
            result.checked += batch.checked;
            result.skipped += batch.skipped;
            result.findings.push(...batch.findings);
            if (result.findings.length > 10000) {
                result.findings.sort(order);
                result.findings.length = 10000;
            }
            progress?.(result.checked, result.skipped);
        }
        signal?.throwIfAborted();
        result.findings.sort(order);
        result.warnings = result.count - result.blocking;
        result.omitted = result.count - result.findings.length;
        return result;
    }
    finally {
        close();
    }
}
const rank = { critical: 0, error: 1, warning: 2 };
function order(a, b) {
    return rank[a.severity] - rank[b.severity] ||
        (a.path < b.path ? -1 : a.path > b.path ? 1 : a.line - b.line);
}
