// THE LIBRARY'S BUILD AND THE ROBOTS' PARTS (vite.config.ts, src/robots.ts): the parts are a file of their own
// beside the library, under a name that never changes, and the library asks for that file by that name and only
// when it is asked to. Whatever serves `common-lib.js` serves `robot-parts.js` beside it.
//
// The library's own build is run here, in memory: nothing is written.
import assert from "node:assert/strict";
import path from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";

import { build } from "vite";

const { ROBOT_PARTS } = await import("../src/robot-parts.ts");

const library = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const built = [await build({ root: library, configFile: path.join(library, "vite.config.ts"), logLevel: "silent", build: { write: false } })].flat();
/** The scripts of one build, by the name of the file each is written to. */
const scripts = (ends) => {
    const found = built.map((one) => one.output.filter((file) => file.type === "chunk")).filter((chunks) => chunks.some((chunk) => chunk.isEntry && chunk.fileName.endsWith(ends)));
    assert.equal(found.length, 1, `one build writes a library that ends in ${ends}`);
    return new Map(found[0].map((chunk) => [chunk.fileName, chunk]));
};
/** An outline that is in the parts and nowhere else: where it is, the parts are. */
const OUTLINE = ROBOT_PARTS.body[0].layers[0][1];

test("the ES build writes the library and, beside it, the robots' parts as robot-parts.js: that name, no other file", () => {
    assert.deepEqual([...scripts(".js").keys()].sort(), ["common-lib.js", "robot-parts.js"]);
});

test("the library asks for that file, by that name, and for nothing else; and not until it is asked to", () => {
    const library = scripts(".js").get("common-lib.js");
    assert.deepEqual(library.dynamicImports, ["robot-parts.js"]);
    assert.ok(library.code.includes('import("./robot-parts.js")'), "asked for beside the library itself");
    // Nothing is fetched as the library loads.
    assert.deepEqual(library.imports, []);
    // The parts are not in the library: a page that draws no robot does not carry them.
    assert.ok(!library.code.includes(OUTLINE));
});

test("robot-parts.js holds the parts, whole, and needs nothing else", async () => {
    const parts = scripts(".js").get("robot-parts.js");
    assert.deepEqual([parts.imports, parts.dynamicImports], [[], []]);
    assert.ok(parts.code.includes(OUTLINE));
    // As a page gets them: the file is loaded, and what it gives is the parts.
    const loaded = await import(`data:text/javascript,${encodeURIComponent(parts.code)}`);
    assert.deepEqual(loaded.ROBOT_PARTS, ROBOT_PARTS);
});

test("the UMD build is one file with the parts inside: it fetches nothing", () => {
    const all = scripts(".umd.cjs");
    assert.deepEqual([...all.keys()], ["common-lib.umd.cjs"]);
    const library = all.get("common-lib.umd.cjs");
    assert.deepEqual([library.imports, library.dynamicImports], [[], []]);
    assert.ok(library.code.includes(OUTLINE));
});
