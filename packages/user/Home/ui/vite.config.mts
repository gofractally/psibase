import { createHash } from "crypto";
import fs from "fs";
import path from "path";
import { type Plugin, defineConfig } from "vite";

import {
    createPsibaseConfig,
    createSharedViteConfig,
    verifyViteCache,
} from "../../../vite.shared";
import { pqlPrepared } from "./pql-prepared.vite";

const appDirectory = path.resolve(__dirname);
verifyViteCache(appDirectory);

const WORKER_OFF = process.env.HOME_WORKER === "off";

/**
 * THE DOCK'S SERVICE WORKER (src/sw.ts) is built with the page and then given what it has to know: the list of the
 * shell's files, each with the hash of its content, and the hash of that list as the build's name. It is written to
 * `/sw.js` (a worker's scope is the folder its file is in, and its name must not change from build to build). A
 * build that changes any file of the shell changes this file's bytes, which is how a browser learns there is one.
 */
const homeWorker = (): Plugin => ({
    name: "home-worker",
    apply: "build",
    enforce: "post",
    // Give the worker its permanent name before Rollup indexes chunks.
    // The shared immutable list reads those keys, not a renamed fileName.
    outputOptions(options) {
        const entries = options.entryFileNames ?? "assets/[name]-[hash].js";
        options.entryFileNames = chunk => chunk.isEntry && chunk.name === "sw"
            ? "sw.js"
            : typeof entries === "function" ? entries(chunk) : entries;
    },
    generateBundle: {
        // Hash the final chunks after Vite has filled import and preload URLs.
        order: "post",
        handler(_options, bundle) {
            const worker = Object.values(bundle).find((item) => item.type === "chunk" && item.isEntry && item.name === "sw");
            if (!worker || worker.type !== "chunk") throw new Error("home-worker: the worker's chunk was not built");
            // THE WAY OUT (`HOME_WORKER=off yarn build`): `/sw.js` is the script that removes the dock's worker and all
            // it kept (sw-kill.js), and the page registers none (src/pwa.ts, `WORKER`).
            if (WORKER_OFF) {
                worker.code = fs.readFileSync(path.resolve(appDirectory, "sw-kill.js"), "utf8");
                return;
            }
            if (worker.imports.length || worker.dynamicImports.length) throw new Error("home-worker: the worker must be one file");
            const hash = (data: string | Uint8Array) => createHash("sha256").update(data).digest("hex").slice(0, 16);
            const files: { url: string; revision: string }[] = [];
            for (const item of Object.values(bundle)) {
                if (item === worker || item.fileName === "_immutable.txt") continue;
                files.push({ url: `/${item.fileName}`, revision: hash(item.type === "chunk" ? item.code : item.source) });
            }
            // (What `public/` holds is copied beside the bundle: the manifest and the icons.)
            const open = path.resolve(appDirectory, "public");
            const walk = (dir: string) => {
                for (const entry of fs.existsSync(dir) ? fs.readdirSync(dir, { withFileTypes: true }) : []) {
                    const at = path.join(dir, entry.name);
                    if (entry.isDirectory()) walk(at);
                    else if (!entry.name.startsWith(".")) files.push({ url: `/${path.relative(open, at).split(path.sep).join("/")}`, revision: hash(fs.readFileSync(at)) });
                }
            };
            walk(open);
            files.sort((a, b) => a.url.localeCompare(b.url));
            if (!files.some((file) => file.url === "/index.html")) throw new Error("home-worker: the shell's page is not among the files");
            const build = { version: hash(JSON.stringify(files)), files };
            const mark = JSON.stringify("__HOME_PRECACHE__");
            if (!worker.code.includes(mark)) throw new Error("home-worker: the worker has no place for the list");
            worker.code = worker.code.replace(mark, JSON.stringify(JSON.stringify(build)));
        },
    },
});

// The dock: one static page, no framework and no shared UI. The account
// module is the node's own /common/account.js.
//
// THE HOOKS ARE THE BUILD'S CHOICE: `#hooks` is src/hooks-live.ts here (the apps' client plugins, through the dock's
// one supervisor). Nothing in the page asks which (src/hooks.ts). THE LIVE QUERIES ARE PREPARED HERE
// (pql-prepared.vite.ts): a `*.graphql` file is imported as the prepared query.
export default defineConfig((config) => ({
    define: { __HOME_WORKER__: JSON.stringify(!WORKER_OFF) },
    resolve: {
        alias: [{ find: "#hooks", replacement: path.resolve(appDirectory, "src/hooks-live.ts") }],
    },
    plugins: [
        pqlPrepared(),
        createSharedViteConfig({ manualChunks: {} }),
        createPsibaseConfig(config, { appDirectory }),
        homeWorker(),
    ],
    build: {
        minify: true,
        sourcemap: false,
        // Three documents: the dock, its small frame that opens a window of another network (src/opener.ts), and
        // "Ways to use <network>" (src/ways.ts). And the dock's service worker (`homeWorker`, above).
        rollupOptions: { input: { index: path.resolve(appDirectory, "index.html"), opener: path.resolve(appDirectory, "opener.html"), ways: path.resolve(appDirectory, "ways.html"), sw: path.resolve(appDirectory, "src/sw.ts") } },
    },
}));
