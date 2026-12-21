// Plants faults, one at a time, in what makes Settings show the supervisor's list of outside hosts as it is, and says
// which tests each turns red: the rule (hosts-lines.ts: when the list is read, and that a line the dock itself wrote
// or took back is in it at once), and how the dock's page goes by it (main.ts, read by hosts-lines-wiring.test.ts).
//
//   node src/hosts-lines.faults.mjs [rule|wiring]      (from packages/user/Home/ui; Node 22, offline)
//
// A fault here is what a careless edit makes: every function keeps its name and what it takes, and does the wrong
// thing. Several are the page AS IT WAS before the rule (a line the dock wrote was not kept; after "Remove" the list
// was read again). Each part and its tests are copied to a scratch folder of this run's own, inside this package (so
// that the tests' imports resolve) and outside `src` (so that no other run of the suite meets them); each fault is
// put into a copy of its own, ONE run of the tests goes over all the copies (four at a time at most), and the folder
// is removed when the run ends, however it ends. The files in `src` are never changed. A fault that leaves every test
// green is a hole in the tests, and a test no fault turns red shows nothing: either is printed and the run fails.
import { spawnSync } from "node:child_process";
import { copyFileSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const here = path.dirname(fileURLToPath(import.meta.url));
const pkg = path.resolve(here, "..");

const WANTED = "kept.as !== who || kept.apps !== apps;";
const ASKED = "(kept.as === who ? { ...kept, apps } : { as: who, apps, lines: [], wrote: 0 });";
const OTHERS = "    if (kept.as !== asked.as) return { kept, again: false };\n";
const BEFORE = "    if (kept.wrote !== asked.wrote) return { kept, again: true };\n";
const ADDED = "const lines = kept.lines.some((l) => same(l, line)) ? kept.lines : [...kept.lines, line];";
const ORDER = "at(a.app) - at(b.app) || byText(a.app, b.app) || byText(a.via, b.via) || byText(a.host, b.host)";
const TAKEN = "kept.as === who ? { ...kept, lines: kept.lines.filter((l) => !same(l, line)), wrote: kept.wrote + 1 } : kept;";

/** [what goes wrong, the text as it is (it must be there exactly once), the text with the fault]. */
const RULE_FAULTS = [
    ["the list is not read again for another account", WANTED, "kept.apps !== apps;"],
    ["the list is not read again when the dock has another number of apps", WANTED, "kept.as !== who;"],
    ["the list is read at every draw of Settings", WANTED, "true || kept.as !== who || kept.apps !== apps;"],
    ["while another account's list is on its way, the lines of the account before are shown", ASKED, "({ ...kept, as: who, apps });"],
    ["a read for the same account empties the list until its answer comes", ASKED, "({ as: who, apps, lines: [], wrote: 0 });"],
    ["an answer that comes after the account changed is taken", OTHERS, ""],
    ["an answer that comes after the account changed is asked for again", OTHERS, "    if (kept.as !== asked.as) return { kept, again: true };\n"],
    ["a read that began before the dock wrote a line is taken", BEFORE, ""],
    ["a read that began before the dock wrote a line is dropped, and not made again", BEFORE, "    if (kept.wrote !== asked.wrote) return { kept, again: false };\n"],
    ["a read's answer is not kept", "return { kept: { ...kept, lines }, again: false };", "return { kept, again: false };"],
    ["AS IT WAS: a line the dock wrote is not kept", ADDED, "const lines = kept.lines;"],
    ["a line written again stands twice", ADDED, "const lines = [...kept.lines, line];"],
    ["a line written again loses the time it was first given", ADDED, "const lines = [...kept.lines.filter((l) => !same(l, line)), line];"],
    ["a written line goes to the end of the list", ORDER, "0"],
    ["the apps are in the alphabet's order, not the dock's", ORDER, "byText(a.app, b.app) || byText(a.via, b.via) || byText(a.host, b.host)"],
    ["the plugin is not looked at in the order", ORDER, "at(a.app) - at(b.app) || byText(a.app, b.app) || byText(a.host, b.host)"],
    ["the hosts of one app and plugin are not in order", ORDER, "at(a.app) - at(b.app) || byText(a.app, b.app) || byText(a.via, b.via)"],
    ["a line written for another account is put into this one's list", "    if (kept.as !== who) return kept;\n    const lines", "    const lines"],
    ["a line counts as there when the app has any line through that plugin", "a.app === b.app && a.via === b.via && a.host === b.host;", "a.app === b.app && a.via === b.via;"],
    ["a line the dock wrote is not counted: a read from before it is taken", "byText(a.host, b.host)), wrote: kept.wrote + 1 };", "byText(a.host, b.host)), wrote: kept.wrote };"],
    ["AS IT WAS: a line taken back stays in the list", TAKEN, "kept;"],
    ["a line taken back takes every line of its app", TAKEN, "kept.as === who ? { ...kept, lines: kept.lines.filter((l) => l.app !== line.app), wrote: kept.wrote + 1 } : kept;"],
    ["a line taken back takes the host at every port", TAKEN, 'kept.as === who ? { ...kept, lines: kept.lines.filter((l) => !(l.app === line.app && l.via === line.via && l.host.split(":")[0] === line.host.split(":")[0])), wrote: kept.wrote + 1 } : kept;'],
    ["a line taken back takes the host through every plugin", TAKEN, "kept.as === who ? { ...kept, lines: kept.lines.filter((l) => !(l.app === line.app && l.host === line.host)), wrote: kept.wrote + 1 } : kept;"],
    ["a line taken back for another account is taken from this one's list", TAKEN, "({ ...kept, lines: kept.lines.filter((l) => !same(l, line)), wrote: kept.wrote + 1 });"],
    ["a line the dock took back is not counted: a read from before it is taken", TAKEN, "kept.as === who ? { ...kept, lines: kept.lines.filter((l) => !same(l, line)) } : kept;"],
];

const WROTE = "        if (answer.ok) hostWrote(as, line);\n";
const TOLD = `        tell(want.app, { type: "host-allowed", id: want.id, allowed: answer.ok, ...(answer.ok ? {} : { why: answer.why }) });\n`;
const SHEET = "                    if (answer.ok) hostWrote(as, { app: want.app, via: want.app, host });\n";
const REMOVED = ".then((answer) => void (answer.ok && hostTookBack(as, { app, via, host })));";
const REFUSED = "    if (!yes && who && settings) settings.set({ hostsRefused: withApproval(settings.get().hostsRefused, want.app, want.host) });\n";
const WIRING_FAULTS = [
    ["Settings reads the list once and never again, whatever the account or its apps", "if (linesWanted(hostLines, who, apps.length)) readLines();", "if (hostLines === NO_LINES) readLines();"],
    ["Settings draws the lines read for another account", "const lines = hostLines.as === who ? hostLines.lines : [];", "const lines = hostLines.lines;"],
    ["a read's answer is taken whatever the dock wrote meanwhile", "const read = linesRead(hostLines, asked, all.flat());", "const read = { kept: { ...hostLines, lines: all.flat() }, again: false };"],
    ["a read the rule wants made again is not made", "        if (read.again) return readLines();\n", ""],
    ["a read's answer is kept and Settings is not drawn", "        if (read.again) return readLines();\n        drawPanels();\n", "        if (read.again) return readLines();\n"],
    ["a read begins without the rule: the answer of a read from before a write is taken", "const asked = (hostLines = linesAsked(hostLines, as, apps.length));", "const asked = hostLines;\n    hostLines = linesAsked(hostLines, as, apps.length);\n    void asked;"],
    ['AS IT WAS, "Allow" in the bar: nothing is kept of the line', WROTE, ""],
    ['"Allow" in the bar: the line is shown whatever the supervisor answered', WROTE, "        hostWrote(as, line);\n"],
    ['"Allow" in the bar: the line shown is the host as it was asked, not the line that was sent', "const [as, line] = [who, { app: want.app, via: want.app, host: lineHost(want) }];", "const [as, line] = [who, { app: want.app, via: want.app, host: want.host }];"],
    ['"Allow" in the bar: the app is told before the line is shown', WROTE + TOLD, TOLD + WROTE],
    ['"Allow" in the bar: the line is shown for whoever is in use when the supervisor answers', WROTE, '        if (answer.ok) hostWrote(who ?? "", line);\n'],
    ['AS IT WAS, "Allow" on the sheet: nothing is kept of the lines', SHEET, ""],
    ['"Allow" on the sheet: a line is shown whatever the supervisor answered', SHEET, "                    hostWrote(as, { app: want.app, via: want.app, host });\n"],
    ['"Allow" on the sheet: the lines are shown for whoever is in use when the supervisor answers', SHEET, '                    if (answer.ok) hostWrote(who ?? "", { app: want.app, via: want.app, host });\n'],
    ['AS IT WAS, "Remove": the list is read again from the supervisor', REMOVED, ".then(readLines);"],
    ['"Remove": the line goes from Settings whatever the supervisor answered', REMOVED, ".then(() => hostTookBack(as, { app, via, host }));"],
    ['"Remove": the line is taken from the list of whoever is in use when the supervisor answers', "            const as = who;\n            return void carry.outside(app, \"outside-remove\"", "            const as = \"\";\n            return void carry.outside(app, \"outside-remove\""],
    ["a written line is kept and Settings is not drawn", "apps.map((a) => a.app));\n    drawPanels();\n", "apps.map((a) => a.app));\n"],
    ["a written line is put where the alphabet has its app, not the dock", "{ ...line, at: Date.now() }, apps.map((a) => a.app));", "{ ...line, at: Date.now() }, []);"],
    ["a line taken back is kept as gone and Settings is not drawn", "hostLines = linesWithout(hostLines, as, line);\n    drawPanels();\n", "hostLines = linesWithout(hostLines, as, line);\n"],
    ["the panels are drawn and Settings is not", "    if (settingsPage.up) settingsUi.draw();\n", ""],
    ['AS IT WAS, "Don\'t allow" in the bar: the dock is drawn before the refusal is kept', REFUSED + "    draw();\n", "    draw();\n" + REFUSED],
    ['"Don\'t allow" on the sheet: the refusals are kept and nothing is drawn', "                // (Settings, if it is up, shows them now.)\n                drawPanels();\n", ""],
    ["Settings draws the refusals of a copy taken once, not the settings as they are", "const refused = sorted(settings?.get().hostsRefused);", "const refused = sorted(refusedOnce);"],
];

/** The parts: the file the faults go into, and its tests. */
const SETS = [
    { name: "rule", model: "hosts-lines.ts", tests: "hosts-lines.test.ts", faults: RULE_FAULTS },
    // (main.ts is read by its tests, not loaded: its copy is a text beside them.)
    { name: "wiring", model: "main.ts", tests: "hosts-lines-wiring.test.ts", faults: WIRING_FAULTS },
];
/** `node src/hosts-lines.faults.mjs wiring`: one part only. */
const only = process.argv[2];
const sets = SETS.filter((set) => !only || set.name === only);
if (!sets.length) throw new Error(`no such part: ${only} (${SETS.map((set) => set.name).join(", ")})`);

mkdirSync(path.join(pkg, ".tmp"), { recursive: true });
const PREFIX = path.join(pkg, ".tmp", "hosts-lines-faults-");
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
            copyFileSync(path.join(here, set.tests), path.join(dir, set.tests));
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
        /** The tests of copy `n`, each by its whole name (a name is said twice in a file where a wide window and a phone are held to the same thing): all of them, and the failed ones. */
        const of = (n) => {
            const file = results.find((one) => path.basename(path.dirname(one.name)) === tag(set, n));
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
