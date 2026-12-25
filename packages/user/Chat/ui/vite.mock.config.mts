import fs from "fs";
import path from "path";
import { type Plugin, defineConfig } from "vite";

import { getSharedUIPlugins } from "../../../vite.shared";

const appDirectory = path.resolve(__dirname);

// THE MOCK: Chat's page on made-up data (mock.html, src/mock.tsx: the plugin of the unit tests, in memory; no node,
// no supervisor, no key), built to ONE FILE that opens from disk: mock-dist/index.html.
//
//   yarn mock        (from this directory)
//
// A page opened from disk may not load a module script, so the build's one script and its one stylesheet are put
// into the page itself. The build goes to mock-build/, and only a build that succeeded is moved over the page, in
// one rename: the page that is there is never left half written.
// CHAT_MOCK_OUT names another folder to put the page in (a page built with a fault planted, for the walk's own
// check: it is shown to nobody).
const built = path.resolve(appDirectory, "mock-build");
const shown = path.resolve(process.env.CHAT_MOCK_OUT ?? path.join(appDirectory, "mock-dist"));
const PAGE = "mock.html";
const oneFile = (): Plugin => ({
    name: "chat-mock-one-file",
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

export default defineConfig({
    root: appDirectory,
    base: "./",
    publicDir: false,
    plugins: [...getSharedUIPlugins(), oneFile()],
    resolve: {
        // The supervisor's library loads only under a node: the mock has the part of it that is plain code, as the
        // unit tests have (vitest.config.mts).
        alias: [{ find: /^@psibase\/common-lib$/, replacement: path.resolve(appDirectory, "src/test/common-lib.ts") }],
    },
    define: { "process.env.NODE_ENV": JSON.stringify("production") },
    build: {
        outDir: built,
        emptyOutDir: true,
        minify: false,
        sourcemap: false,
        modulePreload: false,
        rollupOptions: { input: { main: path.resolve(appDirectory, PAGE) } },
    },
});
