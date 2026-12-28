// visitor-asks-faults.mjs: FAULTS PLANTED IN HOW THE DOCK TAKES AN APP'S OWN ASKING FOR SIGN-IN (src/main.ts: the
// listener of what a frame says, `signInAsked`, `sendVisitor`, `slotIs`, `draw`; src/arrive.ts: `pageAsksSignIn`,
// `pageAskGets`, `visitorRound`, `visitorWords`), one at a time. Under each, the tests of the rule and of the wiring
// are run (src/arrive.test.ts, src/visitor-asks-wiring.test.ts), the dock's page is built, and visitor-asks.mjs walks
// it. It says which tests and which checks of the walk each fault turned red, and at the end EVERY TEST OF THE CHANGE
// AND EVERY CHECK OF THE WALK WITH THE FAULTS THAT TURN IT RED. A test or a check that no fault turns red shows
// nothing: the run says which those are, and fails.
//
// A fault is one change of the sources that leaves every name and signature as it is, and that the package's build
// takes. THE PACKAGE'S BUILD BUILDS FROM ITS OWN FOLDER ONLY, so a fault is planted IN PLACE in the tree named by
// FAULT_TREE (a checkout's packages/user/Home/ui; best one that nobody is working in), and the file is put back as it
// was, byte for byte: after each fault, at the end, and when this script is stopped. (Killed outright it puts nothing
// back: `git status` in that tree then shows the one planted line.) AT THE END the page is built once more with
// nothing planted.
//
//   PLAYWRIGHT_CORE=<a folder that holds node_modules/playwright-core> FAULT_TREE=<a checkout's packages/user/Home/ui> \
//       node e2e/visitor-asks-faults.mjs <chromium|webkit> [a word of a fault's name, or several: "a|b"]
//
// The walk is this folder's own, at 1280x900 (FAULT_SIZES="1280x900,390x844" for both), and it goes on after a check
// that fails: every red is read. In the lists, `t` is a test, `*` a check that is the FIRST red of its part of the walk
// under that fault (what comes after it in the same browser may only follow from it), and a line in brackets is the
// walk saying it could not go on, which is no check. `unseen`: a fault the walk is said not to see (and why); it is
// planted all the same, and it is wrong if the walk does see it. THE TWO TABLES are printed when every fault was run.
// FAULT_BEFORE: a command that is run, and waited for, before each build and each walk (where a machine has a rule
// of its own for when one may start).
//
// A BUILD THAT FAILED IS NEVER TAKEN AS BUILT, and the page that is walked under a fault is the one built for it: the
// page is built by the build step of every fault run here (fault-build.mjs), which empties the tree's `dist` before
// each build and takes as built only a build that ended by itself with 0 and wrote the page. TESTS THAT COULD NOT SAY
// ARE NEVER TAKEN AS HAVING SAID: ended by a signal, not started, ended with neither 0 nor 1, or with no report that
// can be read. Either way the fault is said by name (NOT RUN, and why: never an empty reason), nothing is walked for
// it, and the run ends with 1. Held by mock-faults.selftest.mjs (FAULT_STAND_INS, below).
//
// It writes the planted lines (put back), the tree's `dist` (emptied before each build), and a folder of its own in
// the system's temporary folder for what the tests said (removed when the run ends, however it ends).
import { existsSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";

import { buildStep, notDone, standIns, toItsEnd } from "./fault-build.mjs";

const here = path.dirname(fileURLToPath(import.meta.url));
// (FAULT_STAND_INS: for mock-faults.selftest.mjs and nobody else. A folder whose yarn.mjs is run, by node, where yarn
// is; whose walk.mjs is run where the walk is; and whose faults.json is the faults. A run that is handed one SAYS SO
// IN ITS FIRST LINE: asked here, before anything is printed.)
const STAND = standIns();
const [engine, only] = process.argv.slice(2);
const tree = process.env.FAULT_TREE ? path.resolve(process.env.FAULT_TREE) : undefined;
if ((engine !== "chromium" && engine !== "webkit") || !tree || !existsSync(path.join(tree, "src", "main.ts"))) {
    console.error('usage: FAULT_TREE=<a checkout\'s packages/user/Home/ui> node e2e/visitor-asks-faults.mjs <chromium|webkit> [a word of a fault\'s name, or several: "a|b"]');
    process.exit(2);
}
const SIZES = process.env.FAULT_SIZES ?? "1280x900";
const YARN = STAND ? { command: process.execPath, argv: [path.join(STAND, "yarn.mjs")] } : { command: "yarn", argv: [] };
const WALK = STAND ? path.join(STAND, "walk.mjs") : path.join(here, "visitor-asks.mjs");
const MAIN = "src/main.ts";
const RULE = "src/arrive.ts";
/** The two files as they were when this started: what is put back, and what they are compared with. */
const kept = new Map([MAIN, RULE].map((file) => [file, readFileSync(path.join(tree, file))]));
const same = () => [...kept].every(([file, bytes]) => readFileSync(path.join(tree, file)).equals(bytes));
const putBack = () => {
    for (const [file, bytes] of kept) if (!readFileSync(path.join(tree, file)).equals(bytes)) writeFileSync(path.join(tree, file), bytes);
};

const ROUND = 'if (gets === "round") return signInAsked(app, page.frame);';
const PANEL = 'return void (gets === "panel" && app === active && openPanel("me"));';
const GETS = '(who === undefined ? "nothing" : who ? "panel" : "round")';
const ASKED = "if (frames.get(app) !== frame || left.has(app) || atSignIn.has(frame)) return;";
const FRONT = "    // (Its frame was sent to sign in while it was not in front: now that it is, as when that page asks in front.)\n    sendVisitor(app);";
/** Why the walk sees nothing of what an ACCOUNT's page gets when it asks. (What turns red under such a fault is a test: `t` in the lists.) */
const NO_ACCOUNTS_PAGE = "the walk frames no app's page for an account: a frame waits for the account's own settings, read through the Supervisor, and the made-up network has none";
/** Each `{ name, file, find, put }`: `find` stands exactly once in `file`. `also`: further lines of the same fault. */
const OWN = [
    // ---- the listener: who is heard, and what the asking gets ----
    { name: "who-so-far: the asking is ruled by who the dock has so far, not by who it knows is there", file: MAIN, find: "const gets = pageAskGets(knownWho(answered, who));", put: "const gets = pageAskGets(who);" },
    { name: "as-before: the listener starts the round itself, for whoever is not an account", file: MAIN, find: ROUND, put: 'if (gets !== "panel") return void account.signIn({ path: placeForRound() });' },
    { name: "visitor-gets-nothing: a visitor's asking is dropped", file: MAIN, find: ROUND, put: 'if (gets === "round") return;' },
    { name: "front-only: a visitor's asking from an app that is not in front is dropped", file: MAIN, find: ROUND, put: 'if (gets === "round") return void (app === active && signInAsked(app, page.frame));' },
    { name: "front-first: the case is left for an app that is not in front before the asking is read", file: MAIN, find: "            if (pageAsksSignIn(m.want)) {", put: "            if (app !== active) return;\n            if (pageAsksSignIn(m.want)) {" },
    { name: "account-no-panel: an account's asking opens nothing", file: MAIN, find: PANEL, put: "return;", unseen: NO_ACCOUNTS_PAGE },
    { name: "account-starts-round: an account's asking starts the round", file: MAIN, find: PANEL, put: 'return void (gets === "panel" && app === active && account.signIn({ path: placeForRound() }));', unseen: NO_ACCOUNTS_PAGE },
    { name: "panel-from-behind: an account's app that is not in front opens the panel", file: MAIN, find: PANEL, put: 'return void (gets === "panel" && openPanel("me"));', unseen: NO_ACCOUNTS_PAGE },
    { name: "origin-not-held: any origin in the slot's own frame is taken", file: MAIN, find: "if (!page || event.origin !== originOf(page.app, here)) return;", put: "if (!page) return;" },
    {
        name: "window-not-held: a window of the app's origin that is no slot's is taken",
        file: MAIN,
        find: "    const page = pageOfWindow(event.source);\n    // THE NETWORK'S SIGN-IN PAGE, IN THE FRAME",
        put: "    const page = pageOfWindow(event.source) ?? [...pages].map(([id, shown]) => ({ id, ...shown })).find((shown) => !shown.asked && originOf(shown.app, here) === event.origin);\n    // THE NETWORK'S SIGN-IN PAGE, IN THE FRAME",
    },
    {
        name: "inner-window-is-the-slot's: a frame inside the app's page is taken for the slot's own",
        file: MAIN,
        find: "for (const [id, shown] of pages) if (shown.frame.contentWindow === source) return { id, ...shown };",
        put: "for (const [id, shown] of pages) if (shown.frame.contentWindow === source || shown.frame.contentWindow === (source as Window | null)?.parent) return { id, ...shown };",
    },
    // (Two places refuse it, and the fault is that neither does: with one of them left, the walk stays green.)
    { name: "left-has-say: a page the dock did not load is taken", file: MAIN, find: 'if (left.has(app) && m.type !== "go") return;', put: 'if (left.has(app) && m.type !== "go" && m.type !== "account") return;', also: [{ file: MAIN, find: ASKED, put: "if (frames.get(app) !== frame || atSignIn.has(frame)) return;" }] },
    { name: "href-used: a visitor's asking that names an address sends the tab there", file: MAIN, find: ROUND, put: 'if (gets === "round") return typeof m.href === "string" ? void location.assign(m.href) : signInAsked(app, page.frame);' },
    { name: "path-used: the place to come back to is the path the asking names", file: MAIN, find: ROUND, put: 'if (gets === "round") return void (typeof m.path === "string" && history.replaceState(null, "", m.path), signInAsked(app, page.frame));' },
    { name: "account-href-used: an account's asking that names an address sends the tab there", file: MAIN, find: PANEL, put: 'return void (gets === "panel" && app === active && (typeof m.href === "string" ? location.assign(m.href) : openPanel("me")));', unseen: NO_ACCOUNTS_PAGE },
    { name: "app-go-taken: the sign-in page's own words from an app's page send the tab to their address", file: MAIN, find: 'if (m.want === "go") return void (app === KEYS_APP && keysMayGo(m.href, here) && location.assign(m.href));', put: 'if (m.want === "go") return void (typeof m.href === "string" && location.assign(m.href));' },
    { name: "throws-for-nobody: the dock's page throws at an asking while it has nobody", file: MAIN, find: "const gets = pageAskGets(knownWho(answered, who));", put: "const gets = pageAskGets(knownWho(answered, who!.toString()));" },
    // ---- what takes the asking: once for a frame, once for a place, the app in front ----
    { name: "throws-at-asking: the dock's page throws when a visitor's page asks", file: MAIN, find: "    atSignIn.add(frame);\n    // (Its place is the dock's from here on", put: "    atSignIn.add(frame.contentDocument!.body as unknown as HTMLIFrameElement);\n    // (Its place is the dock's from here on" },
    { name: "asked-twice: a second asking from the same document is ruled again", file: MAIN, find: ASKED, put: "if (frames.get(app) !== frame || left.has(app)) return;" },
    { name: "every-app-asked: a visitor's app is taken as having asked when it is shown", file: MAIN, find: FRONT, put: FRONT.replace("    sendVisitor(app);", "    signInAsked(app, frames.get(app)!);\n    sendVisitor(app);") },
    { name: "line-waits: the dock's line is not drawn when the asking is ruled", file: MAIN, find: "    sendVisitor(app);\n    // (Not taken, `visitorRound` said \"line\": the dock's line is over the place at once, not when the wait runs out.)\n    if (app === active) draw();", put: "    sendVisitor(app);" },
    { name: "once-for-a-place-lost: the rule is asked and not followed", file: MAIN, find: '    if (visitorRound(tabKeeper(), withoutFragment(hereNow()).place, Date.now()) !== "round") return;\n', put: "    visitorRound(tabKeeper(), withoutFragment(hereNow()).place, Date.now());\n" },
    { name: "behind-takes: an app that is not in front has the visitor taken", file: MAIN, find: "if (sending !== undefined || app !== active || !frame || !atSignIn.has(frame) || knownWho(answered, who) !== null) return;", put: "if (sending !== undefined || !frame || !atSignIn.has(frame) || knownWho(answered, who) !== null) return;" },
    { name: "front-forgets: an app that asked behind is not ruled when it comes to the front", file: MAIN, find: FRONT, put: FRONT.replace("\n    sendVisitor(app);", "") },
    { name: "comes-back-elsewhere: the round comes back to the app's kept route, not to the tab's address", file: MAIN, find: "    void account.signIn({ path: placeForRound() }).catch(() => {", put: '    void account.signIn({ path: desk.routes[app] ?? "/" }).catch(() => {' },
    { name: "bar-call-dead: the bar's call takes a visitor nowhere", file: MAIN, find: 'if (accountControl(who).is === "call") return void account.signIn({ path: placeForRound() });', put: 'if (accountControl(who).is === "call") return;' },
    // ---- the place of a page that asked: not drawn, no press, no key, the dock's words over it ----
    { name: "page-stays-drawn: a page that asked is not covered", file: MAIN, find: "const covered = !!slot.cover || atSignIn.has(frame);", put: "const covered = !!slot.cover;" },
    { name: "not-covered-at-asking: the frame is not made covered at its asking", file: MAIN, find: "    if (slot) slotIs(app, frame, slot);\n    sendVisitor(app);", put: "    sendVisitor(app);" },
    { name: "visitor-page-covered: a visitor's page is covered whether it asked or not", file: MAIN, find: "const covered = !!slot.cover || atSignIn.has(frame);", put: "const covered = !!slot.cover || !who;" },
    { name: "asked-page-drawn: a page that asked takes no press but stays drawn", file: MAIN, find: 'if (covered) frame.dataset.waiting = "1";', put: 'if (slot.cover) frame.dataset.waiting = "1";' },
    { name: "asked-page-pressable: a page that asked is not drawn but takes presses", file: MAIN, find: 'frame.toggleAttribute("inert", covered || underAsk || underBackground);', put: 'frame.toggleAttribute("inert", !!slot.cover || underAsk || underBackground);' },
    { name: "keys-stay: the keys stay in a page that asked", file: MAIN, find: "if (covered && document.activeElement === frame) frame.blur();", put: "if (slot.cover && document.activeElement === frame) frame.blur();" },
    { name: "taking-unsaid: the dock does not say that it is taking them", file: MAIN, find: "const going = active !== undefined && sending === active;", put: "const going = false;" },
    { name: "line-untold: no line for a page that asked and was not taken", file: MAIN, find: "const told = !who && !going && !!frontFrame && atSignIn.has(frontFrame);", put: "const told = false;" },
    { name: "no-cover: the dock's ground is not put over a page that asked", file: MAIN, find: '$("cover").hidden = !mute && !gone && !going && !told;', put: '$("cover").hidden = !mute && !gone;' },
    { name: "told-other-words: the words over a page that asked and was not taken are not the visitor's line", file: MAIN, find: "if ((mute || told) && active && !who) {", put: "if (mute && active && !who) {" },
    // ---- the rule ----
    { name: "switch-is-not-asking: the library's word of switching is not the asking", file: RULE, find: 'want === "sign-in" || want === "switch";', put: 'want === "sign-in";', unseen: "the walk's pages ask by signing in (`account.signIn()`), never by switching" },
    { name: "go-is-asking: the sign-in page's own word is taken for the library's asking", file: RULE, find: 'want === "sign-in" || want === "switch";', put: 'want === "sign-in" || want === "switch" || want === "go";' },
    { name: "unknown-gets-round: not known yet is ruled as nobody", file: RULE, find: GETS, put: '(who ? "panel" : "round")' },
    { name: "visitor-gets-panel: a visitor's asking opens the bar's panel", file: RULE, find: GETS, put: '(who === undefined ? "nothing" : "panel")' },
    { name: "account-gets-round: an account's asking is ruled as a visitor's", file: RULE, find: GETS, put: '(who === undefined ? "nothing" : "round")', unseen: NO_ACCOUNTS_PAGE },
    { name: "record-outlives-line: the record of having taken them is kept when the line is shown", file: RULE, find: '            keeper.removeItem(SENT_KEY);\n            return "line";', put: '            return "line";' },
    // (The planted words must not be the call's own: with the call named "Sign in", "Sign in to open it as you." would hold them.)
    { name: "line-names-no-call: the dock's line does not point to the bar's call", file: RULE, find: 'hint: `"${SIGN_CALL}", at the top, opens it as you.`,', put: "hint: `Log in to open it as you.`," },
];
const FAULTS = STAND ? JSON.parse(readFileSync(path.join(STAND, "faults.json"), "utf8")) : OWN;
const chosen = only ? FAULTS.filter((fault) => only.split("|").some((part) => fault.name.includes(part))) : FAULTS;
if (!chosen.length) {
    console.error(`no fault is called "${only}"`);
    process.exit(2);
}
if (new Set(FAULTS.map((fault) => fault.name.split(":")[0])).size !== FAULTS.length) {
    console.error("two faults have the same short name");
    process.exit(2);
}

const scratch = mkdtempSync(path.join(os.tmpdir(), "visitor-asks-faults-"));
const clean = () => rmSync(scratch, { recursive: true, force: true });
const running = new Set();
for (const signal of ["SIGINT", "SIGTERM", "SIGHUP"])
    process.on(signal, () => {
        for (const child of running) child.kill("SIGKILL");
        putBack();
        clean();
        process.exit(130);
    });
/** A command of this run's own, to its end: what it printed, and how it ended. (`argv` null: a command line as it was given, FAULT_BEFORE, for the shell.) */
const run = (command, argv, cwd, env, limit) => toItsEnd(command, argv ?? [], { cwd, env, limit, running, shell: argv === null });
const before = async () => void (process.env.FAULT_BEFORE && (await run(process.env.FAULT_BEFORE, null, tree, {}, 3_600_000)));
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
/** The tests of this change: the wiring's file whole, and of the rule's file the part that is the page's asking. */
const OF_THE_CHANGE = (test) => test.file.endsWith("visitor-asks-wiring.test.ts") || test.name.startsWith("an app's own page, which did come up, asks the dock for sign-in");
const tests = async () => {
    const said = path.join(scratch, "tests.json");
    writeFileSync(said, "");
    const ran = await run(YARN.command, [...YARN.argv, "vitest", "run", "src/arrive.test.ts", "src/visitor-asks-wiring.test.ts", "--reporter=json", `--outputFile=${said}`], tree, {}, 180_000);
    let all;
    try {
        all = JSON.parse(readFileSync(said, "utf8")).testResults.flatMap((file) => file.assertionResults.map((test) => ({ file: file.name, name: test.fullName, ok: test.status === "passed" })));
    } catch {
        // (No report that can be read: said below.)
    }
    // (`broken`: THE TESTS COULD NOT SAY, and why, never empty. They said: they ended by themselves with 0, or with
    // 1 as they do when a test failed, and left a report that can be read.)
    const broken = notDone("the run of the tests", ran, { well: [0, 1], lacking: all ? undefined : "left no report that can be read" });
    return broken === null ? { all, mine: all.filter(OF_THE_CHANGE), red: all.filter((test) => !test.ok) } : { broken };
};
/** The page built from the tree as it is now, by THE BUILD STEP (fault-build.mjs). Null: built; else why it is not taken as built. */
const build = async () => {
    await before();
    return buildStep({ command: YARN.command, argv: [...YARN.argv, "vite", "build", "--logLevel", "error"], cwd: tree, limit: 240_000, running, page: path.join(tree, "dist", "index.html") });
};
/** The walk on the tree's page: its green checks, and its reds in order (`first`: the first red of its part). */
const walk = async () => {
    await before();
    const ran = await run(process.execPath, [WALK, engine, path.join(tree, "dist"), "none"], path.join(here, ".."), { WALK_SIZES: SIZES, WALK_STOP: "", WALK_PARTS: "" }, 540_000);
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
    // ---- no fault planted: every test and every check is green, and no two checks have the same words ----
    const base = await tests();
    if (base.broken !== undefined || base.red.length) throw new Error(`the tests are not green with no fault planted: ${base.broken ?? base.red.map((test) => test.name).join(" | ")}`);
    const notBuilt = await build();
    if (notBuilt !== null) throw new Error(`the page could not be built: ${notBuilt}`);
    const whole = await walk();
    if (whole.red.length || whole.status !== 0) throw new Error(`the walk is not green with no fault planted: nothing below would say anything\n   ${whole.red.map((red) => red.words).join("\n   ")}\n   ${whole.last}`);
    const twice = whole.ok.filter((check, n) => whole.ok.indexOf(check) !== n);
    if (twice.length) throw new Error(`two checks of the walk have the same words, and a red could not be told to be the one or the other: ${twice.join(" | ")}`);
    console.log(`no fault planted: the ${base.mine.length} tests of this change green (${base.all.length} in the two files), every check of the walk green (${whole.ok.length}; ${engine}, ${SIZES})`);
    /** The check a red line is: its own words, or the check whose words it begins with (a failing check says more after them). */
    const checkOf = (words) => whole.ok.filter((check) => words === check || words.startsWith(`${check} `)).sort((a, b) => b.length - a.length)[0];
    const byTest = new Map(base.mine.map((test) => [test.name, []]));
    const byCheck = new Map(whole.ok.map((check) => [check, []]));

    for (const fault of chosen) {
        const text = new Map([...kept].map(([file, bytes]) => [file, bytes.toString("utf8")]));
        const changes = [fault, ...(fault.also ?? [])];
        const off = changes.find((change) => text.get(change.file).split(change.find).length - 1 !== 1);
        if (off) {
            wrong++;
            console.log(`CANNOT PLANT  ${fault.name}: its line stands ${text.get(off.file).split(off.find).length - 1} times in ${off.file}`);
            continue;
        }
        for (const change of changes) text.set(change.file, text.get(change.file).replace(change.find, () => change.put));
        const from = Date.now();
        try {
            for (const [file, bytes] of kept) if (text.get(file) !== bytes.toString("utf8")) writeFileSync(path.join(tree, file), text.get(file));
            const tested = await tests();
            const failed = await build();
            if (tested.broken !== undefined || failed !== null) {
                wrong++;
                console.log(`NOT RUN       ${fault.name}: ${tested.broken ?? failed}`);
                continue;
            }
            const got = await walk();
            const reds = got.red.map((red) => ({ ...red, check: checkOf(red.words) }));
            const mine = tested.red.filter(OF_THE_CHANGE);
            const others = tested.red.filter((test) => !OF_THE_CHANGE(test));
            for (const test of mine) byTest.get(test.name).push(fault.name);
            for (const red of reds) if (red.check && !byCheck.get(red.check).some((had) => had.fault === fault.name)) byCheck.get(red.check).push({ fault: fault.name, first: red.first });
            const seen = reds.length > 0;
            // (Wrong: a fault that nothing sees; one the walk was to see and did not; one it was said not to see and did.)
            if ((!mine.length && !others.length && !seen) || seen === Boolean(fault.unseen)) wrong++;
            console.log(
                `${mine.length ? "TESTS RED  " : others.length ? "tests of before red" : "TESTS GREEN"} / ${seen ? (fault.unseen ? "WALK RED, SAID TO BE UNSEEN" : "WALK RED") : fault.unseen ? "walk green, as said" : "WALK GREEN"}   ${fault.name}  (${((Date.now() - from) / 1000).toFixed(0)} s)` +
                    (fault.unseen ? `\n     (said to be unseen by the walk: ${fault.unseen})` : "") +
                    mine.map((test) => `\n   t ${test.name}`).join("") +
                    (others.length ? `\n   t (and of the tests that were there before: ${others.map((test) => test.name).join(" | ")})` : "") +
                    reds.map((red) => `\n   ${red.first ? "*" : " "} ${red.check ?? `(${red.words.slice(0, 240)})`}`).join(""),
            );
        } finally {
            putBack();
            if (!same()) throw new Error("THE SOURCES ARE NOT WHAT THEY WERE");
        }
    }

    if (!only) {
        const short = (name) => name.split(":")[0];
        console.log(`\nEACH TEST OF THIS CHANGE, AND THE FAULTS THAT TURN IT RED`);
        for (const [name, by] of byTest) {
            if (!by.length) wrong++;
            console.log(`${by.length ? "  " : "NO FAULT TURNS RED "} ${name}\n        ${by.map(short).join(", ")}`);
        }
        console.log(`\nEACH CHECK OF THE WALK, AND THE FAULTS THAT TURN IT RED (* the check is the first red of its part under that fault)`);
        for (const [check, by] of byCheck) {
            if (!by.length) wrong++;
            console.log(`${by.length ? "  " : "NO FAULT TURNS RED "} ${check}\n        ${by.map((had) => `${had.first ? "*" : ""}${short(had.fault)}`).join(", ")}`);
        }
    }
} catch (error) {
    wrong++;
    console.log(`STOPPED: ${error?.message ?? error}`);
} finally {
    putBack();
    clean();
    // (The page of the sources as they are is what is left built.)
    const left = await build();
    console.log(`\nthe sources are ${same() ? "byte for byte what they were" : "NOT WHAT THEY WERE"}; the page ${left !== null ? `could NOT be built again: ${left}` : "is built again from them"}`);
    if (!same() || left !== null) wrong++;
}
console.log(`${wrong ? `${wrong} WRONG` : only ? "every fault that was run was seen as said" : "every fault was seen as said, and every test and every check has a fault that turns it red"} (${chosen.length} of ${FAULTS.length} faults; ${engine}, ${SIZES}; ${((Date.now() - started) / 1000).toFixed(0)} s)`);
process.exit(wrong ? 1 : 0);
