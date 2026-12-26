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

// The relay app's page: the networks this one is connected to, and adding
// one. A view of the relay app's client plugin (/client-plugin.wasm).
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
            // The small window has its own few styles in its document.
            name: "offer-window-without-the-pages-stylesheet",
            transformIndexHtml: {
                order: "post",
                handler: (html: string, ctx: { path: string }) =>
                    ctx.path.endsWith("offer.html")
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
                // Another app's request (the host sends the person to `/approve.html?request=…`): the Add page.
                approve: path.resolve(appDirectory, "approve.html"),
                // "Which network is this?": a document of its own, opened by another network's relay page.
                offer: path.resolve(appDirectory, "offer.html"),
            },
        },
    },
}));
