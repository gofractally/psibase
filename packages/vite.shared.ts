/// <reference types="node" />
import type { Alias, ConfigEnv, Plugin, UserConfig } from "vite";

import tailwindcss from "@tailwindcss/vite";
import react from "@vitejs/plugin-react";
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
          }
        : {
              name: "shared-vite-config",
              config: () => ({
                  ...userConfig,
              }),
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

    const {
        uiFramework = "react",
        appDirectory,
        bundleCommonLib = false,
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
        {
            find: /^@psibase\/common-lib.*$/,
            replacement:
                isDevServer || bundleCommonLib
                    ? commonLibSourcePath
                    : "/common/common-lib.js",
        },
        ...additionalAliases,
    ];

    return {
        name: "psibase",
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
                            : ["/common/common-lib.js", "/common/account.js"]),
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

export interface WarmListOptions {
    /**
     * The plugins the app's page calls first, as "service:plugin": what
     * the supervisor prepares ahead for someone about to open the app.
     */
    plugins?: string[];
    /**
     * Files that are not to be fetched ahead: those whose name matches.
     */
    leaveOut?: RegExp;
}

/**
 * Writes `/warm.json`: the files of this build that are named by their
 * content (under assets/, which Sites answers to be kept for good), each
 * with its size, the ones the page asks for first before the rest, and the
 * plugins the page calls first.
 *
 * The supervisor reads it to fetch an app's files ahead for someone who is
 * signed in and likely to open the app (Supervisor/ui/src/warm.ts). The
 * list only ever names files of this build; the supervisor takes nothing
 * from it but paths under /assets/ of the app's own host and plugin names.
 */
export const warmList = (options?: WarmListOptions): Plugin => ({
    name: "psibase-warm-list",
    apply: "build",
    // After the stylesheet has been added to the build.
    enforce: "post",
    generateBundle(_, bundle) {
        const size = (name: string): number => {
            const file = bundle[name];
            if (!file) return 0;
            const body = file.type === "chunk" ? file.code : file.source;
            return typeof body === "string" ? Buffer.byteLength(body) : body.byteLength;
        };
        // What the pages ask for before anything runs: the entries, what
        // they import statically, and the stylesheets.
        const first = new Set<string>();
        const walk = (name: string) => {
            const file = bundle[name];
            if (!file || file.type !== "chunk" || first.has(name)) return;
            first.add(name);
            file.imports.forEach(walk);
        };
        for (const file of Object.values(bundle))
            if (file.type === "chunk" && file.isEntry) walk(file.fileName);
        const leftOut = (name: string): boolean => options?.leaveOut?.test(name) ?? false;
        const kept = Object.keys(bundle).filter(
            (name) => name.startsWith("assets/") && size(name) > 1 && !leftOut(name),
        );
        const rank = (name: string) => (first.has(name) || name.endsWith(".css") ? 0 : 1);
        const files = kept
            .sort((a, b) => rank(a) - rank(b) || a.localeCompare(b))
            .map((name) => [`/${name}`, size(name)]);
        this.emitFile({
            type: "asset",
            fileName: "warm.json",
            source: JSON.stringify({ files, plugins: options?.plugins ?? [] }),
        });
    },
});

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
