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

// The Forum page: a view of the forum app's client plugin
// (/client/client-plugin.wasm), drawn with the shared UI.
export default defineConfig((config) => ({
    resolve: {
        preserveSymlinks: true,
        // The canonical project keeps tests beside ui. Only Vite's dev
        // server may substitute that preview for the installed session.
        alias: config.command === "serve" ? [
            { find: /^\.\.?\/forum-session$/, replacement: path.join(appDirectory, "tests/preview.ts") },
            { find: /^\.\.\/ui\/src\//, replacement: path.join(appDirectory, "src/") },
        ] : [],
    },
    plugins: [
        {
            name: "forum-entry",
            transformIndexHtml: {
                order: "pre",
                handler: (html) => html.replace('src="/ui/src/main.tsx"', 'src="/src/main.tsx"'),
            },
        },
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
    },
}));
