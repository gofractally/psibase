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

// The Contacts page: a view of the contacts app's client plugin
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
        // The welcome page carries its own small sheet in itself and uses
        // none of the shared UI: the app's one stylesheet (which the build
        // links from every page) is not asked for there, and does not
        // restyle it.
        {
            name: "welcome-has-its-own-sheet",
            transformIndexHtml: {
                order: "post" as const,
                handler: (html: string, ctx: { path: string }) =>
                    ctx.path.endsWith("/welcome.html")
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
                // The welcome page: one step of a new account's welcome,
                // shown by the dock (packages/user/Home/README.md, decision 21).
                welcome: path.resolve(appDirectory, "welcome.html"),
            },
        },
    },
}));
