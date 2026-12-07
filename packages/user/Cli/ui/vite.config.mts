import path from "path";
import { defineConfig } from "vite";

import {
    createPsibaseConfig,
    createSharedViteConfig,
    verifyViteCache,
} from "../../../vite.shared";

const appDirectory = path.resolve(__dirname);
verifyViteCache(appDirectory);

// The web terminal: one static page, the terminal (xterm.js) and its
// WebGL renderer as a chunk of its own, loaded after the first screen.
// No framework and no shared UI. The account module stays the node's own
// /common/account.js.
export default defineConfig((config) => ({
    plugins: [
        createSharedViteConfig({ manualChunks: {} }),
        createPsibaseConfig(config, { appDirectory }),
    ],
    build: {
        minify: true,
        sourcemap: false,
    },
}));
