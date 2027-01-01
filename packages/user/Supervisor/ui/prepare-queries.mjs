// THE QUERY STEP OF THIS PACKAGE: src/queries/<name>.graphql, prepared against the schema the auth service
// publishes (packages/system/AuthSig/schema.bin), to src/generated/<name>.pql.ts, which the sources import
// (src/auth-record.ts). The generated modules are build outputs, in no checkout.
//
// A QUERY OF ANOTHER SERVICE IS IN A SET OF ITS OWN (`SETS` below): src/queries/<service>/<name>.graphql, prepared
// against the schema THAT service publishes, to src/generated/<service>/<name>.pql.ts. A set is a folder because a
// text is compiled against one schema, and the step that prepares a folder reads and clears that folder alone,
// never a folder inside it: so the auth service's set, directly in src/queries, and the others do not meet.
//
// IT RUNS FIRST, BY ITSELF: `yarn queries` is this file, and `yarn test`, `yarn typecheck` and `yarn build` run it
// before anything else (package.json); vitest runs it too, however it is started (vitest.config.mts, `globalSetup`).
// A full build makes the auth service's set by its own step as well (web-apps.cmake, psibase_page_queries), with
// the same two programs, unchanged: the build's packages/prepare-page-queries.mjs and PSIO's command
// external/psio/js/tools/pql-prepare.mjs. THE OTHER SETS ARE MADE HERE ALONE, which `yarn build` runs first; their
// schema files are named in the build line of package.json, so that a build starts the page's step when one of them
// changes.
//
// THE ONE THING THE TREE DOES NOT HOLD is PSIO's compiler as JavaScript, which PSIO's command imports from beside
// itself (`../dist/pql-prepare.js`): the tree holds its TypeScript. So this makes it, in .tmp/pql-tool (ignored):
// one bundle of external/psio/js/src/pql-prepare.ts by vite, which this package has, and PSIO's command copied
// beside it as it is. Nothing is written under external/psio, and nothing is downloaded.
//
// NOTHING IS DONE where every generated module of every set is there and is newer than everything the sets are made
// from: the query files and their directories (a file added or taken away), the schemas, PSIO's source and command,
// the build's script and this file. Otherwise every set is prepared (a module whose content comes out the same is
// not written again), and after the run the modules are marked made now.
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
const prepare = path.join(root, "packages/prepare-page-queries.mjs");
const tool = path.join(here, ".tmp/pql-tool");

/**
 * THE SETS: the schema a service publishes, the folder under src/queries that holds the texts asked of it (that
 * folder alone; "": src/queries itself) and so the folder under src/generated their modules are made to, and the
 * step's own mark for the set (its scratch folder is named after it, so no two sets share one).
 */
const SETS = [
    { schema: "packages/system/AuthSig/schema.bin", folder: "", stamp: "queries.stamp" },
    { schema: "packages/system/Accounts/schema.bin", folder: "accounts", stamp: "queries-accounts.stamp" },
    { schema: "packages/user/Branding/schema.bin", folder: "branding", stamp: "queries-branding.stamp" },
].map(({ schema, folder, stamp }) => ({
    schema: path.join(root, schema),
    queries: path.join(here, "src/queries", folder),
    generated: path.join(here, "src/generated", folder),
    stamp: path.join(tool, stamp),
}));

const changed = (file) => fs.statSync(file).mtimeMs;

/** Prepares this package's queries where a generated module is missing or older than what it is made from. Throws, in one sentence, where it cannot. */
export const prepareQueries = async () => {
    if (![compiler, command, packageFile].every((file) => fs.existsSync(file)))
        throw new Error("PSIO's source is not at external/psio/js, and this package's queries cannot be prepared without it: check out the pinned external/psio.");
    const sets = SETS.map((set) => {
        const names = fs
            .readdirSync(set.queries)
            .filter((name) => name.endsWith(".graphql"))
            .sort();
        return { ...set, texts: names.map((name) => path.join(set.queries, name)), modules: names.map((name) => path.join(set.generated, name.replace(/\.graphql$/, ".pql.ts"))) };
    });
    const modules = sets.flatMap((set) => set.modules);
    const sources = fs
        .readdirSync(path.dirname(compiler))
        .filter((name) => name.endsWith(".ts"))
        .map((name) => path.join(path.dirname(compiler), name));
    const madeFrom = [...sets.flatMap((set) => [set.queries, ...set.texts, set.schema]), ...sources, command, packageFile, prepare, fileURLToPath(import.meta.url)];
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
    for (const set of sets)
        try {
            execFileSync(
                process.execPath,
                [prepare, "--tool", path.join(tool, "tools/pql-prepare.mjs"), "--schema", set.schema, "--queries", set.queries, "--out", set.generated, "--stamp", set.stamp],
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
