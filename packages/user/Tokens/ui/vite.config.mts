import path from "path";
import { defineConfig } from "vite";

import {
    createPsibaseConfig,
    createSharedViteConfig,
    getSharedUIPlugins,
    verifyViteCache,
    warmList,
} from "../../../vite.shared";

const appDirectory = path.resolve(__dirname);
verifyViteCache(appDirectory);

// https://vitejs.dev/config/
export default defineConfig((config) => ({
    resolve: {
        preserveSymlinks: true,
        alias: [
            { find: /^(?:\.\.\/)+shared\//, replacement: `${path.resolve(__dirname, "../../../shared-ui")}/` },
            { find: /^(?:\.\.\/)+common\//, replacement: `${path.resolve(__dirname, "../../CommonApi/common/packages/common-lib/src")}/` },
            { find: /^(?:\.\.\/)+vendor\/tanstack--react-query\.mjs$/, replacement: "@tanstack/react-query" },
            { find: /^(?:\.\.\/)+vendor\/dayjs--plugin--localizedFormat\.mjs$/, replacement: "dayjs/plugin/localizedFormat" },
            { find: /^(?:\.\.\/)+vendor\/([^/]+)\.mjs$/, replacement: "$1" },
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
        warmList({ plugins: ["tokens:plugin"] }),
        {
            // The approval page has its own few styles in its document: it
            // does not load the one stylesheet the build attaches to every
            // entry (the wallet's, which is large and would restyle it).
            name: "approval-page-without-the-wallets-stylesheet",
            transformIndexHtml: {
                order: "post",
                handler: (html: string, ctx: { path: string }) =>
                    ctx.path.endsWith("approve.html")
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
                // The approval page: a document of its own, a view of the
                // wallet's client plugin with none of the wallet's older
                // page in it (no React, no legacy supervisor).
                approve: path.resolve(appDirectory, "approve.html"),
            },
        },
    },
}));
