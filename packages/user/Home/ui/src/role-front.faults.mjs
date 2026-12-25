// Plants faults, one at a time, in the rule of what comes in front once a role is taken and in its keeper
// (role-front.ts; gofractally/psibase#2930), and says which tests each turns red (role-front.test.ts).
//
//   node src/role-front.faults.mjs      (from packages/user/Home/ui; Node 22, offline)
//
// A fault here is what a careless edit makes: every function keeps its name and what it takes, and does the wrong
// thing. THE FIRST IS THE RULE AS THE DOCK HAD IT (main.ts `roleChanged`, before): the tests it turns red are what was
// wrong. The file and its tests are copied to a scratch folder of this run's own, inside this package (so that the
// tests' imports resolve) and outside `src` (so that no other run of the suite meets them); each fault is put into a
// copy of its own, ONE run of the tests goes over all the copies (two at a time at most), and the folder is removed
// when the run ends, however it ends. The files in `src` are never changed. A fault that leaves every test green is a
// hole in the tests, and a test no fault turns red shows nothing: either is printed and the run fails.
//
// WHAT THIS CANNOT SHOW: that the dock's page tells the keeper what the person opened, asks it at every change of
// role, and asks it to hold the app that comes back at each of its two waits (main.ts). No test here loads that page:
// it needs a browser, and a walk on a node presses it.
import { spawnSync } from "node:child_process";
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const here = path.dirname(fileURLToPath(import.meta.url));
const pkg = path.resolve(here, "..");
const MODEL = "role-front.ts";
const TESTS = "role-front.test.ts";

const RULE = `    const stands = now.opened ? undefined : now.note;
    if (now.active === undefined) return stands;
    if (now.frames.has(now.active)) return undefined;
    return stands?.app === now.active ? stands : { app: now.active, at: undefined };
`;
const STANDS = "const stands = now.opened ? undefined : now.note;";
const NO_APP = "if (now.active === undefined) return stands;";
const FRAMED = "    if (now.frames.has(now.active)) return undefined;\n";
const LOADS = "return stands?.app === now.active ? stands : { app: now.active, at: undefined };";
const TAKEN = "const taken = openings;";
const HELD = "coming?.app === app && coming.opened === openings ? keeper.note({ app, at }) : undefined";
const COMING = "coming = front && { app: front.app, opened: openings };";

/** [what goes wrong, the text as it is (it must be there exactly once), the text with the fault]. */
const FAULTS = [
    [
        "THE RULE AS IT WAS: the app noted comes back wherever no app is in front, or it is still in front without a frame; what the person opened is not asked",
        RULE,
        "    const { note, active, frames } = now;\n    return note && (!active || (active === note.app && !frames.has(note.app))) ? note : undefined;\n",
    ],
    ["the note stands whatever the person opened since", STANDS, "const stands = now.note;"],
    ["the note stands only where the person DID open something", STANDS, "const stands = now.opened ? now.note : undefined;"],
    ["with no app in front nothing ever comes back (the OK of the notice brings up nothing)", NO_APP, "if (now.active === undefined) return undefined;"],
    ["an app in front whose frame stands is shown again", FRAMED, ""],
    ["whether a frame stands is asked of the app noted, not of the app in front", FRAMED, "    if (now.note && now.frames.has(now.note.app)) return undefined;\n"],
    ["an app in front whose frame went is not loaded", LOADS, "return undefined;"],
    ["the app comes back where it last was, never at the place noted", LOADS, "return { app: now.active, at: undefined };"],
    ["the app noted takes the front from another app whose frame went", LOADS, "return stands ?? { app: now.active, at: undefined };"],
    ["the keeper does not count what the person opens", "openings += 1;", "openings += 0;"],
    ["a note counts what the person opened before it was taken", TAKEN, "const taken = 0;"],
    ["a new note sets the count back: an earlier note no longer knows what was opened since", TAKEN, "openings = 0;\n            const taken = openings;"],
    ["the app in front is read when the note is taken, not when the role is taken", "active: dock.active(), frames: dock.frames,", "active: app, frames: dock.frames,"],
    ["the keeper says that no frame stands", "active: dock.active(), frames: dock.frames,", "active: dock.active(), frames: { has: () => false },"],
    ["the app asked for while the notice is up is not what is noted", "const note = of ?? (app === undefined ? undefined : { app, at: dock.at(app) });", "const note = app === undefined ? undefined : { app, at: dock.at(app) };"],
    ["the place is not noted", "{ app, at: dock.at(app) }", "{ app, at: undefined }"],
    ["the app that comes back is never held where it has to wait: it comes out of the wait over whatever the person opened", HELD, "undefined"],
    ["whatever app the dock shows by itself is held, once a note said that some app comes in front", HELD, "coming ? keeper.note({ app, at }) : undefined"],
    ["the app is held though the person opened something since the note said it comes", HELD, "coming?.app === app ? keeper.note({ app, at }) : undefined"],
    ["the app is held where it last was, not at the place the dock shows it at", HELD, "coming?.app === app && coming.opened === openings ? keeper.note({ app, at: dock.at(app) }) : undefined"],
    ["an app is still coming back after a later note said that nothing comes in front", COMING, "coming = front ? { app: front.app, opened: openings } : coming;"],
    ["what the person had opened is counted from when the note was taken, not from when it said the app comes", COMING, "coming = front && { app: front.app, opened: taken };"],
];

