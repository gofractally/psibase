// Prepares the page's queries: node tools/page-queries.mjs
//
// Every site/src/queries/<name>.graphql becomes
// site/src/generated/<name>.pql.ts: the query as the bytes the page sends,
// and the types of its variables and of its answer. They are prepared
// against the schema the client plugin publishes
// (client-plugin/api/schema.bin, which the plugin's own tests hold to what
// the plugin answers), so a query that asks for what the plugin does not
// say ends the build here, in the compiler's words.
//
// Inside the psibase repository CMake does this for a page
// (web-apps.cmake: psio_js and psibase_page_queries). An app that is a
// folder of its own is not built by CMake, so the same three steps are
// here, with the same tools:
//
// 1. PSIO's JavaScript, built. What prepares a query is PSIO's own
//    compiler (external/psio/js of the checkout, the pinned one). A build
//    tree of the checkout has it built ($PSIBASE_BUILD/psio-js); where it
//    has not, it is built here in target/psio-js (`npm ci`, `npm run
//    build`, as PSIO's own instructions say), and built again only when a
//    file of its source differs.
// 2. The run time the page imports, `psio/pql-runtime`, is the yarn
//    workspace packages/psio-pql-runtime of the checkout: its dist/ is
//    copied from that same build (when it differs).
// 3. The queries, prepared: packages/prepare-page-queries.mjs of the
//    checkout, which writes a file only when its content differs.
import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import { cpSync, existsSync, mkdirSync, readFileSync, readdirSync, rmSync, statSync, writeFileSync } from "node:fs";
import { dirname, join, relative, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const root = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const source = resolve(process.env.PSIBASE_SRC ?? join(root, "..", ".."));
const fail = (message) => {
    console.error(`page-queries: ${message}`);
    process.exit(1);
};

// ---- 1. PSIO's JavaScript ----
const built = (dir) => existsSync(join(dir, "tools", "pql-prepare.mjs")) && existsSync(join(dir, "dist", "pql-prepare.js")) && existsSync(join(dir, "dist", "pql-runtime.js"));
const psioSource = join(source, "external", "psio", "js");
const listed = (dir) =>
    readdirSync(dir)
        .sort()
        .flatMap((name) => (statSync(join(dir, name)).isDirectory() ? listed(join(dir, name)) : [join(dir, name)]));
/** What the source is, as one word: the build is this source's while it says the same. */
const sourceIs = () => {
    const hash = createHash("sha256");
    const files = [...listed(join(psioSource, "src")), ...listed(join(psioSource, "tools")), ...["package.json", "package-lock.json", "tsconfig.json"].map((name) => join(psioSource, name))];
    for (const file of files) hash.update(relative(psioSource, file)).update("\0").update(readFileSync(file)).update("\0");
    return hash.digest("hex");
};

let psioJs = process.env.PSIBASE_BUILD ? join(resolve(process.env.PSIBASE_BUILD), "psio-js") : "";
if (!psioJs || !built(psioJs)) {
    if (!existsSync(join(psioSource, "package.json")))
        fail(`${psioSource} is not there.\nSet PSIBASE_SRC to a psibase checkout that has been configured with CMake.`);
    psioJs = join(root, "target", "psio-js");
    const stamp = join(psioJs, ".source");
    const is = sourceIs();
    if (!built(psioJs) || !existsSync(stamp) || readFileSync(stamp, "utf8") !== is) {
        console.log("page-queries: building PSIO's JavaScript (the query compiler and the page's run time)");
        mkdirSync(psioJs, { recursive: true });
        for (const part of ["src", "tools", "dist"]) rmSync(join(psioJs, part), { recursive: true, force: true });
        for (const part of ["src", "tools"]) cpSync(join(psioSource, part), join(psioJs, part), { recursive: true });
        for (const file of ["package.json", "package-lock.json", "tsconfig.json"]) cpSync(join(psioSource, file), join(psioJs, file));
        try {
            execFileSync("npm", ["ci", "--no-audit", "--no-fund"], { cwd: psioJs, stdio: "inherit" });
            execFileSync("npm", ["run", "build"], { cwd: psioJs, stdio: "inherit" });
        } catch (e) {
            process.exit(e.status || 1);
        }
        if (!built(psioJs)) fail(`${psioJs} was not built`);
        writeFileSync(stamp, is);
    }
}

// ---- 2. the run time the page imports ----
const runtime = join(source, "packages", "psio-pql-runtime", "dist");
mkdirSync(runtime, { recursive: true });
for (const file of ["pql-runtime.js", "pql-runtime.js.map", "pql-runtime.d.ts", "pql-errors.js", "pql-errors.js.map", "pql-errors.d.ts"]) {
    const from = readFileSync(join(psioJs, "dist", file));
    const to = join(runtime, file);
    if (!existsSync(to) || !readFileSync(to).equals(from)) writeFileSync(to, from);
}

// ---- 3. the queries ----
const schema = join(root, "client-plugin", "api", "schema.bin");
if (!existsSync(schema) || statSync(schema).size === 0)
    fail(`${schema} is not there. It is written by the plugin's schema test:\n  PSIO_WRITE_FIXTURES=1 cargo test -p ethereum-client-plugin --test schema`);
mkdirSync(join(root, "target"), { recursive: true });
try {
    execFileSync(
        process.execPath,
        [
            join(source, "packages", "prepare-page-queries.mjs"),
            ...["--tool", join(psioJs, "tools", "pql-prepare.mjs")],
            ...["--schema", schema],
            ...["--sdl", join(root, "client-plugin", "api", "schema.graphql")],
            ...["--queries", join(root, "site", "src", "queries")],
            ...["--out", join(root, "site", "src", "generated")],
            ...["--stamp", join(root, "target", "page-queries.stamp")],
        ],
        { cwd: root, stdio: "inherit" },
    );
} catch (e) {
    process.exit(e.status || 1);
}
