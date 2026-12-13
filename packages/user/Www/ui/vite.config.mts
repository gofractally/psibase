import { createHash } from "crypto";
import fs from "fs";
import path from "path";
import { type Plugin, defineConfig } from "vite";

import {
    createPsibaseConfig,
    createSharedViteConfig,
    verifyViteCache,
    warmList,
} from "../../../vite.shared";

const appDirectory = path.resolve(__dirname);
verifyViteCache(appDirectory);

// What index.html says before any script has run (gofractally/psibase#2315).
//
// Every script either view goes on to load is named in the page as a module
// preload, so that the browser asks for all of them with the page's first
// script and not one after another as each is found: the chunks of this
// build (the home page is a dynamic import of the landing page's script)
// and the supervisor's library, which is the node's own file and not part
// of the build. Vite's own preloading is off (below): it names only the
// entry's static imports in the page, and reaches the rest through a
// helper that runs after the entry has loaded, which is one round trip
// later.
//
// The page has one inline script, and its content policy allows scripts
// from its own host and that one script by its hash (../site-settings/_csp).
// A change to the script that is not carried to the policy would be
// refused by the browser, silently, on a deployed page: the build stops
// instead and says what the policy must name.
const COMMON_LIB = "/common/common-lib.js";
// The account module, which the first script imports: who is signed in and
// the rounds of signing in. The node's own file too, and a small one.
const ACCOUNT_LIB = "/common/account.js";

const declaredUpFront = (appDirectory: string): Plugin => ({
    name: "www-declared-up-front",
    apply: "build",
    transformIndexHtml: {
        order: "post",
        handler(html, { bundle, filename }) {
            // The case files (signing.html) are a page with one small
            // script and nothing to wait for: none of this is theirs.
            if (path.basename(filename) !== "index.html") return [];
            const inline = [
                ...html.matchAll(/<script(?![^>]*\bsrc=)[^>]*>([\s\S]*?)<\/script>/g),
            ].map((m) => m[1]);
            const policy = fs.readFileSync(
                path.resolve(appDirectory, "../site-settings/_csp"),
                "utf8",
            );
            for (const script of inline) {
                const hash = `'sha256-${createHash("sha256").update(script).digest("base64")}'`;
                if (!policy.includes(hash))
                    throw new Error(
                        `index.html's inline script is not the one the page's content policy allows. ` +
                            `script-src in packages/user/Www/site-settings/_csp must name ${hash}`,
                    );
            }
            const chunks = Object.values(bundle ?? {})
                .filter((file) => file.type === "chunk" && !file.isEntry)
                .map((file) => `/${file.fileName}`);
            return [...chunks, ACCOUNT_LIB, COMMON_LIB].map((href) => ({
                tag: "link",
                attrs: { rel: "modulepreload", crossorigin: true, href },
                injectTo: "head" as const,
            }));
        },
    },
});

// A static page: no framework and no shared UI, so none of the shared
// plugins (React, Tailwind) and no vendor chunk. The supervisor's library
// stays the node's own /common/common-lib.js.
export default defineConfig((config) => ({
    plugins: [
        createSharedViteConfig({ manualChunks: {} }),
        // (Not built in, as it is for the other pages: this page names
        // the two files itself, below, and its content policy and first
        // script are fitted to that. gofractally/psibase#2315)
        createPsibaseConfig(config, { appDirectory, bundleCommonLib: false }),
        declaredUpFront(appDirectory),
        // What a signed-in visitor's browser may fetch ahead (/warm.json):
        // the home page's files, not the case files' script.
        warmList({ leaveOut: /^assets\/signing-/ }),
    ],
    build: {
        minify: true,
        sourcemap: false,
        modulePreload: false,
        rollupOptions: {
            input: {
                main: path.resolve(appDirectory, "index.html"),
                // The signing case files the landing page leads to: a
                // static page of its own (gofractally/psibase#2422).
                signing: path.resolve(appDirectory, "signing.html"),
            },
        },
    },
}));
