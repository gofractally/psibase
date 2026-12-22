// UNIT TESTS, WITH FAULTS PLANTED: which tests does each fault turn red, and is there a fault for every test? The
// engine of the lists beside it (*.faults.mjs), which hand in their faults and the tests each is held against.
//
//   node src/<one of them> [a part's name] [a word of a fault's name]      (from packages/user/Home/ui; Node 22, offline)
//
// A fault here is what a careless edit makes: every function keeps its name and what it takes, and does the wrong
// thing. THE FILES IN `src` ARE NEVER CHANGED, and none is copied: the tests are run where they are, once for each
// fault, with the fault put into the one file as it is loaded for that run (a configuration of this run's own, written
// to a scratch folder inside this package, takes the package's own and adds that one step). A part may be ANOTHER
// PACKAGE's (`pkg`): its tests are run there, with that package's configuration, the same way. The text a fault changes
// must stand in its file exactly once: looked at here, in the file itself, before the run. The scratch folder is
// removed when the run ends, however it ends.
//
// A fault that leaves every test green is a hole in the tests, and a test no fault turns red shows nothing: either is
// printed, and the run fails.
import { spawnSync } from "node:child_process";
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const here = path.dirname(fileURLToPath(import.meta.url));
const pkg = path.resolve(here, "..");

/**
 * `sets`: the parts, each `{ name, tests, faults, held? }`: the test files a part's faults are held against, and its
 * faults, each `[what it is, the file, the text that stands once in it, what takes its place]`. `held`: where the
 * part's faults are a piece's and its test file holds more than that piece, the tests of the file that ARE the
 * piece's, by their names (the others are run, and a fault may turn them red, but a fault is not asked for each of
 * them here). `pkg`: the package the part's tests and files are in, from this one (none: this one).
 * `scratchName`: the scratch folder's name begins with it.
 */
