// THE FAULT RUNS OF THIS FOLDER NEVER TAKE A BUILD THAT FAILED AS BUILT (./fault-build.mjs, the one build step they all
// build by): CHECKED WITHOUT A BUILD OF A PAGE, A BROWSER, A CHAIN OR A NODE. Each run is run itself, in a process of
// its own for each case, with stand-ins for what it builds by and what it walks by. The stand-ins write down what they
// were run for, in the order they were run.
//
// I. THE FAULT RUN OF THE DUMMY-HOOKS PAGE (./mock-faults.mjs, `faultRun`), handed two stand-ins. FOR THE PAGE'S
// BUILD, a script that does what the fault planted in its copy says: writes a page that names that fault; ends with 1
// and says nothing; ends with 3 and says why; is killed; ends with 0 and writes no page. FOR THE WALK, a script that
// reads the page it is given, and turns one check red on the first fault's page and another on the last fault's.
//
//   1. EVERY BUILD ENDS WELL: each fault's own page is walked, each turns its check red, and the run ends with 0;
//   2. ONE BUILD ENDS WITH 1 AND SAYS NOTHING;  3. ONE IS KILLED;  4. ONE ENDS WITH 3 AND SAYS WHY;
//   5. ONE ENDS WITH 0 AND WRITES NO PAGE:
//      the run says NOT BUILT for that fault by name, with how its build ended; NOTHING IS WALKED FOR IT (above all
//      not the page of the fault before it, which is what was walked before this was held); the fault after it is
//      built and walked; and the run ends with 1;
//   6. THE FIRST BUILD OF ALL, with nothing planted, is killed: the run says the page could not be built and how,
//      walks nothing, and ends with 1;
//   7. THE BUILD CANNOT BE STARTED: the run says so, ends with 1, and leaves no scratch folder in the package.
//
// II. THE THREE OTHER FAULT RUNS (./visitor-asks-faults.mjs, ./launcher-chain-faults.mjs,
// ./background-node-faults.mjs), each started as it is, with FAULT_STAND_INS: a made-up tree of one line, made-up
// faults that say what the stand-in is to do, and one stand-in script for what the run builds by, tests by and walks
// by (for the two that walk a chain, the commands they are handed anyway). The same is held of each: a build that
// ends with 1 and says nothing, or is killed, is said by name with how it ended, nothing is walked for it, the fault
// after it is built and walked, and the run ends with 1. And of visitor-asks-faults.mjs, which can look at its page
// and runs tests: a build that ends with 0 and wrote no page is not built (the page of the fault before it is not
// walked); TESTS THAT WERE KILLED, OR ENDED WITH NO REPORT, AND SAID NOTHING are not taken as having said (the fault is
// said NOT RUN, by name); where either happens with nothing planted, the run stops and says which; and where the last
// build of all, with nothing planted again, fails, the run says so and ends with 1.
//
// AND WHAT SUCH A RUN PRINTS CAN NEVER BE SHOWN AS A RUN OF THE FILE'S OWN FAULTS: the first line of every one of
// these runs says, in capitals, that stand-ins are in use and that it is not a run of the file's own faults; and each
// of the three, started with no stand-ins (and nothing to run on: it ends at once with 2), does not say it.
//
//       node e2e/mock-faults.selftest.mjs
// Four cases are run at a time. Its run folder is removed when it ends: passed, failed or told to end; and a scratch
// folder that a run of a case left in the package (where the run is at fault) is removed after that case.
import { spawn } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";

const me = fileURLToPath(import.meta.url);
const here = path.dirname(me);
const pkg = path.join(here, "..");
const SCRATCH = "mock-faults-selftest";

