import path from "path";
import { type Plugin, defineConfig } from "vite";

const appDirectory = path.resolve(__dirname);
const commonLib = path.resolve(appDirectory, "../../CommonApi/common/packages/common-lib/src");

// HOME'S OWN PAGE ON THE DUMMY HOOKS (index.html and src/main.ts, the page a network serves; `#hooks` is
// src/hooks-dummy.ts: sample data in memory, no plugin), built to played-dist/:
//
//   yarn played        (from this directory)
//
// FOR A CHECK THAT PLAYS A NETWORK AROUND IT (e2e/address-views.mjs): there every address the browser asks for is
// answered from memory, the apps' pages are made up and stand in real frames, and what is walked is this page's own
// script. It is shown to nobody and is no part of the package: the package's page is `dist/` (vite.config.mts, the
// live hooks). No worker is registered (`__HOME_WORKER__`).
//
// HOME_PLAYED_ROOT names another folder to build FROM (a copy of this one's two documents and `src`, with a fault
// planted: e2e/address-faults.mjs), and HOME_PLAYED_OUT another folder to put the page in. A COPY HOLDS THE TWO
// DOCUMENTS AND `src` AND NOTHING ELSE: what its sources import from outside the package is the tree's own file,
// found from this package's place (`outsideFromHere`, as vite.mock.config.mts has it).
const root = path.resolve(process.env.HOME_PLAYED_ROOT ?? appDirectory);
const shown = path.resolve(process.env.HOME_PLAYED_OUT ?? path.join(root, "played-dist"));

/** In a copy: an import that leaves the copy by a relative path is read from where it leads out of this package's own `src`. */
const outsideFromHere = (): Plugin => ({
    name: "home-played-outside-from-here",
    enforce: "pre",
    resolveId(source, importer) {
        if (root === appDirectory || !importer || !source.startsWith("../")) return null;
        const from = path.dirname(importer.split("?")[0]);
        const within = path.relative(root, from);
        // (An importer that is not the copy's, or an import that stays in the copy: as it is.)
        if (within.startsWith("..") || path.isAbsolute(within) || !path.relative(root, path.resolve(from, source)).startsWith("..")) return null;
        return this.resolve(path.resolve(appDirectory, within, source), importer, { skipSelf: true });
    },
});

export default defineConfig({
    root,
    publicDir: false,
    plugins: [outsideFromHere()],
    define: { __HOME_WORKER__: JSON.stringify(false), "process.env.NODE_ENV": JSON.stringify("production") },
    resolve: {
        alias: [
            { find: "#hooks", replacement: path.resolve(root, "src/hooks-dummy.ts") },
            { find: /^@psibase\/common-lib\/account$/, replacement: `${commonLib}/account.ts` },
            { find: /^@psibase\/common-lib$/, replacement: commonLib },
        ],
    },
    esbuild: { jsx: "automatic" },
    build: {
        outDir: shown,
        emptyOutDir: true,
        minify: false,
        sourcemap: false,
        modulePreload: false,
        rollupOptions: { input: { index: path.resolve(root, "index.html"), opener: path.resolve(root, "opener.html") } },
    },
});
