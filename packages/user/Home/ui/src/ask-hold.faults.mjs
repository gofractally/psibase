// Plants faults, one at a time, in the rule of when the page of another app's question is drawn and when it takes a
// press or a key (ask-hold.ts), and says which tests each turns red.
//
//   node src/ask-hold.faults.mjs [rule]      (from packages/user/Home/ui; Node 22, offline)
//
// A fault here is what a careless edit makes: every function keeps its name and what it takes, and does the wrong
// thing. Each part, what it imports and its tests are copied to a scratch folder of this run's own, inside this
// package (so that the tests' imports resolve) and outside `src` (so that no other run of the suite meets them); each
// fault is put into a copy of its own, ONE run of the tests goes over all the copies (four at a time at most), and the
// folder is removed when the run ends, however it ends. The files in `src` are never changed. A fault that leaves
// every test green is a hole in the tests, and a test no fault turns red shows nothing: either is printed and the run
// fails. (The form of src/open-apps.faults.mjs.)
import { spawnSync } from "node:child_process";
import { copyFileSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const here = path.dirname(fileURLToPath(import.meta.url));
const pkg = path.resolve(here, "..");

const DRAWN = "if (greetedAt === undefined || height === undefined || changedAt === undefined) return { shown: false, held: true, height, again: undefined };";
const UNLOADED = "if (loadedAt === undefined) return { shown: true, held: true, height, again: undefined };";
const SINCE = "const free = Math.max(loadedAt, greetedAt, changedAt) + sheet.holdMs;";
const ENDS = "return now < free ? { shown: true, held: true, height, again: free } : { shown: true, held: false, height, again: undefined };";
const TAKEN = "if (sheet.gone || tall === undefined || tall === sheet.height) return sheet;";
const CHANGED = "return { ...sheet, height: tall, changedAt: now };";
const LOADED = "(sheet.loadedAt !== undefined ? sheet : { ...sheet, loadedAt: now });";
const GREETED = "(sheet.greetedAt !== undefined ? sheet : { ...sheet, greetedAt: now });";

/** [what goes wrong, the text as it is (it must be there exactly once), the text with the fault]. */
const RULE_FAULTS = [
    ["the page is drawn at its hello, whatever was said of its height", DRAWN, "if (greetedAt === undefined) return { shown: false, held: true, height, again: undefined };\n    if (height === undefined || changedAt === undefined) return { shown: true, held: true, height, again: undefined };"],
    ["a page that is not drawn takes a press", DRAWN, DRAWN.replace("held: true", "held: false")],
    ["a height said before the hello does not count: the page is not drawn", DRAWN, DRAWN.replace("changedAt === undefined)", "changedAt === undefined || changedAt < greetedAt)")],
    ["the page is drawn for a height, before its hello is taken", DRAWN, "if (height === undefined || changedAt === undefined) return { shown: false, held: true, height, again: undefined };\n    if (greetedAt === undefined) return { shown: true, held: true, height, again: undefined };"],
    ["the page is not drawn before its frame's load is heard", UNLOADED, "if (loadedAt === undefined) return { shown: false, held: true, height, again: undefined };"],
    ["the page takes a press without its frame's load having been heard", UNLOADED, "if (loadedAt === undefined) return now < Math.max(greetedAt, changedAt) + sheet.holdMs ? { shown: true, held: true, height, again: Math.max(greetedAt, changedAt) + sheet.holdMs } : { shown: true, held: false, height, again: undefined };"],
    ["the hold is counted from the frame's load alone (the hold of before)", SINCE, "const free = loadedAt + sheet.holdMs;"],
    ["the hold does not count the hello", SINCE, "const free = Math.max(loadedAt, changedAt) + sheet.holdMs;"],
    ["the hold does not count the load", SINCE, "const free = Math.max(greetedAt, changedAt) + sheet.holdMs;"],
    ["the hold is counted from the first of the three, not the last", SINCE, "const free = Math.min(loadedAt, greetedAt, changedAt) + sheet.holdMs;"],
    ["the hold ends a millisecond early", ENDS, ENDS.replace("now < free ?", "now + 1 < free ?")],
    ["the hold lasts a millisecond too long", ENDS, ENDS.replace("now < free ?", "now <= free ?")],
    ["the hold is half as long", SINCE, "const free = Math.max(loadedAt, greetedAt, changedAt) + sheet.holdMs / 2;"],
    ["when to look again is said from now, not from when the sheet last moved", ENDS, ENDS.replace("again: free }", "again: now + sheet.holdMs }")],
    ["when to look again is not said", ENDS, ENDS.replace("again: free }", "again: undefined }")],
    ["a free page is said to be looked at again", ENDS, ENDS.replace("held: false, height, again: undefined }", "held: false, height, again: free }")],
    ["a changed height does not hold the page again", CHANGED, "return { ...sheet, height: tall, changedAt: sheet.changedAt ?? now };"],
    ["a height that changes while the page is held does not start the hold again (counted from the first change)", CHANGED, "return { ...sheet, height: tall, changedAt: sheet.changedAt !== undefined && now < sheet.changedAt + sheet.holdMs ? sheet.changedAt : now };"],
    ["only a taller sheet holds the page again", CHANGED, "return { ...sheet, height: tall, changedAt: sheet.height !== undefined && tall < sheet.height ? (sheet.changedAt ?? now) : now };"],
    ["a changed height holds the page and is not given to the sheet", CHANGED, "return { ...sheet, height: sheet.height ?? tall, changedAt: now };"],
    ["the height the sheet has, said again, holds the page again", TAKEN, "if (sheet.gone || tall === undefined) return sheet;"],
    ["the height is compared as the page said it, not as the sheet has it", TAKEN, "if (sheet.gone || tall === undefined || said === sheet.height) return sheet;"],
    ["what is not a height gives the sheet its least", TAKEN, "if (sheet.gone) return sheet;\n    if (tall === undefined) return sheet.height === undefined ? { ...sheet, height: 160, changedAt: now } : sheet;\n    if (tall === sheet.height) return sheet;"],
    ["what is not a height holds the page again", TAKEN, "if (sheet.gone || tall === sheet.height) return sheet;\n    if (tall === undefined) return sheet.changedAt === undefined ? sheet : { ...sheet, changedAt: now };"],
    ["the height is taken as the page said it, out of the sheet's bounds", "const tall = sheetHeight(said);", "const tall = sheetHeight(said) === undefined ? undefined : (said as number);"],
    ["a load heard again starts the hold again", LOADED, "({ ...sheet, loadedAt: now });"],
    ["a hello heard again starts the hold again", GREETED, "({ ...sheet, greetedAt: now });"],
    ["a page that went elsewhere is drawn again", "if (sheet.gone) return { shown: false, held: true, height, again: undefined };\n", ""],
    ["a page that went elsewhere is not drawn, and takes a press", "if (sheet.gone) return { shown: false, held: true, height, again: undefined };", "if (sheet.gone) return { shown: false, held: false, height, again: undefined };"],
    ["a page that went elsewhere gives the sheet the height it says after", TAKEN, "if (tall === undefined || tall === sheet.height) return sheet;"],
];

/** The parts: the file the faults go into, what it imports from beside it, and its tests. */
const SETS = [{ name: "rule", model: "ask-hold.ts", beside: ["ask-sheet.ts"], tests: "ask-hold.test.ts", faults: RULE_FAULTS }];
/** `node src/ask-hold.faults.mjs rule`: one part only. */
const only = process.argv[2];
const sets = SETS.filter((set) => !only || set.name === only);
if (!sets.length) throw new Error(`no such part: ${only} (${SETS.map((set) => set.name).join(", ")})`);

mkdirSync(path.join(pkg, ".tmp"), { recursive: true });
const PREFIX = path.join(pkg, ".tmp", "ask-hold-faults-");
const scratch = mkdtempSync(PREFIX);
const clean = () => {
    // (Only this run's own folder, made above.)
    if (scratch.startsWith(PREFIX) && scratch.length > PREFIX.length) rmSync(scratch, { recursive: true, force: true });
};
for (const signal of ["SIGINT", "SIGTERM", "SIGHUP"]) process.on(signal, () => (clean(), process.exit(130)));

const tag = (set, n) => `${set.name}-${String(n).padStart(3, "0")}`;
let holes = 0;
/** The tests no planted fault has turned red: a test that stays here shows nothing. */
const idle = [];
try {
    for (const set of sets) {
        const source = readFileSync(path.join(here, set.model), "utf8");
        // (Copy 000 is the part as it is: every test must be green there.)
        const copies = [source, ...set.faults.map(([what, as, faulty]) => {
            const times = source.split(as).length - 1;
            if (times !== 1) throw new Error(`"${what}": the text to change is in ${set.model} ${times} times, not once:\n${as}`);
            return source.replace(as, () => faulty);
        })];
        copies.forEach((model, n) => {
            // (Under `src`, where this package's own configuration of the tests looks for them.)
            const dir = path.join(scratch, "src", tag(set, n));
            mkdirSync(dir, { recursive: true });
            writeFileSync(path.join(dir, set.model), model);
            for (const file of [...set.beside, set.tests]) copyFileSync(path.join(here, file), path.join(dir, file));
        });
    }
    const report = path.join(scratch, "report.json");
    const run = spawnSync("yarn", ["vitest", "run", "--root", scratch, "--maxWorkers=4", "--minWorkers=1", "--reporter=json", `--outputFile=${report}`], { cwd: pkg, encoding: "utf8", timeout: 600_000, maxBuffer: 64 * 1024 * 1024 });
    if (run.error) throw run.error;
    let results;
    try {
        results = JSON.parse(readFileSync(report, "utf8")).testResults;
    } catch {
        throw new Error(`the tests did not run:\n${run.stdout}\n${run.stderr}`);
    }
    for (const set of sets) {
        /** The tests of copy `n`, each by its whole name: all of them, and the failed ones. */
        const of = (n) => {
            const file = results.find((one) => path.basename(path.dirname(one.name)) === tag(set, n) && path.basename(one.name) === set.tests);
            // (A fault that keeps the file from loading turns every test of it red: that is said as such.)
            if (!file) throw new Error(`copy ${tag(set, n)} was not run:\n${run.stderr}`);
            if (!file.assertionResults.length) return { every: [], failed: ["(the file did not load)"], broken: file.message ?? "" };
            return { every: file.assertionResults.map((test) => test.fullName), failed: file.assertionResults.filter((test) => test.status !== "passed").map((test) => test.fullName) };
        };
        const sound = of(0);
        if (sound.broken !== undefined) throw new Error(`${set.tests} does not load before any fault is planted:\n${sound.broken}`);
        if (sound.failed.length) throw new Error(`${set.tests} is red before any fault is planted: ${sound.failed.join("; ")}`);
        console.log(`\n${set.model}  (${set.tests})\nno fault planted: every test green\n`);
        let left = sound.every.slice();
        set.faults.forEach(([what], at) => {
            const { failed, broken } = of(at + 1);
            // (A copy that does not load is not a fault a test saw: the fault is badly made.)
            if (broken !== undefined) throw new Error(`"${what}": the copy with this fault does not load:\n${broken}`);
            if (!failed.length) holes++;
            left = left.filter((name) => !failed.includes(name));
            console.log(`${failed.length ? "RED  " : "GREEN"} ${what}`);
            for (const name of failed) console.log(`        -> ${name}`);
        });
        idle.push(...left.map((name) => `${set.tests}: ${name}`));
    }
} finally {
    clean();
}
console.log(holes ? `\n${holes} FAULT(S) NO TEST SAW` : "\nevery planted fault turned a test red");
console.log(idle.length ? `${idle.length} TEST(S) NO PLANTED FAULT TURNED RED:\n${idle.map((name) => `        ${name}`).join("\n")}` : "every test was turned red by a planted fault");
process.exit(holes || idle.length ? 1 : 0);