// ------------------------------------------------------------------ one case of I, in a process of its own: the run
const handed = process.argv.find((arg) => arg.startsWith("--stand-in="))?.slice("--stand-in=".length);
if (handed) {
    const { faultRun } = await import("./mock-faults.mjs");
    const { faults, build } = JSON.parse(fs.readFileSync(path.join(handed, "case.json"), "utf8"));
    await faultRun({ faults, walk: path.join(handed, "walk.mjs"), me: "mock-faults.selftest.mjs", scratchName: `${SCRATCH}-${path.basename(handed)}`, build });
    // (The run ends the process itself; a run that came back did not.)
    process.exit(70);
}

// ------------------------------------------------------------------ I: the stand-ins
/** The build: what the fault in its copy says (the first line of the copy's page), or with none planted what the case says. */
const BUILD = `import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
const notes = path.join(path.dirname(fileURLToPath(import.meta.url)), "notes.txt");
const page = fs.readFileSync(path.join(process.env.HOME_MOCK_ROOT, "launcher-mock.html"), "utf8");
const does = /^<!-- stand-in: ([a-z-]+) -->/.exec(page)?.[1] ?? process.env.STAND_IN_FIRST ?? "none";
fs.appendFileSync(notes, \`build \${does}\\n\`);
if (does === "silent") process.exit(1);
if (does === "loud") {
    console.error("the stand-in build says why it failed");
    process.exit(3);
}
if (does === "killed") {
    process.kill(process.pid, "SIGKILL");
    setInterval(() => {}, 1000);
} else if (does !== "no-page") {
    fs.mkdirSync(process.env.HOME_MOCK_OUT, { recursive: true });
    fs.writeFileSync(path.join(process.env.HOME_MOCK_OUT, "index.html"), \`page \${does}\\n\`);
}
`;
/** The walk: two checks; the first is red on the page of the fault "first", the second on the page of the fault "last". */
const WALK = `import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
const notes = path.join(path.dirname(fileURLToPath(import.meta.url)), "notes.txt");
let page = "(no page)";
try {
    page = fs.readFileSync(process.argv[3], "utf8").trim().replace(/^page /, "");
} catch {
    // (No page where the run said one is: written down, and nothing is checked.)
}
fs.appendFileSync(notes, \`walk \${page}\\n\`);
if (page === "(no page)") process.exit(1);
console.log("== part 1");
console.log(\`\${page === "first" ? "FAIL" : "ok  "} stand-in: the first check\`);
console.log(\`\${page === "last" ? "FAIL" : "ok  "} stand-in: the second check\`);
process.exit(page === "first" || page === "last" ? 1 : 0);
`;
/** A fault of a case: one line at the top of the copy's page, which says what the stand-in build is to do. */
const fault = (does) => ({ name: `stand-in: ${does}`, file: "launcher-mock.html", find: "<!doctype html>", put: `<!-- stand-in: ${does} --><!doctype html>` });

