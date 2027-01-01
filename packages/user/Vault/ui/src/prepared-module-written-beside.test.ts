// HOW THE BUILD'S QUERY SCRIPT PUTS A MODULE IN ITS PLACE (packages/prepare-page-queries.mjs): written beside, under
// a name of the process alone, and renamed over. Two pages make the modules of this package's src/generated, each in
// a process of its own (../prepare-queries.mjs), so a reader of a module meets the old one or the new one, whole.
//
// THE SCRIPT IS RUN AS THE BUILD RUNS IT, AS A PROCESS, on a folder of this test's own under the package's scratch
// (.tmp, ignored), made and removed here. THE COMPILER IS STOOD IN FOR: the script's `--tool` is a program of this
// test's own that gives each text back as its module. The package's own tool (.tmp/pql-tool) is not used: it is not
// there where the other page made this package's modules first (../prepare-queries.mjs does nothing then), and what
// is held here is the script's write, which no compiler has a part in.
import { execFileSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";

import { afterEach, beforeEach, expect, it } from "vitest";

const ui = path.resolve(import.meta.dirname, "..");
const script = path.resolve(ui, "../../../prepare-page-queries.mjs");
/** This test's own folder, and what it holds. */
const own = path.join(ui, ".tmp", "prepared-module-written-beside");
const texts = path.join(own, "queries");
const generated = path.join(own, "generated");
const text = path.join(texts, "one.graphql");
const made = path.join(generated, "one.pql.ts");
const tool = path.join(own, "tool.mjs");
const schema = path.join(own, "schema.bin");
const stamp = path.join(own, "step.stamp");

/** The stand-in for the compiler, called as the script calls one (`<schema> <text>... --out-dir <folder>`): each text, as it is, to <name>.pql.ts. */
const TOOL = `import fs from "node:fs";
import path from "node:path";
const given = process.argv.slice(2);
const at = given.indexOf("--out-dir");
for (const file of given.slice(1, at)) fs.copyFileSync(file, path.join(given[at + 1], path.basename(file).replace(/\\.graphql$/, ".pql.ts")));
`;
const FIRST = "query { first }\n";
const SECOND = "query { second, and longer than the first }\n";

const prepare = () => execFileSync(process.execPath, [script, "--tool", tool, "--schema", schema, "--queries", texts, "--out", generated, "--stamp", stamp], { cwd: own, stdio: "pipe" });

beforeEach(() => {
    fs.rmSync(own, { recursive: true, force: true });
    fs.mkdirSync(texts, { recursive: true });
    fs.writeFileSync(tool, TOOL);
    fs.writeFileSync(schema, "");
});
afterEach(() => fs.rmSync(own, { recursive: true, force: true }));

it("a module that differs is renamed over its place: who holds the old module open reads it whole, its place holds the new one, and the folder holds nothing else", () => {
    fs.writeFileSync(text, FIRST);
    prepare();
    expect(fs.readFileSync(made, "utf8")).toBe(FIRST);

    const held = fs.openSync(made, "r");
    try {
        fs.writeFileSync(text, SECOND);
        prepare();
        expect(fs.readFileSync(held, "utf8")).toBe(FIRST);
    } finally {
        fs.closeSync(held);
    }
    expect(fs.readFileSync(made, "utf8")).toBe(SECOND);
    expect(fs.readdirSync(generated)).toEqual(["one.pql.ts"]);
});
