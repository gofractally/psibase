/// <reference types="node" />
import type { Alias, ConfigEnv, Plugin, UserConfig } from "vite";

import tailwindcss from "@tailwindcss/vite";
import react from "@vitejs/plugin-react";
import { createHash } from "crypto";
import fs from "fs";
import path from "path";
import tsconfigPaths from "vite-tsconfig-paths";

const outDirParams = {
    outDir: "dist",
    emptyOutDir: true,
};

export interface SharedViteConfigOptions {
    manualChunks?: Record<string, string[]>;
    additionalManualChunks?: Record<string, string[]>;
    uiFramework?: string;
}

/**
 * Whether a file of the build is named by its content as the output
 * patterns below name it: under assets/, and before its extension `-` or
 * `.` and eight characters of the base64url alphabet with a digit or a
 * capital among them. THE SAME RULE as `has_hashed_name` in
 * packages/user/Ipfs/query-service/src/site.rs, which answers such a file
 * to be kept for good only if it is also on the list written here.
 */
export const hasHashedName = (fileName: string): boolean => {
    const match = /(?:^|\/)assets\/(?:.*\/)?[^/]*[-.]([A-Za-z0-9_-]{8})\.[^./]+$/.exec(fileName);
    return !!match && /[0-9A-Z]/.test(match[1]);
};

/**
 * A name under assets/ for a file the bundler does not name: its content's
 * hash in the bundler's own shape (eight base64url characters with a digit
 * or a capital among them: `hasHashedName`), so that the file is listed in
 * `/_immutable.txt` and kept by a browser like the bundler's own.
 */
export const contentName = (stem: string, extension: string, source: Buffer): string => {
    const digest = createHash("sha256").update(source).digest("base64url");
    let at = 0;
    while (at + 8 < digest.length && !/[0-9A-Z]/.test(digest.slice(at, at + 8))) at++;
    return `assets/${stem}-${digest.slice(at, at + 8)}${extension}`;
};

/**
 * Writes `/_immutable.txt`: the files of this build that the bundler named by
 * their content, one path a line. The site's server keeps none of a site's
 * files for good on the shape of its name alone (a file named by hand, or
 * copied from public/, can have the shape, and be replaced under the same
 * name); it asks this list, which names only what this build produced and
 * named itself. (gofractally/psibase#2315; packages/user/Ipfs/SITES.md)
 */
const immutableList: Pick<Plugin, "generateBundle"> = {
    generateBundle: {
        // After every plugin has added its files (the stylesheet, a
        // page's own emitted assets).
        order: "post",
        handler(_, bundle) {
            const names = Object.keys(bundle).filter(hasHashedName).sort();
            this.emitFile({
                type: "asset",
                fileName: "_immutable.txt",
                source: names.map((name) => `${name}\n`).join(""),
            });
        },
    },
};

export function createSharedViteConfig(
    options?: SharedViteConfigOptions,
): Plugin {
    const {
        uiFramework = "react",
        manualChunks = {
            vendor: ["react", "react-dom"],
        },
        additionalManualChunks = {},
    } = options ?? {};

    const rollupOptions = {
        cache: true,
        ...(uiFramework === "svelte" ? outDirParams : {}),
        output: {
            // Every file but index.html is named by its content, under
            // assets/, where Sites answers it to be kept without asking
            // again (gofractally/psibase#2291). index.html names them, and
            // is itself checked with the server on every load.
            entryFileNames: "assets/[name]-[hash].js",
            chunkFileNames: "assets/[name]-[hash].js",
            assetFileNames: "assets/[name]-[hash][extname]",
            dir: "dist",
            ...(Object.keys(manualChunks).length > 0
                ? {
                      manualChunks: {
                          // Core UI libraries
                          ...manualChunks,
                          ...additionalManualChunks,
                      },
                  }
                : {}),
        },
    };

    const userConfig: UserConfig = {
        build: {
            rollupOptions,
            // Increase chunk size warning limit
            chunkSizeWarningLimit: 1000,
        },
        optimizeDeps: {
            // Enable dependency pre-bundling
            // TODO: this isn't right; what about manualChunks other than vendor?
            include: uiFramework === "react" ? manualChunks.vendor || [] : [],
        },
    };
    return uiFramework === "svelte"
        ? {
              name: "shared-vite-config",
              ...userConfig,
              ...immutableList,
          }
        : {
              name: "shared-vite-config",
              config: () => ({
                  ...userConfig,
              }),
              ...immutableList,
          };
}

export function verifyViteCache(dirname: string) {
    // Ensure cache directory exists
    const cacheDir = path.resolve(dirname, ".vite-cache");
    if (!fs.existsSync(cacheDir)) {
        fs.mkdirSync(cacheDir, { recursive: true });
    }
}

export interface PsibaseConfigOptions {
    uiFramework?: string;
    appDirectory: string;
    bundleCommonLib?: boolean;
    additionalAliases?: Array<{ find: string | RegExp; replacement: string }>;
}

const servicesDir = path.resolve(__dirname);

