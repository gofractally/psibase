import path from "path";
import { defineConfig } from "vite";

import {
    createPsibaseConfig,
    createSharedViteConfig,
    verifyViteCache,
} from "../../../../vite.shared";
import { pqlPrepared } from "./pql-prepared.vite";

const appDirectory = path.resolve(__dirname);
verifyViteCache(appDirectory);

// The app's first page of auth-multi (new.html: src/main.ts, src/live.ts): a static page on its CLIENT PLUGIN,
// with no framework and no shared UI (as packages/user/Profiles/ui). The library is part of the page's own build
// (vite.shared.ts), and so are the robots' parts: a file of their own, named by its content, which the page fetches
// when it first draws a robot and a browser keeps.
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
        rollupOptions: {
            input: { main: path.resolve(appDirectory, "new.html") },
        },
    },
}));
