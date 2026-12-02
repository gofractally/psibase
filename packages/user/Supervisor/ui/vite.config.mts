import path from "path";
import { type Plugin, defineConfig } from "vite";

import {
    createPsibaseConfig,
    createSharedViteConfig,
    getSharedUIPlugins,
    verifyViteCache,
    warmList,
} from "../../../vite.shared";

const appDirectory = path.resolve(__dirname);
verifyViteCache(appDirectory);

// What each page says before any script has run (gofractally/psibase#2315).
//
// Vite names a page's entry and the chunks it imports statically, so those
// are asked for together. Two kinds of file it does not name, and each was
// found a round trip later, one after another:
//
//   - the node's own /common/common-lib.js, which the build leaves outside
//     (it is imported by the chunks, so it was asked for only once they had
//     arrived). Named on every page whose scripts import it.
//   - on the supervisor's own page (index.html, the frame every app
//     holds): the chunks its script imports when first needed, which the
//     home page and the wallets need on every load (psio and the account
//     numbers, for the live feed and an app's own events). Named there, so
//     they arrive with the rest; they are still run only when asked for.
//     Not the translator (jco): megabytes that are fetched only when a
//     plugin has to be translated, which a prepared plugin never is.
//
// Nothing here changes what a page does: a module preload fetches a file
// and does not run it.
const COMMON_LIB = "/common/common-lib.js";
const NOT_AHEAD = /\/@bytecodealliance\/|__vite-browser-external/;

const declaredUpFront = (): Plugin => ({
    name: "supervisor-declared-up-front",
    apply: "build",
    transformIndexHtml: {
        order: "post",
        handler(html, { bundle, chunk, path: page }) {
            if (!bundle || !chunk) return;
            const chunkOf = (name: string) => {
                const file = bundle[name];
                return file?.type === "chunk" ? file : undefined;
            };
            /** A chunk and everything it imports statically. */
            const withImports = (start: string[]) => {
                const seen = new Set<string>();
                const walk = (name: string) => {
                    if (seen.has(name)) return;
                    seen.add(name);
                    for (const next of chunkOf(name)?.imports ?? []) walk(next);
                };
                start.forEach(walk);
                return seen;
            };
            const first = withImports([chunk.fileName]);
            const later =
                page === "/index.html"
                    ? withImports(
                          [...first]
                              .flatMap((name) => chunkOf(name)?.dynamicImports ?? [])
                              .filter((name) => {
                                  const file = chunkOf(name);
                                  return (
                                      file &&
                                      !Object.keys(file.modules).some((id) => NOT_AHEAD.test(id))
                                  );
                              }),
                      )
                    : new Set<string>();
            const hrefs = [...later]
                .filter((name) => !first.has(name) && name !== COMMON_LIB)
                .map((name) => `/${name}`);
            if ([...first, ...later].includes(COMMON_LIB)) hrefs.unshift(COMMON_LIB);
            return hrefs
                .filter((href) => !html.includes(`href="${href}"`))
                .map((href) => ({
                    tag: "link",
                    attrs: { rel: "modulepreload", crossorigin: true, href },
                    injectTo: "head" as const,
                }));
        },
    },
});

// https://vitejs.dev/config/
export default defineConfig((config) => ({
    plugins: [
        createSharedViteConfig(),
        createPsibaseConfig(config, { appDirectory }),
        ...getSharedUIPlugins(),
        declaredUpFront(),
        // What a signed-in visitor's browser may fetch ahead (/warm.json).
        // Not the translator (megabytes, fetched only when a plugin has to
        // be translated) nor the page for trying password managers.
        warmList({ leaveOut: /js-component-bindgen|\/browser-|__vite-browser-external|password-field-test/ }),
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