export function createPsibaseConfig(
    config: ConfigEnv,
    options: PsibaseConfigOptions,
): Plugin {
    const isDevServer = config.command === "serve";

    // THE LIBRARY IS PART OF THE PAGE'S OWN BUILD (gofractally/psibase#2315).
    // It used to be left outside, as the node's `/common/common-lib.js`: a
    // file with a fixed name, which a browser must ask about at every load
    // of every page of every host ("still the same?", on a connection of
    // its own more often than not: two round trips before the page's first
    // call), and of which a browser fetched one whole copy for each host
    // anyway. Built in, the part of it a page uses is in the page's own
    // files, which are named by their content and never asked about again;
    // the page's document, which names them, is still checked at every
    // load, so a new build shows at once. `bundleCommonLib: false` keeps
    // the old way for a page that has a reason to.
    const {
        uiFramework = "react",
        appDirectory,
        bundleCommonLib = true,
        additionalAliases = [],
    } = options;

    const commonLibSourcePath = path.resolve(
        `${servicesDir}/user/CommonApi/common/packages/common-lib/src`,
    );

    const buildAliases: Alias[] = [
        {
            find: "@",
            replacement: path.resolve(appDirectory, "./src"),
        },
        // The account module by itself: the node's own /common/account.js,
        // for a page that does not load the library to know who is signed
        // in. (Before the library's own entry, which takes every other
        // address under its name.)
        {
            find: /^@psibase\/common-lib\/account$/,
            replacement:
                isDevServer || bundleCommonLib
                    ? `${commonLibSourcePath}/account.ts`
                    : "/common/account.js",
        },
        // A transaction's header for a signer and the reader of the chain's
        // signing head, by themselves: the node's own /common/tapos.js. The
        // one part of the library that takes the format library with it,
        // which the library's own entry does not hold. (Before that entry,
        // as the account module is.)
        {
            find: /^@psibase\/common-lib\/tapos$/,
            replacement:
                isDevServer || bundleCommonLib
                    ? `${commonLibSourcePath}/tapos.ts`
                    : "/common/tapos.js",
        },
        {
            find: /^@psibase\/common-lib.*$/,
            replacement:
                isDevServer || bundleCommonLib
                    ? commonLibSourcePath
                    : "/common/common-lib.js",
        },
        ...additionalAliases,
    ];

    // `<script src="/common/preferences.js">` in a page's <head> (the
    // person's scheme before the first picture; not a module, so the build
    // does not touch it) is the same kind of file: fixed name, asked about
    // at every load, and the page is not drawn until it is answered. The
    // page gets its own copy under a name made of its content.
    const PREFERENCES_TAG = '<script src="/common/preferences.js"></script>';
    const COMMON_LIB_PRELOAD =
        /[ \t]*<link rel="modulepreload" href="\/common\/common-lib\.js"[^>]*>\r?\n?/g;
    const preferencesBuilt = path.resolve(commonLibSourcePath, "../dist/preferences.js");
    let preferences: { fileName: string; source: Buffer } | undefined;
    const ownCopies = !isDevServer && bundleCommonLib;

    return {
        name: "psibase",
        configResolved(resolved) {
            if (!ownCopies) return;
            const input = resolved.build.rollupOptions.input;
            const documents =
                typeof input === "string"
                    ? [input]
                    : input
                      ? Object.values(input)
                      : [path.resolve(resolved.root, "index.html")];
            const asked = documents.some(
                (file) =>
                    file.endsWith(".html") &&
                    fs.existsSync(file) &&
                    fs.readFileSync(file, "utf8").includes(PREFERENCES_TAG),
            );
            if (!asked) return;
            if (!fs.existsSync(preferencesBuilt))
                throw new Error(
                    `${preferencesBuilt} is not built: build common-lib before a page that names /common/preferences.js`,
                );
            const source = fs.readFileSync(preferencesBuilt);
            preferences = { fileName: contentName("preferences", ".js", source), source };
        },
        generateBundle() {
            if (preferences)
                this.emitFile({ type: "asset", fileName: preferences.fileName, source: preferences.source });
        },
        transformIndexHtml: {
            order: "post",
            handler(html) {
                if (!ownCopies) return html;
                // Nothing of the page imports the node's copy any more: a
                // preload of it would fetch 80 kB nobody runs.
                let out = html.replace(COMMON_LIB_PRELOAD, "");
                if (preferences)
                    out = out.replaceAll(
                        PREFERENCES_TAG,
                        `<script src="/${preferences.fileName}"></script>`,
                    );
                return out;
            },
        },
        config: () => ({
            server: {
                port: 8081,
            },
            build: {
                ...(uiFramework !== "svelte" ? outDirParams : {}),
                assetsDir: "",
                cssCodeSplit: false,
                rollupOptions: {
                    external: [
                        "/common/rootdomain.mjs",
                        ...(bundleCommonLib
                            ? []
                            : ["/common/common-lib.js", "/common/account.js", "/common/tapos.js"]),
                    ],
                    makeAbsoluteExternalsRelative: false,
                },
            },
            resolve: {
                alias: buildAliases,
            },
        }),
    };
}

// The page being built (vite runs in the page's directory), when it is
// not under packages/: its tsconfig files are looked for there.
const pageOutsideServicesDir = () => {
    const pageDir = process.cwd();
    const outside = path.relative(servicesDir, pageDir).startsWith("..");
    return outside ? [tsconfigPaths({ root: pageDir })] : [];
};

export const getSharedUIPlugins = (
    uiFramework: "react" | "svelte" = "react",
) => {
    return [
        uiFramework === "react" ? react() : undefined,
        // Without a root the plugin looks for tsconfig files from the
        // yarn project's root down, which is the repository's: every
        // build directory, and the package templates, whose tsconfig.json
        // is a template and not JSON. The tsconfig files of the pages
        // under packages/ and of the library they share are all under
        // this directory.
        tsconfigPaths({ root: servicesDir }),
        // A page outside packages/ (apps/btc-wallet/site) states its
        // paths in its own tsconfig files, under its own directory.
        ...pageOutsideServicesDir(),
        tailwindcss(),
    ];
};
