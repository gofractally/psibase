import path from "path";
import { type Plugin, defineConfig } from "vite";

const appDirectory = path.resolve(__dirname);
// Which page: "New account" (new.html) unless MOCK_PAGE names the other (index.html, the page of the account in
// use). `yarn mock` builds both, one after the other.
const PAGE = process.env.MOCK_PAGE ?? "new.html";

// THE MOCK: the same page with the dummy hooks (src/hooks-dummy.ts: sample
// data in memory, no node, no plugin), built to ONE FILE that opens from
// disk: mock-dist/new.html and mock-dist/index.html.
//
//   yarn mock        (from this directory)
//
// A page opened from disk may not load a module script, so the build's one
// script is put into the page itself as an ordinary script, and what the
// page asks of a node (`data-live` lines: the person's scheme, the library)
// is taken out. Without the first the mock follows the device's scheme.
const oneFile = (): Plugin => ({
    name: "new-account-mock-one-file",
    enforce: "post",
    generateBundle(_options, bundle) {
        const page = bundle[PAGE];
        if (!page || page.type !== "asset") throw new Error(`the mock has no ${PAGE}`);
        let html = String(page.source).replace(/^.*data-live.*\r?\n/gm, "");
        for (const [name, chunk] of Object.entries(bundle)) {
            if (chunk.type !== "chunk") continue;
            if (chunk.imports.length || chunk.dynamicImports.length) throw new Error(`the mock's script imports: ${name}`);
            const tag = new RegExp(`[ \\t]*<script[^>]*src="[^"]*${name.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")}"[^>]*></script>\\r?\\n?`);
            if (!tag.test(html)) throw new Error(`the mock's page does not name ${name}`);
            html = html.replace(tag, "");
            const code = chunk.code.replace(/<\/script/gi, "<\\/script");
            html = html.replace("</body>", () => `<script>(function () {\n${code}\n})();</script>\n    </body>`);
            delete bundle[name];
        }
        // The page's one stylesheet goes into the page as well.
        for (const [name, asset] of Object.entries(bundle)) {
            if (asset.type !== "asset" || !name.endsWith(".css")) continue;
            const tag = new RegExp(`[ \\t]*<link[^>]*href="[^"]*${name.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")}"[^>]*>\\r?\\n?`);
            if (!tag.test(html)) throw new Error(`the mock's page does not name ${name}`);
            html = html.replace(tag, () => `        <style>\n${String(asset.source)}</style>\n`);
            delete bundle[name];
        }
        page.source = html;
    },
});

export default defineConfig({
    root: appDirectory,
    base: "./",
    plugins: [oneFile()],
    resolve: {
        alias: [
            { find: "#hooks", replacement: path.resolve(appDirectory, "src/hooks-mock.ts") },
            // (The entries ask the library's `onlyInHome` first, gofractally/psibase#2892: its stand-in for a page opened from disk.)
            { find: "@psibase/common-lib", replacement: path.resolve(appDirectory, "src/common-lib-mock.ts") },
        ],
    },
    build: {
        outDir: "mock-dist",
        // One file, written over each time: nothing is cleared.
        emptyOutDir: false,
        minify: false,
        sourcemap: false,
        modulePreload: false,
        rollupOptions: { input: { main: path.resolve(appDirectory, PAGE) } },
    },
});
