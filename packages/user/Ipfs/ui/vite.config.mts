import path from "path";
import { defineConfig } from "vite";

import { uiLoop } from "../../../ui-loop/vite";
import {
    createPsibaseConfig,
    createSharedViteConfig,
    getSharedUIPlugins,
    verifyViteCache,
} from "../../../vite.shared";

const appDirectory = path.resolve(__dirname);
verifyViteCache(appDirectory);

// The Files page: a view of the ipfs service's client plugin
// (/client/client-plugin.wasm), drawn with the shared UI as the wallet is.
export default defineConfig((config) => ({
    plugins: [
        createSharedViteConfig({
            manualChunks: {
                vendor: ["react", "react-dom"],
            },
        }),
        createPsibaseConfig(config, { appDirectory }),
        ...getSharedUIPlugins(),
        // The approval page carries its own small sheet in itself and uses
        // none of the shared UI: the app's one stylesheet (which the build
        // links from every page) is not asked for there, and does not
        // restyle it.
        {
            name: "approve-has-its-own-sheet",
            transformIndexHtml: {
                order: "post" as const,
                handler: (html: string, ctx: { path: string }) =>
                    ctx.path.endsWith("/approve.html")
                        ? html.replace(/\s*<link rel="stylesheet"[^>]*>/g, "")
                        : html,
            },
        },
        // The data layer of the screens under review (src/data), and the dummy server, which draws src/review.tsx in
        // place of the page (packages/user/UI-LOOP.md).
        uiLoop(config, { appDirectory, review: "/src/review.tsx" }),
    ],
    build: {
        minify: true,
        sourcemap: false,
        rollupOptions: {
            input: {
                main: path.resolve(appDirectory, "index.html"),
                // The approval page: the one question by itself (may this
                // app keep files for you?), for the dock's panel
                // (packages/user/Supervisor/DOCK-APPS.md, 6). A static
                // page: none of React or the shared UI is in it.
                approve: path.resolve(appDirectory, "approve.html"),
            },
        },
    },
}));
