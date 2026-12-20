// HOW FAR THE NODE WALK OF THE BADGES GOES (./badges-node-plan.mjs), CHECKED WITHOUT A CHAIN AND WITHOUT A BROWSER,
// and that the walk itself (./badges-node.mjs) goes by it.
//
//   node badges-node-plan.selftest.mjs             the checks
//   node badges-node-plan.selftest.mjs --faults    each fault below is planted in a COPY (of the plan, or of the
//                                                  walk's text) and must turn a check red; and each check must be
//                                                  turned red by one of them
// The copies are files of a folder this run makes, which is removed when it ends.
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

const here = path.dirname(fileURLToPath(import.meta.url));
const PLAN = path.join(here, "badges-node-plan.mjs");
const WALK = path.join(here, "badges-node.mjs");
/** The whole walk's last line, by its shape: its counts, the open lines among them. */
const WHOLE = /: \d+ passed, \d+ failed, \d+ open \(issue \d+\), \d+ s$/;
const SAID = { engine: "chromium", view: "1280x900", passed: 13, failed: 0, opened: 0, issue: "2855", seconds: 30 };

/** Which parts a run begins, of a walk whose parts begin at points 1, 2 and 4. */
const begun = async (plan, env) => {
    const at = [];
    await plan.walkPoints([1, 2, 4].map((from) => ({ from, run: async () => void at.push(from) })), plan.lastPointOf(env)); // prettier-ignore
    return at;
};
const refuses = (plan, value) => {
    try {
        plan.lastPointOf({ [plan.STOP_AFTER]: value });
        return false;
    } catch {
        return true;
    }
};