mkdirSync(path.join(pkg, ".tmp"), { recursive: true });
const PREFIX = path.join(pkg, ".tmp", "role-front-faults-");
const scratch = mkdtempSync(PREFIX);
const clean = () => {
    // (Only this run's own folder, made above.)
    if (scratch.startsWith(PREFIX) && scratch.length > PREFIX.length) rmSync(scratch, { recursive: true, force: true });
};
for (const signal of ["SIGINT", "SIGTERM", "SIGHUP"]) process.on(signal, () => (clean(), process.exit(130)));

const tag = (n) => `copy-${String(n).padStart(3, "0")}`;
let holes = 0;
/** The tests no planted fault has turned red: a test that stays here shows nothing. */
let idle = [];
try {
    const source = readFileSync(path.join(here, MODEL), "utf8");
    // (What the tests import beside the file the faults go into is this package's own, read from where it is.)
    const tests = readFileSync(path.join(here, TESTS), "utf8").replace(/from "\.\/(?!role-front")([^"]+)"/g, (_all, name) => `from ${JSON.stringify(path.join(here, name))}`);
    // (Copy 000 is the file as it is: every test must be green there.)
    const copies = [source, ...FAULTS.map(([what, as, faulty]) => {
        const times = source.split(as).length - 1;
        if (times !== 1) throw new Error(`"${what}": the text to change is in ${MODEL} ${times} times, not once:\n${as}`);
        return source.replace(as, () => faulty);
    })];
    copies.forEach((model, n) => {
        const dir = path.join(scratch, "src", tag(n));
        mkdirSync(dir, { recursive: true });
        writeFileSync(path.join(dir, MODEL), model);
        writeFileSync(path.join(dir, TESTS), tests);
    });
    const report = path.join(scratch, "report.json");
    const run = spawnSync("yarn", ["vitest", "run", "--root", scratch, "--maxWorkers=2", "--minWorkers=1", "--reporter=json", `--outputFile=${report}`], { cwd: pkg, encoding: "utf8", timeout: 600_000, maxBuffer: 64 * 1024 * 1024 });
    if (run.error) throw run.error;
    let results;
    try {
        results = JSON.parse(readFileSync(report, "utf8")).testResults;
    } catch {
        throw new Error(`the tests did not run:\n${run.stdout}\n${run.stderr}`);
    }
    /** The tests of copy `n`, each by its whole name: all of them, and the failed ones. */
    const of = (n) => {
        const file = results.find((one) => path.basename(path.dirname(one.name)) === tag(n));
        if (!file) throw new Error(`${tag(n)} was not run:\n${run.stderr}`);
        // (A fault that keeps the file from loading turns every test of it red: that is said as such.)
        if (!file.assertionResults.length) return { every: [], failed: [], broken: file.message ?? "" };
        return { every: file.assertionResults.map((test) => test.fullName), failed: file.assertionResults.filter((test) => test.status !== "passed").map((test) => test.fullName) };
    };
    const sound = of(0);
    if (sound.broken !== undefined) throw new Error(`${TESTS} does not load before any fault is planted:\n${sound.broken}`);
    if (sound.failed.length) throw new Error(`${TESTS} is red before any fault is planted: ${sound.failed.join("; ")}`);
    console.log(`${MODEL}  (${TESTS})\nno fault planted: every test green (${sound.every.length})\n`);
    idle = sound.every.slice();
    FAULTS.forEach(([what], at) => {
        const { failed, broken } = of(at + 1);
        // (A copy that does not load is not a fault a test saw: the fault is badly made.)
        if (broken !== undefined) throw new Error(`"${what}": the copy with this fault does not load:\n${broken}`);
        if (!failed.length) holes++;
        idle = idle.filter((name) => !failed.includes(name));
        console.log(`${failed.length ? "RED  " : "GREEN"} ${what}`);
        for (const name of failed) console.log(`        -> ${name}`);
    });
} finally {
    clean();
}
console.log(holes ? `\n${holes} FAULT(S) NO TEST SAW` : "\nevery planted fault turned a test red");
console.log(idle.length ? `${idle.length} TEST(S) NO PLANTED FAULT TURNED RED:\n${idle.map((name) => `        ${name}`).join("\n")}` : "every test was turned red by a planted fault");
process.exit(holes || idle.length ? 1 : 0);
