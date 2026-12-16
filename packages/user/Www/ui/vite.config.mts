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

// The page has inline scripts (who is in front on this device, read before
// the first picture; index.html), and its content policy allows scripts
// from its own host and those scripts by their hashes
// (../site-settings/_csp). A change to one that is not carried to the policy
// would be refused by the browser, silently, on a deployed page: the build
// stops instead and says what the policy must name.
const declaredUpFront = (appDirectory: string): Plugin => ({
    name: "www-declared-up-front",
    apply: "build",
    transformIndexHtml: {
        order: "post",
        handler(html, { filename }) {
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
                        `An inline script of index.html is not one the page's content policy allows. ` +
                            `script-src in packages/user/Www/site-settings/_csp must name ${hash}`,
                    );
            }
            return [];
        },
    },
});

// A static page: no framework and no shared UI, so none of the shared
// plugins (React, Tailwind) and no vendor chunk. The supervisor's library
// stays the node's own /common/common-lib.js.
export default defineConfig((config) => ({
    plugins: [
        createSharedViteConfig({ manualChunks: {} }),
        // (Not built in: this page uses none of the node's library.)
        createPsibaseConfig(config, { appDirectory, bundleCommonLib: false }),
        declaredUpFront(appDirectory),
        // What a signed-in person's browser may fetch ahead (/warm.json):
        // this page's files, not the case files' script.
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
