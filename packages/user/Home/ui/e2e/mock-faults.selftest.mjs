// THE FAULT RUN OF THE DUMMY-HOOKS PAGE (./mock-faults.mjs) NEVER TAKES A BUILD THAT FAILED AS BUILT: CHECKED WITHOUT
// A BUILD OF THE PAGE OR A BROWSER. The run itself is run (`faultRun`, in a process of its own for each case) with
// two stand-ins it is handed. FOR THE PAGE'S BUILD, a script that does what the fault planted in its copy says:
// writes a page that names that fault; ends with 1 and says nothing; ends with 3 and says why; is killed; ends with
// 0 and writes no page. FOR THE WALK, a script that reads the page it is given, and turns one check red on the first
// fault's page and another on the last fault's. Both write down what they were run for, in the order they were run.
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
//       node e2e/mock-faults.selftest.mjs
// Its run folder is removed when it ends: passed, failed or told to end; and a scratch folder that a run of a case
// left in the package (where the run is at fault) is removed after that case.
import { spawnSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";

const me = fileURLToPath(import.meta.url);
const pkg = path.join(path.dirname(me), "..");
const SCRATCH = "mock-faults-selftest";

// ------------------------------------------------------------------ one case, in a process of its own: the run
const handed = process.argv.find((arg) => arg.startsWith("--stand-in="))?.slice("--stand-in=".length);
if (handed) {
    const { faultRun } = await import("./mock-faults.mjs");
    const { faults, build } = JSON.parse(fs.readFileSync(path.join(handed, "case.json"), "utf8"));
    await faultRun({ faults, walk: path.join(handed, "walk.mjs"), me: "mock-faults.selftest.mjs", scratchName: SCRATCH, build });
    // (The run ends the process itself; a run that came back did not.)
    process.exit(70);
}

// ------------------------------------------------------------------ the stand-ins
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

// ------------------------------------------------------------------ the cases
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

// ------------------------------------------------------------------ run
const folder = fs.mkdtempSync(path.join(os.tmpdir(), `${SCRATCH}-`));
const tidy = () => fs.rmSync(folder, { recursive: true, force: true });
for (const [signal, number] of [["SIGINT", 2], ["SIGTERM", 15], ["SIGHUP", 1]])
    process.on(signal, () => {
        tidy();
        process.exit(128 + number);
    });
/** The run's scratch folders that are in the package now. */
const scratches = () => (fs.existsSync(path.join(pkg, ".tmp")) ? fs.readdirSync(path.join(pkg, ".tmp")).filter((name) => name.startsWith(`${SCRATCH}-`)) : []);
let bad = 0;
try {
    for (const [n, one] of CASES.entries()) {
        const at = path.join(folder, `case-${n + 1}`);
        fs.mkdirSync(at);
        fs.writeFileSync(path.join(at, "build.mjs"), BUILD);
        fs.writeFileSync(path.join(at, "walk.mjs"), WALK);
        fs.writeFileSync(path.join(at, "notes.txt"), "");
        fs.writeFileSync(path.join(at, "case.json"), JSON.stringify({ faults: one.faults.map(fault), build: one.command ? { command: path.join(at, one.command), argv: [] } : { command: process.execPath, argv: [path.join(at, "build.mjs")] } }));
        const before = scratches();
        const ran = spawnSync(process.execPath, [me, "chromium", `--stand-in=${at}`], { cwd: pkg, encoding: "utf8", timeout: 120_000, env: { ...process.env, ...(one.first ? { STAND_IN_FIRST: one.first } : {}) } });
        const out = `${ran.stdout ?? ""}${ran.stderr ?? ""}`;
        const notes = fs.readFileSync(path.join(at, "notes.txt"), "utf8").split("\n").filter(Boolean);
        const check = (ok, what, found) => {
            if (ok) return void console.log(`ok   ${n + 1}. ${one.name}: ${what}`);
            bad++;
            console.log(`FAIL ${n + 1}. ${one.name}: ${what}\n        found: ${typeof found === "string" ? found.trim().split("\n").join("\n               ") : JSON.stringify(found)}`);
        };
        if (one.status !== undefined) check(ran.status === one.status, `the run ends with ${one.status}`, { status: ran.status, signal: ran.signal });
        for (const [says, what] of one.says) check(says.test(out), `the run says ${what}`, out);
        if (one.notes) check(JSON.stringify(notes) === JSON.stringify(one.notes), `what was built and what was walked, in order: ${one.notes.join(", ")}`, notes);
        const left = scratches().filter((name) => !before.includes(name));
        if (one.noScratch) check(left.length === 0, "the run left no scratch folder in the package", left);
        // (What a run of this case left there all the same is this check's to take away: nothing of it stays.)
        for (const name of left) fs.rmSync(path.join(pkg, ".tmp", name), { recursive: true, force: true });
    }
} finally {
    tidy();
}
console.log(bad ? `\n${bad} RED` : `\nall ok (${CASES.length} cases)`);
process.exit(bad ? 1 : 0);
