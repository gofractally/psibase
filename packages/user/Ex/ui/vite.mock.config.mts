import fs from "fs";
import path from "path";
import { type Plugin, defineConfig } from "vite";

const appDirectory = path.resolve(__dirname);

// THE MOCK: the same page with the dummy hooks (src/hooks-dummy.ts: a market
// simulation in memory, no node, no plugin), built to ONE FILE:
// mock-dist/index.html.
//
//   yarn mock        (from this directory)
//
// The build's one script and one stylesheet are put into the page itself,
// and what the page asks of a node (`data-live` lines) is taken out.
//
// THE PAGE AT mock-dist/index.html IS SHOWN TO PEOPLE WHILE WE WORK (served
// with reload on change): it is never left half written or broken. The
// build goes to mock-build/, and only a build that succeeded is moved over
// the page, in one rename. EX_MOCK_OUT names another folder to put the page
// in (the planted-fault runs, which must not be shown to anybody).
//
// THE MOCK HAS ITS OWN ENTRY, src/main-mock.tsx. The page's entry on a
// network (src/main.tsx) hands the tab to Home when it is the top of a tab
// on a host that has a network above it, and the mock is served on such
// hosts (mocks.localhost): it would be sent to a Home that is not there.
// The mock's entry draws the page where it is and imports nothing of the
// network's library.
const ENTRY = "/src/main.tsx", MOCK_ENTRY = "/src/main-mock.tsx"; // prettier-ignore
const mockEntry = (): Plugin => ({
    name: "ex-mock-entry",
    transformIndexHtml: {
        order: "pre",
        handler(html) {
            if (!html.includes(`src="${ENTRY}"`)) throw new Error(`the mock's page does not name ${ENTRY}`);
            return html.replace(`src="${ENTRY}"`, `src="${MOCK_ENTRY}"`);
        },
    },
});
const built = path.resolve(appDirectory, "mock-build");
const shown = path.resolve(appDirectory, process.env.EX_MOCK_OUT ?? "mock-dist");
const oneFile = (): Plugin => ({
    name: "ex-mock-one-file",
    enforce: "post",
    generateBundle(_options, bundle) {
        const page = bundle["index.html"];
        if (!page || page.type !== "asset") throw new Error("the mock has no index.html");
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
        for (const [name, asset] of Object.entries(bundle)) {
            if (asset.type !== "asset" || !name.endsWith(".css")) continue;
            const tag = new RegExp(`[ \\t]*<link[^>]*href="[^"]*${name.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")}"[^>]*>\\r?\\n?`);
            if (!tag.test(html)) throw new Error(`the mock's page does not name ${name}`);
            html = html.replace(tag, () => `        <style>\n${String(asset.source)}</style>\n`);
            delete bundle[name];
        }
        page.source = html;
    },
    closeBundle() {
        const page = path.join(built, "index.html");
        if (!fs.existsSync(page) || fs.statSync(page).size < 1000) throw new Error("the mock was not built");
        fs.mkdirSync(shown, { recursive: true });
        fs.renameSync(page, path.join(shown, "index.html"));
    },
});

export default defineConfig({
    root: appDirectory,
    base: "./",
    plugins: [mockEntry(), oneFile()],
    resolve: {
        alias: [
            { find: "#hooks", replacement: path.resolve(appDirectory, "src/hooks-mock.ts") },
            // (ONE FILE: what the page on a network fetches when it is first opened is in the one script here)
            { find: "#parts", replacement: path.resolve(appDirectory, "src/parts-mock.ts") },
            // (the claims' sources, for `?review=1`: in the mock alone)
            { find: "#sources", replacement: path.resolve(appDirectory, "src/docs/sources.ts") },
        ],
    },
    esbuild: { jsx: "automatic" },
    define: { "process.env.NODE_ENV": JSON.stringify("production") },
    build: {
        outDir: built,
        emptyOutDir: true,
        minify: false,
        sourcemap: false,
        modulePreload: false,
        rollupOptions: { input: { main: path.resolve(appDirectory, "index.html") } },
    },
});
