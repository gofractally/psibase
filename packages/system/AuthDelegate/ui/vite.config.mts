import path from "path";
import { defineConfig } from "vite";
import { pqlPrepared } from "./pql-prepared.vite";

import {
    createPsibaseConfig,
    createSharedViteConfig,
    verifyViteCache,
} from "../../../vite.shared";

const appDirectory = path.resolve(__dirname);
verifyViteCache(appDirectory);

// The "New account" page of auth-delg: a static page on its CLIENT PLUGIN, with
// no framework and no shared UI (as packages/user/Profiles/ui). The
// supervisor's library stays the node's own /common/common-lib.js.
//
// THE HOOKS ARE THE BUILD'S CHOICE: `#hooks` is src/hooks-live.ts here (the
// client plugin) and src/hooks-dummy.ts in vite.mock.config.mts. Nothing in
// the page asks which.
export default defineConfig((config) => ({
    plugins: [
        pqlPrepared(),
        createSharedViteConfig({ manualChunks: {} }),
        createPsibaseConfig(config, { appDirectory }),
    ],
    resolve: {
        alias: [{ find: "#hooks", replacement: path.resolve(appDirectory, "src/hooks-live.ts") }],
    },
    build: {
        minify: true,
        sourcemap: false,
        modulePreload: false,
        rollupOptions: {
            input: {
                // The page of the account in use (what Home opens for "Sign-in & security").
                main: path.resolve(appDirectory, "index.html"),
                // "New account".
                new: path.resolve(appDirectory, "new.html"),
            },
        },
    },
}));
