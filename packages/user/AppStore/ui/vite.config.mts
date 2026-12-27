import path from "path";
import { defineConfig } from "vite";

import {
    createPsibaseConfig,
    createSharedViteConfig,
    getSharedUIPlugins,
    verifyViteCache,
} from "../../../vite.shared";

const appDirectory = path.resolve(__dirname);
verifyViteCache(appDirectory);

// The App Store's pages: a view of the appstore service's client plugin
// (/client/client-plugin.wasm), drawn with the shared UI.
export default defineConfig((config) => ({
    resolve: {
        preserveSymlinks: true,
        alias: [
            { find: "/approve.js", replacement: path.resolve(appDirectory, "approve.ts") },
            {
                find: "/common/common-lib.js",
                replacement: path.resolve(appDirectory, "../../CommonApi/common/packages/common-lib/src/client-plugin.ts"),
            },
        ],
    },
    plugins: [
        createSharedViteConfig({
            manualChunks: {
                vendor: ["react", "react-dom"],
            },
        }),
        createPsibaseConfig(config, { appDirectory }),
        ...getSharedUIPlugins(),
    ],
    build: {
        minify: true,
        sourcemap: false,
        rollupOptions: {
            input: { main: path.resolve(appDirectory, "index.html"), approve: path.resolve(appDirectory, "approve.html") },
        },
    },
}));
