// Plants faults, one at a time, in the rule of what a slot does at a LATER LOAD of its frame (slot.ts, "A later load:
// the slot in doubt"), and says which tests of slot.test.ts each turns red.
//
//   node src/slot.faults.mjs      (from packages/user/Home/ui; Node 22, offline)
//
// A fault here is what a careless edit makes: every function keeps its name and what it takes, and does the wrong
// thing. The rule and its tests are copied to a scratch folder of this run's own, inside this package (so that the
// tests' imports resolve) and outside `src` (so that no other run of the suite meets them); each fault is put into a
// copy of its own, ONE run of the tests goes over all the copies (two at a time at most), and the folder is removed
// when the run ends, however it ends. The files in `src` are never changed. A fault that leaves every test green is a
// hole in the tests, and a test OF THIS RULE that no fault turns red shows nothing: either is printed and the run
// fails. (The file's other tests, of the path the node serves and of the hello, are run in every copy and are not
// this run's to account for.)
import { spawnSync } from "node:child_process";
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const here = path.dirname(fileURLToPath(import.meta.url));
const pkg = path.resolve(here, "..");

const LOADED = "return slot.word !== undefined && slot.greeted && slot.cover === undefined && slot.doubt === undefined ? { ...slot, loads, doubt: challenge } : { ...dead(slot), loads };";
const ASKS = "export const asksProof = (before: Slot, after: Slot): string | undefined => (before.doubt === undefined ? after.doubt : undefined);";
const HEARD = "if (origin !== own || slot.doubt === undefined || challenge !== slot.doubt) return slot;";
const WORD = 'if (typeof word !== "string" || word !== slot.word) return dead(slot);';
const LIFTED = "    if (typeof word !== \"string\" || word !== slot.word) return dead(slot);\n    return { ...slot, doubt: undefined };";
const UNPROVED = "export const slotUnproved = (slot: Slot, challenge: string): Slot => (slot.doubt === challenge ? dead(slot) : slot);";
const HELD = "export const slotHeld = (slot: Slot, held: number): Slot => (slot.doubt !== undefined && held >= HELD_IN_DOUBT ? dead(slot) : slot);";
const DEAD = 'const dead = (slot: Slot): Slot => ({ ...slot, word: undefined, keys: undefined, greeted: false, cover: "left", doubt: undefined });';
const POSTS = "export const posts = (slot: Slot): string | undefined => (slot.loads === 1 ? slot.word : undefined);";
const ASKED = "export const slotAsked = (slot: Slot, origin: string, own: string): string | undefined => (origin === own && slot.loads <= 1 && !slot.greeted ? slot.word : undefined);";

