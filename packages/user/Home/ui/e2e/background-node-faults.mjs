// background-node-faults.mjs: FAULTS PLANTED IN HOW HOME ASKS, SWITCHES AND TELLS "BACKGROUND TRANSACTIONS" (and in
// the walk's own app, where the rule is the host's), each built, put on the walk's chain and walked by background.mjs,
// WHICH MUST TURN RED AT THE STEP THE FAULT NAMES AND AT NO EARLIER ONE. What the question, the switches and the
// notice look like, and every fault of those, is background-faults.mjs (the dummy hooks, no chain).
//
// A fault is one change of the sources that leaves every name and signature as it is and that the package's own
// build takes (Home's is type-checked and linted like any change). It is planted in the checkout the chain's
// packages are built from, and every file is put back as it was: after each fault, and when this script is stopped.
//
//   FAULT_TREE=<that checkout's packages/user/Home/ui>   (not set: this file's own)
//   FAULT_PUT=<a command: Home and the walk's app (e2e/background-app) are built from that checkout and put on the
//              walk's chain in place of what is there>
//   FAULT_WALK=<a command: background.mjs is run on that chain, Chromium, and what it printed is printed; it is
//               handed STOP in its environment (the fault's step: the walk ends there)>
//       node background-node-faults.mjs [part of a fault's name, or several: "a|b"]
//
//   node background-node-faults.mjs --plantable        every fault's lines stand exactly once: nothing is built
//   FAULT_BUILD=<a command: Home and the walk's app are built from that checkout, and nothing is put anywhere>
//       node background-node-faults.mjs --build [part of a name]     each fault is planted and built: no chain
//
// WHAT IT SAYS, for each fault: "RED AT ITS STEP" and the walk's line; or what was wrong: "GREEN" (the walk did not
// see it), "RED AT ANOTHER STEP" (the first step that failed is not the one named), "NOT BUILT".
// AT THE END Home and the app are built once more with nothing planted and put on the chain.
//
// A BUILD THAT FAILED IS NEVER TAKEN AS BUILT: FAULT_PUT and FAULT_BUILD are run by the build step of every fault run
// here (fault-build.mjs). Ended with anything but 0, ended by a signal, not started, WHETHER OR NOT IT SAID ANYTHING:
// the fault is said by name (NOT BUILT, and how the command ended), nothing is walked for it, and the run ends with 1.
// WHAT IS ON THE CHAIN is not looked at here: that the walk walks what this fault's command put there rests on that
// command's own exit. Held by mock-faults.selftest.mjs (FAULT_STAND_INS, below).
import { spawnSync } from "node:child_process";
import { existsSync, readFileSync, writeFileSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

import { buildStep, standIns } from "./fault-build.mjs";

// (FAULT_STAND_INS: for mock-faults.selftest.mjs and nobody else. A folder whose faults.json is the faults. A run that
// is handed one SAYS SO IN ITS FIRST LINE: asked here, before anything is printed.)
const STAND = standIns();
const tree = process.env.FAULT_TREE ?? path.join(path.dirname(fileURLToPath(import.meta.url)), "..");
const args = process.argv.slice(2);
const mode = args.includes("--plantable") ? "plantable" : args.includes("--build") ? "build" : "walk";
const only = args.find((arg) => !arg.startsWith("--"));
const needed = mode === "walk" ? ["FAULT_PUT", "FAULT_WALK"] : mode === "build" ? ["FAULT_BUILD"] : [];
const lacking = needed.filter((name) => !process.env[name]);
if (lacking.length || !existsSync(path.join(tree, "src", "main.ts"))) {
    console.error(lacking.length ? `not started: not set: ${lacking.join(", ")} (see the top of this file)` : `not started: ${tree} is not Home's ui folder`);
    process.exit(2);
}

/** Home's: the dock, the question's and the notice's view, the rules, the rows of Settings. The walk's app: its plugin, its service. */
const MAIN = "src/main.ts";
const TSX = "src/background.tsx";
const CORE = "src/background-core.ts";
const ROWS = "src/background-settings.ts";
const PLUGIN = "e2e/background-app/plugin/src/lib.rs";
const SERVICE = "e2e/background-app/service/src/lib.rs";
/** The block of the app's own words in the sheet, as the view writes it. */
const BLOCK = `                    <blockquote id="bg-ask-reason" className="app-said">\n                        {up.reason}\n                    </blockquote>\n`;
/** A request of the passkey that nothing asked for, made where it is planted. */
const PROMPT = `void navigator.credentials.get({ publicKey: { challenge: new Uint8Array(32), rpId: location.hostname.split(".").slice(1).join(".") } }).catch(() => undefined);`;

/**
 * `step`: the step of background.mjs the fault must turn red (its first red). `find` stands exactly once in `file`;
 * `put` takes its place. `more`: further places of the same fault (each in `file`, or in a file of its own).
 */
const OWN = [
    // ---- step 2: the app is added and opened from Home's grid; never asked, its plugin's own send is refused ----
    { step: 2, name: "an icon of the home screen opens nothing", file: MAIN, find: `            tryAgain(app);\n            show(app, undefined, true, undefined, "pressed");\n        },\n        onRemove:`, put: `            tryAgain(app);\n        },\n        onRemove:` },
    { step: 2, name: "adding an app asks the passkey", file: MAIN, find: "    adding = app;\n    drawStore();\n    void hooks\n        .addApp(app)", put: `    adding = app;\n    drawStore();\n    ${PROMPT}\n    void hooks\n        .addApp(app)` },
    {
        // (THE WALK'S PREMISE: what the app sends by itself has no call of its page at its root. Planted away, the
        // host does not judge the send by the switch, and nothing after step 2 would say anything about the switch.)
        step: 2,
        name: "the app's plugin sends inside the page's call, with no wake",
        file: PLUGIN,
        find: "        pcp::spawn(async move {\n            let became = match host::wake_at(pcp::now_ms() / 1000).await {",
        put: "        {\n            let became = match Ok::<(), pcp::Error>(()) {",
        more: [{ find: "            BG_SENT_MORE.with(|more| more.notify_all());\n            Ok(())\n        });", put: "            BG_SENT_MORE.with(|more| more.notify_all());\n        }" }],
    },
    // ---- step 3: the question, in Home's own sentences, the app's reason set apart as text ----
    { step: 3, name: "the reason is put in the page as markup", file: TSX, find: BLOCK, put: `                    <blockquote id="bg-ask-reason" className="app-said" dangerouslySetInnerHTML={{ __html: up.reason }} />\n` },
    { step: 3, name: "the app's words stand in a paragraph of Home's, not in a block of their own", file: TSX, find: BLOCK, put: `                    <p id="bg-ask-reason">{up.reason}</p>\n` },
    { step: 3, name: `"Not now" is drawn as a primary press too`, file: TSX, find: `<button id="bg-ask-not-now" className="press quiet"`, put: `<button id="bg-ask-not-now" className="press"` },
    // ---- step 4: "Not now" is answered false and kept as off ----
    { step: 4, name: `"Not now" is said as Allow`, file: TSX, find: `<button id="bg-ask-not-now" className="press quiet" type="button" onClick={() => questions.answer("not-now")}>`, put: `<button id="bg-ask-not-now" className="press quiet" type="button" onClick={() => questions.answer("allow")}>` },
    { step: 4, name: `"Not now" is said as closed: nothing is kept`, file: TSX, find: `<button id="bg-ask-not-now" className="press quiet" type="button" onClick={() => questions.answer("not-now")}>`, put: `<button id="bg-ask-not-now" className="press quiet" type="button" onClick={() => questions.answer("undecided")}>` },
    { step: 4, name: "every switch says it is on", file: ROWS, find: `"aria-checked": String(row.on)`, put: `"aria-checked": "true"` },
    // ---- step 5: switched on, the app's own send is applied, with no passkey prompt, and Home tells ----
    { step: 5, name: "a press on a switch asks for what it already is", file: CORE, find: ".backgroundSet(app, !row.on)", put: ".backgroundSet(app, row.on)" },
    {
        step: 5,
        name: "a switch turned on is drawn on, and the supervisor is not asked",
        file: CORE,
        find: "            if (!row) return undefined;\n            return hooks\n",
        put: "            if (!row) return undefined;\n            if (!row.on) {\n                rows = rows.map((one) => (one === row ? { ...one, on: true } : one));\n                changed();\n                return undefined;\n            }\n            return hooks\n",
    },
    { step: 5, name: "the app's service adds no stamp", file: SERVICE, find: "        let stamps = stamps(account) + 1;", put: "        let stamps = stamps(account);" },
    { step: 5, name: "Home asks the passkey when it is told of a background transaction", file: CORE, find: "        const had = lines.find((one) => one.app === event.app);", put: `        ${PROMPT}\n        const had = lines.find((one) => one.app === event.app);` },
    { step: 5, name: "the app's words in the notice are among Home's", file: TSX, find: `{line.last.words ? <blockquote className="app-said">{line.last.words}</blockquote> : null}`, put: `{line.last.words ? <small>{line.last.words}</small> : null}` },
    // ---- step 6: switched off, the app's own send is refused and nothing reaches the chain ----
    { step: 6, name: "a press only ever turns a switch on", file: CORE, find: ".backgroundSet(app, !row.on)", put: ".backgroundSet(app, true)" },
    {
        step: 6,
        name: "a switch turned off is drawn off, and the supervisor is not asked",
        file: CORE,
        find: "            if (!row) return undefined;\n            return hooks\n",
        put: "            if (!row) return undefined;\n            if (row.on) {\n                rows = rows.map((one) => (one === row ? { ...one, on: false } : one));\n                changed();\n                return undefined;\n            }\n            return hooks\n",
    },
    // ---- step 8: never asked again; closed keeps nothing, "Allow" is kept as on ----
    { step: 8, name: "the × is said as Not now", file: TSX, find: `aria-label={BACKGROUND_WORDS.close} onClick={() => questions.answer("undecided")}>`, put: `aria-label={BACKGROUND_WORDS.close} onClick={() => questions.answer("not-now")}>` },
    { step: 8, name: `"Allow" is said as Not now`, file: TSX, find: `onClick={() => questions.answer("allow")}>`, put: `onClick={() => questions.answer("not-now")}>` },
];

const FAULTS = STAND ? JSON.parse(readFileSync(path.join(STAND, "faults.json"), "utf8")) : OWN;
// (Several parts of names: "a|b".)
const chosen = only ? FAULTS.filter((fault) => only.split("|").some((part) => fault.name.includes(part))) : FAULTS;
if (!chosen.length) {
    console.error(`no fault is called "${only}"`);
    process.exit(2);
}
/** Every place of a fault: the file it is in, what stands there, what is put. */
const editsOf = (fault) => [fault, ...(fault.more ?? [])].map((edit) => ({ file: path.join(tree, edit.file ?? fault.file), find: edit.find, put: edit.put }));

/** What is planted now: each file's own text, to be put back. */
let planted = new Map();
const putBack = () => {
    for (const [file, text] of planted) writeFileSync(file, text);
    planted = new Map();
};
/** The build that is running now, if one is. */
const running = new Set();
for (const signal of ["SIGINT", "SIGTERM", "SIGHUP"])
    process.on(signal, () => {
        for (const child of running) child.kill("SIGKILL");
        putBack();
        process.exit(130);
    });
const plant = (fault) => {
    for (const edit of editsOf(fault)) {
        const text = readFileSync(edit.file, "utf8");
        if (!planted.has(edit.file)) planted.set(edit.file, text);
        writeFileSync(edit.file, text.replace(edit.find, () => edit.put));
    }
};

const run = (command, env = {}) => spawnSync("bash", ["-c", command], { encoding: "utf8", env: { ...process.env, ...env }, maxBuffer: 64 * 1024 * 1024 });
/** A command that builds (and, FAULT_PUT, puts on the chain), run by THE BUILD STEP (fault-build.mjs). Null: done; else why it is not taken as built. */
const made = (command) => buildStep({ command: "bash", argv: ["-c", command], running });
/** One run of the walk: its steps that passed, the lines of those that failed, the step of the first that failed, and whether it came to its end. */
const walk = (stop) => {
    const ran = run(process.env.FAULT_WALK, stop ? { STOP: String(stop) } : {});
    const lines = `${ran.stdout}`.split("\n");
    const red = lines.filter((line) => line.startsWith("FAIL "));
    return { ok: lines.filter((line) => line.startsWith("ok  ")).length, red: red.map((line) => line.slice(5, 700)), first: Number(red[0]?.match(/^FAIL \[[^\]]*\] (\d+)\./)?.[1] ?? 0), ended: lines.some((line) => /^home background node walk \w+: \d+ passed, \d+ failed/.test(line)), tail: lines.slice(-4).join(" | ").slice(0, 400) };
};