// ------------------------------------------------------------------ I: the cases
const RED_FIRST = [/^RED +stand-in: first {2}\(1 of the walk's checks\)\n {3}\* stand-in: the first check$/m, "the first fault turned the first check red"];
const RED_LAST = [/^RED +stand-in: last {2}\(1 of the walk's checks\)\n {3}\* stand-in: the second check$/m, "the last fault turned the second check red"];
const NOT_ALL = [/^NOT ALL: see GREEN, CANNOT PLANT, NOT BUILT and the checks no fault turned red, above$/m, "in its last line that not every fault was run to its end"];
/** A build in the middle that fails: said by name with how it ended, nothing walked for it, the next fault run, and the run ends with 1. */
const oneFails = (name, does, how) => ({
    name,
    faults: ["first", does, "last"],
    status: 1,
    says: [RED_FIRST, [new RegExp(`^NOT BUILT +stand-in: ${does}: ${how}$`, "m"), `NOT BUILT for that fault by name, and that ${how}`], RED_LAST, NOT_ALL],
    notes: ["build none", "walk none", "build first", "walk first", `build ${does}`, "build last", "walk last"],
});
const CASES = [
    {
        name: "every build ends well",
        faults: ["first", "last"],
        status: 0,
        says: [RED_FIRST, RED_LAST, [/^every planted fault turned a check red \(2\)$/m, "in its last line that every fault turned a check red"]],
        notes: ["build none", "walk none", "build first", "walk first", "build last", "walk last"],
    },
    oneFails("a build ends with 1 and says nothing", "silent", "the build ended with 1, and said nothing"),
    oneFails("a build is killed", "killed", "the build was ended by SIGKILL, and said nothing"),
    oneFails("a build ends with 3 and says why", "loud", "the build ended with 3: the stand-in build says why it failed"),
    oneFails("a build ends with 0 and writes no page", "no-page", "the build ended with 0 and wrote no page, and said nothing"),
    {
        name: "the first build of all, with nothing planted, is killed",
        faults: ["first", "last"],
        first: "killed",
        status: 1,
        says: [[/^FAIL the page could not be built from the copy: the build was ended by SIGKILL, and said nothing$/m, "the page could not be built, and that the build was ended by SIGKILL"]],
        notes: ["build killed"],
    },
    {
        name: "the build cannot be started",
        faults: ["first", "last"],
        command: "no-such-build",
        status: 1,
        says: [[/^FAIL the page could not be built from the copy: the build could not be started \(.*ENOENT.*\), and said nothing$/m, "the page could not be built, and that the build could not be started"]],
        noScratch: true,
    },
];

// ------------------------------------------------------------------ II: the stand-in, and the cases
/**
 * ONE SCRIPT FOR EVERYTHING the three other runs start. What it does is said by what is planted in the made-up tree
 * (`const does = "<word>";`; "none": nothing is planted, and then by what the case says of the tests, or of ONE of
 * the builds, with nothing planted: STAND_IN_NONE_BUILD, and STAND_IN_NONE_BUILD_AT for which of them, the first if it
 * is not said). As `yarn.mjs`: the tests (a report with one test, red under the fault "first"; "tests-die": killed, no
 * report; "tests-mute": ended with 1, no report, nothing said) and the page's build (`dist/index.html` in the tree).
 * As `walk.mjs`: the walk of that page. As `do.mjs put | build | walk-launcher | walk-background`: what a run that
 * walks a chain is handed (the "chain" is a file beside this one). A walk's first check is red on what the fault
 * "first" built, its second on "last".
 */
const OTHER = `import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
const self = fileURLToPath(import.meta.url);
const at = path.dirname(self);
const note = (line) => fs.appendFileSync(path.join(at, "notes.txt"), \`\${line}\\n\`);
const planted = /const does = "([a-z-]+)";/.exec(fs.readFileSync(path.join(at, "tree", "src", "main.ts"), "utf8"))[1];
const args = process.argv.slice(2);
const role = path.basename(self) === "yarn.mjs" ? (args[0] === "vitest" ? "tests" : "page") : path.basename(self) === "walk.mjs" ? "walk-visitor" : args[0];
const killed = () => {
    process.kill(process.pid, "SIGKILL");
    setInterval(() => {}, 1000);
};
if (role === "tests") {
    const does = planted === "none" ? (process.env.STAND_IN_NONE_TESTS ?? "none") : planted;
    note(\`tests \${does}\`);
    if (does === "tests-die") killed();
    else if (does === "tests-mute") process.exit(1);
    else {
        const report = args.find((arg) => arg.startsWith("--outputFile=")).slice("--outputFile=".length);
        fs.writeFileSync(report, JSON.stringify({ testResults: [{ name: "/stand-in/src/visitor-asks-wiring.test.ts", assertionResults: [{ fullName: "stand-in: the test", status: does === "first" ? "failed" : "passed" }] }] }));
        process.exit(does === "first" ? 1 : 0);
    }
} else if (role === "page" || role === "put" || role === "build") {
    let does = planted;
    if (planted === "none") {
        // (Which build with nothing planted this is, counted beside this file: the case may say what ONE of them does.)
        fs.appendFileSync(path.join(at, "none-builds.txt"), ".");
        const nth = fs.readFileSync(path.join(at, "none-builds.txt"), "utf8").length;
        does = nth === Number(process.env.STAND_IN_NONE_BUILD_AT ?? 1) ? (process.env.STAND_IN_NONE_BUILD ?? "none") : "none";
    }
    note(\`\${role === "put" ? "put" : "build"} \${does}\`);
    if (does === "silent") process.exit(1);
    if (does === "killed") killed();
    else if (does !== "no-page" && role === "page") {
        fs.mkdirSync(path.join(at, "tree", "dist"), { recursive: true });
        fs.writeFileSync(path.join(at, "tree", "dist", "index.html"), \`page \${does}\\n\`);
    } else if (role === "put") fs.writeFileSync(path.join(at, "chain.txt"), \`page \${does}\\n\`);
} else {
    let page = "(no page)";
    try {
        page = fs.readFileSync(role === "walk-visitor" ? path.join(args[1], "index.html") : path.join(at, "chain.txt"), "utf8").trim().replace(/^page /, "");
    } catch {
        // (No page where the run said one is: written down, and nothing is checked.)
    }
    note(\`walk \${page}\`);
    if (page === "(no page)") process.exit(1);
    const checks = [{ red: page === "first", words: "the first check" }, { red: page === "last", words: "the second check" }];
    const reds = checks.filter((check) => check.red).length;
    if (role === "walk-background") {
        for (const [n, check] of checks.entries()) console.log(\`\${check.red ? "FAIL" : "ok  "} [stand-in] \${check.red ? 3 : n + 1}. \${check.words}\`);
        console.log(\`home background node walk chromium: \${checks.length - reds} passed, \${reds} failed\`);
    } else {
        console.log("== part 1");
        for (const check of checks) console.log(\`\${check.red ? "FAIL" : "ok  "} stand-in: \${check.words}\`);
        if (role === "walk-launcher") console.log(\`stand-in walk: \${checks.length - reds} ok, \${reds} FAIL; ended\`);
    }
    process.exit(reds ? 1 : 0);
}
`;
/** A fault of a case of II: the one line of the made-up tree says what the stand-in is to do. (`step`: where background-node-faults.mjs is told the walk turns red.) */
const made = (does) => ({ name: `${does}: a stand-in fault`, file: "src/main.ts", find: 'const does = "none";', put: `const does = "${does}";`, step: 3 });
/** How each of the three is started on a case's folder. */
const node = JSON.stringify(process.execPath);
const RUNS = {
    "visitor-asks-faults.mjs": (at) => ({ args: ["chromium"], env: {} }),
    "launcher-chain-faults.mjs": (at) => ({ args: [], env: { FAULT_PUT: `${node} ${JSON.stringify(path.join(at, "do.mjs"))} put`, FAULT_WALK: `${node} ${JSON.stringify(path.join(at, "do.mjs"))} walk-launcher` } }),
    "background-node-faults.mjs": (at) => ({ args: [], env: { FAULT_PUT: `${node} ${JSON.stringify(path.join(at, "do.mjs"))} put`, FAULT_WALK: `${node} ${JSON.stringify(path.join(at, "do.mjs"))} walk-background`, FAULT_BUILD: `${node} ${JSON.stringify(path.join(at, "do.mjs"))} build` } }),
};
const VISITOR = "visitor-asks-faults.mjs";
const LAUNCHER = "launcher-chain-faults.mjs";
const BACKGROUND = "background-node-faults.mjs";
/** What the run of visitor-asks-faults.mjs says of a fault that was run, and of one that was not. */
const SEEN_FIRST = [/^TESTS RED +\/ WALK RED +first: a stand-in fault {2}\(\d+ s\)\n {3}t stand-in: the test\n {3}\* stand-in: the first check$/m, "the first fault turned the test and the walk's first check red"];
const SEEN_LAST = [/^TESTS GREEN \/ WALK RED +last: a stand-in fault {2}\(\d+ s\)\n {3}\* stand-in: the second check$/m, "the last fault turned the walk's second check red"];
const notRun = (does, why) => [new RegExp(`^NOT RUN +${does}: a stand-in fault: ${why}$`, "m"), `NOT RUN for that fault by name, and that ${why}`];
const notBuilt = (does, why) => [new RegExp(`^NOT BUILT +${does}: a stand-in fault: ${why}$`, "m"), `NOT BUILT for that fault by name, and that ${why}`];
const ONE_WRONG = [/^1 WRONG \(3 of 3 faults; /m, "in its last line that one fault was not seen as said"];
/** The page's and the tests' order under visitor-asks-faults.mjs where every fault is run: with nothing planted, each fault, and the page built again at the end. */
const visitorNotes = (...faults) => ["tests none", "build none", "walk none", ...faults.flat(), "build none"];
const chainNotes = (...faults) => ["put none", "walk none", ...faults.flat(), "put none"];
/** The first line of a run that is handed stand-ins: both things said, and no small letter in it. */
const STAND_INS_SAID = /^[^a-z]*STAND-INS ARE IN USE[^a-z]*NOT A RUN OF THIS FILE'S OWN FAULTS[^a-z]*$/;
const OTHERS = [
    // ---- visitor-asks-faults.mjs: it builds a page it can look at, and runs tests ----
    {
        run: VISITOR,
        name: "every build ends well",
        faults: ["first", "last"],
        status: 0,
        says: [SEEN_FIRST, SEEN_LAST, [/^every fault was seen as said, and every test and every check has a fault that turns it red \(2 of 2 faults; /m, "in its last line that every fault was seen"]],
        notes: visitorNotes(["tests first", "build first", "walk first"], ["tests last", "build last", "walk last"]),
    },
    {
        run: VISITOR,
        name: "a build ends with 1 and says nothing",
        faults: ["first", "silent", "last"],
        status: 1,
        says: [SEEN_FIRST, notRun("silent", "the build ended with 1, and said nothing"), SEEN_LAST, ONE_WRONG],
        notes: visitorNotes(["tests first", "build first", "walk first"], ["tests silent", "build silent"], ["tests last", "build last", "walk last"]),
    },
    {
        run: VISITOR,
        name: "a build ends with 0 and writes no page",
        faults: ["first", "no-page", "last"],
        status: 1,
        says: [SEEN_FIRST, notRun("no-page", "the build ended with 0 and wrote no page, and said nothing"), SEEN_LAST, ONE_WRONG],
        notes: visitorNotes(["tests first", "build first", "walk first"], ["tests no-page", "build no-page"], ["tests last", "build last", "walk last"]),
    },
    {
        run: VISITOR,
        name: "the tests are killed and say nothing",
        faults: ["first", "tests-die", "last"],
        status: 1,
        says: [SEEN_FIRST, notRun("tests-die", "the run of the tests was ended by SIGKILL, and said nothing"), SEEN_LAST, ONE_WRONG],
        notes: visitorNotes(["tests first", "build first", "walk first"], ["tests tests-die", "build tests-die"], ["tests last", "build last", "walk last"]),
    },
    {
        run: VISITOR,
        name: "the tests end with 1, say nothing and leave no report",
        faults: ["first", "tests-mute", "last"],
        status: 1,
        says: [SEEN_FIRST, notRun("tests-mute", "the run of the tests ended with 1 and left no report that can be read, and said nothing"), SEEN_LAST, ONE_WRONG],
        notes: visitorNotes(["tests first", "build first", "walk first"], ["tests tests-mute", "build tests-mute"], ["tests last", "build last", "walk last"]),
    },
    {
        run: VISITOR,
        name: "the first build of all, with nothing planted, ends with 1 and says nothing",
        faults: ["first", "last"],
        env: { STAND_IN_NONE_BUILD: "silent" },
        status: 1,
        says: [[/^STOPPED: the page could not be built: the build ended with 1, and said nothing$/m, "it stopped: the page could not be built, and that the build ended with 1 and said nothing"]],
        notes: ["tests none", "build silent", "build none"],
    },
    {
        run: VISITOR,
        name: "the last build of all, with nothing planted again, ends with 1 and says nothing",
        faults: ["first", "last"],
        env: { STAND_IN_NONE_BUILD: "silent", STAND_IN_NONE_BUILD_AT: "2" },
        status: 1,
        says: [[/; the page could NOT be built again: the build ended with 1, and said nothing$/m, "at its end that the page could not be built again, and that the build ended with 1 and said nothing"], [/^1 WRONG \(2 of 2 faults; /m, "in its last line that one thing was wrong"]],
        notes: ["tests none", "build none", "walk none", "tests first", "build first", "walk first", "tests last", "build last", "walk last", "build silent"],
    },
    {
        run: VISITOR,
        name: "the tests are killed with nothing planted",
        faults: ["first", "last"],
        env: { STAND_IN_NONE_TESTS: "tests-die" },
        status: 1,
        says: [[/^STOPPED: the tests are not green with no fault planted: the run of the tests was ended by SIGKILL, and said nothing$/m, "it stopped: the tests are not green, and that their run was ended by SIGKILL and said nothing"]],
        notes: ["tests tests-die", "build none"],
    },
    // ---- launcher-chain-faults.mjs: it is handed the command that builds and puts on a chain ----
    {
        run: LAUNCHER,
        name: "every build ends well",
        faults: ["first", "last"],
        status: 0,
        says: [
            [/^RED +first: a stand-in fault\n {3}stand-in: the first check$/m, "the first fault turned the first check red"],
            [/^RED +last: a stand-in fault\n {3}stand-in: the second check$/m, "the last fault turned the second check red"],
            [/^every planted fault turned the walk red \(2\)$/m, "that every fault turned the walk red"],
        ],
        notes: chainNotes(["put first", "walk first"], ["put last", "walk last"]),
    },
    {
        run: LAUNCHER,
        name: "a build ends with 1 and says nothing",
        faults: ["first", "silent", "last"],
        status: 1,
        says: [notBuilt("silent", "the build ended with 1, and said nothing"), [/^RED +last: a stand-in fault\n {3}stand-in: the second check$/m, "the last fault turned the second check red"], [/^1 of 3 faults were NOT seen by the walk$/m, "that one fault was not seen"]],
        notes: chainNotes(["put first", "walk first"], ["put silent"], ["put last", "walk last"]),
    },
    {
        run: LAUNCHER,
        name: "a build is killed",
        faults: ["first", "killed", "last"],
        status: 1,
        // (The command is a line for the shell: a shell that stays to wait for it says 137 where the command was killed.)
        says: [notBuilt("killed", "the build (was ended by SIGKILL|ended with 137).*"), [/^RED +last: a stand-in fault\n {3}stand-in: the second check$/m, "the last fault turned the second check red"]],
        notes: chainNotes(["put first", "walk first"], ["put killed"], ["put last", "walk last"]),
    },
    // ---- background-node-faults.mjs: the same, and a way of its own that only builds ----
    {
        run: BACKGROUND,
        name: "every build ends well",
        faults: ["first", "last"],
        status: 0,
        says: [
            [/^RED AT ITS STEP 3 +first: a stand-in fault\n {3}\[stand-in\] 3\. the first check$/m, "the first fault turned the walk red at its step"],
            [/^RED AT ITS STEP 3 +last: a stand-in fault\n {3}\[stand-in\] 3\. the second check$/m, "the last fault turned the walk red at its step"],
            [/^every planted fault turned the walk red at its step \(2\)$/m, "that every fault turned the walk red at its step"],
        ],
        notes: chainNotes(["put first", "walk first"], ["put last", "walk last"]),
    },
    {
        run: BACKGROUND,
        name: "a build ends with 1 and says nothing",
        faults: ["first", "silent", "last"],
        status: 1,
        says: [notBuilt("silent", "the build ended with 1, and said nothing"), [/^RED AT ITS STEP 3 +last: a stand-in fault\n {3}\[stand-in\] 3\. the second check$/m, "the last fault turned the walk red at its step"], [/^1 of 3 faults were NOT seen by the walk at their step$/m, "that one fault was not seen"]],
        notes: chainNotes(["put first", "walk first"], ["put silent"], ["put last", "walk last"]),
    },
    {
        run: BACKGROUND,
        name: "only built (--build), and a build ends with 1 and says nothing",
        faults: ["silent", "first"],
        args: ["--build"],
        status: 1,
        says: [notBuilt("silent", "the build ended with 1, and said nothing"), [/^built +first: a stand-in fault$/m, "the fault after it is built"], [/^1 of 2 faults were NOT built$/m, "that one fault was not built"]],
        notes: ["build silent", "build first", "build none"],
    },
    // ---- each of the three, handed no stand-ins (and nothing else: it says how it is started, and ends) ----
    ...[VISITOR, LAUNCHER, BACKGROUND].map((run) => ({ run, name: "started with no stand-ins", bare: true, faults: [], says: [] })),
];

// ------------------------------------------------------------------ run
const folder = fs.mkdtempSync(path.join(os.tmpdir(), `${SCRATCH}-`));
const tidy = () => fs.rmSync(folder, { recursive: true, force: true });
/** The cases' runs that are running now. */
const running = new Set();
for (const [signal, number] of [["SIGINT", 2], ["SIGTERM", 15], ["SIGHUP", 1]])
    process.on(signal, () => {
        for (const child of running) child.kill("SIGKILL");
        tidy();
        process.exit(128 + number);
    });
/** A case's run, to its end: what it printed, and how it ended. (Not by fault-build.mjs: that is what is checked.) */
const runOf = (argv, env) =>
    new Promise((done) => {
        const child = spawn(process.execPath, argv, { cwd: pkg, env, stdio: ["ignore", "pipe", "pipe"] });
        running.add(child);
        let out = "";
        child.stdout.on("data", (chunk) => (out += chunk));
        child.stderr.on("data", (chunk) => (out += chunk));
        const tooLong = setTimeout(() => child.kill("SIGKILL"), 120_000);
        child.on("close", (status, signal) => {
            clearTimeout(tooLong);
            running.delete(child);
            done({ out, status, signal });
        });
    });
/** The scratch folders in the package that are a case of I's (the run of each case names its own after the case). */
const scratches = (n) => (fs.existsSync(path.join(pkg, ".tmp")) ? fs.readdirSync(path.join(pkg, ".tmp")).filter((name) => name.startsWith(`${SCRATCH}-case-${n}-`)) : []);
/** A case's checks: how its run ended, what it said, and what the stand-ins wrote down. `lines`: what the case says of them. */
const held = (label, one, ran, at, lines) => {
    const notes = fs.readFileSync(path.join(at, "notes.txt"), "utf8").split("\n").filter(Boolean);
    const check = (ok, what, found) => void lines.push(ok ? `ok   ${label}: ${what}` : `FAIL ${label}: ${what}\n        found: ${typeof found === "string" ? found.trim().split("\n").join("\n               ") : JSON.stringify(found)}`);
    if (one.status !== undefined) check(ran.status === one.status, `the run ends with ${one.status}`, { status: ran.status, signal: ran.signal });
    for (const [says, what] of one.says) check(says.test(ran.out), `the run says ${what}`, ran.out);
    if (one.notes) check(JSON.stringify(notes) === JSON.stringify(one.notes), `what was built and what was walked, in order: ${one.notes.join(", ")}`, notes);
    return check;
};
/** A case of I: the fault run of the dummy-hooks page, handed the two stand-ins. */
const first = async (one, n) => {
    const at = path.join(folder, `case-${n}`);
    fs.mkdirSync(at);
    fs.writeFileSync(path.join(at, "build.mjs"), BUILD);
    fs.writeFileSync(path.join(at, "walk.mjs"), WALK);
    fs.writeFileSync(path.join(at, "notes.txt"), "");
    fs.writeFileSync(path.join(at, "case.json"), JSON.stringify({ faults: one.faults.map(fault), build: one.command ? { command: path.join(at, one.command), argv: [] } : { command: process.execPath, argv: [path.join(at, "build.mjs")] } }));
    const before = scratches(n);
    const ran = await runOf([me, "chromium", `--stand-in=${at}`], { ...process.env, ...(one.first ? { STAND_IN_FIRST: one.first } : {}) });
    const lines = [];
    const check = held(`${n}. ${one.name}`, one, ran, at, lines);
    const left = scratches(n).filter((name) => !before.includes(name));
    if (one.noScratch) check(left.length === 0, "the run left no scratch folder in the package", left);
    // (What a run of this case left there all the same is this check's to take away: nothing of it stays.)
    for (const name of left) fs.rmSync(path.join(pkg, ".tmp", name), { recursive: true, force: true });
    return lines;
};
/** A case of II: one of the three other runs, started as it is on a made-up tree. */
const other = async (one, n) => {
    const at = path.join(folder, `case-${n}`);
    fs.mkdirSync(path.join(at, "tree", "src"), { recursive: true });
    // (The made-up tree: the two files visitor-asks-faults.mjs keeps and puts back; the faults are planted in the first.)
    fs.writeFileSync(path.join(at, "tree", "src", "main.ts"), '// A stand-in for a source file.\nconst does = "none";\n');
    fs.writeFileSync(path.join(at, "tree", "src", "arrive.ts"), "// A stand-in for a source file.\n");
    for (const name of ["yarn.mjs", "walk.mjs", "do.mjs"]) fs.writeFileSync(path.join(at, name), OTHER);
    fs.writeFileSync(path.join(at, "faults.json"), JSON.stringify(one.faults.map(made)));
    fs.writeFileSync(path.join(at, "notes.txt"), "");
    const how = RUNS[one.run](at);
    // (Nothing of the machine's own way of running these reaches a case: what a run is handed is all said here.)
    const env = Object.fromEntries(Object.entries(process.env).filter(([name]) => !name.startsWith("FAULT_") && !name.startsWith("STAND_IN_")));
    const ran = await runOf([path.join(here, one.run), ...how.args, ...(one.args ?? [])], one.bare ? env : { ...env, FAULT_TREE: path.join(at, "tree"), FAULT_STAND_INS: at, ...how.env, ...one.env });
    const lines = [];
    const check = held(`${n}. ${one.run}, ${one.name}`, one, ran, at, lines);
    const firstLine = ran.out.split("\n")[0];
    if (one.bare) check(ran.status === 2 && !/stand-ins are in use/i.test(ran.out), "the run ends at once with 2, and does not say that stand-ins are in use", { status: ran.status, firstLine });
    else check(STAND_INS_SAID.test(firstLine), "the run's first line says, in capitals, that stand-ins are in use and that it is not a run of the file's own faults", firstLine);
    return lines;
};
// (FOUR CASES AT A TIME, each in a folder of its own; what they say is said in the cases' order when all have ended.)
const cases = [...CASES.map((one, n) => () => first(one, n + 1)), ...OTHERS.map((one, n) => () => other(one, CASES.length + n + 1))];
const said = cases.map(() => undefined);
let next = 0;
const worker = async () => {
    while (next < cases.length) {
        const mine = next++;
        said[mine] = await cases[mine]().catch((error) => [`FAIL ${mine + 1}. the case could not be run: ${String(error?.stack ?? error)}`]);
    }
};
try {
    await Promise.all(Array.from({ length: 4 }, worker));
} finally {
    tidy();
}
const lines = said.flat();
for (const line of lines) console.log(line);
const bad = lines.filter((line) => line.startsWith("FAIL ")).length;
console.log(bad ? `\n${bad} RED` : `\nall ok (${cases.length} cases)`);
process.exit(bad ? 1 : 0);
