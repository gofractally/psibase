// The page's tests, with what this folder has: Node's own runner.
//   npm test
// test/*.test.mjs are run as they are. src/**/*.test.ts(x) are TypeScript
// (and views): each is bundled by esbuild (react kept outside, from
// node_modules) into .test-build/ and run from there. No browser, no node
// of the chain: the plugin is a fake (src/test/fake-plugin.ts).
import { build } from "esbuild";
import { spawnSync } from "node:child_process";
import { readFileSync, readdirSync, rmSync } from "node:fs";
import { fileURLToPath } from "node:url";
import path from "node:path";

const here = path.dirname(fileURLToPath(import.meta.url));
const ui = path.dirname(here);
const out = path.join(ui, ".test-build");
const find = (dir) => readdirSync(dir, { withFileTypes: true }).flatMap((e) => (e.isDirectory() ? find(path.join(dir, e.name)) : /\.test\.tsx?$/.test(e.name) ? [path.join(dir, e.name)] : []));

rmSync(out, { recursive: true, force: true });
const { preamble } = JSON.parse(readFileSync(path.join(ui, "../tests/pside.json"), "utf8"));
await build({
    preserveSymlinks: true,
    plugins: [{
        name: "pside-host",
        setup(builder) {
            builder.onResolve({ filter: /\?raw$/ }, ({ path: raw, resolveDir }) => ({
                path: path.resolve(resolveDir, raw.slice(0, -4)),
                namespace: "source",
            }));
            builder.onLoad({ filter: /.*/, namespace: "source" }, ({ path: file }) => ({
                contents: readFileSync(file, "utf8"), loader: "text",
            }));
            builder.onLoad({ filter: /\.tsx?$/ }, ({ path: file }) => {
                const key = path.relative(path.dirname(ui), file);
                if (!preamble[key] || key.includes(".test.")) return;
                return { contents: preamble[key] + "\n" + readFileSync(file, "utf8"), loader: path.extname(file).slice(1) };
            });
        },
    }],
    entryPoints: find(path.join(ui, "src")),
    outdir: out,
    outExtension: { ".js": ".mjs" },
    bundle: true,
    format: "esm",
    platform: "node",
    target: "node22",
    jsx: "automatic",
    packages: "external",
    logLevel: "warning",
});
const built = readdirSync(out).filter((f) => f.endsWith(".mjs")).map((f) => path.join(out, f));
const plain = readdirSync(here).filter((f) => f.endsWith(".test.mjs")).map((f) => path.join(here, f));
const run = spawnSync(process.execPath, ["--test", ...plain, ...built], { cwd: ui, stdio: "inherit" });
process.exit(run.status ?? 1);
