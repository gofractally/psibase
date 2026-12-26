import path from "path";
import { defineConfig } from "vite";

import {
    createPsibaseConfig,
    createSharedViteConfig,
    getSharedUIPlugins,
    verifyViteCache,
    warmList,
} from "../../../packages/vite.shared";

const appDirectory = path.resolve(__dirname);
verifyViteCache(appDirectory);

// The Ethereum app's page: a view of the app's client plugin
// (/client/client-plugin.wasm). Two files of its own: the entry, which only
// decides whether the page may run here (src/main.tsx), and the page, which
// the entry loads (src/start.tsx).
export default defineConfig((config) => ({
    // The same source uses offline vendor files in PsiDE. Here use the
    // workspace packages so shared components see the same React contexts.
    resolve: {
        preserveSymlinks: true,
        alias: [
            { find: /^(?:\.\.\/)+vendor\/(scure|noble)--([\w-]+?)--([\w-]+)\.mjs$/, replacement: "@$1/$2/$3" },
            { find: /^(?:\.\.\/)+vendor\/([\w-]+)\.mjs$/, replacement: "$1" },
        ],
    },
    plugins: [
        createSharedViteConfig({
            manualChunks: {
                vendor: ["react", "react-dom", "react-router-dom"],
            },
        }),
        createPsibaseConfig(config, { appDirectory }),
        ...getSharedUIPlugins(),
        // What a signed-in visitor's browser may fetch ahead (/warm.json).
        warmList(),
    ],
    build: {
        minify: true,
        sourcemap: false,
    },
}));
