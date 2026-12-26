import path from "path";
import { defineConfig } from "vite";

import {
    createPsibaseConfig,
    createSharedViteConfig,
    verifyViteCache,
} from "../../../vite.shared";

const appDirectory = path.resolve(__dirname);
verifyViteCache(appDirectory);

// The psi page: a view of the psi app's client plugin
// (/client/client-plugin.wasm). Plain TypeScript: no framework and none of
// the shared UI, so none of the shared plugins and no vendor chunk. Its
// queries are prepared by the build step before this one
// (`psibase_page_queries` in web-apps.cmake: src/queries to src/generated).
export default defineConfig((config) => ({
    resolve: { preserveSymlinks: true },
    plugins: [
        createSharedViteConfig({ manualChunks: {} }),
        createPsibaseConfig(config, { appDirectory }),
    ],
    build: {
        minify: true,
        sourcemap: false,
        modulePreload: false,
    },
}));
