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
// A BUILD THAT FAILED IS NEVER TAKEN AS BUILT (`unbuilt`, below): one that ends with anything but 0, one that is
// ended by a signal (this run's own limit among them) and one that cannot be started, WHETHER OR NOT IT SAID
// ANYTHING; and one that ends with 0 and wrote no page. The page's folder is emptied before each build, so the page
// that is walked under a fault was written by the build made for that fault, never by one before it. A fault whose
// page is not built is said by name (NOT BUILT, and how its build ended), nothing is walked for it, the faults after
// it are run, and the run ends with 1. Held by mock-faults.selftest.mjs, which hands in a stand-in for the build and
// one for the walk.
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
 * WHY A BUILD IS NOT TAKEN AS BUILT; null where it is. BUILT: the command ended by itself with 0, and the page is
 * there. Whatever else has a reason, AND THE REASON IS NEVER EMPTY, whatever the build did or did not say. `made`:
 * how the command ended (`status`; the `signal` that ended it; `error`: it could not be started) and what it
 * printed (`out`).
 */
export const unbuilt = (made, pageThere) => {
    const said = made.out.trim().split("\n").slice(-6).join(" | ");
    const how = made.error ? `could not be started (${made.error})` : made.signal ? `was ended by ${made.signal}` : made.status !== 0 ? `ended with ${made.status}` : pageThere ? null : "ended with 0 and wrote no page";
    return how === null ? null : `the build ${how}${said ? `: ${said}` : ", and said nothing"}`;
};

/**
 * `faults`: each `{ name, file, find, put }` (`find` stands exactly once in `file`; `put` takes its place), and
 * `unseen` where it is said that the walk cannot see it: the reason, or `{ <engine>: the reason }` where that is so
 * in one engine only. Such a fault is planted all the same, and what it did is said. `also`: the same fault's lines
 * in OTHER files, each `{ file, find, put }` (where two lines each hold what the check looks at, and the fault is
 * that neither does). `walk`: the walk's file in this folder, run as
 * `node <walk> <engine> <page> none`. `me`: the file that was started, for the usage line. `scratchName`: the
 * scratch folder's name begins with it. `build`: A STAND-IN FOR THE PAGE'S BUILD, `{ command, argv }`, handed in by
 * mock-faults.selftest.mjs and by nobody else: it is run as the page's build is (HOME_MOCK_ROOT: the copy of the
 * sources; HOME_MOCK_OUT: the folder its page, `index.html`, is to be written to).
 */
export async function faultRun({ faults: FAULTS, walk: WALK, me, scratchName, build: BUILD = { command: "yarn", argv: ["vite", "build", "--config", "vite.mock.config.mts", "--logLevel", "error"] } }) {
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

    /** A command of this run's own, to its end: what it printed, and how it ended (`signal`: what ended it, this run's limit among them; `error`: it could not be started). */
    const run = (command, argv, env, limit) =>
        new Promise((done) => {
            const child = spawn(command, argv, { cwd: pkg, env: { ...process.env, ...env }, stdio: ["ignore", "pipe", "pipe"] });
            running.add(child);
            let out = "";
            let error;
            child.stdout.on("data", (chunk) => (out += chunk));
            child.stderr.on("data", (chunk) => (out += chunk));
            const tooLong = setTimeout(() => child.kill("SIGKILL"), limit);
            child.on("error", (failed) => (error = String(failed?.message ?? failed)));
            child.on("close", (status, signal) => {
                clearTimeout(tooLong);
                running.delete(child);
                done({ out, status, signal, error });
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
        cpSync(path.join(pkg, "launcher-mock.html"), path.join(root, "launcher-mock.html"));
        cpSync(path.join(pkg, "src"), path.join(root, "src"), { recursive: true });
        return { root, page };
    };
    /** The page built from a copy as the copy is now. Null: built; else why it is not taken as built (`unbuilt`). */
    const build = async ({ root, page }) => {
        // (The page's folder is this run's own, in its scratch. It is emptied first: a page that is there when the
        // build has ended was written by THIS build, and a build that wrote none leaves none to be walked.)
        rmSync(path.dirname(page), { recursive: true, force: true });
        const made = await run(BUILD.command, BUILD.argv, { HOME_MOCK_ROOT: root, HOME_MOCK_OUT: path.dirname(page) }, 180_000);
        return unbuilt(made, existsSync(page));
    };
    /** The walk on a copy's page: its green checks, and its reds in order (`first`: the first red of its part of the walk). */
    const walk = async ({ page }) => {
        const ran = await run(process.execPath, [path.resolve(here, WALK), engine, page, "none"], STOP ? { WALK_STOP: "1" } : { WALK_STOP: "" }, 330_000);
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
        return { ok, red, status: ran.status };
    };

    let wrong = 0;
    try {
        // ---- no fault planted: every check is green, and no two checks have the same words ----
        const first = copy(0);
        const notBuilt = await build(first);
        if (notBuilt !== null) throw new Error(`the page could not be built from the copy: ${notBuilt}`);
        const whole = await walk(first);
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
                // (The copy's own text: what is worked on in the package meanwhile is not in this run.)
                const changes = [fault, ...(fault.also ?? [])].map((change) => {
                    const at = path.join(made.root, change.file);
                    const text = readFileSync(at, "utf8");
                    return { ...change, at, text, times: text.split(change.find).length - 1 };
                });
                const off = changes.find((change) => change.times !== 1);
                if (off) {
                    wrong++;
                    said.set(fault, `CANNOT PLANT  ${fault.name}: its line stands ${off.times} times in ${off.file}`);
                    continue;
                }
                for (const change of changes) writeFileSync(change.at, change.text.replace(change.find, () => change.put));
                try {
                    const failed = await build(made);
                    if (failed !== null) {
                        wrong++;
                        said.set(fault, `NOT BUILT     ${fault.name}: ${failed}`);
                        continue;
                    }
                    const got = await walk(made);
                    const reds = got.red.map((red) => ({ ...red, check: checkOf(red.words) }));
                    const checks = reds.filter((red) => red.check);
                    for (const red of checks) if (!proof.get(red.check).some((had) => had.fault === fault.name)) proof.get(red.check).push({ fault: fault.name, first: red.first, unseen: Boolean(unseenOf(fault)) });
                    const lines = reds.map((red) => `   ${red.first ? "*" : " "} ${red.check ?? `(${red.words})`}`).join("\n");
                    if (unseenOf(fault)) said.set(fault, `${reds.length ? "RED          " : "NOT SEEN     "} ${fault.name} (said to be unseen here: ${unseenOf(fault)})${reds.length ? `\n${lines}` : ""}`);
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
        console.log(wrong ? `\nNOT ALL: see GREEN, CANNOT PLANT, NOT BUILT and the checks no fault turned red, above` : `\nevery planted fault turned a check red (${unseen})`);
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
