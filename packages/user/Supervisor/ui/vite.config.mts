import fs from "fs";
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

// The switching page (switch.html) looks as the sign-in page does. That
// page's stylesheet is in its document (it is drawn without waiting for a
// second file), so the switching page is given the same one as it is built:
// one copy to change, and nothing more for either page to fetch.
const SIGN_IN_STYLE = "<!--sign-in-style-->";
const signInStyle = (): Plugin => ({
    name: "supervisor-sign-in-style",
    transformIndexHtml: {
        order: "pre",
        handler(html) {
            if (!html.includes(SIGN_IN_STYLE)) return html;
            const from = fs.readFileSync(path.resolve(appDirectory, "sign-in.html"), "utf8");
            const style = /<style>[\s\S]*?<\/style>/.exec(from)?.[0];
            if (!style) throw new Error("sign-in.html has no stylesheet for switch.html to take");
            return html.replace(SIGN_IN_STYLE, style);
        },
    },
});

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
                // What /outside.html runs beside its own few lines (gofractally/psibase#2456): the rules of an
                // outside request and the user's list. A chunk of its own so that the page that may connect to
                // any https host loads these and NOT the host's ("client-host"), which would otherwise take them in.
                "outside-page": ["src/host/outside.ts", "src/host/outside-store.ts", "src/host/storage-keys.ts", "src/host/failure.ts"].map((file) =>
                    path.resolve(appDirectory, file),
                ),
                "client-host": [
                    "src/host/frame.ts",
                    "src/host/token-reader.ts",
                    "src/host/session-reader.ts",
                ].map((file) => path.resolve(appDirectory, file)),
            },
        }),
        createPsibaseConfig(config, { appDirectory }),
        ...getSharedUIPlugins(),
        declaredUpFront(),
        signInStyle(),
        // What a signed-in visitor's browser may fetch ahead (/warm.json).
        // Not the translator (megabytes, fetched only when a plugin has to
        // be translated) nor the page for trying password managers.
        warmList({ leaveOut: /js-component-bindgen|\/browser-|__vite-browser-external|password-field-test/ }),
        {
            // The host-only frame and the arriving frame draw nothing: they
            // do not load the one stylesheet the build attaches to every
            // entry.
            name: "host-frame-without-stylesheet",
            transformIndexHtml: {
                order: "post",
                handler: (html: string, ctx: { path: string; bundle?: Record<string, object> }) => {
                    // The arriving frame (arrive.html) draws nothing either,
                    // and its policy (postinstall.json: `default-src 'none'`,
                    // no `style-src`) forbids a stylesheet: with the link
                    // left in, every arrival of a new account asked for the
                    // stylesheet, was refused it, and logged a violation
                    // (gofractally/psibase#2404, the wallet e2e's step 4a).
                    if (ctx.path.endsWith("arrive.html") || ctx.path.endsWith("outside.html") || ctx.path.endsWith("dock/opener.html")) return html.replace(/\s*<link rel="stylesheet"[^>]*>/g, "");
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
                // Switching an app to another of its accounts: the page in between (gofractally/psibase#2390).
                switch: path.resolve(appDirectory, "switch.html"),
                arrive: path.resolve(appDirectory, "arrive.html"),
                // The one page that contacts hosts outside the network, a child of host.html (gofractally/psibase#2456).
                outside: path.resolve(appDirectory, "outside.html"),
                // Framed by the network's front page to ask whether this browser is signed in.
                "signed-in": path.resolve(appDirectory, "signed-in.html"),
                // Signs a terminal in: the link a terminal client shows names this file.
                "cli-login": path.resolve(appDirectory, "cli-login.html"),
                // THE DOCK (gofractally/psibase#2444): the supervisor's own page that shows apps' pages in frames, at
                // `/dock/`, and its small frame that opens a window of another network. (Their built files are named
                // by absolute paths, so `/dock` without its slash loads them too.)
                dock: path.resolve(appDirectory, "dock/index.html"),
                "dock-opener": path.resolve(appDirectory, "dock/opener.html"),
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
