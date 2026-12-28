// keys-back-faults.mjs: FAULTS PLANTED IN "THE KEYBOARD COMES BACK TO THE DOCK WHEN IT STOPS SHOWING AN APP'S FRAME"
// (src/keys-back.ts) AS THE DOCK'S OWN PAGE DOES IT (src/main.ts: `notShown`, `forget`, `draw`, `keyboardTo`), one
// at a time. Under each the dock's page is built and keys-back.mjs walks
// it. It says which checks of the walk each fault turned red, and at the end EVERY CHECK OF THE WALK WITH THE FAULTS
// THAT TURN IT RED. A check that no fault turns red shows nothing: the run says which those are, and fails. (The
// rule's own tests have their faults in src/keys-back.faults.mjs; the mock page's in keys-back-mock-faults.mjs.)
//
// A fault is a change of the sources that leaves every name and signature as it is, and that the build takes. THE
// BUILD BUILDS FROM ITS OWN FOLDER ONLY, so a fault is planted IN PLACE in the tree named by FAULT_TREE (a checkout's
// packages/user/Home/ui; best one that nobody is working in), and each file is put back as it was, byte for byte:
// after each fault, at the end, and when this script is stopped. (Killed outright it puts nothing back: `git status`
// in that tree then shows the planted lines.) AT THE END the page is built once more with nothing planted.
//
//   PLAYWRIGHT_CORE=<a folder that holds node_modules/playwright-core> FAULT_TREE=<a checkout's packages/user/Home/ui> \
//       node e2e/keys-back-faults.mjs <chromium|webkit> [a word of a fault's name, or several: "a|b"]
//
// The walk goes on after a check that fails: every red is read. In the lists, `*` is a check that is the FIRST red of
// its part under that fault (what comes after it in the same browser may only follow from it), and a line in brackets
// is the walk saying it could not go on, which is no check. `unseen`: a fault the walk is said not to see in that
// engine (and why); it is planted all the same, and it is wrong if the walk does see it.
//
// WHY THE SAME FAULT TURNS THE SAME CHECKS RED EACH TIME: the walk reads at the moment the dock stopped drawing a
// frame, before the engine has drawn the page again and tidied up by itself (keys-back.mjs says what each engine
// does then). A reading made later was red in one run and green in the next under the same fault.
//
// WALK_MAY_RUN (see keys-back.mjs) is handed on to each walk as it is; a walk that was not run stops this run.
// It writes the planted lines (put back) and the page's own output folder, and nothing else.
import { spawn } from "node:child_process";
import { existsSync, readFileSync, writeFileSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const here = path.dirname(fileURLToPath(import.meta.url));
const [engine, only] = process.argv.slice(2);
const tree = process.env.FAULT_TREE ? path.resolve(process.env.FAULT_TREE) : undefined;
if ((engine !== "chromium" && engine !== "webkit") || !tree || !existsSync(path.join(tree, "src", "main.ts")) || !existsSync(path.join(tree, "src", "keys-back.ts"))) {
    console.error('usage: FAULT_TREE=<a checkout\'s packages/user/Home/ui> node e2e/keys-back-faults.mjs <chromium|webkit> [a word of a fault\'s name, or several: "a|b"]');
    process.exit(2);
}
const MAIN = "src/main.ts";
const RULE = "src/keys-back.ts";
/** The files as they were when this started: what is put back, and what they are compared with. */
const kept = new Map([MAIN, RULE].map((file) => [file, readFileSync(path.join(tree, file))]));
const same = () => [...kept].every(([file, bytes]) => readFileSync(path.join(tree, file)).equals(bytes));
const putBack = () => {
    for (const [file, bytes] of kept) if (!readFileSync(path.join(tree, file)).equals(bytes)) writeFileSync(path.join(tree, file), bytes);
};

// ---- the rule ----
const ASKS = "if (!frame.contains(deps.at())) return;";
const TAKES = "        deps.ground.focus({ preventScroll: true });\n";
const LETS_GO = "        deps.ground.blur();\n";
const ABLE = '        plain.setAttribute("tabindex", "-1");\n';
const UNABLE = '        plain.removeAttribute("tabindex");\n';
// ---- the dock's page ----
const DRAWN = "        if (app !== active) notShown(frame);\n";
const FORGOTTEN = "    if (frame) notShown(frame);\n";
const HANDS = "    const at = document.activeElement;\n    if (!frame || at === frame) return;";
// (Seen on the dock's page before this rule, in Chromium 159 and in Playwright's WebKit 27.2: when a frame that has the
// keyboard is taken out of the page, the dock's document says the body has it. The rule's call before a frame is
// taken away is there so that this does not rest on the engine; no check of this walk can tell it from its absence,
// and the fault is planted to say so each time.)
const GONE_LEAVES_NOTHING = "the engine itself leaves the keyboard with nothing when a frame that has it is taken out of the page";

/** Each: its name, and its changes (`find` stands exactly once in `file`; `put` takes its place). */
const FAULTS = [
    { name: "front-only: a frame that is no longer in front keeps the keyboard (the stage is drawn without the rule)", changes: [{ file: MAIN, find: DRAWN, put: "" }] },
    { name: "never-taken: the rule never takes the keyboard back", changes: [{ file: RULE, find: ASKS, put: "return;" }] },
    { name: "never-moved: the dock moves the keyboard neither back from a frame nor to the app in front", changes: [{ file: MAIN, find: DRAWN, put: "" }, { file: MAIN, find: HANDS, put: "    const at = document.activeElement;\n    if (frame || at === frame) return;" }] },
    { name: "never-able: the stage is never made able to take the keyboard", changes: [{ file: RULE, find: ABLE, put: "" }] },
    { name: "stays-able: the stage stays able to take the keyboard once it has let go", changes: [{ file: RULE, find: UNABLE, put: "" }] },
    { name: "lets-go-only: the stage is told to let the keyboard go, and never took it", changes: [{ file: RULE, find: TAKES, put: "" }] },
    { name: "ground-keeps: the stage keeps the keyboard", changes: [{ file: RULE, find: LETS_GO, put: "" }] },
    { name: "from-anything: the keyboard is taken from whatever has it, a control of the dock's too", changes: [{ file: RULE, find: ASKS, put: "if (deps.at() === null) return;" }] },
    { name: "page-is-told: the page that is put away is sent a word about the keyboard", changes: [{ file: MAIN, find: DRAWN, put: '        if (app !== active) {\n            notShown(frame);\n            frame.contentWindow?.postMessage({ dock: 1, type: "keys", keys: false }, "*");\n        }\n' }] },
    { name: "taken-away: a frame is taken out of the page without being asked for the keyboard first", changes: [{ file: MAIN, find: FORGOTTEN, put: "" }], unseen: { chromium: GONE_LEAVES_NOTHING, webkit: GONE_LEAVES_NOTHING } },
];
const chosen = only ? FAULTS.filter((fault) => only.split("|").some((part) => fault.name.includes(part))) : FAULTS;
if (!chosen.length) {
    console.error(`no fault is called "${only}"`);
    process.exit(2);
}
if (new Set(FAULTS.map((fault) => fault.name.split(":")[0])).size !== FAULTS.length) {
    console.error("two faults have the same short name");
    process.exit(2);
}

const running = new Set();
for (const signal of ["SIGINT", "SIGTERM", "SIGHUP"])
    process.on(signal, () => {
        for (const child of running) child.kill("SIGKILL");
        putBack();
        process.exit(130);
    });
/** A command of this run's own, to its end: what it printed, and how it ended. */
const run = (command, argv, cwd, env, limit) =>
    new Promise((done) => {
        const child = spawn(command, argv, { cwd, env: { ...process.env, ...env }, stdio: ["ignore", "pipe", "pipe"] });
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
class NotWalked extends Error {}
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
const last = (out) => out.trim().split("\n").slice(-6).join(" | ");
/** The dock's page, built from the tree as it is now. Null: built. */
const build = async () => {
    const made = await run("yarn", ["vite", "build", "--logLevel", "error"], tree, {}, 240_000);
    return made.status === 0 ? null : last(made.out);
};
/** The walk on the tree's page: its green checks, and its reds in order (`first`: the first red of its part). */
const walk = async () => {
    const ran = await run(process.execPath, [path.join(here, "keys-back.mjs"), engine, path.join(tree, "dist"), "none"], path.join(here, ".."), { WALK_STOP: "", WALK_PARTS: "" }, 600_000);
    if (ran.status === 3) throw new NotWalked(last(ran.out));
    const ok = [];
    const red = [];
    let first = true;
    for (const line of ran.out.split("\n")) {
        if (line.startsWith("== part ")) first = true;
        else if (line.startsWith("ok  ")) ok.push(plain(line.slice(5)));
        else if (line.startsWith("FAIL ")) {
            red.push({ words: plain(line.slice(5)), first });
            first = false;
        }
    }
    return { ok, red, status: ran.status, last: ran.out.trim().split("\n").slice(-1)[0] };
};

let wrong = 0;
const started = Date.now();
try {
    // ---- no fault planted: every check is green, and no two checks have the same words ----
    const unbuilt = await build();
    if (unbuilt) throw new Error(`the page could not be built: ${unbuilt}`);
    const whole = await walk();
    if (whole.red.length || whole.status !== 0) throw new Error(`the walk is not green with no fault planted: nothing below would say anything\n   ${whole.red.map((red) => red.words).join("\n   ")}\n   ${whole.last}`);
    const twice = whole.ok.filter((check, n) => whole.ok.indexOf(check) !== n);
    if (twice.length) throw new Error(`two checks of the walk have the same words, and a red could not be told to be the one or the other: ${twice.join(" | ")}`);
    console.log(`no fault planted: every check of the walk green (${whole.ok.length}; ${engine})`);
    /** The check a red line is: its own words, or the check whose words it begins with (a failing check says more after them). */
    const checkOf = (words) => whole.ok.filter((check) => words === check || words.startsWith(`${check} `)).sort((a, b) => b.length - a.length)[0];
    const byCheck = new Map(whole.ok.map((check) => [check, []]));

    for (const fault of chosen) {
        const planted = [];
        let off;
        for (const change of fault.changes) {
            // (A fault's second change is made in the text its first one left.)
            const text = planted.find((had) => had.file === change.file)?.text ?? kept.get(change.file).toString("utf8");
            const times = text.split(change.find).length - 1;
            if (times !== 1) off = `its line stands ${times} times in ${change.file}`;
            const now = text.replace(change.find, () => change.put);
            const had = planted.find((one) => one.file === change.file);
            if (had) had.text = now;
            else planted.push({ file: change.file, text: now });
        }
        if (off) {
            wrong++;
            console.log(`CANNOT PLANT  ${fault.name}: ${off}`);
            continue;
        }
        const unseen = fault.unseen?.[engine];
        const from = Date.now();
        try {
            for (const one of planted) writeFileSync(path.join(tree, one.file), one.text);
            const failed = await build();
            if (failed) {
                wrong++;
                console.log(`NOT RUN       ${fault.name}: ${failed}`);
                continue;
            }
            const got = await walk();
            // (A walk that ended badly with no red line did not walk: it says nothing of the fault.)
            if (!got.red.length && got.status !== 0) {
                wrong++;
                console.log(`NOT WALKED    ${fault.name}: the walk ended ${got.status} with no check red (${got.last})`);
                continue;
            }
            const reds = got.red.map((red) => ({ ...red, check: checkOf(red.words) }));
            for (const red of reds) if (red.check && !byCheck.get(red.check).some((had) => had.fault === fault.name)) byCheck.get(red.check).push({ fault: fault.name, first: red.first });
            // (Seen: a CHECK of the walk is red. The walk saying it could not go on is no check.)
            const seen = reds.some((red) => red.check);
            if (seen === Boolean(unseen)) wrong++;
            console.log(
                `${seen ? (unseen ? "WALK RED, SAID TO BE UNSEEN" : "WALK RED") : unseen ? "walk green, as said" : "WALK GREEN"}   ${fault.name}  (${((Date.now() - from) / 1000).toFixed(0)} s)` +
                    (unseen ? `\n     (said to be unseen by the walk in ${engine}: ${unseen})` : "") +
                    reds.map((red) => `\n   ${red.first ? "*" : " "} ${red.check ?? `(${red.words.slice(0, 240)})`}`).join(""),
            );
        } finally {
            putBack();
            if (!same()) throw new Error("THE SOURCES ARE NOT WHAT THEY WERE");
        }
    }

    if (!only) {
        const short = (name) => name.split(":")[0];
        console.log(`\nEACH CHECK OF THE WALK, AND THE FAULTS THAT TURN IT RED (* the check is the first red of its part under that fault)`);
        for (const [check, by] of byCheck) {
            if (!by.length) wrong++;
            console.log(`${by.length ? "  " : "NO FAULT TURNS RED "} ${check}\n        ${by.map((had) => `${had.first ? "*" : ""}${short(had.fault)}`).join(", ")}`);
        }
    }
} catch (error) {
    wrong++;
    console.log(`${error instanceof NotWalked ? "NOT WALKED" : "STOPPED"}: ${error?.message ?? error}`);
} finally {
    putBack();
    // (The page of the sources as they are is what is left built.)
    const left = await build();
    console.log(`\nthe sources are ${same() ? "byte for byte what they were" : "NOT WHAT THEY WERE"}; the page ${left ? `could NOT be built again: ${left}` : "is built again from them"}`);
    if (!same() || left) wrong++;
}
console.log(`${wrong ? `${wrong} WRONG` : only ? "every fault that was run was seen as said" : "every fault was seen as said, and every check has a fault that turns it red"} (${chosen.length} of ${FAULTS.length} faults; ${engine}; ${((Date.now() - started) / 1000).toFixed(0)} s)`);
process.exit(wrong ? 1 : 0);
