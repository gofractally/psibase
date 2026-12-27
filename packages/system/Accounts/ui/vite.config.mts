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

// The page of the accounts service: a static page on its CLIENT PLUGIN, with
// no framework and no shared UI (as packages/user/Profiles/ui). The
// supervisor's library stays the node's own /common/common-lib.js.
//
// THE HOOKS ARE THE BUILD'S CHOICE: `#hooks` is src/hooks-live.ts here (the
// client plugin) and src/hooks-dummy.ts in vite.mock.config.mts. Nothing in
// the page asks which. THE QUERIES ARE PREPARED HERE (pql-prepared.vite.ts):
// a `*.graphql` file is imported as the prepared query.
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
        // TWO PAGES: the Accounts page, and the approval page (approve.html),
        // which the site gives under its own name (a name with an extension
        // is never answered with the single page).
        rollupOptions: {
            input: {
                main: path.resolve(appDirectory, "index.html"),
                approve: path.resolve(appDirectory, "approve.html"),
            },
        },
    },
}));