/** [what goes wrong, the text as it is (it must be there exactly once), the text with the fault]. */
const FAULTS = [
    // ---- the later load ----
    ["a later load kills the word at once, as before the rule (the same page is covered at every step back)", LOADED, "return { ...dead(slot), loads };"],
    ["a later load of a slot that is shown opens no doubt: it is only counted", LOADED, "return slot.word !== undefined && slot.greeted && slot.cover === undefined && slot.doubt === undefined ? { ...slot, loads } : { ...dead(slot), loads };"],
    ["the later load is not counted", LOADED, "return slot.word !== undefined && slot.greeted && slot.cover === undefined && slot.doubt === undefined ? { ...slot, doubt: challenge } : { ...dead(slot), loads };"],
    ["in doubt the slot is covered (the frame is hidden, and the page blinks at every step back)", LOADED, LOADED.replace("{ ...slot, loads, doubt: challenge }", '{ ...slot, loads, doubt: challenge, cover: "wait" }')],
    ["the doubt is not about this load: its challenge is not the one handed in", LOADED, LOADED.replace("doubt: challenge }", 'doubt: "c" }')],
    ["a slot whose page has not said hello is put in doubt, not killed", LOADED, LOADED.replace("slot.word !== undefined && slot.greeted && ", "slot.word !== undefined && ")],
    ["a slot that is covered is put in doubt, not killed", LOADED, LOADED.replace(" && slot.cover === undefined", "")],
    ["a later load of a slot in doubt opens another doubt (the first answer still to come)", LOADED, LOADED.replace(" && slot.doubt === undefined", "")],
    ["a slot with no word is put in doubt", LOADED, LOADED.replace("slot.word !== undefined && ", "")],
    ["a frame is made in doubt", 'greeted: false, cover: "wait", doubt: undefined });\n\n/** The word is dead', 'greeted: false, cover: "wait", doubt: "made" });\n\n/** The word is dead'],
    ["nothing is ever in doubt for the dock: presses pass and what the frame says is taken", "export const inDoubt = (slot: Slot): boolean => slot.doubt !== undefined;", "export const inDoubt = (_slot: Slot): boolean => false;"],
    ["every slot is in doubt for the dock, shown or not", "export const inDoubt = (slot: Slot): boolean => slot.doubt !== undefined;", "export const inDoubt = (_slot: Slot): boolean => true;"],
    // ---- the challenge ----
    ["no challenge is posted: the document is never asked", ASKS, ASKS.replace("(before.doubt === undefined ? after.doubt : undefined)", "(before.doubt === undefined ? undefined : after.doubt)")],
    ["the challenge is posted again whenever the slot is in doubt (asked twice)", ASKS, ASKS.replace("(before.doubt === undefined ? after.doubt : undefined)", "after.doubt")],
    // ---- the answer ----
    ["an answer from another origin is taken", HEARD, "if (slot.doubt === undefined || challenge !== slot.doubt) return slot;"],
    ["an answer is ruled on when no doubt is open (one with no challenge and another word kills a page that is shown)", HEARD, "if (origin !== own || challenge !== slot.doubt) return slot;"],
    ["an answer with another challenge is taken: the word alone lifts the doubt, and another word kills", HEARD, "if (origin !== own || slot.doubt === undefined) return slot;"],
    ["the right challenge with another word is only not taken: it can be tried again", WORD, 'if (typeof word !== "string" || word !== slot.word) return slot;'],
    ["the right challenge is enough: any word, or none, lifts the doubt", WORD, "if (false) return dead(slot);"],
    ["a slot with no word is answered for by an answer with no word", WORD, "if (word !== slot.word) return dead(slot);"],
    ["the right answer does not lift the doubt", LIFTED, LIFTED.replace("return { ...slot, doubt: undefined };", "return slot;")],
    ["the right answer kills", LIFTED, LIFTED.replace("return { ...slot, doubt: undefined };", "return dead(slot);")],
    ["the right answer takes the count of the load back (the word would be posted again)", LIFTED, LIFTED.replace("return { ...slot, doubt: undefined };", "return { ...slot, doubt: undefined, loads: 1 };")],
    // ---- the wait ----
    ["the wait ends nothing: a slot nobody answers for stays in doubt for good", UNPROVED, UNPROVED.replace("(slot.doubt === challenge ? dead(slot) : slot)", "slot")],
    ["any wait that runs out kills a slot in doubt, an earlier doubt's too", UNPROVED, UNPROVED.replace("slot.doubt === challenge", "slot.doubt !== undefined")],
    ["a wait that runs out kills whatever it finds, a page that answered too", UNPROVED, UNPROVED.replace("(slot.doubt === challenge ? dead(slot) : slot)", "dead(slot)")],
    ["the wait is longer than half a second", "export const PROOF_WAIT_MS = ", "export const PROOF_WAIT_MS = 2000 + "],
    ["a dead slot is still in doubt", DEAD, DEAD.replace(', cover: "left", doubt: undefined });', ', cover: "left" });')],
    ["a dead slot is not covered when it dies of a doubt", DEAD, DEAD.replace('cover: "left", doubt: undefined', 'cover: slot.doubt === undefined ? "left" : slot.cover, doubt: undefined')],
    // ---- what is kept in doubt ----
    ["what the frame says in doubt is kept without end: nothing said ends the doubt", HELD, HELD.replace("slot.doubt !== undefined && held >= HELD_IN_DOUBT ? dead(slot) : slot", "slot")],
    ["one thing more is kept than the bound: the 65th is kept, and the 66th ends the doubt", HELD, HELD.replace("held >= HELD_IN_DOUBT", "held > HELD_IN_DOUBT")],
    ["one thing fewer is kept than the bound: the 64th ends the doubt", HELD, HELD.replace("held >= HELD_IN_DOUBT", "held >= HELD_IN_DOUBT - 1")],
    ["the bound is far above 64", "export const HELD_IN_DOUBT = ", "export const HELD_IN_DOUBT = 1000 + "],
    ["the bound is eight", "export const HELD_IN_DOUBT = 64;", "export const HELD_IN_DOUBT = 8;"],
    ["at the bound the doubt is lifted, not ended: the slot is shown again", HELD, HELD.replace("? dead(slot) : slot", "? { ...slot, doubt: undefined } : slot")],
    ["how much was kept ends a slot that is not in doubt too", HELD, HELD.replace("slot.doubt !== undefined && held >= HELD_IN_DOUBT", "held >= HELD_IN_DOUBT")],
    // ---- nothing else is heard in doubt ----
    ["in doubt a hello is heard: the word with another path kills", "    if (slot.doubt !== undefined) return slot;\n", ""],
    ["in doubt the approval window's page is shown and takes presses", 'slot.greeted && slot.doubt === undefined ? "shown" : "wait"', 'slot.greeted ? "shown" : "wait"'],
    ["a page in doubt is let go on to another page", "if (asked.slot.cover || asked.slot.doubt !== undefined) return", "if (asked.slot.cover) return"],
    // ---- the word stays closed ----
    ["the word is posted at every load", POSTS, POSTS.replace("slot.loads === 1", "slot.loads >= 1")],
    ["the word is posted again while the slot is in doubt", POSTS, POSTS.replace("(slot.loads === 1 ? slot.word : undefined)", "(slot.loads === 1 || slot.doubt !== undefined ? slot.word : undefined)")],
    ["a page that asks while the slot is in doubt is given the word", ASKED, ASKED.replace("origin === own && slot.loads <= 1 && !slot.greeted", "origin === own && ((slot.loads <= 1 && !slot.greeted) || slot.doubt !== undefined)")],
    ["a page of the app's origin that asks is given the word at any time", ASKED, ASKED.replace("origin === own && slot.loads <= 1 && !slot.greeted", "origin === own")],
    ["after the answer a page that asks is given the word again", ASKED, ASKED.replace("origin === own && slot.loads <= 1 && !slot.greeted", "origin === own && ((slot.loads <= 1 && !slot.greeted) || (slot.loads > 1 && slot.greeted && slot.doubt === undefined))")],
];

