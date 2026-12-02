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
        createSharedViteConfig({
            additionalManualChunks: {
                // The host-only frame's whole script in ONE file. As eleven
                // chunks it took three round trips, not one: the node speaks
                // HTTP/1.1, where a browser asks an origin for six files at a
                // time, and host.html already asks for the chain id and
                // common-lib beside them (gofractally/psibase#2315).
                //
                // TWO chunks, not one, for the bytes. A manual chunk is
                // fetched by every entry that imports a module in it. What
                // the Supervisor's OTHER pages also import at once (the guest
                // session, the origin rule, Vite's own two helpers: 3 KB) is
                // "page-shared"; everything only the host-only frame and the
                // two sign-in pages import at once is "client-host" (79 KB).
                // As one chunk, every page that imports the guest session
                // (the legacy supervisor's frame, the prompt page, the
                // signed-in page) fetched all of it: about 26 KB more over
                // the wire for each. As two, those pages fetch what they did
                // (within 0.5 KB), and the legacy frame imports "client-host"
                // only when a page first uses a client plugin, as before.
                "page-shared": [
                    "vite/modulepreload-polyfill",
                    "\0vite/preload-helper.js",
                    path.resolve(appDirectory, "src/guest-session.ts"),
                    path.resolve(appDirectory, "src/host/origin.ts"),
                ],
                "client-host": [
                    "src/host/frame.ts",
                    "src/host/token-reader.ts",
                    "src/host/session-reader.ts",
                ].map((file) => path.resolve(appDirectory, file)),
            },
        }),
        createPsibaseConfig(config, { appDirectory }),
        ...getSharedUIPlugins(),
        {
            // The host-only frame draws nothing: it does not load the one
            // stylesheet the build attaches to every entry.
            name: "host-frame-without-stylesheet",
            transformIndexHtml: {
                order: "post",
                handler: (html: string, ctx: { path: string; bundle?: Record<string, object> }) => {
                    if (!ctx.path.endsWith("host.html")) return html;
                    // The shared worker's script is asked for WITH the frame's
                    // script, not after the frame has run: the file is named
                    // by its content (kept without asking again), so the
                    // worker's own request for it is then answered from what
                    // this one brought.
                    const worker = Object.values(ctx.bundle ?? {})
                        .map((chunk) => /\/assets\/worker-[\w-]{8}\.js/.exec("code" in chunk && typeof chunk.code === "string" ? chunk.code : "")?.[0])
                        .find((name) => name);
                    return html
                        .replace(/\s*<link rel="stylesheet"[^>]*>/g, "")
                        .replace("</head>", worker ? `  <link rel="preload" as="script" href="${worker}" />\n    </head>` : "</head>");
                },
            },
        },
    ],
    worker: {
        // The worker's script under assets/, named by its content like every
        // other built file: Sites answers such a name to be kept without
        // asking again. At the site's root it was asked about at every load.
        rollupOptions: { output: { entryFileNames: "assets/[name]-[hash].js", chunkFileNames: "assets/[name]-[hash].js" } },
    },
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