/** The checks, of a plan (the module) and of the walk's text: each { name, ok }. */
const checksOf = async (plan, walk) => {
    const stopped = { [plan.STOP_AFTER]: "3" };
    const early = plan.lastLine({ ...SAID, until: plan.lastPointOf(stopped) });
    const whole = plan.lastLine({ ...SAID, until: plan.lastPointOf({}) });
    return [
        { name: "the switch not named: every part of the walk is begun", ok: JSON.stringify(await begun(plan, {})) === "[1,2,4]" && JSON.stringify(await begun(plan, { [plan.STOP_AFTER]: "" })) === "[1,2,4]" },
        { name: "STOP_AFTER_POINT=3: points 1 to 3 are walked", ok: (await begun(plan, stopped)).slice(0, 2).join() === "1,2" },
        { name: "STOP_AFTER_POINT=3: point 4's first step is not attempted", ok: !(await begun(plan, stopped)).includes(4) },
        { name: 'STOP_AFTER_POINT=3: the last line says "points 1-3 only"', ok: early.includes("points 1-3 only") && early.includes("13 passed, 0 failed") },
        { name: "STOP_AFTER_POINT=3: the last line is never the whole walk's", ok: !WHOLE.test(early) && !early.includes("open (issue") },
        { name: "STOP_AFTER_POINT=3: what was left out is said: points 4 to 10", ok: String(plan.leftOut(plan.lastPointOf(stopped))).startsWith("points 4 to 10") && plan.leftOut(plan.lastPointOf({})) === null },
        { name: "the switch not named: the last line is the whole walk's, with its open lines", ok: WHOLE.test(whole) && !whole.includes("only") },
        { name: "any other value of the switch is refused", ok: ["4", "0", "2", "10", "x", "1-3", "3 "].every((value) => refuses(plan, value)) },
        // (THE WALK GOES BY THE PLAN: how far is the plan's word of the run's own environment, its parts are begun by
        // the plan, the part of point 4 is one of them, and its last line is the plan's and no other.)
        { name: "the walk asks the plan how far, of its own environment", ok: walk.includes("lastPointOf(process.env)") },
        { name: "the walk's parts are begun by the plan, point 4's among them", ok: /await walkPoints\(\s*\[/.test(walk) && /\{\s*from: 4,\s*run: async \(\) => \{\s*await step\("4\. /.test(walk) },
        { name: "the walk's last line is the plan's, and it writes no other", ok: walk.split("console.log(lastLine(").length === 2 && !/passed, \$\{/.test(walk) },
    ];
};

/** THE FAULTS: each planted in a copy. `in`: the plan or the walk's text; `find` is there exactly once. */
const FAULTS = [
    { name: "the switch stops nothing", in: "plan", find: "until === null || point <= until;", put: "until === null || point <= until || true;" },
    { name: "the switch is not read", in: "plan", find: "    if (said === String(STOP)) return STOP;\n", put: "    if (said === String(STOP)) return null;\n" },
    { name: "with the switch not named the walk ends after point 3", in: "plan", find: '    if (said === undefined || said === "") return null;\n', put: '    if (said === undefined || said === "") return STOP;\n' },
    { name: "the walk ends after point 2", in: "plan", find: "until === null || point <= until;", put: "until === null || point < until - 1;" },
    { name: "a run that ended early has the whole walk's last line", in: "plan", find: "    until === null\n        ? `the apps' badges", put: "    until === null || until > 0\n        ? `the apps' badges" },
    { name: 'a run that ended early does not say "only"', in: "plan", find: ", points 1-${until} only (points", put: " (points" },
    { name: "a run that ended early counts open lines as the whole walk does", in: "plan", find: "${passed} passed, ${failed} failed, ${seconds} s`;", put: "${passed} passed, ${failed} failed, ${opened} open (issue ${issue}), ${seconds} s`;" },
    { name: "what was left out is not said", in: "plan", find: "(until === null ? null : `points ${until + 1} to ${LAST}: ${STOP_AFTER}=${until}`)", put: "(until === null ? null : null)" },
    { name: "the whole walk's last line says that it ended early", in: "plan", find: "${opened} open (issue ${issue}), ${seconds} s`\n", put: "${opened} open (issue ${issue}), only, ${seconds} s`\n" },
    { name: "any value of the switch is taken for 3", in: "plan", find: "    throw new Error(`${STOP_AFTER}=${said}", put: "    if (said) return STOP;\n    throw new Error(`${STOP_AFTER}=${said}" },
    { name: "the walk does not ask the plan how far", in: "walk", find: "lastPointOf(process.env)", put: "lastPointOf({})" },
    { name: "the walk begins point 4 by itself", in: "walk", find: "                    from: 4,\n", put: "                    from: 2,\n" },
    { name: "the walk writes a last line of its own", in: "walk", find: "console.log(lastLine(", put: "console.log(`${counts.ok} passed, ${failed} failed`, lastLine(" },
];

const plain = async () => checksOf(await import(pathToFileURL(PLAN).href), fs.readFileSync(WALK, "utf8"));

if (!process.argv.includes("--faults")) {
    const checks = await plain();
    for (const one of checks) console.log(`${one.ok ? "ok  " : "FAIL"} ${one.name}`);
    const failed = checks.filter((one) => !one.ok).length;
    console.log(`how far the node walk of the badges goes: ${checks.length - failed} passed, ${failed} failed`);
    process.exit(failed ? 1 : 0);
}

// ------------------------------------------------------------------ with faults planted
const base = await plain();
if (base.some((one) => !one.ok)) {
    console.log(`no fault planted: NOT every check is green (${base.filter((one) => !one.ok).map((one) => one.name).join(" | ")})`); // prettier-ignore
    process.exit(1);
}
console.log(`no fault planted: every check green (${base.length})`);
const dir = fs.mkdtempSync(path.join(os.tmpdir(), "badges-node-plan-"));
const texts = { plan: fs.readFileSync(PLAN, "utf8"), walk: fs.readFileSync(WALK, "utf8") };
const turned = new Set();
let bad = 0;
try {
    for (const [n, fault] of FAULTS.entries()) {
        const text = texts[fault.in];
        if (text.split(fault.find).length !== 2) {
            bad += 1;
            console.log(`CANNOT PLANT  ${fault.name}: its place is there ${text.split(fault.find).length - 1} times`);
            continue;
        }
        const planted = text.replace(fault.find, () => fault.put);
        let checks;
        try {
            const file = path.join(dir, `plan-${n}.mjs`);
            if (fault.in === "plan") fs.writeFileSync(file, planted);
            checks = await checksOf(fault.in === "plan" ? await import(pathToFileURL(file).href) : await import(pathToFileURL(PLAN).href), fault.in === "walk" ? planted : texts.walk);
        } catch (e) {
            checks = [{ name: `(the planted copy could not be read: ${String(e?.message ?? e).split("\n")[0]})`, ok: false }];
        }
        const red = checks.filter((one) => !one.ok).map((one) => one.name);
        for (const name of red) turned.add(name);
        if (!red.length) bad += 1;
        console.log(`${red.length ? "RED  " : "GREEN"} ${fault.name}${red.length ? `\n        -> ${red.join("\n        -> ")}` : ""}`);
    }
} finally {
    fs.rmSync(dir, { recursive: true, force: true });
}
const never = base.map((one) => one.name).filter((name) => !turned.has(name));
for (const name of never) console.log(`NO FAULT TURNED RED: ${name}`);
console.log(bad || never.length ? "NOT ALL: see GREEN, CANNOT PLANT and the checks no fault turned red, above" : `every planted fault turned a check red (${FAULTS.length}); every check was turned red by a planted fault (${base.length})`);
process.exit(bad || never.length ? 1 : 0);
