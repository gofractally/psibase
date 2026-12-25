// Plants faults, one at a time, in the library's answer to the dock's challenge (src/dock.ts, "The dock's challenge")
// and says which tests of test/dock-proof.test.mjs each turns red.
//
//   node test/dock-proof.faults.mjs      (from this package; Node 22, offline)
//
// A fault here is what a careless edit makes: nothing the file exports changes its name or what it takes, and the
// listener does the wrong thing. dock.ts, the one file it imports and the test are copied to a scratch folder of this
// run's own inside this package; each fault is put into a copy of its own and the test is run on it, one copy at a
// time; the folder is removed when the run ends, however it ends. The files in `src` are never changed. A fault that
// leaves every test green is a hole in the tests, and a test that no fault turns red shows nothing: either is printed
// and the run fails.
import { spawnSync } from "node:child_process";
import { copyFileSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const here = path.dirname(fileURLToPath(import.meta.url));
const pkg = path.resolve(here, "..");

const HELD = 'if (state.word === undefined || typeof challenge !== "string" || !challenge || challenge.length > MAX_WORD) return;';
const ANSWER = 'post({ type: "proof", word: state.word, challenge });';
const FROM_THE_DOCK = "if (event.source !== window.parent || event.origin !== origin) return;";
const TO_THE_DOCK = "if (to) window.parent.postMessage({ dock: DOCK_PROTOCOL, ...message }, to);";
const WORD_KEPT = "                state.word = word;\n                if (!state.inDock) enter();";
const alsoWritten = (how) => WORD_KEPT.replace("state.word = word;", `state.word = word;\n                ${how}`);

/** [what goes wrong, the text as it is (it must be there exactly once), the text with the fault]. */
const FAULTS = [
    // ---- the answer ----
    ["the challenge is not answered (a library from before it)", ANSWER, ""],
    ["the answer is said at a later turn of the page, not at once", ANSWER, `setTimeout(() => ${ANSWER.slice(0, -1)}, 0);`],
    ["the answer carries no word", ANSWER, 'post({ type: "proof", challenge });'],
    ["the answer does not carry the challenge as it came", ANSWER, 'post({ type: "proof", word: state.word, challenge: state.word });'],
    ["the answer says more than the word and the challenge", ANSWER, 'post({ type: "proof", word: state.word, challenge, path: here() });'],
    ["only the first challenge is answered", ANSWER, `if (!(state as { proved?: boolean }).proved) ${ANSWER}\n                (state as { proved?: boolean }).proved = true;`],
    ["the word is let go when it has been said once", ANSWER, `${ANSWER}\n                state.word = undefined;`],
    ["the answer is posted for any origin, not the dock's only", TO_THE_DOCK, 'if (to) window.parent.postMessage({ dock: DOCK_PROTOCOL, ...message }, "*");'],
    // ---- who is answered ----
    ["a document that was given no word answers all the same", HELD, HELD.replace("state.word === undefined || ", "")],
    ["a document that was given no word takes the challenge for its word", HELD, `${HELD.replace("state.word === undefined || ", "")}\n                state.word ??= challenge;`],
    ["a challenge from any origin is answered: the dock's origin is not held", FROM_THE_DOCK, "if (event.source !== window.parent) return;"],
    ["a challenge from any window at the dock's origin is answered: the page's parent is not held", FROM_THE_DOCK, "if (event.origin !== origin) return;"],
    // ---- what is a challenge ----
    ["a challenge that is not text is answered", HELD, "if (state.word === undefined || !challenge || (challenge as string).length > MAX_WORD) return;"],
    ["an empty challenge is answered", HELD, HELD.replace("!challenge || ", "")],
    ["a challenge of any length is answered", HELD, HELD.replace(" || challenge.length > MAX_WORD", "")],
    ["a challenge as long as a word may be is not answered", HELD, HELD.replace("challenge.length > MAX_WORD", "challenge.length >= MAX_WORD")],
    // ---- where the word is kept ----
    ["the word is kept in the session's storage too", WORD_KEPT, alsoWritten('window.sessionStorage.setItem("psibase.dock.word", word);')],
    ["the word is kept in the browser's storage too", WORD_KEPT, alsoWritten('localStorage.setItem("psibase.dock.word", word);')],
    ["the word is kept in the window's name", WORD_KEPT, alsoWritten("window.name = word;")],
    ["the word is kept in a cookie", WORD_KEPT, alsoWritten("document.cookie = `psibase-dock-word=${word}; path=/`;")],
    ["the word is put in the page's address", WORD_KEPT, alsoWritten('window.history.replaceState(null, "", `#${word}`);')],
    ["the answer is written to storage as it is said", ANSWER, `window.sessionStorage.setItem("psibase.dock.proof", challenge);\n                ${ANSWER}`],
];

mkdirSync(path.join(pkg, ".tmp"), { recursive: true });
const PREFIX = path.join(pkg, ".tmp", "dock-proof-faults-");
const scratch = mkdtempSync(PREFIX);
const clean = () => {
    // (Only this run's own folder, made above.)
    if (scratch.startsWith(PREFIX) && scratch.length > PREFIX.length) rmSync(scratch, { recursive: true, force: true });
};
for (const signal of ["SIGINT", "SIGTERM", "SIGHUP"]) process.on(signal, () => (clean(), process.exit(130)));

const tag = (n) => `dock-${String(n).padStart(3, "0")}`;
let holes = 0;
let idle = [];
try {
    const source = readFileSync(path.join(pkg, "src", "dock.ts"), "utf8");
    // (Copy 000 is the library as it is: every test must be green there.)
    const copies = [
        source,
        ...FAULTS.map(([what, as, faulty]) => {
            const times = source.split(as).length - 1;
            if (times !== 1) throw new Error(`"${what}": the text to change is in dock.ts ${times} times, not once:\n${as}`);
            return source.replace(as, () => faulty);
        }),
    ];
    /** The tests of copy `n`, each by its name: all of them, and the failed ones. */
    const of = (n) => {
        const dir = path.join(scratch, tag(n));
        mkdirSync(path.join(dir, "src"), { recursive: true });
        mkdirSync(path.join(dir, "test"), { recursive: true });
        writeFileSync(path.join(dir, "src", "dock.ts"), copies[n]);
        copyFileSync(path.join(pkg, "src", "preferences.ts"), path.join(dir, "src", "preferences.ts"));
        copyFileSync(path.join(here, "dock-proof.test.mjs"), path.join(dir, "test", "dock-proof.test.mjs"));
        const run = spawnSync(process.execPath, ["--test", "--test-reporter=tap", "test/dock-proof.test.mjs"], { cwd: dir, encoding: "utf8", timeout: 120_000, maxBuffer: 16 * 1024 * 1024, env: { ...process.env, NO_COLOR: "1" } });
        if (run.error) throw run.error;
        // (The tests of the file, by name: one file is run, and its tests are the lines that start at the margin.)
        const lines = run.stdout.split("\n").filter((line) => /^(not ok|ok) \d+ - /.test(line));
        const every = lines.map((line) => line.replace(/^(not ok|ok) \d+ - /, ""));
        const failed = lines.filter((line) => line.startsWith("not ok")).map((line) => line.replace(/^not ok \d+ - /, ""));
        return { every, failed, out: `${run.stdout}\n${run.stderr}` };
    };
    const sound = of(0);
    if (!sound.every.length) throw new Error(`dock-proof.test.mjs did not run before any fault was planted:\n${sound.out}`);
    if (sound.failed.length) throw new Error(`dock-proof.test.mjs is red before any fault is planted: ${sound.failed.join("; ")}`);
    console.log(`dock.ts  (dock-proof.test.mjs)\nno fault planted: every test green (${sound.every.length})\n`);
    idle = sound.every.slice();
    FAULTS.forEach(([what], at) => {
        const { every, failed, out } = of(at + 1);
        // (A fault that keeps the file from loading is not a fault a test saw: it is badly made.)
        if (every.length !== sound.every.length) throw new Error(`"${what}": the copy with this fault did not run its tests:\n${out}`);
        if (!failed.length) holes++;
        idle = idle.filter((name) => !failed.includes(name));
        console.log(`${failed.length ? "RED  " : "GREEN"} ${what}`);
        for (const name of failed) console.log(`        -> ${name}`);
    });
} finally {
    clean();
}
console.log(holes ? `\n${holes} FAULT(S) NO TEST SAW` : `\nevery planted fault turned a test red (${FAULTS.length} faults)`);
console.log(idle.length ? `${idle.length} TEST(S) NO PLANTED FAULT TURNED RED:\n${idle.map((name) => `        ${name}`).join("\n")}` : "every test was turned red by a planted fault");
process.exit(holes || idle.length ? 1 : 0);