let wrong = 0;
try {
    // ---- every fault can be planted (before anything is built) ----
    for (const fault of chosen) {
        for (const edit of editsOf(fault)) {
            const times = readFileSync(edit.file, "utf8").split(edit.find).length - 1;
            if (times !== 1) throw new Error(`"${fault.name}" cannot be planted: a line of it stands ${times} times in ${path.relative(tree, edit.file)}: ${edit.find.slice(0, 80)}`);
        }
    }
    if (mode === "plantable") console.log(`every fault can be planted: its lines stand exactly once (${chosen.length} faults)`);
    else if (mode === "build") {
        for (const fault of chosen) {
            plant(fault);
            try {
                const failed = await made(process.env.FAULT_BUILD);
                if (failed !== null) wrong++;
                console.log(failed !== null ? `NOT BUILT     ${fault.name}: ${failed}` : `built         ${fault.name}`);
            } finally {
                putBack();
            }
        }
        console.log(wrong ? `\n${wrong} of ${chosen.length} faults were NOT built` : `\nevery fault is built with its fault planted (${chosen.length}): nothing was put on a chain or walked`);
    } else {
        // ---- no fault planted: the walk is green ----
        let failed = await made(process.env.FAULT_PUT);
        if (failed !== null) throw new Error(`Home and the app could not be built and put on the chain with nothing planted: ${failed}`);
        const whole = walk();
        console.log(whole.red.length || !whole.ended ? `no fault planted: NOT GREEN\n   ${whole.red.join("\n   ") || whole.tail}` : `no fault planted: every step green (${whole.ok} lines)`);
        if (whole.red.length || !whole.ended) throw new Error("the walk is not green with no fault planted: nothing below would say anything");
        for (const fault of chosen) {
            plant(fault);
            try {
                failed = await made(process.env.FAULT_PUT);
                if (failed !== null) {
                    wrong++;
                    console.log(`NOT BUILT           ${fault.name}: ${failed}`);
                    continue;
                }
                const got = walk(fault.step);
                if (!got.red.length) {
                    wrong++;
                    console.log(`GREEN               ${fault.name} (it should turn step ${fault.step} red)${got.ended ? "" : ` (the walk did not come to its end: ${got.tail})`}`);
                } else if (got.first !== fault.step) {
                    wrong++;
                    console.log(`RED AT ANOTHER STEP ${fault.name} (it should turn step ${fault.step} red, and no step before it)\n   ${got.red.join("\n   ")}`);
                } else console.log(`RED AT ITS STEP ${fault.step}   ${fault.name}\n   ${got.red.join("\n   ")}`);
            } finally {
                putBack();
            }
        }
        console.log(wrong ? `\n${wrong} of ${chosen.length} faults were NOT seen by the walk at their step` : `\nevery planted fault turned the walk red at its step (${chosen.length})`);
    }
} catch (error) {
    wrong++;
    console.log(`\nFAIL ${String(error?.message ?? error)}`);
} finally {
    putBack();
    if (mode !== "plantable") {
        // ---- as it was: with nothing planted, built (and, for a walk, on the chain) again ----
        const failed = await made(mode === "build" ? process.env.FAULT_BUILD : process.env.FAULT_PUT);
        console.log(failed !== null ? `WITH NOTHING PLANTED, HOME AND THE APP COULD NOT BE ${mode === "build" ? "BUILT" : "PUT BACK ON THE CHAIN"}: ${failed}` : `Home and the app with nothing planted are ${mode === "build" ? "built" : "on the chain"} again`);
        if (failed !== null) wrong++;
    }
}
process.exit(wrong ? 1 : 0);
