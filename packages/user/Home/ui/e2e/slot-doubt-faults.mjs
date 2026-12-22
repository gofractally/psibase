// slot-doubt-faults.mjs: FAULTS PLANTED IN THE RULE OF A LATER LOAD (src/slot.ts, "A later load: the slot in doubt") AS
// THE DOCK'S PAGE AND THE PAGE LIBRARY DO IT (src/main.ts: `slotIs`, `doubtIs`, `ruleMoves`, `askProof`, `doubtHears`;
// common-lib src/dock.ts: the answer to the dock's challenge), one at a time. Under each, the library's account
// module and the dock's page are built and slot-doubt.mjs walks them. It says which checks of the walk each fault
// turned red, and at the end EVERY CHECK OF THE WALK WITH THE FAULTS THAT TURN IT RED. A check that no fault turns
// red shows nothing: the run says which those are, and fails. (The rule's own tests, and the library's, have their
// faults in src/slot.faults.mjs and common-lib test/dock-proof.faults.mjs.)
//
// A fault is one change of the sources that leaves every name and signature as it is, and that the build takes. THE
// BUILD BUILDS FROM ITS OWN FOLDER ONLY, so a fault is planted IN PLACE in the tree named by FAULT_TREE (a checkout's
// packages/user/Home/ui; best one that nobody is working in), and the file is put back as it was, byte for byte:
// after each fault, at the end, and when this script is stopped. (Killed outright it puts nothing back: `git status`
// in that tree then shows the one planted line.) AT THE END both are built once more with nothing planted.
//
//   PLAYWRIGHT_CORE=<a folder that holds node_modules/playwright-core> FAULT_TREE=<a checkout's packages/user/Home/ui> \
//       node e2e/slot-doubt-faults.mjs <chromium|webkit> [a word of a fault's name, or several: "a|b"]
//
// The walk goes on after a check that fails: every red is read. A fault names the parts of the walk it is walked
// through (`parts`; with nothing planted the whole walk is). In the lists, `*` is a check that is the FIRST red of its
// part under that fault (what comes after it in the same browser may only follow from it), and a line in brackets is
// the walk saying it could not go on, which is no check. `unseen`: a fault the walk is said not to see in that
// engine (and why); it is planted all the same, and it is wrong if the walk does see it.
// FAULT_BEFORE: a command that is run, and waited for, before each build and each walk (where a machine has a rule of
// its own for when one may start). FAULT_MAY_WALK: a command that is run immediately before each walk; if it does not
// end well the walk is NOT run, and this run stops and says so (where an engine can be walked only at times).
//
// It writes the planted lines (put back) and the two builds' own output folders, and nothing else.
import { spawn } from "node:child_process";
import { existsSync, readFileSync, writeFileSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const here = path.dirname(fileURLToPath(import.meta.url));
const [engine, only] = process.argv.slice(2);
const tree = process.env.FAULT_TREE ? path.resolve(process.env.FAULT_TREE) : undefined;
const LIBRARY = "../../CommonApi/common/packages/common-lib";
if ((engine !== "chromium" && engine !== "webkit") || !tree || !existsSync(path.join(tree, "src", "main.ts")) || !existsSync(path.join(tree, LIBRARY, "src", "dock.ts"))) {
    console.error('usage: FAULT_TREE=<a checkout\'s packages/user/Home/ui> node e2e/slot-doubt-faults.mjs <chromium|webkit> [a word of a fault\'s name, or several: "a|b"]');
    process.exit(2);
}
const library = path.join(tree, LIBRARY);
const MAIN = "src/main.ts";
const RULE = "src/slot.ts";
const LIB = `${LIBRARY}/src/dock.ts`;
/** The three files as they were when this started: what is put back, and what they are compared with. */
const kept = new Map([MAIN, RULE, LIB].map((file) => [file, readFileSync(path.join(tree, file))]));
const same = () => [...kept].every(([file, bytes]) => readFileSync(path.join(tree, file)).equals(bytes));
const putBack = () => {
    for (const [file, bytes] of kept) if (!readFileSync(path.join(tree, file)).equals(bytes)) writeFileSync(path.join(tree, file), bytes);
};

// ---- the rule ----
const LOADED = "return slot.word !== undefined && slot.greeted && slot.cover === undefined && slot.doubt === undefined ? { ...slot, loads, doubt: challenge } : { ...dead(slot), loads };";
const HEARD = "if (origin !== own || slot.doubt === undefined || challenge !== slot.doubt) return slot;";
const WORD = 'if (typeof word !== "string" || word !== slot.word) return dead(slot);';
const UNPROVED = "export const slotUnproved = (slot: Slot, challenge: string): Slot => (slot.doubt === challenge ? dead(slot) : slot);";
const ASKED = "(origin === own && slot.loads <= 1 && !slot.greeted ? slot.word : undefined);";
const WAIT = kept.get(RULE).toString("utf8").match(/export const PROOF_WAIT_MS = \d+;/)?.[0] ?? "export const PROOF_WAIT_MS = ?;";
// ---- the dock's page ----
const CHALLENGE = '    of.frame.contentWindow?.postMessage({ dock: 1, type: "challenge", challenge }, of.own);';
const WAITED = "        if (slot && now && now !== slot) ruleMoves(of, slot, now);";
const INERT = '    const keysWereThere = document.activeElement === frame;\n    frame.toggleAttribute("inert", true);';
const KEYS_LEAVE = "    frame.blur();\n    keysInDoubt.add(frame);";
// (Walked with that line gone, in Chromium 159 and in Playwright's WebKit 27.2: a key typed in doubt still did not
// reach the page. The line is the dock taking the keys at once, as it does from a frame it covers; no check of this
// walk can tell it from its absence, and the fault is planted to say so each time.)
const INERT_TAKES_KEYS = "with the line gone the engine itself gives no key to a frame that is inert";
const MARK = '    frame.dataset.doubt = "1";\n';
const KEPT = "    if (!inDoubt(slot)) return false;\n    if (event.origin !== of.own) return true;";
const BOUND = "    const ruled = slotHeld(slot, kept.length);";
const KEEPS = "    else saidInDoubt.set(of.frame, [...kept, event]);";
const LET_GO = "    saidInDoubt.delete(of.frame);";
const TAKEN = "    for (const event of said) frameSaid(event);";
const ANSWER = "        if (now !== slot) ruleMoves(of, slot, now);\n        return true;";
const KEYS_BACK = "    if (hadKeys) of.keys();";
const PUT = "    doubtIs(frame, inDoubt(slot));";
const SETTLED = "    const said = saidInDoubt.get(of.frame) ?? [];";
const PROVED = "const now = slotProved(slot, event.origin, of.own, m.word, m.challenge);";
const WAITED_FOR = "        const now = slot && slotUnproved(slot, challenge);";
const LEFT = 'if (left.has(app) && m.type !== "go") return;';
const WINDOW = "for (const [id, shown] of pages) if (shown.frame.contentWindow === source) return { id, ...shown };";
// ---- the library ----
const LIB_HELD = 'if (state.word === undefined || typeof challenge !== "string" || !challenge || challenge.length > MAX_WORD) return;';
const LIB_ANSWER = 'post({ type: "proof", word: state.word, challenge });';

/** Each `{ name, file, find, put, parts }`: `find` stands exactly once in `file`. `unseen`: by engine, why the walk does not see it there. */
const FAULTS = [
    // ---- the rule (src/slot.ts) ----
    { name: "as-before: a later load kills the word at once (the same page is covered at every step back)", file: RULE, find: LOADED, put: "return { ...dead(slot), loads };", parts: "1,2" },
    { name: "load-uncounted: the later load is not counted", file: RULE, find: LOADED, put: LOADED.replace("{ ...slot, loads, doubt: challenge }", "{ ...slot, doubt: challenge }"), parts: "1" },
    { name: "word-to-asker: a page of the app's origin that asks is given the word at any time", file: RULE, find: ASKED, put: "(origin === own ? slot.word : undefined);", parts: "1,3" },
    { name: "other-challenge-ruled: an answer with another challenge is ruled on as the right one's", file: RULE, find: HEARD, put: "if (origin !== own || slot.doubt === undefined) return slot;", parts: "4" },
    { name: "wrong-word-lifts: the right challenge with any word lifts the doubt", file: RULE, find: `    ${WORD}\n`, put: "", parts: "4" },
    { name: "wrong-word-ignored: the right challenge with another word is only not taken", file: RULE, find: WORD, put: 'if (typeof word !== "string" || word !== slot.word) return slot;', parts: "4" },
    { name: "second-answer-ruled: an answer is ruled on when no doubt is open", file: RULE, find: HEARD, put: "if (origin !== own || (slot.doubt !== undefined && challenge !== slot.doubt)) return slot;", parts: "2" },
    { name: "wait-long: the wait for the one answer is five seconds", file: RULE, find: WAIT, put: "export const PROOF_WAIT_MS = 5000;", parts: "2" },
    { name: "wait-ends-nothing: a slot nobody answers for stays in doubt for good", file: RULE, find: UNPROVED, put: UNPROVED.replace("(slot.doubt === challenge ? dead(slot) : slot)", "(slot.doubt === challenge ? slot : slot)"), parts: "3,5" },
    { name: "wait-kills-all: a wait that runs out kills whatever it finds, a page that answered too", file: RULE, find: UNPROVED, put: UNPROVED.replace("(slot.doubt === challenge ? dead(slot) : slot)", "dead(slot)"), parts: "2" },
    // ---- the dock's page (src/main.ts) ----
    { name: "no-challenge: the document is never asked", file: MAIN, find: `${CHALLENGE}\n`, put: "", parts: "1" },
    { name: "challenge-any-origin: the challenge is posted for any origin", file: MAIN, find: CHALLENGE, put: CHALLENGE.replace("}, of.own);", '}, "*");'), parts: "5" },
    { name: "asked-twice: the challenge is posted twice for one load", file: MAIN, find: CHALLENGE, put: `${CHALLENGE}\n${CHALLENGE}`, parts: "1" },
    { name: "word-with-challenge: the word is posted again with the challenge", file: MAIN, find: CHALLENGE, put: `${CHALLENGE}\n    of.frame.contentWindow?.postMessage({ dock: 1, type: "word", word: of.slot()?.word }, of.own);`, parts: "1,3" },
    { name: "no-wait: the wait that runs out ends nothing", file: MAIN, find: `${WAITED}\n`, put: "", parts: "3,5" },
    { name: "doubt-pressable: a frame in doubt is not made inert", file: MAIN, find: INERT, put: INERT.replace('\n    frame.toggleAttribute("inert", true);', ""), parts: "2,5" },
    { name: "doubt-keys-stay: the keys are not taken from a frame in doubt", file: MAIN, find: KEYS_LEAVE, put: "    keysInDoubt.add(frame);", parts: "2", unseen: { chromium: INERT_TAKES_KEYS, webkit: INERT_TAKES_KEYS } },
    { name: "doubt-hidden: a frame in doubt is not drawn", file: MAIN, find: MARK, put: `${MARK}    frame.dataset.waiting = "1";\n`, parts: "2" },
    { name: "said-taken: what a frame in doubt says is taken at once", file: MAIN, find: KEPT, put: KEPT.replace("if (!inDoubt(slot)) return false;", "if (!inDoubt(slot) || event.origin === of.own) return false;"), parts: "2" },
    { name: "said-dropped: what the page said in doubt is let go when its answer comes", file: MAIN, find: `${TAKEN}\n`, put: "", parts: "2" },
    { name: "kept-without-end: nothing a frame says in doubt ends the doubt", file: MAIN, find: BOUND, put: "    const ruled = slot;", parts: "6" },
    { name: "kept-one-fewer: the 64th thing said in one doubt ends it", file: MAIN, find: BOUND, put: "    const ruled = slotHeld(slot, kept.length + 1);", parts: "6" },
    { name: "kept-out-of-order: what was kept is taken last said first", file: MAIN, find: KEEPS, put: "    else saidInDoubt.set(of.frame, [event, ...kept]);", parts: "6" },
    { name: "kept-across-doubts: what was kept in one doubt is still counted in the next", file: MAIN, find: `${LET_GO}\n`, put: "", parts: "6" },
    { name: "answer-not-taken: the right answer lifts nothing", file: MAIN, find: ANSWER, put: ANSWER.replace("if (now !== slot)", "if (now !== slot && now.cover)"), parts: "1,2" },
    { name: "keys-not-back: the keys do not come back to a frame that had them", file: MAIN, find: `${KEYS_BACK}\n`, put: "", parts: "2" },
    { name: "doubt-sticks: a frame that was in doubt stays inert after its answer", file: MAIN, find: PUT, put: '    doubtIs(frame, inDoubt(slot) || frame.dataset.doubt === "1");', parts: "1,2" },
    { name: "throws-at-answer: the dock's page throws when the answer comes", file: MAIN, find: SETTLED, put: "    const said = saidInDoubt.get(of.frame)!;", parts: "1" },
    { name: "any-origin-answers: an answer from any origin is ruled on, as if it named the open doubt", file: MAIN, find: PROVED, put: "const now = slotProved(slot, of.own, of.own, m.word, inDoubt(slot) ? slot.doubt : m.challenge);", parts: "5" },
    { name: "throws-at-wait: the dock's page throws when the wait runs out", file: MAIN, find: WAITED_FOR, put: WAITED_FOR.replace("slotUnproved(slot, challenge)", "slotUnproved(slot, (challenge as unknown as { no: { such: string } }).no.such)"), parts: "2,3,4,5,6" },
    { name: "left-has-say: what the document of a covered slot says is taken", file: MAIN, find: LEFT, put: 'if (false && left.has(app) && m.type !== "go") return;', parts: "3" },
    { name: "inner-window-heard: a frame inside the app's document is heard as the slot's own window", file: MAIN, find: WINDOW, put: WINDOW.replace("shown.frame.contentWindow === source)", "shown.frame.contentWindow === source || shown.frame.contentWindow === (source as Window | null)?.parent)"), parts: "4" },
    // ---- the library (common-lib src/dock.ts) ----
    { name: "lib-silent: the library does not answer the challenge (a page built before it)", file: LIB, find: LIB_ANSWER, put: "", parts: "1" },
    { name: "lib-answers-once: the library answers the first challenge only", file: LIB, find: LIB_ANSWER, put: `if (!(state as { proved?: boolean }).proved) ${LIB_ANSWER}\n                (state as { proved?: boolean }).proved = true;`, parts: "1" },
    { name: "lib-late: the library answers after the dock's wait is over", file: LIB, find: LIB_ANSWER, put: `setTimeout(() => ${LIB_ANSWER.slice(0, -1)}, 1500);`, parts: "1" },
    { name: "lib-other-challenge: the library's answer does not carry the challenge as it came", file: LIB, find: LIB_ANSWER, put: 'post({ type: "proof", word: state.word, challenge: state.word });', parts: "1" },
    { name: "lib-answers-wordless: a document that was given no word answers all the same", file: LIB, find: LIB_HELD, put: LIB_HELD.replace("state.word === undefined || ", ""), parts: "3" },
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
        // (`argv` null: a command line as it was given, FAULT_BEFORE or FAULT_MAY_WALK, for the shell.)
        const child = spawn(command, argv ?? [], { cwd, env: { ...process.env, ...env }, stdio: ["ignore", "pipe", "pipe"], shell: argv === null });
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
const before = async () => void (process.env.FAULT_BEFORE && (await run(process.env.FAULT_BEFORE, null, tree, {}, 3_600_000)));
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
/** The library's account module and the dock's page, built from the tree as it is now. Null: both built. */
const build = async (which) => {
    if (which !== "page") {
        await before();
        const made = await run("yarn", ["vite", "build", "--config", "vite.account.config.ts", "--logLevel", "error"], library, {}, 240_000);
        if (made.status !== 0) return last(made.out);
    }
    await before();
    const made = await run("yarn", ["vite", "build", "--logLevel", "error"], tree, {}, 240_000);
    return made.status === 0 ? null : last(made.out);
};
/** The walk on the tree's page and library: its green checks, and its reds in order (`first`: the first red of its part). */
const walk = async (parts) => {
    await before();
    if (process.env.FAULT_MAY_WALK) {
        const may = await run(process.env.FAULT_MAY_WALK, null, tree, {}, 120_000);
        if (may.status !== 0) throw new NotWalked(`the walk may not be run now (${process.env.FAULT_MAY_WALK} ended ${may.status}: ${last(may.out)})`);
    }
    const ran = await run(process.execPath, [path.join(here, "slot-doubt.mjs"), engine, path.join(tree, "dist"), "none"], path.join(here, ".."), { ACCOUNT_JS: path.join(library, "dist", "account.js"), WALK_STOP: "", WALK_PARTS: parts ?? "" }, 540_000);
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
    const unbuilt = await build("both");
    if (unbuilt) throw new Error(`the library or the page could not be built: ${unbuilt}`);
    const whole = await walk();
    if (whole.red.length || whole.status !== 0) throw new Error(`the walk is not green with no fault planted: nothing below would say anything\n   ${whole.red.map((red) => red.words).join("\n   ")}\n   ${whole.last}`);
    const twice = whole.ok.filter((check, n) => whole.ok.indexOf(check) !== n);
    if (twice.length) throw new Error(`two checks of the walk have the same words, and a red could not be told to be the one or the other: ${twice.join(" | ")}`);
    console.log(`no fault planted: every check of the walk green (${whole.ok.length}; ${engine})`);
    /** The check a red line is: its own words, or the check whose words it begins with (a failing check says more after them). */
    const checkOf = (words) => whole.ok.filter((check) => words === check || words.startsWith(`${check} `)).sort((a, b) => b.length - a.length)[0];
    const byCheck = new Map(whole.ok.map((check) => [check, []]));

    for (const fault of chosen) {
        const text = kept.get(fault.file).toString("utf8");
        const times = text.split(fault.find).length - 1;
        if (times !== 1) {
            wrong++;
            console.log(`CANNOT PLANT  ${fault.name}: its line stands ${times} times in ${fault.file}`);
            continue;
        }
        const unseen = fault.unseen?.[engine];
        const from = Date.now();
        try {
            writeFileSync(path.join(tree, fault.file), text.replace(fault.find, () => fault.put));
            const failed = await build(fault.file === LIB ? "both" : "page");
            if (failed) {
                wrong++;
                console.log(`NOT RUN       ${fault.name}: ${failed}`);
                continue;
            }
            const got = await walk(fault.parts);
            const reds = got.red.map((red) => ({ ...red, check: checkOf(red.words) }));
            for (const red of reds) if (red.check && !byCheck.get(red.check).some((had) => had.fault === fault.name)) byCheck.get(red.check).push({ fault: fault.name, first: red.first });
            // (Seen: a CHECK of the walk is red. The walk saying it could not go on is no check.)
            const seen = reds.some((red) => red.check);
            if (seen === Boolean(unseen)) wrong++;
            console.log(
                `${seen ? (unseen ? "WALK RED, SAID TO BE UNSEEN" : "WALK RED") : unseen ? "walk green, as said" : "WALK GREEN"}   ${fault.name}  (parts ${fault.parts ?? "all"}; ${((Date.now() - from) / 1000).toFixed(0)} s)` +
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
    // (The library and the page of the sources as they are is what is left built.)
    const left = await build("both");
    console.log(`\nthe sources are ${same() ? "byte for byte what they were" : "NOT WHAT THEY WERE"}; the library and the page ${left ? `could NOT be built again: ${left}` : "are built again from them"}`);
    if (!same() || left) wrong++;
}
console.log(`${wrong ? `${wrong} WRONG` : only ? "every fault that was run was seen as said" : "every fault was seen as said, and every check has a fault that turns it red"} (${chosen.length} of ${FAULTS.length} faults; ${engine}; ${((Date.now() - started) / 1000).toFixed(0)} s)`);
process.exit(wrong ? 1 : 0);
