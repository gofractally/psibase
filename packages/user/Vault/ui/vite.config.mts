import path from "path";
import { defineConfig } from "vite";

import {
    createPsibaseConfig,
    createSharedViteConfig,
    verifyViteCache,
    warmList,
} from "../../../vite.shared";

const appDirectory = path.resolve(__dirname);
verifyViteCache(appDirectory);

// The vault's origin runs a small fixed set of its own files and nothing
// else (gofractally/psibase#2334, section 1): no framework, no shared UI,
// no plugin, nothing remote. Three pages: the one a person sees to manage
// a vault, the one where the account's passkey is used, and the frame
// Supervisor talks to.
export default defineConfig((config) => ({
    plugins: [
        createSharedViteConfig({ manualChunks: {} }),
        createPsibaseConfig(config, { appDirectory }),
        // What a signed-in visitor's browser may fetch ahead (/warm.json):
        // a list of this build's files, read by Supervisor.
        warmList(),
        {
            // The frame loads what the sign-in page asks of it by address
            // (frame.ts PASSKEY_OPS), so that the frame itself is one small
            // script with nothing to wait for. The address is the built
            // file's, written in here.
            name: "vault-frame-knows-passkey-ops",
            generateBundle(_options, bundle) {
                const files = Object.values(bundle);
                const ops = files.find((f) => f.type === "chunk" && f.name === "passkey-ops");
                const frame = files.find((f) => f.type === "chunk" && f.name === "frame");
                if (!ops || !frame || frame.type !== "chunk" || !frame.code.includes("/passkey-ops.js"))
                    throw new Error("the frame's address for passkey-ops was not found in the build");
                frame.code = frame.code.replace("/passkey-ops.js", `/${ops.fileName}`);
            },
        },
        {
            // The frames draw nothing: each is one script, and no style sheet
            // is asked for with it.
            name: "vault-frame-is-one-script",
            enforce: "post",
            transformIndexHtml: (html, ctx) =>
                ctx.filename.endsWith("frame.html") || ctx.filename.endsWith("enter.html") ? html.replace(/\s*<link rel="stylesheet"[^>]*>/g, "") : html,
        },
    ],
    build: {
        minify: true,
        sourcemap: false,
        // The files a page's script needs are named in the page, so that
        // they are asked for together and not one after another. (No
        // polyfill: it would be an inline script, which the vault's
        // content policy does not allow.)
        modulePreload: { polyfill: false },
        rollupOptions: {
            input: {
                "passkey-ops": path.resolve(appDirectory, "src/passkey/ops-entry.ts"),
                main: path.resolve(appDirectory, "index.html"),
                frame: path.resolve(appDirectory, "frame.html"),
                // Where the account's passkey is used (section 8).
                passkey: path.resolve(appDirectory, "passkey.html"),
                // Signs a terminal in: the link a terminal client shows leads here.
                "cli-login": path.resolve(appDirectory, "cli-login.html"),
                // The frame of the node's entering page (enter/frame.ts). The node sends visitors
                // to the entering page only while this file is served: it is the switch.
                enter: path.resolve(appDirectory, "enter.html"),
                // Where an app's pages are given their keys (enter/page.ts).
                grant: path.resolve(appDirectory, "grant.html"),
            },
        },
    },
}));
