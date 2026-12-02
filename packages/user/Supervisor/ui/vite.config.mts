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

// https://vitejs.dev/config/
export default defineConfig((config) => ({
    plugins: [
        createSharedViteConfig(),
        createPsibaseConfig(config, { appDirectory }),
        ...getSharedUIPlugins(),
        {
            // The host-only frame draws nothing: it does not load the one
            // stylesheet the build attaches to every entry.
            name: "host-frame-without-stylesheet",
            transformIndexHtml: {
                order: "post",
                handler: (html: string, ctx: { path: string }) =>
                    ctx.path.endsWith("host.html")
                        ? html.replace(/\s*<link rel="stylesheet"[^>]*>/g, "")
                        : html,
            },
        },
    ],
    build: {
        target: "esnext",
        minify: true,
        sourcemap: false,
        rollupOptions: {
            external: ["hash.js", "elliptic"],
            input: {
                main: path.resolve(appDirectory, "index.html"),
                // The frame of a page that only uses clientPlugin(): the host of client plugins without the legacy supervisor's startup.
                "host-frame": path.resolve(appDirectory, "host.html"),
                prompt: path.resolve(appDirectory, "prompt.html"),
                "sign-in": path.resolve(appDirectory, "sign-in.html"),
                // Framed by the network's front page to ask whether this browser is signed in.
                "signed-in": path.resolve(appDirectory, "signed-in.html"),
                // Signs a terminal in: the link a terminal client shows names this file.
                "cli-login": path.resolve(appDirectory, "cli-login.html"),
                // A standalone page for trying password managers; not part of sign-in.
                "password-field-test": path.resolve(appDirectory, "password-field-test.html"),
            },
            output: {
                entryFileNames: "assets/[name].js",
                chunkFileNames: "assets/[name].js",
                assetFileNames: (assetInfo) => {
                    if (assetInfo.name === "prompt.html") {
                        return "prompt.html";
                    }
                    return "assets/[name].[ext]";
                },
            },
        },
    },
}));
