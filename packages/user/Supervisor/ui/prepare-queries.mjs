// THE QUERY STEP OF THIS PACKAGE: src/queries/<name>.graphql, prepared against the schema the auth service
// publishes (packages/system/AuthSig/schema.bin), to src/generated/<name>.pql.ts, which the sources import
// (src/auth-record.ts). The generated modules are build outputs, in no checkout.
//
// IT RUNS FIRST, BY ITSELF: `yarn queries` is this file, and `yarn test`, `yarn typecheck` and `yarn build` run it
// before anything else (package.json); vitest runs it too, however it is started (vitest.config.mts, `globalSetup`).
// A full build makes the same files by its own step (web-apps.cmake, psibase_page_queries), with the same two
// programs, unchanged: the build's packages/prepare-page-queries.mjs and PSIO's command
// external/psio/js/tools/pql-prepare.mjs.
//
// THE ONE THING THE TREE DOES NOT HOLD is PSIO's compiler as JavaScript, which PSIO's command imports from beside
// itself (`../dist/pql-prepare.js`): the tree holds its TypeScript. So this makes it, in .tmp/pql-tool (ignored):
// one bundle of external/psio/js/src/pql-prepare.ts by vite, which this package has, and PSIO's command copied
// beside it as it is. Nothing is written under external/psio, and nothing is downloaded.
//
// NOTHING IS DONE where every generated module is there and is newer than everything it is made from: the query
// files and their directory (a file added or taken away), the schema, PSIO's source and command, the build's
// script and this file. After a run the modules are marked made now, also where their content came out the same.
import { execFileSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const here = path.dirname(fileURLToPath(import.meta.url));
const root = path.resolve(here, "../../../..");
const psio = path.join(root, "external/psio/js");
const command = path.join(psio, "tools/pql-prepare.mjs");
const compiler = path.join(psio, "src/pql-prepare.ts");
const packageFile = path.join(psio, "package.json");
const schema = path.join(root, "packages/system/AuthSig/schema.bin");
const prepare = path.join(root, "packages/prepare-page-queries.mjs");
const queries = path.join(here, "src/queries");
const generated = path.join(here, "src/generated");
const tool = path.join(here, ".tmp/pql-tool");

const changed = (file) => fs.statSync(file).mtimeMs;

/** Prepares this package's queries where a generated module is missing or older than what it is made from. Throws, in one sentence, where it cannot. */
export const prepareQueries = async () => {
    if (![compiler, command, packageFile].every((file) => fs.existsSync(file)))
        throw new Error("PSIO's source is not at external/psio/js, and this package's queries cannot be prepared without it: check out the pinned external/psio.");
    const texts = fs
        .readdirSync(queries)
        .filter((name) => name.endsWith(".graphql"))
        .sort();
    const modules = texts.map((name) => path.join(generated, name.replace(/\.graphql$/, ".pql.ts")));
    const sources = fs
        .readdirSync(path.dirname(compiler))
        .filter((name) => name.endsWith(".ts"))
        .map((name) => path.join(path.dirname(compiler), name));
    const madeFrom = [queries, ...texts.map((name) => path.join(queries, name)), schema, ...sources, command, packageFile, prepare, fileURLToPath(import.meta.url)];
    const newest = Math.max(...madeFrom.map(changed));
    if (modules.every((file) => fs.existsSync(file) && changed(file) > newest)) return;

    // PSIO's command and, beside it, its compiler as one file of JavaScript: the layout the command expects, under
    // PSIO's own package file (which says that a `.js` file there is a module).
    fs.mkdirSync(path.join(tool, "tools"), { recursive: true });
    fs.copyFileSync(command, path.join(tool, "tools/pql-prepare.mjs"));
    fs.copyFileSync(packageFile, path.join(tool, "package.json"));
    const { build } = await import("vite").catch(() => {
        throw new Error("vite, which this package has, could not be loaded: run the step as `yarn queries`, not as a bare `node prepare-queries.mjs`.");
    });
    await build({
        configFile: false,
        root: here,
        logLevel: "error",
        publicDir: false,
        build: {
            ssr: compiler,
            outDir: path.join(tool, "dist"),
            emptyOutDir: false,
            minify: false,
            target: "node20",
            rollupOptions: { output: { format: "es", entryFileNames: "pql-prepare.js", inlineDynamicImports: true } },
        },
    });
    try {
        execFileSync(
            process.execPath,
            [prepare, "--tool", path.join(tool, "tools/pql-prepare.mjs"), "--schema", schema, "--queries", queries, "--out", generated, "--stamp", path.join(tool, "queries.stamp")],
            { stdio: "inherit", cwd: here },
        );
    } catch {
        throw new Error("this package's queries were not prepared: what stopped it is said above.");
    }
    const now = new Date();
    for (const file of modules) {
        if (!fs.existsSync(file)) throw new Error(`${path.relative(here, file)} was not made, though the step ran.`);
        fs.utimesSync(file, now, now);
    }
};

/** vitest's own start (vitest.config.mts): the same step, before any test file is loaded. */
export const setup = prepareQueries;

if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url))
    await prepareQueries().catch((e) => {
        console.error(`prepare-queries: ${e?.message ?? e}`);
        process.exit(1);
    });
