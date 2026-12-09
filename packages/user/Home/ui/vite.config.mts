import path from "path";
import { defineConfig } from "vite";

import {
    createPsibaseConfig,
    createSharedViteConfig,
    verifyViteCache,
} from "../../../vite.shared";

const appDirectory = path.resolve(__dirname);
verifyViteCache(appDirectory);

// The dock: one static page, no framework and no shared UI. The account
// module is the node's own /common/account.js.
export default defineConfig((config) => ({
    plugins: [
        createSharedViteConfig({ manualChunks: {} }),
        createPsibaseConfig(config, { appDirectory }),
    ],
    build: {
        minify: true,
        sourcemap: false,
        // Two documents: the dock, and its small frame that opens a window of another network (src/opener.ts).
        rollupOptions: { input: { index: path.resolve(appDirectory, "index.html"), opener: path.resolve(appDirectory, "opener.html") } },
    },
}));