export function unitFaultRun({ sets: SETS, scratchName }) {
    const [only, word] = process.argv.slice(2);
    const sets = SETS.filter((set) => !only || only === "all" || set.name === only);
    if (!sets.length) throw new Error(`no such part: ${only} (${SETS.map((set) => set.name).join(", ")}, or all)`);

    mkdirSync(path.join(pkg, ".tmp"), { recursive: true });
    const PREFIX = path.join(pkg, ".tmp", `${scratchName}-`);
    const scratch = mkdtempSync(PREFIX);
    const clean = () => {
        // (Only this run's own folder, made above.)
        if (scratch.startsWith(PREFIX) && scratch.length > PREFIX.length) rmSync(scratch, { recursive: true, force: true });
    };
    for (const signal of ["SIGINT", "SIGTERM", "SIGHUP"]) process.on(signal, () => (clean(), process.exit(130)));

    /** The package a part is of. */
    const pkgOf = (set) => (set.pkg ? path.resolve(pkg, set.pkg) : pkg);
    /** This run's own configuration of a package's tests: the package's, and the fault put into its file as that file is loaded. */
    const configs = new Map();
    const configOf = (of) => {
        if (configs.has(of)) return configs.get(of);
        const config = path.join(scratch, `vitest-${configs.size}.config.mts`);
        configs.set(of, config);
        writeFileSync(config, configText(of));
        return config;
    };
    const configText = (of) =>
        `import { defineConfig, mergeConfig } from "vitest/config";
    import base from ${JSON.stringify(path.join(of, "vitest.config.mts"))};
    const fault: { file: string; find: string; put: string } | null = JSON.parse(process.env.HOME_PLANTED_FAULT ?? "null");
    export default mergeConfig(
        base,
        defineConfig({
            root: ${JSON.stringify(of)},
            plugins: fault
                ? [
                      {
                          name: "planted-fault",
                          enforce: "pre",
                          transform(code: string, id: string) {
                              if (id.split("?")[0] !== fault.file) return null;
                              if (code.split(fault.find).length !== 2) throw new Error("the text to change does not stand once in the file as it is loaded");
                              return { code: code.replace(fault.find, () => fault.put), map: null };
                          },
                      },
                  ]
                : [],
        }),
    );
    `;
    /** The tests of a part, run once: with `fault` planted, or as they are. Each test by its whole name: all, and those that are not green. */
    const run = (set, fault, n) => {
        const report = path.join(scratch, `report-${set.name}-${n}.json`);
        const ran = spawnSync("yarn", ["vitest", "run", "--config", configOf(pkgOf(set)), "--maxWorkers=2", "--minWorkers=1", "--reporter=json", `--outputFile=${report}`, ...set.tests], {
            cwd: pkgOf(set),
            encoding: "utf8",
            timeout: 300_000,
            maxBuffer: 64 * 1024 * 1024,
            env: { ...process.env, YARN_ENABLE_NETWORK: "0", HOME_PLANTED_FAULT: fault ? JSON.stringify(fault) : "null" },
        });
        if (ran.error) throw ran.error;
        let files;
        try {
            files = JSON.parse(readFileSync(report, "utf8")).testResults;
        } catch {
            throw new Error(`the tests did not run:\n${ran.stdout}\n${ran.stderr}`);
        }
        if (files.length !== set.tests.length) throw new Error(`${set.tests.join(", ")}: ${files.length} of the files were run:\n${ran.stderr}`);
        // (A fault that keeps a file from loading turns every test of it red: that is no fault a test saw.)
        const broken = files.find((file) => !file.assertionResults.length);
        const tests = files.flatMap((file) => file.assertionResults.map((test) => ({ name: `${path.basename(file.name)}: ${test.fullName}`, green: test.status === "passed" })));
        return { broken: broken ? String(broken.message ?? "") : undefined, every: tests.map((test) => test.name), failed: tests.filter((test) => !test.green).map((test) => test.name) };
    };

    let holes = 0;
    let planted = 0;
    /** The tests no planted fault has turned red: a test that stays here shows nothing. */
    const idle = [];
    try {
        for (const set of sets) {
            const sound = run(set, null, 0);
            if (sound.broken !== undefined) throw new Error(`${set.tests.join(", ")} does not load before any fault is planted:\n${sound.broken}`);
            if (sound.failed.length) throw new Error(`${set.tests.join(", ")} is red before any fault is planted: ${sound.failed.join("; ")}`);
            const twice = sound.every.filter((name, at) => sound.every.indexOf(name) !== at);
            if (twice.length) throw new Error(`two tests have the same name, and a red could not be told to be the one or the other: ${twice.join("; ")}`);
            console.log(`\n${set.name}  (${set.tests.join(", ")})\nno fault planted: every test green\n`);
            let left = sound.every.filter((name) => !set.held || set.held.test(name));
            if (set.held && !left.length) throw new Error(`${set.name}: no test of ${set.tests.join(", ")} has a name that this part holds`);
            const chosen = set.faults.filter(([what]) => !word || what.includes(word));
            chosen.forEach(([what, file, find, put], at) => {
                const text = readFileSync(path.join(pkgOf(set), file), "utf8");
                const times = text.split(find).length - 1;
                if (times !== 1) throw new Error(`"${what}": the text to change is in ${file} ${times} times, not once:\n${find}`);
                if (find === put) throw new Error(`"${what}": the fault changes nothing`);
                const { failed, broken } = run(set, { file: path.join(pkgOf(set), file), find, put }, at + 1);
                if (broken !== undefined) throw new Error(`"${what}": with this fault a file of the tests does not load:\n${broken}`);
                planted++;
                if (!failed.length) holes++;
                left = left.filter((name) => !failed.includes(name));
                console.log(`${failed.length ? "RED  " : "GREEN"} ${what}`);
                for (const name of failed) console.log(`        -> ${name}`);
            });
            if (!word) idle.push(...left);
        }
    } finally {
        clean();
    }
    console.log(holes ? `\n${holes} FAULT(S) NO TEST SAW` : `\nevery planted fault turned a test red`);
    if (word) console.log(`(only the faults called "${word}" were planted: the tests are not held against them)`);
    else console.log(idle.length ? `${idle.length} TEST(S) NO PLANTED FAULT TURNED RED:\n${idle.map((name) => `        ${name}`).join("\n")}` : "every test was turned red by a planted fault");
    process.exit(holes || idle.length ? 1 : 0);
}
