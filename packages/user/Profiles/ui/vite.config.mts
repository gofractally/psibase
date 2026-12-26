import path from "path";
import { defineConfig } from "vite";

import {
    createPsibaseConfig,
    createSharedViteConfig,
    verifyViteCache,
} from "../../../vite.shared";
import { pqlPrepared } from "./pql-prepared.vite";

const appDirectory = path.resolve(__dirname);
verifyViteCache(appDirectory);

// A static page on the profiles service's CLIENT PLUGIN: no framework and no
// shared UI, so none of the shared
// plugins (React, Tailwind) and no vendor chunk. The supervisor's library
// stays the node's own /common/common-lib.js, imported when the page asks.
//
// THE HOOKS ARE THE BUILD'S CHOICE: `#hooks` is src/hooks-live.ts here (the
// client plugin) and src/hooks-mock.ts in vite.mock.config.mts. Nothing in
// the page asks which. THE QUERIES ARE PREPARED HERE (pql-prepared.vite.ts):
// a `*.graphql` file is imported as the prepared query.
export default defineConfig((config) => ({
    plugins: [
        pqlPrepared(),
        createSharedViteConfig({ manualChunks: {} }),
        createPsibaseConfig(config, { appDirectory }),
    ],
    resolve: {
        preserveSymlinks: true,
        alias: [{ find: "#hooks", replacement: path.resolve(appDirectory, "src/hooks-live.ts") }],
    },
    build: {
        minify: true,
        sourcemap: false,
        modulePreload: false,
        rollupOptions: {
            input: {
                main: path.resolve(appDirectory, "index.html"),
                // The approval page: the one question by itself, for the
                // dock's panel (packages/user/Supervisor/DOCK-APPS.md, 6).
                approve: path.resolve(appDirectory, "approve.html"),
                // The welcome page: one step of a new account's welcome,
                // shown by the dock (packages/user/Home/README.md, decision 21).
                welcome: path.resolve(appDirectory, "welcome.html"),
            },
        },
    },
}));
