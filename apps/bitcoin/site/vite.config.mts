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

// https://vitejs.dev/config/
export default defineConfig((config) => ({
    // The same source uses offline vendor files in PsiDE. Here use the
    // workspace packages so shared components see the same React contexts.
    resolve: {
        preserveSymlinks: true,
        alias: [
            { find: "./bdk-url", replacement: "@bitcoindevkit/bdk-wallet-web/bitcoindevkit_bg.wasm?url" },
            { find: /^(?:\.\.\/)+shared\//, replacement: path.resolve(__dirname, "../../../packages/shared-ui") + "/" },
            { find: /^(?:\.\.\/)+vendor\/bitcoindevkit--bdk-wallet-web--bitcoindevkit_bg\.mjs$/, replacement: "@bitcoindevkit/bdk-wallet-web/bitcoindevkit_bg.js" },
            { find: /^(?:\.\.\/)+vendor\/(scure|noble)--([\w-]+?)--([\w-]+)\.mjs$/, replacement: "@$1/$2/$3" },
            { find: /^(?:\.\.\/)+vendor\/(scure|tanstack)--([\w-]+)\.mjs$/, replacement: "@$1/$2" },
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
        warmList({ plugins: ["host:vault"] }),
    ],
    build: {
        minify: true,
        sourcemap: false,
    },
}));
