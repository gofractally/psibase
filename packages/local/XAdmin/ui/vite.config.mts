import path from "path";
import { defineConfig } from "vite";
import topLevelAwait from "vite-plugin-top-level-await";
import wasm from "vite-plugin-wasm";

import {
    createPsibaseConfig,
    createSharedViteConfig,
    getSharedUIPlugins,
    verifyViteCache,
} from "../../../vite.shared";

const appDirectory = path.resolve(__dirname);
verifyViteCache(appDirectory);

// https://vitejs.dev/config/
export default defineConfig((config) => ({
    plugins: [
        createSharedViteConfig({
            manualChunks: {
                vendor: ["react", "react-dom", "react-router-dom"],
            },
        }),
        createPsibaseConfig(config, {
            appDirectory,
            additionalAliases: [
                {
                    find: "wasm-transpiled",
                    replacement: path.resolve(
                        appDirectory,
                        "./wasm-transpiled/x_admin",
                    ),
                },
            ],
        }),
        ...getSharedUIPlugins(),
        wasm(),
        topLevelAwait(),
    ],
    // (The boot's transactions are built in a worker, src/lib/boot-worker.ts, which loads the page's wasm as the page does.)
    worker: {
        format: "es" as const,
        plugins: () => [wasm(), topLevelAwait()],
        // (Beside the page's own scripts, under the same names: its wasm is then the page's one file, not a second copy.)
        rollupOptions: {
            output: {
                entryFileNames: "assets/[name]-[hash].js",
                chunkFileNames: "assets/[name]-[hash].js",
                assetFileNames: "assets/[name]-[hash][extname]",
            },
        },
    },
    build: {
        minify: true,
        sourcemap: false,
    },
}));
