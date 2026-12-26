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

// The bridge's page: a view of the bridge service's client plugin
// (/client/client-plugin.wasm), drawn with the shared UI as the wallet is.
export default defineConfig((config) => ({
    resolve: { preserveSymlinks: true },
    plugins: [
        createSharedViteConfig({
            manualChunks: {
                vendor: ["react", "react-dom"],
            },
        }),
        createPsibaseConfig(config, { appDirectory }),
        ...getSharedUIPlugins(),
        {
            // The check window has its own few styles in its document: it
            // does not load the stylesheet the build attaches to every
            // entry (the page's, which is large and would restyle it).
            name: "check-window-without-the-pages-stylesheet",
            transformIndexHtml: {
                order: "post",
                handler: (html: string, ctx: { path: string }) =>
                    ctx.path.endsWith("check.html")
                        ? html.replace(/\s*<link rel="stylesheet"[^>]*>/g, "")
                        : html,
            },
        },
    ],
    build: {
        minify: true,
        sourcemap: false,
        rollupOptions: {
            input: {
                main: path.resolve(appDirectory, "index.html"),
                // The check window: a document of its own, opened by
                // another chain's bridge page (LANDING-FLOW.md).
                check: path.resolve(appDirectory, "check.html"),
            },
        },
    },
}));
