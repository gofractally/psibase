// THE QUERY STEP OF THIS PACKAGE, AND THE ONE MAKER OF THE PAGES' PREPARED QUERIES THAT NO BUILD STEP OF THEIR OWN
// MAKES: src/queries/<name>.graphql, prepared against the schema the auth service publishes
// (packages/system/AuthSig/schema.bin), to src/generated/<name>.pql.ts, which the sources import
// (src/auth-record.ts). The generated modules are build outputs, in no checkout.
//
// A SET is the texts asked of one service: a folder of <name>.graphql, the schema THAT service publishes, and the
// folder their modules are made to. A set is a folder because a text is compiled against one schema, and the step
// that prepares a folder reads and clears that folder alone, never a folder inside it. This package has one set
// (`VAULT_SETS`).
//
// THE PAGE HOST (packages/user/Supervisor/ui) IMPORTS src/auth-record.ts, SO IT MAKES THIS PACKAGE'S SET TOO, with
// this file: its own prepare-queries.mjs names this package's set before its own sets and calls `prepareSets`.
// Whichever of the two pages is built or tested first makes src/generated here; the other finds it made. Each works
// in ITS OWN scratch folder (<its folder>/.tmp/pql-tool), so two builds at once share none, and a module whose
// content comes out the same is not written again.
//
// IT RUNS FIRST, BY ITSELF: `yarn queries` is this file, and `yarn test`, `yarn typecheck` and `yarn build` run it
// before anything else (package.json); vitest runs it too, however it is started (vitest.config.mts, `globalSetup`).
// It uses two programs, unchanged: the build's packages/prepare-page-queries.mjs (which a full build also runs for
// the page host's own set of the auth service: web-apps.cmake, psibase_page_queries) and PSIO's command
// external/psio/js/tools/pql-prepare.mjs. The schema file is named in the build line of package.json, so that a
// build starts the page's step when it changes.
//
// THE ONE THING THE TREE DOES NOT HOLD is PSIO's compiler as JavaScript, which PSIO's command imports from beside
// itself (`../dist/pql-prepare.js`): the tree holds its TypeScript. So this makes it, in the scratch folder
// (ignored): one bundle of external/psio/js/src/pql-prepare.ts by vite, which each of the two packages has, and
// PSIO's command copied beside it as it is. Nothing is written under external/psio, and nothing is downloaded.
//
// NOTHING IS DONE where every generated module of every set is there and is newer than everything the sets are made
// from: the query files and their directories (a file added or taken away), the schemas, PSIO's source and command,
// the build's script, this file and the file that called it. Otherwise every set is prepared (a module whose content
// comes out the same is not written again), and after the run the modules are marked made now.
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

/**
 * THIS PACKAGE'S SET: the record of an account as the auth service holds it (src/queries/record.graphql). A set is
 * the schema a service publishes, the folder that holds the texts asked of it (that folder alone), the folder their
 * modules are made to, and the NAME of the step's own mark for the set in the scratch folder of the package that
 * runs the step (the step's scratch for the set is named after it, so no two sets of one run share one).
 * ONE SET FOR src/generated, FROM BOTH PAGES (the page host's list takes this one as it is): two would each remove the other's modules.
 */
export const VAULT_SETS = [
    {
        schema: path.join(root, "packages/system/AuthSig/schema.bin"),
        queries: path.join(here, "src/queries"),
        generated: path.join(here, "src/generated"),
        stamp: "queries-vault.stamp",
    },
];

const changed = (file) => fs.statSync(file).mtimeMs;

/**
 * Prepares the queries of `sets` where a generated module is missing or older than what it is made from. `page`:
 * the folder of the package that runs the step (its scratch is <page>/.tmp/pql-tool). `steps`: the files of that
 * package the list of sets is written in, which the modules are made from too. Throws, in one sentence, where it
 * cannot.
 */
export const prepareSets = async (page, sets, steps = []) => {
    const tool = path.join(page, ".tmp/pql-tool");
    if (![compiler, command, packageFile].every((file) => fs.existsSync(file)))
        throw new Error("PSIO's source is not at external/psio/js, and this package's queries cannot be prepared without it: check out the pinned external/psio.");
    const listed = sets.map((set) => {
        const names = fs
            .readdirSync(set.queries)
            .filter((name) => name.endsWith(".graphql"))
            .sort();
        return { ...set, texts: names.map((name) => path.join(set.queries, name)), modules: names.map((name) => path.join(set.generated, name.replace(/\.graphql$/, ".pql.ts"))) };
    });
    const modules = listed.flatMap((set) => set.modules);
    const sources = fs
        .readdirSync(path.dirname(compiler))
        .filter((name) => name.endsWith(".ts"))
        .map((name) => path.join(path.dirname(compiler), name));
    const madeFrom = [...listed.flatMap((set) => [set.queries, ...set.texts, set.schema]), ...sources, command, packageFile, prepare, fileURLToPath(import.meta.url), ...steps];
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
        root: page,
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
    for (const set of listed)
        try {
            execFileSync(
                process.execPath,
                [prepare, "--tool", path.join(tool, "tools/pql-prepare.mjs"), "--schema", set.schema, "--queries", set.queries, "--out", set.generated, "--stamp", path.join(tool, set.stamp)],
                { stdio: "inherit", cwd: page },
            );
        } catch {
            throw new Error("this package's queries were not prepared: what stopped it is said above.");
        }
    const now = new Date();
    for (const file of modules) {
        if (!fs.existsSync(file)) throw new Error(`${path.relative(page, file)} was not made, though the step ran.`);
        fs.utimesSync(file, now, now);
    }
};

/** This package's own step: its one set, in its own scratch folder. */
export const prepareQueries = () => prepareSets(here, VAULT_SETS);

/** vitest's own start (vitest.config.mts): the same step, before any test file is loaded. */
export const setup = prepareQueries;

if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url))
    await prepareQueries().catch((e) => {
        console.error(`prepare-queries: ${e?.message ?? e}`);
        process.exit(1);
    });
