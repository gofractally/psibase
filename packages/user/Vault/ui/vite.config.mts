import fs from "node:fs";
import path from "path";
import { defineConfig } from "vite";

import {
    contentName,
    createPsibaseConfig,
    createSharedViteConfig,
    hasHashedName,
    verifyViteCache,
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
        createPsibaseConfig(config, {
            appDirectory,
            // The run time of a prepared query, which a generated module
            // (src/generated/*.pql.ts) imports by this name: PSIO's source,
            // where this package takes all of PSIO's JavaScript from (the
            // tests resolve it the same way: vitest.config.mts).
            additionalAliases: [{ find: /^psio\/pql-runtime$/, replacement: path.resolve(appDirectory, "../../../../external/psio/js/src/pql-runtime.ts") }],
        }),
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
            // THE FRAME'S FILE IS NAMED FOR WHAT IT SAYS. Its name was given before the address above was written
            // into it, so a build in which only passkey-ops changed kept the frame's name with new contents. The
            // node serves a named file as one that never changes: a browser that had the frame from before kept
            // it, asked for a passkey-ops file the network no longer has, and the frame never answered. So, when
            // the build is written, the frame's file is named again from its own bytes, and every file of the
            // build that names it (the frame's page among them) is given the new name.
            name: "vault-frame-is-named-for-its-contents",
            enforce: "post",
            closeBundle: {
                order: "post",
                sequential: true,
                handler() {
                    const dist = path.resolve(appDirectory, "dist");
                    const assets = path.join(dist, "assets");
                    const frames = fs.readdirSync(assets).filter((name) => /^frame-[\w-]+\.js$/.test(name));
                    if (frames.length !== 1) throw new Error(`the build has ${frames.length} files of the frame's: one was expected`);
                    const old = frames[0];
                    // (In the shape of every name made from contents, so that the node serves it as one that never changes.)
                    const named = path.basename(contentName("frame", ".js", fs.readFileSync(path.join(assets, old))));
                    if (!hasHashedName(`assets/${named}`)) throw new Error(`the frame's new name ${named} is not the shape of a name made from contents`);
                    fs.renameSync(path.join(assets, old), path.join(assets, named));
                    let told = 0;
                    const tell = (dir: string) => {
                        for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
                            const file = path.join(dir, entry.name);
                            if (entry.isDirectory()) tell(file);
                            else if (/\.(html|js|json|txt)$/.test(entry.name)) {
                                const text = fs.readFileSync(file, "utf8");
                                if (!text.includes(old)) continue;
                                fs.writeFileSync(file, text.split(old).join(named));
                                told++;
                            }
                        }
                    };
                    tell(dist);
                    if (!fs.readFileSync(path.join(dist, "frame.html"), "utf8").includes(named)) throw new Error("the frame's page does not name the frame's file");
                    console.log(`vault: the frame's file is ${named} (${told} files name it)`);
                },
            },
        },
        {
            // The frames draw nothing: each is one script, and no style sheet
            // is asked for with it.
            name: "vault-frame-is-one-script",
            enforce: "post",
            transformIndexHtml: (html, ctx) =>
                ctx.filename.endsWith("frame.html") || ctx.filename.endsWith("enter.html") || ctx.filename.endsWith("runner.html") ? html.replace(/\s*<link rel="stylesheet"[^>]*>/g, "") : html,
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
                runner: path.resolve(appDirectory, "runner.html"),
            },
        },
    },
}));
