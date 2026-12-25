import path from "path";
import { defineConfig } from "vite";

import {
    createPsibaseConfig,
    createSharedViteConfig,
    verifyViteCache,
} from "../../../vite.shared";

const appDirectory = path.resolve(__dirname);
verifyViteCache(appDirectory);

// Nifty, the nft app's page: a view of the nft app's client plugin
// (/client/client-plugin.wasm). Plain TypeScript: no framework and none of
// the shared UI, so none of the shared plugins and no vendor chunk. Its one
// query is prepared by the build step before this one
// (`psibase_page_queries` in web-apps.cmake: src/queries to src/generated).
export default defineConfig((config) => ({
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
