// THE DUMMY-HOOKS PAGE, WITH FAULTS PLANTED: which checks of a walk of that page does each fault turn red, and is
// there a fault for every check? The engine of launcher-faults.mjs and background-faults.mjs, which hand in their
// walk and their faults.
//
//   node e2e/<one of them> <chromium|webkit> [a word of a fault's name, or several: "a|b"] [--jobs=N] [--stop] [--json=<file>]
//
// One fault at a time is planted in a COPY of the page's sources (launcher-mock.html and src/, in a scratch folder
// inside this package's .tmp, so that the packages they import are found as they are from here), the page is built
// from the copy (vite.mock.config.mts, HOME_MOCK_ROOT), and the walk is run on that page. Nothing here changes a
// signature: a fault is a line of the implementation that does the wrong thing. The scratch folder is removed when the
// run ends, however it ends.
//
// THE WALK GOES ON AFTER A CHECK THAT FAILS, and every red is read: so each CHECK is held against the faults, not
// only each fault against the walk. A check that no planted fault turns red shows nothing and is not kept in the
// walk; the run says which those are, and fails. In the lists, `*` marks a red that is the FIRST of its part of the
// walk under that fault (what comes after it in the same browser may only follow from it). --stop: each part ends at
// its first red (WALK_STOP=1), which is quicker and says of a fault only whether the walk sees it.
//
// A check is known by its words without what it measured: the brackets at its end, and whatever a failing check
// says after its words. What the walk says when it cannot press something ("... is not shown") is no check of the
// list: such lines are counted under the fault and held against nothing.
//
// ONE ENGINE A RUN. --jobs=N (4 at most): N copies, each with its own build and its own walk, at a time.
// --json=<file>: what each check was turned red by is written there too (of the faults that were run).
import { spawn } from "node:child_process";
import { cpSync, existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const here = path.dirname(fileURLToPath(import.meta.url));
const pkg = path.join(here, "..");

/**
 * `faults`: each `{ name, file, find, put }` (`find` stands exactly once in `file`; `put` takes its place), and
 * `unseen` where it is said that the walk cannot see it: the reason, or `{ <engine>: the reason }` where that is so
 * in one engine only. Such a fault is planted all the same, and what it did is said. `also`: the same fault's lines
 * elsewhere (another file, or another line of the same), each `{ file, find, put }` (where two lines each hold what
 * the check looks at, and the fault is that neither does). `walk`: the walk's file in this folder, run as
 * `node <walk> <engine> <page> none`. `me`: the file that was started, for the usage line. `scratchName`: the
 * scratch folder's name begins with it. `parts`, on a fault: the parts of the walk it is walked on ("3,4", the walk's
 * WALK_PARTS), where the walk is long and the fault is in what only those parts go through; the whole walk without it.
 *
 * ANOTHER PAGE THAN THE LAUNCHER'S MOCK (Home's own page on the dummy hooks, address-faults.mjs) says what it is built
 * from: `documents`, the page's documents that are copied beside `src`; `config`, the vite config that builds it;
 * `env`, the two names that config reads the copy's folder and the page's folder from.
 *
 * A FAULT IN WHAT THE WALK'S PAGES CARRY BESIDE THE PAGE ITSELF (the shared library's account module, which the made-up
 * apps' pages of address-views.mjs load): the fault (or one of its `also`) says `library: true`, and its `file` is
 * then in `library.folder`. `library`: `{ folder, files, config, built, env }`: the package's folder, what is copied
 * beside its `src` (its build's own config), the vite config that builds the module, where that leaves it under the
 * copy, and the name the walk reads its file from. Such a fault is planted in a COPY of that package's sources too,
 * built from the copy, and walked on the page with no fault in it.
 *
 * A WALK THAT DID NOT RUN TO ITS END AND SAID NO RED LINE (it was not allowed to start, it could not find its page) is
 * neither red nor green: "NOT WALKED", and the run is not whole.
 *
 * FAULTS_MAY_RUN: a command that is run, and waited for however long it takes, before each fault is planted (where a
 * machine has rules of its own for when a build or a walk may start). What it says is not read.
 */
export async function faultRun({ faults: FAULTS, walk: WALK, me, scratchName, documents = ["launcher-mock.html"], config = "vite.mock.config.mts", env: named = { root: "HOME_MOCK_ROOT", out: "HOME_MOCK_OUT" }, library }) {
    const args = process.argv.slice(2);
    const flag = (name) => args.find((arg) => arg === `--${name}` || arg.startsWith(`--${name}=`));
    const [engine, only] = args.filter((arg) => !arg.startsWith("--"));
    const STOP = Boolean(flag("stop"));
    const jobs = Math.min(4, Math.max(1, Number(flag("jobs")?.split("=")[1] ?? 1) || 1));
    const jsonFile = flag("json")?.split("=")[1];
    if (engine !== "chromium" && engine !== "webkit") {
        console.error(`usage: node e2e/${me} <chromium|webkit> [a word of a fault's name, or several: "a|b"] [--jobs=N] [--stop] [--json=<file>]`);
        process.exit(2);
    }

    /** Why a fault is said to be unseen in this engine (nothing: the walk is to see it). */
    const unseenOf = (fault) => (typeof fault.unseen === "string" ? fault.unseen : fault.unseen?.[engine]);
    // (Several parts of names: "a|b".)
    const chosen = only ? FAULTS.filter((fault) => only.split("|").some((part) => fault.name.includes(part))) : FAULTS;
    if (!chosen.length) {
        console.error(`no fault is called "${only}"`);
        process.exit(2);
    }

    mkdirSync(path.join(pkg, ".tmp"), { recursive: true });
    const scratch = mkdtempSync(path.join(pkg, ".tmp", `${scratchName}-`));
    const clean = () => rmSync(scratch, { recursive: true, force: true });
    const running = new Set();
    for (const signal of ["SIGINT", "SIGTERM", "SIGHUP"])
        process.on(signal, () => {
            for (const child of running) child.kill("SIGKILL");
            clean();
            process.exit(130);
        });

    /** A command of this run's own, to its end: what it printed, and how it ended. */
    const run = (command, argv, env, limit) =>
        new Promise((done) => {
            const child = spawn(command, argv, { cwd: pkg, env: { ...process.env, ...env }, stdio: ["ignore", "pipe", "pipe"] });
            running.add(child);
            let out = "";
            child.stdout.on("data", (chunk) => (out += chunk));
            child.stderr.on("data", (chunk) => (out += chunk));
            const tooLong = setTimeout(() => child.kill("SIGKILL"), limit);
            child.on("close", (status) => {
                clearTimeout(tooLong);
                running.delete(child);
                done({ out, status });
            });
        });

    /** A check's words without what it measured: the brackets at its end (whatever stands in them, brackets too). */
    const plain = (line) => {
        const text = line.replace(/\s+/g, " ").trim();
        if (!text.endsWith(")")) return text;
        let depth = 0;
        for (let at = text.length - 1; at > 0; at--) {
            if (text[at] === ")") depth++;
            else if (text[at] === "(" && --depth === 0) return text[at - 1] === " " ? text.slice(0, at).trim() : text;
        }
        return text;
    };
    /** One copy of the sources, and the page built from it. */
    const copy = (n) => {
        const root = path.join(scratch, `case-${n}`);
        const page = path.join(scratch, `page-${n}`, "index.html");
        for (const document of documents) cpSync(path.join(pkg, document), path.join(root, document));
        cpSync(path.join(pkg, "src"), path.join(root, "src"), { recursive: true });
        return { root, page };
    };
    const build = async ({ root, page }) => {
        const made = await run("yarn", ["vite", "build", "--config", config, "--logLevel", "error"], { [named.root]: root, [named.out]: path.dirname(page) }, 180_000);
        return made.status === 0 ? null : made.out.trim().split("\n").slice(-6).join(" | ");
    };
    /** One copy of the library's sources (the header), made when a fault first needs it. */
    const libraryOf = (made) => {
        if (made.lib) return made.lib;
        const root = path.join(scratch, `library-${path.basename(made.root)}`);
        cpSync(path.join(library.folder, "src"), path.join(root, "src"), { recursive: true });
        for (const file of library.files) cpSync(path.join(library.folder, file), path.join(root, file));
        return (made.lib = { root, built: path.join(root, library.built) });
    };
    const buildLibrary = async ({ root, built }) => {
        // (The copy is the build's own root: what the build names its file by is the copy's package file, as in the library's folder.)
        const made = await run("yarn", ["vite", "build", root, "--config", path.join(root, library.config), "--outDir", path.dirname(built), "--logLevel", "error"], {}, 180_000);
        if (made.status === 0 && existsSync(built)) return null;
        return made.out.trim().split("\n").slice(-6).join(" | ") || `the build ended with ${made.status} and left no ${path.relative(root, built)}`;
    };
    /** The walk on a copy's page: its green checks, and its reds in order (`first`: the first red of its part of the walk). */
    const walk = async ({ page }, more = {}) => {
        const ran = await run(process.execPath, [path.join(here, WALK), engine, page, "none"], { ...(STOP ? { WALK_STOP: "1" } : { WALK_STOP: "" }), ...more }, 900_000);
        const ok = [];
        const red = [];
        let clean = true;
        for (const line of ran.out.split("\n")) {
            if (line.startsWith("== part ")) clean = true;
            else if (line.startsWith("ok  ")) ok.push(plain(line.slice(5)));
            else if (line.startsWith("FAIL ")) {
                red.push({ words: plain(line.slice(5)), first: clean });
                clean = false;
            }
        }
        return { ok, red, status: ran.status, last: ran.out.trim().split("\n").slice(-2).join(" | ").slice(0, 300) };
    };

    let wrong = 0;
    try {
        // ---- no fault planted: every check is green, and no two checks have the same words ----
        const first = copy(0);
        const unbuilt = await build(first);
        if (unbuilt) throw new Error(`the page could not be built from the copy: ${unbuilt}`);
        const whole = await walk(first);
        // (A page with no fault in it, for a fault that is in the library alone: `first` is built again for every fault of the page.)
        const plain = FAULTS.some((fault) => [fault, ...(fault.also ?? [])].some((change) => change.library)) ? copy("plain") : undefined;
        if (plain) {
            const not = await build(plain);
            if (not) throw new Error(`the page could not be built from the copy: ${not}`);
        }
        console.log(whole.red.length || whole.status !== 0 ? `no fault planted: NOT GREEN\n   ${whole.red.map((red) => red.words).join("\n   ")}` : `no fault planted: every check green (${whole.ok.length})`);
        if (whole.red.length || whole.status !== 0) throw new Error("the walk is not green with no fault planted: nothing below would say anything");
        const twice = whole.ok.filter((check, n) => whole.ok.indexOf(check) !== n);
        if (twice.length) throw new Error(`two checks of the walk have the same words, and a red could not be told to be the one or the other: ${twice.join(" | ")}`);
        /** The check a red line is: its own words, or the check whose words it begins with (a failing check says more after them). The longest, where several do. */
        const checkOf = (words) => whole.ok.filter((check) => words === check || words.startsWith(`${check} `)).sort((a, b) => b.length - a.length)[0];
        /** check -> the faults that turned it red, each with whether it was the first red of its part. */
        const proof = new Map(whole.ok.map((check) => [check, []]));

        const todo = chosen.slice();
        const said = new Map();
        const one = async (made) => {
            for (let fault = todo.shift(); fault; fault = todo.shift()) {
                if (process.env.FAULTS_MAY_RUN) await run(process.env.FAULTS_MAY_RUN, [], {}, 24 * 3_600_000);
                // (The copy's own text: what is worked on in the package meanwhile is not in this run.)
                const changes = [fault, ...(fault.also ?? [])].map((change) => {
                    const at = path.join(change.library ? libraryOf(made).root : made.root, change.file);
                    const text = readFileSync(at, "utf8");
                    return { ...change, at, text, times: text.split(change.find).length - 1 };
                });
                const off = changes.find((change) => change.times !== 1);
                if (off) {
                    wrong++;
                    said.set(fault, `CANNOT PLANT  ${fault.name}: its line stands ${off.times} times in ${off.file}`);
                    continue;
                }
                // (Each into the file as the one before left it: two lines of one fault may stand in the same file.)
                for (const change of changes) writeFileSync(change.at, readFileSync(change.at, "utf8").replace(change.find, () => change.put));
                try {
                    const inPage = changes.some((change) => !change.library);
                    const inLibrary = changes.some((change) => change.library);
                    const failed = (inPage ? await build(made) : null) ?? (inLibrary ? await buildLibrary(libraryOf(made)) : null);
                    if (failed) {
                        wrong++;
                        said.set(fault, `NOT BUILT     ${fault.name}: ${failed}`);
                        continue;
                    }
                    const got = await walk(inPage ? made : plain, { ...(inLibrary ? { [library.env]: libraryOf(made).built } : {}), ...(fault.parts ? { WALK_PARTS: fault.parts } : {}) });
                    const reds = got.red.map((red) => ({ ...red, check: checkOf(red.words) }));
                    const checks = reds.filter((red) => red.check);
                    for (const red of checks) if (!proof.get(red.check).some((had) => had.fault === fault.name)) proof.get(red.check).push({ fault: fault.name, first: red.first, unseen: Boolean(unseenOf(fault)) });
                    const lines = reds.map((red) => `   ${red.first ? "*" : " "} ${red.check ?? `(${red.words})`}`).join("\n");
                    // (A WALK THAT DID NOT RUN TO ITS END AND SAID NO RED shows nothing of the fault: it is neither red nor green.)
                    if (!reds.length && got.status !== 0) {
                        wrong++;
                        said.set(fault, `NOT WALKED    ${fault.name}: the walk ended with ${got.status} and no red line: ${got.last}`);
                    } else if (unseenOf(fault)) said.set(fault, `${reds.length ? "RED          " : "NOT SEEN     "} ${fault.name} (said to be unseen here: ${unseenOf(fault)})${reds.length ? `\n${lines}` : ""}`);
                    else if (!reds.length) {
                        wrong++;
                        said.set(fault, `GREEN         ${fault.name}`);
                    } else said.set(fault, `RED           ${fault.name}  (${checks.length} of the walk's checks${reds.length > checks.length ? `, and ${reds.length - checks.length} that it could not go on` : ""})\n${lines}`);
                } finally {
                    for (const change of changes) writeFileSync(change.at, change.text);
                    // (Said in the faults' own order: a fault is said when every one before it has been.)
                    for (const next of chosen) {
                        if (!said.has(next)) break;
                        if (said.get(next) !== null) console.log(said.get(next));
                        said.set(next, null);
                    }
                }
            }
        };
        await Promise.all([first, ...Array.from({ length: Math.min(jobs, chosen.length) - 1 }, (_, n) => copy(n + 1))].map(one));
        for (const next of chosen) if (said.get(next)) console.log(said.get(next));

        if (!STOP) {
            // ---- THE TABLE: every check, and a fault that turns it red (one under which it is the first red of its part, where there is one) ----
            const table = whole.ok.map((check) => {
                const by = proof.get(check).filter((had) => !had.unseen);
                return { check, by: by.find((had) => had.first) ?? by[0], faults: by };
            });
            console.log(`\nEACH CHECK, AND A FAULT THAT TURNS IT RED (* the check is the first red of its part under that fault; +n: as many other faults turn it red)`);
            for (const row of table) if (row.by) console.log(`   ${row.check}\n        <- ${row.by.first ? "*" : " "} ${row.by.fault}${row.faults.length > 1 ? `  +${row.faults.length - 1}` : ""}`);
            const never = table.filter((row) => !row.by).map((row) => row.check);
            if (only) console.log(`\n(only the faults called "${only}" were planted: ${never.length} of the ${whole.ok.length} checks were turned red by none of THESE)`);
            else if (never.length) {
                wrong += never.length;
                console.log(`\nCHECKS THAT NO FAULT HERE TURNED RED (${never.length} of ${whole.ok.length}): each shows nothing, and is not kept\n   ${never.join("\n   ")}`);
            } else console.log(`\nevery check of the walk was turned red by a planted fault (${whole.ok.length})`);
            const after = table.filter((row) => row.by && !row.by.first).length;
            console.log(`${table.length - never.length - after} checks are the first red of their part under some fault; ${after} are red only after another red`);
            if (jsonFile) writeFileSync(jsonFile, JSON.stringify({ engine, planted: chosen.map((fault) => fault.name), checks: table }, null, 1));
        }
        const unseen = chosen.filter((fault) => !unseenOf(fault)).length;
        console.log(wrong ? `\nNOT ALL: see GREEN, NOT WALKED, CANNOT PLANT, NOT BUILT and the checks no fault turned red, above` : `\nevery planted fault turned a check red (${unseen})`);
    } catch (error) {
        wrong++;
        console.log(`\nFAIL ${String(error?.message ?? error)}`);
    } finally {
        for (const child of running) child.kill("SIGKILL");
        clean();
    }
    if (existsSync(scratch)) console.log(`NOT REMOVED: ${scratch}`);
    process.exit(wrong ? 1 : 0);
}
