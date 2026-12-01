import path from "path";
import { defineConfig } from "vite";

import {
    createPsibaseConfig,
    createSharedViteConfig,
    verifyViteCache,
} from "../../../vite.shared";

const appDirectory = path.resolve(__dirname);
verifyViteCache(appDirectory);

// The vault's origin runs a small fixed set of its own files and nothing
// else (gofractally/psibase#2334, section 1): no framework, no shared UI,
// no plugin, nothing remote. Three pages: the one a person sees to manage
// a vault, the one where the account's passkey is used, and the frame
// Supervisor talks to.
export default defineConfig((config) => ({
    plugins: [
        createSharedViteConfig({ manualChunks: {} }),
        createPsibaseConfig(config, { appDirectory }),
    ],
    build: {
        minify: true,
        sourcemap: false,
        modulePreload: false,
        rollupOptions: {
            input: {
                main: path.resolve(appDirectory, "index.html"),
                frame: path.resolve(appDirectory, "frame.html"),
                // Where the account's passkey is used (section 8).
                passkey: path.resolve(appDirectory, "passkey.html"),
            },
        },
    },
}));
