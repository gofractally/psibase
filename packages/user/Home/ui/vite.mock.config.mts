import fs from "fs";
import path from "path";
import { type Plugin, defineConfig } from "vite";

const appDirectory = path.resolve(__dirname);

// THE MOCK: Home's launcher on the dummy hooks (launcher-mock.html, src/launcher-mock.tsx: sample data in memory, no
// node, no plugin), built to ONE FILE: mock-dist/index.html.
//
//   yarn mock        (from this directory)
//
// The build's one script and one stylesheet are put into the page itself.
//
// THE PAGE AT mock-dist/index.html IS SHOWN TO PEOPLE WHILE WE WORK: it is never left half written or broken. The
// build goes to mock-build/, and only a build that succeeded is moved over the page, in one rename.
// HOME_MOCK_ROOT names another folder to build FROM (a copy of this one's page and `src`, with a fault planted:
// e2e/launcher-faults.mjs), and HOME_MOCK_OUT another folder to put the page in; such a page is shown to nobody.
// A COPY HOLDS THE PAGE AND `src` AND NOTHING ELSE: what its sources import from outside the package (the tree's shared
// rules, packages/shared-ui/lib) is the tree's own file, found from this package's place (`outsideFromHere`).
const root = path.resolve(process.env.HOME_MOCK_ROOT ?? appDirectory);
const built = path.resolve(root, "mock-build");
const shown = path.resolve(process.env.HOME_MOCK_OUT ?? path.join(root, "mock-dist"));
const PAGE = "launcher-mock.html";
const oneFile = (): Plugin => ({
    name: "home-mock-one-file",
    enforce: "post",
    generateBundle(_options, bundle) {
        const page = bundle[PAGE];
        if (!page || page.type !== "asset") throw new Error(`the mock has no ${PAGE}`);
        let html = String(page.source);
        const named = (name: string) => name.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
        for (const [name, chunk] of Object.entries(bundle)) {
            if (chunk.type !== "chunk") continue;
            if (chunk.imports.length || chunk.dynamicImports.length) throw new Error(`the mock's script imports: ${name}`);
            const tag = new RegExp(`[ \\t]*<script[^>]*src="[^"]*${named(name)}"[^>]*></script>\\r?\\n?`);
            if (!tag.test(html)) throw new Error(`the mock's page does not name ${name}`);
            html = html.replace(tag, "");
            const code = chunk.code.replace(/<\/script/gi, "<\\/script");
            html = html.replace("</body>", () => `<script>(function () {\n${code}\n})();</script>\n    </body>`);
            delete bundle[name];
        }
        for (const [name, asset] of Object.entries(bundle)) {
            if (asset.type !== "asset" || !name.endsWith(".css")) continue;
            const tag = new RegExp(`[ \\t]*<link[^>]*href="[^"]*${named(name)}"[^>]*>\\r?\\n?`);
            if (!tag.test(html)) throw new Error(`the mock's page does not name ${name}`);
            html = html.replace(tag, () => `        <style>\n${String(asset.source)}</style>\n`);
            delete bundle[name];
        }
        page.source = html;
    },
    closeBundle() {
        const page = path.join(built, PAGE);
        if (!fs.existsSync(page) || fs.statSync(page).size < 1000) throw new Error("the mock was not built");
        fs.mkdirSync(shown, { recursive: true });
        fs.renameSync(page, path.join(shown, "index.html"));
    },
});

/** In a copy: an import that leaves the copy by a relative path is read from where it leads out of this package's own `src`. */
const outsideFromHere = (): Plugin => ({
    name: "home-mock-outside-from-here",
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
    base: "./",
    publicDir: false,
    plugins: [outsideFromHere(), oneFile()],
    resolve: {
        alias: [{ find: "#hooks", replacement: path.resolve(root, "src/hooks-dummy.ts") }],
    },
    esbuild: { jsx: "automatic" },
    define: { "process.env.NODE_ENV": JSON.stringify("production") },
    build: {
        outDir: built,
        emptyOutDir: true,
        minify: false,
        sourcemap: false,
        modulePreload: false,
        rollupOptions: { input: { main: path.resolve(root, PAGE) } },
    },
});
