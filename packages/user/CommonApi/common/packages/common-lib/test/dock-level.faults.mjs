// THE TESTS OF dock-level.test.mjs, WITH FAULTS PLANTED: which tests does each fault turn red, and is there a fault
// for every test?
//
//   node test/dock-level.faults.mjs [a word of a fault's name]        (from this package; Node 22, offline)
//
// A fault here is what a careless edit makes: every function keeps its name and what it takes, and does the wrong
// thing. THE FILES IN `src` ARE NEVER CHANGED: `src` and the test are copied to a scratch folder inside this package,
// the fault is put into the copy of src/dock.ts, and the copy of the test is run there, once for each fault. The text
// a fault changes must stand in the file exactly once: looked at here before anything is run. The scratch folder is
// removed when the run ends, however it ends.
//
// A fault that leaves every test green is a hole in the tests, and a test no fault turns red shows nothing: either is
// printed, and the run fails.
import { spawnSync } from "node:child_process";
import { cpSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const pkg = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const FILE = "src/dock.ts";
const TEST = "test/dock-level.test.mjs";

const HEARD = "    if (!level || !state.hello || state.hello.level === level) return;\n    state.hello.level = level;\n    for (const handler of [...(state.levelHandlers ?? [])]) handler(level);\n";
const ANSWERED = "    if (typeof said.id !== \"number\") return;\n    const asked = state.waiting.get(said.id);\n    if (!asked) return;\n    state.waiting.delete(said.id);\n    asked(said.shown === true";
const SAYS = "asked(said.shown === true ? { shown: true } : { shown: false, why: typeof said.why === \"string\" && said.why ? said.why.slice(0, 40) : \"refused\" });";
const NOBODY = "if (!hello || !deps.inDock() || hello.level === undefined) return { shown: false, why: \"no-dock\" };";
const CALL = "    const id = state.next++;\n    return new Promise<DockImproved>((resolve) => {\n        state.waiting.set(id, resolve);\n        deps.post({ type: \"improve\", id });\n    });";
const FROM_THE_DOCK = "if (event.source !== window.parent || event.origin !== origin) return;";
const LEVEL_SAID = "if (said.type === \"level\") return void (state.inDock && levelHeard(state, (said as { level?: unknown }).level));";
const IMPROVED_SAID = "if (said.type === \"improved\") return void (state.inDock && improvedHeard(improveState(), said as { id?: unknown; shown?: unknown; why?: unknown }));";
const READ = "        return typeof window === \"undefined\" ? undefined : known().hello?.level;";

/** Each: what it is, the text that stands once in src/dock.ts, what takes its place. */
const FAULTS = [
    ["any word is taken for a level", "typeof said === \"string\" && LEVELS.includes(said) ? (said as DockLevel) : undefined", "typeof said === \"string\" ? (said as DockLevel) : undefined"],
    ["whatever spells a level is taken for one", "typeof said === \"string\" && LEVELS.includes(said) ? (said as DockLevel) : undefined", "LEVELS.includes(String(said)) ? (String(said) as DockLevel) : undefined"],
    ["the hello's level is not kept", ", ...(level ? { level } : {}) };", " };"],
    ["the level reads as a browser tab whatever the dock said", READ, READ.replace("known().hello?.level", "(known().hello ? \"web\" : undefined)")],
    ["the level is the hello's first word for ever", READ, READ.replace("known().hello?.level", "((known() as Known & { firstLevel?: DockLevel }).firstLevel ??= known().hello?.level)")],
    ["a change is told and not kept", HEARD, HEARD.replace("    state.hello.level = level;\n", "")],
    ["a change is kept and nobody is told", HEARD, HEARD.replace("    for (const handler of [...(state.levelHandlers ?? [])]) handler(level);\n", "")],
    ["the same level said again is told as a change", HEARD, HEARD.replace(" || state.hello.level === level", "")],
    ["a level said before the hello makes a hello of its own", HEARD, HEARD.replace("if (!level || !state.hello || state.hello.level === level) return;", "if (!level || state.hello?.level === level) return;\n    state.hello ??= { account: null, supervisor: false };")],
    ["a change the dock says is not heard", LEVEL_SAID, "if (said.type === \"level\") return;"],
    ["whoever stopped hearing is still told", "        return () => void handlers.delete(handler);\n    },\n    /**\n     * THE DOCK'S SHEET", "        return () => undefined;\n    },\n    /**\n     * THE DOCK'S SHEET"],
    ["the dock's word is taken from any origin", FROM_THE_DOCK, "if (event.source !== window.parent) return;"],
    ["the dock's word is taken from any window", FROM_THE_DOCK, "if (event.origin !== origin) return;"],
    ["the dock is asked with no number", CALL, CALL.replace("deps.post({ type: \"improve\", id });", "deps.post({ type: \"improve\" });")],
    ["every call has the same number", CALL, CALL.replace("state.next++", "state.next")],
    ["the call is answered before the dock's word", CALL, CALL.replace("        deps.post({ type: \"improve\", id });\n", "        deps.post({ type: \"improve\", id });\n        resolve({ shown: true });\n")],
    ["the dock is asked nothing", CALL, CALL.replace("        deps.post({ type: \"improve\", id });\n", "")],
    ["the dock's answer to the call is not heard", IMPROVED_SAID, "if (said.type === \"improved\") return;"],
    ["an answer with another number answers the call", ANSWERED, ANSWERED.replace("const asked = state.waiting.get(said.id);", "const asked = state.waiting.get(said.id) ?? [...state.waiting.values()][0];")],
    ["a number in words is taken for the number", ANSWERED, ANSWERED.replace("    if (typeof said.id !== \"number\") return;\n    const asked = state.waiting.get(said.id);", "    const asked = state.waiting.get(Number(said.id));")],
    ["an answered call stays waiting", ANSWERED, ANSWERED.replace("    state.waiting.delete(said.id);\n", "")],
    ["anything but a no is \"shown\"", SAYS, SAYS.replace("said.shown === true", "said.shown")],
    ["a reason that is not words is passed on", SAYS, SAYS.replace("typeof said.why === \"string\" && said.why ? said.why.slice(0, 40) : \"refused\"", "(said.why as string)")],
    ["a long reason is not cut", SAYS, SAYS.replace(".slice(0, 40)", "")],
    ["a page that is not in the dock asks all the same", NOBODY, NOBODY.replace("!deps.inDock() || ", "")],
    ["a dock from before the call is asked all the same", NOBODY, NOBODY.replace(" || hello.level === undefined", "")],
    ["with no hello the call throws", NOBODY, NOBODY.replace("!hello || ", "")],
    ["a hello that failed is a rejection", "const hello = await deps.hello().catch(() => null);", "const hello = await deps.hello();"],
];

const source = readFileSync(path.join(pkg, FILE), "utf8");
for (const [name, find, put] of FAULTS) {
    if (source.split(find).length !== 2) throw new Error(`"${name}": the text it changes does not stand exactly once in ${FILE}`);
    if (find === put) throw new Error(`"${name}" changes nothing`);
}
const word = process.argv[2];
const faults = FAULTS.filter(([name]) => !word || name.includes(word));

mkdirSync(path.join(pkg, ".tmp"), { recursive: true });
const scratch = mkdtempSync(path.join(pkg, ".tmp", "dock-level-faults-"));
/** The test's copy, run on the copy of `src` with `text` as its dock.ts: the names of every test, and of those that failed. */
const run = (text) => {
    writeFileSync(path.join(scratch, FILE), text);
    const out = spawnSync(process.execPath, ["--test", "--test-reporter=tap", path.join(scratch, TEST)], { encoding: "utf8", timeout: 60_000 }).stdout ?? "";
    const lines = [...out.matchAll(/^(not ok|ok) \d+ - (.*)$/gm)];
    return { all: lines.map((line) => line[2]), failed: lines.filter((line) => line[1] === "not ok").map((line) => line[2]) };
};
let failed = false;
try {
    cpSync(path.join(pkg, "src"), path.join(scratch, "src"), { recursive: true });
    mkdirSync(path.join(scratch, "test"));
    cpSync(path.join(pkg, TEST), path.join(scratch, TEST));
    const clean = run(source);
    if (!clean.all.length || clean.failed.length) throw new Error(`no fault planted, and the tests are not green: ${clean.failed.join("; ") || "none ran"}`);
    console.log(`no fault planted: every test green (${clean.all.length})`);
    const reddened = new Set();
    for (const [name, find, put] of faults) {
        const now = run(source.replace(find, () => put));
        // (A fault is a wrong line, not a file that no longer loads: with it the same tests run.)
        if (now.all.length !== clean.all.length) throw new Error(`"${name}": with it the tests did not run as they do (${now.all.length} of ${clean.all.length})`);
        const red = now.failed;
        if (!red.length) failed = true;
        console.log(`${red.length ? "RED  " : "GREEN"} ${name}`);
        for (const test of red) {
            reddened.add(test);
            console.log(`        -> ${test}`);
        }
    }
    const never = clean.all.filter((test) => !reddened.has(test));
    if (!word) {
        for (const test of never) console.log(`NO FAULT TURNS RED: ${test}`);
        if (never.length) failed = true;
    }
    console.log(failed ? "some fault left every test green, or some test was turned red by none" : word ? "every planted fault that was run turned a test red" : "every planted fault turned a test red\nevery test was turned red by a planted fault");
} finally {
    rmSync(scratch, { recursive: true, force: true });
}
process.exit(failed ? 1 : 0);
