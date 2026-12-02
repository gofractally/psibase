import path from "path";
import { defineConfig } from "vite";

import {
    createPsibaseConfig,
    createSharedViteConfig,
    verifyViteCache,
} from "../../../vite.shared";

const appDirectory = path.resolve(__dirname);
verifyViteCache(appDirectory);

// A static page on the profiles service's CLIENT PLUGIN: no framework and no
// shared UI, so none of the shared
// plugins (React, Tailwind) and no vendor chunk. The supervisor's library
// stays the node's own /common/common-lib.js, imported when the page asks.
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
