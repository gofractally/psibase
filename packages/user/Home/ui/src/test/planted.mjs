// Plants faults in a part of the dock, one at a time, and says which tests each turns red (the way of
// ../launcher.faults.mjs and ../open-apps.faults.mjs, for a part whose tests import more than the part itself).
//
// A fault is what a careless edit makes: every function keeps its name and what it takes, and does the wrong thing.
// The part and its tests are copied to a scratch folder of the run's own, inside this package and outside `src` (no
// other run of the suite meets them); each fault is put into a copy of its own; what a copy's tests import from `src`
// besides the part is the tree's own file (the import is written to lead there). ONE run of the tests goes over all the
// copies (two at a time at most), and the folder is removed when the run ends, however it ends. THE FILES IN `src` ARE
// NEVER CHANGED. A fault that leaves every test green is a hole in the tests, and a test no fault turns red shows
// nothing: either is printed and the run fails.
import { spawnSync } from "node:child_process";
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const src = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const pkg = path.resolve(src, "..");

/** The text with every relative import that is not of `own` written to lead from `dir` to where it led from `src`. */
const leading = (text, own, dir) =>
    text.replace(/(from\s+|import\s+|import\()"(\.{1,2}\/[^"]+)"/g, (all, how, to) => {
        if (own.some((file) => to === `./${file.replace(/\.tsx?$/, "")}`)) return all;
        const there = path.relative(dir, path.resolve(src, to)).split(path.sep).join("/");
        return `${how}"${there.startsWith(".") ? there : `./${there}`}"`;
    });

/**
 * `name`: the run's, for its scratch folder. `sets`: the parts, each `{ name, model, tests, faults }`: the file the
 * faults go into, its tests, and the faults as [what goes wrong, the text as it is (there exactly once), the text with
 * the fault]. `only`: one part's name, where only that one is wanted. Ends the process: 0 where every fault turned a
 * test red and every test was turned red by one.
 */
export const plant = (name, sets, only) => {
    const wanted = sets.filter((set) => !only || set.name === only);
    if (!wanted.length) throw new Error(`no such part: ${only} (${sets.map((set) => set.name).join(", ")})`);
    mkdirSync(path.join(pkg, ".tmp"), { recursive: true });
    const PREFIX = path.join(pkg, ".tmp", `${name}-faults-`);
    const scratch = mkdtempSync(PREFIX);
    const clean = () => {
        // (Only this run's own folder, made above.)
        if (scratch.startsWith(PREFIX) && scratch.length > PREFIX.length) rmSync(scratch, { recursive: true, force: true });
    };
    for (const signal of ["SIGINT", "SIGTERM", "SIGHUP"]) process.on(signal, () => (clean(), process.exit(130)));
    const tag = (set, n) => `${set.name}-${String(n).padStart(3, "0")}`;
    let holes = 0;
    /** The tests no planted fault has turned red. */
    const idle = [];
    try {
        for (const set of wanted) {
            const source = readFileSync(path.join(src, set.model), "utf8");
            const tests = readFileSync(path.join(src, set.tests), "utf8");
            // (Copy 000 is the part as it is: every test must be green there.)
            const copies = [
                source,
                ...set.faults.map(([what, as, faulty]) => {
                    const times = source.split(as).length - 1;
                    if (times !== 1) throw new Error(`"${what}": the text to change is in ${set.model} ${times} times, not once:\n${as}`);
                    return source.replace(as, () => faulty);
                }),
            ];
            copies.forEach((model, n) => {
                const dir = path.join(scratch, "src", tag(set, n));
                mkdirSync(dir, { recursive: true });
                const own = [set.model];
                writeFileSync(path.join(dir, set.model), leading(model, own, dir));
                writeFileSync(path.join(dir, set.tests), leading(tests, own, dir));
            });
        }
        const report = path.join(scratch, "report.json");
        const run = spawnSync("yarn", ["vitest", "run", "--config", path.join(pkg, "vitest.config.mts"), "--root", scratch, "--maxWorkers=2", "--minWorkers=1", "--reporter=json", `--outputFile=${report}`], { cwd: pkg, encoding: "utf8", timeout: 600_000, maxBuffer: 64 * 1024 * 1024 });
        if (run.error) throw run.error;
        let results;
        try {
            results = JSON.parse(readFileSync(report, "utf8")).testResults;
        } catch {
            throw new Error(`the tests did not run:\n${run.stdout}\n${run.stderr}`);
        }
        for (const set of wanted) {
            /** The tests of copy `n`, each by its whole name: all of them, and the failed ones with the first line of why. */
            const of = (n) => {
                const file = results.find((one) => path.basename(path.dirname(one.name)) === tag(set, n));
                if (!file) throw new Error(`copy ${tag(set, n)} was not run:\n${run.stderr}`);
                // (A fault that keeps the file from loading is not one a test saw: it is said as such.)
                if (!file.assertionResults.length) return { every: [], failed: [], broken: file.message ?? "" };
                const failed = file.assertionResults.filter((test) => test.status !== "passed");
                return { every: file.assertionResults.map((test) => test.fullName), failed: failed.map((test) => ({ name: test.fullName, why: String(test.failureMessages?.[0] ?? "").split("\n")[0] })) };
            };
            const sound = of(0);
            if (sound.broken !== undefined) throw new Error(`${set.tests} does not load before any fault is planted:\n${sound.broken}`);
            if (sound.failed.length) throw new Error(`${set.tests} is red before any fault is planted: ${sound.failed.map((test) => test.name).join("; ")}`);
            console.log(`\n${set.model}  (${set.tests})\nno fault planted: every test green (${sound.every.length})\n`);
            let left = sound.every.slice();
            set.faults.forEach(([what], at) => {
                const { failed, broken } = of(at + 1);
                if (broken !== undefined) throw new Error(`"${what}": the copy with this fault does not load:\n${broken}`);
                if (!failed.length) holes++;
                left = left.filter((test) => !failed.some((red) => red.name === test));
                console.log(`${failed.length ? "RED  " : "GREEN"} ${what}`);
                for (const red of failed) console.log(`        -> ${red.name}\n           ${red.why}`);
            });
            idle.push(...left.map((test) => `${set.tests}: ${test}`));
        }
    } finally {
        clean();
    }
    console.log(holes ? `\n${holes} FAULT(S) NO TEST SAW` : "\nevery planted fault turned a test red");
    console.log(idle.length ? `${idle.length} TEST(S) NO PLANTED FAULT TURNED RED:\n${idle.map((test) => `        ${test}`).join("\n")}` : "every test was turned red by a planted fault");
    process.exit(holes || idle.length ? 1 : 0);
};
