// Run with the built LIVE_WASM_PLUGIN (contract 2) and LIVE_WASM_SUPERVISOR.
// Set BEFORE_UI and BEFORE_WASM for a paired comparison against the previous host.
import { build } from "esbuild";
import { createRequire } from "node:module";
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { fileURLToPath } from "node:url";

const local = createRequire(import.meta.url);
const engines = local(process.env.PLAYWRIGHT_CORE || "playwright-core");
const ui = fileURLToPath(new URL("../", import.meta.url));
const samples = Number(process.env.SAMPLES || 15);
const files = new Map([["/plugin", readFileSync(process.env.LIVE_WASM_PLUGIN)]]);
const labels = process.env.BEFORE_UI ? ["before", "after"] : ["after"];
for (const label of labels) {
    const old = label === "before";
    const root = old ? resolve(process.env.BEFORE_UI) : ui;
    files.set("/" + label + ".wasm", readFileSync(old ? process.env.BEFORE_WASM : process.env.LIVE_WASM_SUPERVISOR));
    const result = await build({
        stdin: {
            resolveDir: root,
            contents: `
                export { ClientHost } from "./src/host/host";
                export { createTableStore, indexedDbBackend } from "./src/host/tables";
                export { memorySubscribed } from "./src/host/subscribed";`,
        },
        alias: { "@psibase/common-lib": resolve(root, "../../CommonApi/common/packages/common-lib/src") },
        plugins: [{
            name: "test-deps",
            setup(builder) {
                builder.onResolve({ filter: /^@noble\// }, ({ path }) => ({ path: local.resolve(path) }));
            },
        }],
        logLevel: "error", target: "es2022", format: "esm", platform: "browser", bundle: true, write: false,
    });
    files.set("/" + label + ".js", result.outputFiles[0].contents);
}

async function exercise({ labels, samples }) {
    const plugin = await WebAssembly.compile(await (await fetch("/plugin")).arrayBuffer());
    const clients = {};
    for (const label of labels) {
        const { ClientHost, memorySubscribed, createTableStore, indexedDbBackend } = await import("/" + label + ".js");
        const module = await WebAssembly.compile(await (await fetch("/" + label + ".wasm")).arrayBuffer());
        const tables = createTableStore("alice", indexedDbBackend(label, "alice"));
        const host = new ClientHost({
            user: "alice", token: () => undefined, chain: "c0ffee", session: 1, subscribed: memorySubscribed(), tables,
            now: Date.now, setTimeout: (fn, ms) => setTimeout(fn, ms), clearTimeout: (id) => clearTimeout(id),
            broker: async () => module, loadPlugin: async (app) => app === "board" ? plugin : undefined,
            log: (message) => console.debug(message),
        });
        let pending, id = 0;
        const channel = {
            app: "board", send(message) {
                if (message.kind === "state" && message.state.status === "stale") pending.reject(Error(message.state.reason));
                if (message.kind === "state" && message.state.status === "live" && !id) pending.resolve();
                if (message.kind === "reply") {
                    if (message.id !== id || !message.ok || message.json !== "true") {
                        pending.reject(Error(label + " probe failed: " + JSON.stringify(message)));
                    } else pending.resolve();
                }
            },
        };
        const request = (send) => new Promise((resolve, reject) => { pending = { resolve, reject }; send(); });
        await request(() => host.attach(channel));

        const probe = (size, run) => request(() => host.call(channel, ++id, "table_probe", JSON.stringify({ size, run })));
        const pages = () => request(() => host.call(channel, ++id, "table_pages", "{}"));
        const measure = async (size) => {
            // Count body bytes once, outside the timed loop. This fixture's old JSON is ASCII.
            const requests = [], replies = [];
            const call = host.hostCall, answer = host.answer;
            host.hostCall = (message) => {
                if (message.method.startsWith("table_")) {
                    if (label === "after" && (!(message.table instanceof Uint8Array) || message.json !== "")) throw Error("text request");
                    requests.push(message.table?.byteLength ?? message.json.length);
                }
                return call.call(host, message);
            };
            host.answer = (id, method, body) => {
                if (label === "after" && !(body instanceof Uint8Array)) throw Error("text result");
                replies.push(body.byteLength ?? body.length);
                return answer.call(host, id, method, body);
            };
            try { await probe(size, 999); } finally { host.hostCall = call; host.answer = answer; }
            if (requests.length !== 2 || replies.length !== 2) throw Error("expected one write and one read");
            return { requests, replies };
        };
        clients[label] = { host, probe, measure, pages };
    }
    await clients.after.pages();
    const results = [];
    for (const size of [4096, 1048576]) {
        const n = size === 4096 ? 8 : 1;
        const byHost = {};
        for (const label of labels) byHost[label] = { bytes: await clients[label].measure(size), ms: [] };
        let run = 0;
        for (let j = -3; j < samples; ++j) {
            for (const label of j % 2 ? labels : [...labels].reverse()) {
                const start = performance.now();
                for (let k = 0; k < n; ++k) await clients[label].probe(size, ++run);
                const time = (performance.now() - start) / n;
                if (j >= 0) byHost[label].ms.push(time);
            }
        }
        for (const value of Object.values(byHost)) value.medianMs = [...value.ms].sort((a,b) => a-b)[Math.floor(samples / 2)];
        results.push({ size, operationsPerSample: n, byHost });
    }
    for (const label of labels) clients[label].host.end();
    return results;
}
const report = {};
for (const engine of ["chromium", "webkit"]) {
    const browser = await engines[engine].launch({ headless: true, ...(engine === "chromium" ? { chromiumSandbox: true } : {}) });
    try {
        const page = await browser.newPage();
        page.on("console", (msg) => console.error(msg.text().slice(0,160)));
        page.on("pageerror", (error) => console.error(error));
        await page.route("**/*", (route) => {
            const { pathname } = new URL(route.request().url());
            if (pathname === "/") return route.fulfill({ contentType: "text/html", body: "<title>Binary tables</title>" });
            if (!files.has(pathname)) return route.abort();
            return route.fulfill({ contentType: pathname.endsWith(".js") ? "text/javascript" : "application/wasm", body: Buffer.from(files.get(pathname)) });
        });
        await page.goto("http://127.0.0.1/");
        const results = await page.evaluate(exercise, { labels, samples });
        report[engine] = { version: browser.version(), results };
        console.error(engine, results.map(({ size, byHost }) => [size, ...labels.map((label) => byHost[label].medianMs)]));
    } finally { await browser.close(); }
}
console.log(JSON.stringify(report, null, 2));
