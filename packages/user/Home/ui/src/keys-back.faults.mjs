// Plants faults, one at a time, in the rule that takes the keyboard back from a frame that stops being shown
// (keys-back.ts), and says which tests of keys-back.test.ts each turns red.
//
//   node src/keys-back.faults.mjs      (from packages/user/Home/ui; Node 22, offline)
//
// A fault here is what a careless edit makes: the function keeps its name and what it takes, and does the wrong
// thing. The rule and its tests are copied to a scratch folder of this run's own, inside this package (so that the
// tests' imports resolve) and outside `src` (so that no other run of the suite meets them); each fault is put into a
// copy of its own, ONE run of the tests goes over all the copies (two at a time at most), and the folder is removed
// when the run ends, however it ends. The files in `src` are never changed. A fault that leaves every test green is a
// hole in the tests, and a test that no fault turns red shows nothing: either is printed and the run fails.
import { spawnSync } from "node:child_process";
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const here = path.dirname(fileURLToPath(import.meta.url));
const pkg = path.resolve(here, "..");

const ASKS = "if (!frame.contains(deps.at())) return;";
const TAKES = "        deps.ground.focus({ preventScroll: true });\n";
const LETS_GO = "        deps.ground.blur();\n";
// ---- the ground made of the stage ----
const ABLE = '        plain.setAttribute("tabindex", "-1");\n';
const PASSES = "        plain.focus(options);\n";
const DROPS = "        plain.blur();\n";
const UNABLE = '        plain.removeAttribute("tabindex");\n';

/** [what goes wrong, the text as it is (it must be there exactly once), the text with the fault]. */
const FAULTS = [
    ["the keyboard is never taken back", ASKS, "return;"],
    ["the ground is given the keyboard whoever has it", ASKS, ""],
    ["the test is turned round: the keyboard is taken from everywhere but the frame", ASKS, "if (frame.contains(deps.at())) return;"],
    ["only the frame itself counts, not what is in it", ASKS, "if ((frame as unknown) !== deps.at()) return;"],
    ["the keyboard is taken from whatever has it, a control of the dock's too", ASKS, "if (deps.at() === null) return;"],
    ["the ground is told to let the keyboard go, and never took it (the frame keeps it)", TAKES, ""],
    ["the ground keeps the keyboard", LETS_GO, ""],
    ["the ground lets go before it takes the keyboard (and so keeps it)", TAKES + LETS_GO, LETS_GO + TAKES],
    ["the view may scroll when the ground takes the keyboard", TAKES, "        deps.ground.focus();\n"],
    ["the ground is given the keyboard twice", TAKES, TAKES + TAKES],
    ["where the keyboard is is asked once, and that answer is used ever after", ASKS, "if (!frame.contains(((globalThis as { first?: { at: N | null } }).first ??= { at: deps.at() }).at)) return;"],
    ["the stage is never made able to take the keyboard", ABLE, ""],
    ["the stage is made a stop of the Tab key", ABLE, '        plain.setAttribute("tabindex", "0");\n'],
    ["the stage is given the keyboard, and not as the ground was given it (the view may scroll)", PASSES, "        plain.focus();\n"],
    ["the stage stays able to take the keyboard: a press on it gives it the keyboard", UNABLE, ""],
    ["the stage is made unable to take the keyboard, and keeps the one it has", DROPS, ""],
];

mkdirSync(path.join(pkg, ".tmp"), { recursive: true });
const PREFIX = path.join(pkg, ".tmp", "keys-back-faults-");
const scratch = mkdtempSync(PREFIX);
const clean = () => {
    // (Only this run's own folder, made above.)
    if (scratch.startsWith(PREFIX) && scratch.length > PREFIX.length) rmSync(scratch, { recursive: true, force: true });
};
for (const signal of ["SIGINT", "SIGTERM", "SIGHUP"]) process.on(signal, () => (clean(), process.exit(130)));

const tag = (n) => `keys-${String(n).padStart(3, "0")}`;
let holes = 0;
let idle = [];
try {
    const source = readFileSync(path.join(here, "keys-back.ts"), "utf8");
    const tests = readFileSync(path.join(here, "keys-back.test.ts"), "utf8");
    // (Copy 000 is the rule as it is: every test must be green there.)
    const copies = [
        source,
        ...FAULTS.map(([what, as, faulty]) => {
            const times = source.split(as).length - 1;
            if (times !== 1) throw new Error(`"${what}": the text to change is in keys-back.ts ${times} times, not once:\n${as}`);
            return source.replace(as, () => faulty);
        }),
    ];
    copies.forEach((rule, n) => {
        // (Under `src`, where this package's own configuration of the tests looks for them.)
        const dir = path.join(scratch, "src", tag(n));
        mkdirSync(dir, { recursive: true });
        writeFileSync(path.join(dir, "keys-back.ts"), rule);
        writeFileSync(path.join(dir, "keys-back.test.ts"), tests);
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
        if (!file) throw new Error(`copy ${tag(n)} was not run:\n${run.stderr}`);
        // (A fault that keeps the file from loading is not a fault a test saw: it is badly made.)
        if (!file.assertionResults.length) return { every: [], failed: [], broken: file.message ?? "(the file did not load)" };
        return { every: file.assertionResults.map((test) => test.fullName), failed: file.assertionResults.filter((test) => test.status !== "passed").map((test) => test.fullName) };
    };
    const sound = of(0);
    if (sound.broken !== undefined) throw new Error(`keys-back.test.ts does not load before any fault is planted:\n${sound.broken}`);
    if (sound.failed.length) throw new Error(`keys-back.test.ts is red before any fault is planted: ${sound.failed.join("; ")}`);
    console.log(`keys-back.ts  (keys-back.test.ts)\nno fault planted: every test green (${sound.every.length})\n`);
    idle = sound.every.slice();
    FAULTS.forEach(([what], at) => {
        const { failed, broken } = of(at + 1);
        if (broken !== undefined) throw new Error(`"${what}": the copy with this fault does not load:\n${broken}`);
        if (!failed.length) holes++;
        idle = idle.filter((name) => !failed.includes(name));
        console.log(`${failed.length ? "RED  " : "GREEN"} ${what}`);
        for (const name of failed) console.log(`        -> ${name}`);
    });
} finally {
    clean();
}
console.log(holes ? `\n${holes} FAULT(S) NO TEST SAW` : `\nevery planted fault turned a test red (${FAULTS.length} faults)`);
console.log(idle.length ? `${idle.length} TEST(S) NO PLANTED FAULT TURNED RED:\n${idle.map((name) => `        ${name}`).join("\n")}` : "every test was turned red by a planted fault");
process.exit(holes || idle.length ? 1 : 0);