/** The tests of this rule: the part of the file named for it, and the tests elsewhere in it that the rule changed. */
const OF_THE_RULE = (name) =>
    name.includes("a load after the first: the slot in doubt") ||
    name.includes("covers the slot after a later load that nobody answers for") ||
    name.includes("a later load of that frame puts it in doubt when it is shown") ||
    name.includes("at a later load of a page that was shown it waits again") ||
    name.includes("is refused from a page that is not shown");

mkdirSync(path.join(pkg, ".tmp"), { recursive: true });
const PREFIX = path.join(pkg, ".tmp", "slot-faults-");
const scratch = mkdtempSync(PREFIX);
const clean = () => {
    // (Only this run's own folder, made above.)
    if (scratch.startsWith(PREFIX) && scratch.length > PREFIX.length) rmSync(scratch, { recursive: true, force: true });
};
for (const signal of ["SIGINT", "SIGTERM", "SIGHUP"]) process.on(signal, () => (clean(), process.exit(130)));

const tag = (n) => `slot-${String(n).padStart(3, "0")}`;
let holes = 0;
let idle = [];
try {
    const source = readFileSync(path.join(here, "slot.ts"), "utf8");
    // (The tests' one import of another part of the package is read from where it is; the rule beside them is the copy.)
    const tests = readFileSync(path.join(here, "slot.test.ts"), "utf8");
    const DESK = 'from "./desk";';
    if (tests.split(DESK).length !== 2) throw new Error("slot.test.ts does not import ./desk exactly once: this run does not know how to copy it");
    // (Copy 000 is the rule as it is: every test must be green there.)
    const copies = [
        source,
        ...FAULTS.map(([what, as, faulty]) => {
            const times = source.split(as).length - 1;
            if (times !== 1) throw new Error(`"${what}": the text to change is in slot.ts ${times} times, not once:\n${as}`);
            return source.replace(as, () => faulty);
        }),
    ];
    copies.forEach((rule, n) => {
        // (Under `src`, where this package's own configuration of the tests looks for them.)
        const dir = path.join(scratch, "src", tag(n));
        mkdirSync(dir, { recursive: true });
        writeFileSync(path.join(dir, "slot.ts"), rule);
        writeFileSync(path.join(dir, "slot.test.ts"), tests.replace(DESK, () => `from ${JSON.stringify(path.relative(dir, path.join(here, "desk")).split(path.sep).join("/"))};`));
    });
    const report = path.join(scratch, "report.json");
    const run = spawnSync("yarn", ["vitest", "run", "--root", scratch, "--maxWorkers=2", "--minWorkers=1", "--reporter=json", `--outputFile=${report}`], { cwd: pkg, encoding: "utf8", timeout: 600_000, maxBuffer: 64 * 1024 * 1024, env: { ...process.env, YARN_ENABLE_NETWORK: "0" } });
    if (run.error) throw run.error;
    let results;
    try {
        results = JSON.parse(readFileSync(report, "utf8")).testResults;
    } catch {
        throw new Error(`the tests did not run:\n${run.stdout}\n${run.stderr}`);
    }
    /** The tests of copy `n`, each by its whole name: all of them, and the failed ones. */
    const of = (n) => {
        const file = results.find((one) => path.basename(path.dirname(one.name)) === tag(n));
        if (!file) throw new Error(`copy ${tag(n)} was not run:\n${run.stderr}`);
        // (A fault that keeps the file from loading is not a fault a test saw: it is badly made.)
        if (!file.assertionResults.length) return { every: [], failed: [], broken: file.message ?? "(the file did not load)" };
        return { every: file.assertionResults.map((test) => test.fullName), failed: file.assertionResults.filter((test) => test.status !== "passed").map((test) => test.fullName) };
    };
    const sound = of(0);
    if (sound.broken !== undefined) throw new Error(`slot.test.ts does not load before any fault is planted:\n${sound.broken}`);
    if (sound.failed.length) throw new Error(`slot.test.ts is red before any fault is planted: ${sound.failed.join("; ")}`);
    const mine = sound.every.filter(OF_THE_RULE);
    if (!mine.length) throw new Error("no test of slot.test.ts is one of this rule's: the names this run knows them by have changed");
    console.log(`slot.ts  (slot.test.ts)\nno fault planted: every test green (${sound.every.length}, of which ${mine.length} are of this rule)\n`);
    idle = mine.slice();
    FAULTS.forEach(([what], at) => {
        const { failed, broken } = of(at + 1);
        if (broken !== undefined) throw new Error(`"${what}": the copy with this fault does not load:\n${broken}`);
        if (!failed.length) holes++;
        idle = idle.filter((name) => !failed.includes(name));
        console.log(`${failed.length ? "RED  " : "GREEN"} ${what}`);
        for (const name of failed) console.log(`        -> ${name}`);
    });
} finally {
    clean();
}
console.log(holes ? `\n${holes} FAULT(S) NO TEST SAW` : `\nevery planted fault turned a test red (${FAULTS.length} faults)`);
console.log(idle.length ? `${idle.length} TEST(S) OF THIS RULE NO PLANTED FAULT TURNED RED:\n${idle.map((name) => `        ${name}`).join("\n")}` : "every test of this rule was turned red by a planted fault");
process.exit(holes || idle.length ? 1 : 0);
