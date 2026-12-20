// Plants faults, one at a time, in the dock's client plugin (src/lib.rs: the chain's time) and says which of its
// tests (tests/chain_time.rs) each turns red.
//
//   node packages/user/Home/client-plugin/chain-time.faults.mjs [--target-dir=<a folder to build in, kept>] [a word of a fault's name]
//
// A fault here is what a careless edit makes: every function keeps its name and what it takes, and does the wrong
// thing. THE TREE'S FILES ARE NEVER CHANGED: the plugin is copied to a scratch folder of this run's own, under the
// system's folder for such, into a tree that is the real one by links (everything but the plugin's own folder is a
// link to the real file; the workspace's manifest and lock are copies), so that the copy is built exactly as the plugin is: the same
// workspace, the same locked versions (`--locked --offline`). Each fault is put into the copy, the tests are run
// there, and the copy is set back. The folder is removed when the run ends, however it ends (the build too, unless
// `--target-dir` names a folder to keep it in).
//
// A fault that leaves every test green is a hole in the tests, and a test no fault turns red shows nothing: either is
// printed and the run fails. So does a fault that does not build: it shows nothing.
//
// cargo is run as the build runs these tests (rust/CMakeLists.txt `add_user_workspace_tests`): from outside
// `packages` (whose `.cargo/config.toml` would build for wasm), `-r`, by the workspace's manifest.
import { spawnSync } from "node:child_process";
import { cpSync, copyFileSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, rmSync, symlinkSync, writeFileSync } from "node:fs";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";

const here = path.dirname(fileURLToPath(import.meta.url));
const tree = path.resolve(here, "../../../..");
/** The plugin's folder, from the tree's top down: the one thing of the tree that is copied. */
const PLUGIN = ["packages", "user", "Home", "client-plugin"];
const PART = "src/lib.rs";
const CRATE = "home-client-plugin";
const TESTS = "chain_time";

const GUARD = "        own_view()?;\n";
const FOLLOW = "        let followed = HEAD.with(|head| std::mem::replace(&mut head.borrow_mut().followed, true));\n        if !followed {\n            pcp::spawn(follow_head());\n        }\n";
const ASKED = `${GUARD}${FOLLOW}`;
const SAY = "                if later(time) {\n                    emit().chain_time_changed(time);\n                }\n";
const TIME = `            if let Some(time) = update.time {\n${SAY}            }\n`;
const HELD = "        if head.time.is_some_and(|held| time <= held) {\n            return false;\n        }\n";
const STOP = "        if !told {\n            HEAD.with(|head| head.borrow_mut().followed = false);\n            return Ok(());\n        }\n";
const BEGIN = "    loop {\n        let mut updates = host::subscribe_head();\n        let mut told = false;\n";
const ITEM = "            let Ok(update) = update else { break };\n            told = true;\n";
/** { what goes wrong, each text as it is (it must be there exactly once) with the text of the fault }. */
const FAULTS = [
    // ---- when the head is followed ----
    { name: "the head is followed before the page asks", edits: [["        Ok(())\n    }\n\n    async fn settings_read", "        HEAD.with(|head| head.borrow_mut().followed = true);\n        pcp::spawn(follow_head());\n        Ok(())\n    }\n\n    async fn settings_read"]] },
    { name: "the head is never followed", edits: [["            pcp::spawn(follow_head());\n", ""]] },
    { name: "each question of the page has the head followed again", edits: [["        if !followed {\n            pcp::spawn(follow_head());\n        }\n", "        let _ = followed;\n        pcp::spawn(follow_head());\n"]] },
    // ---- what is said to the page, and answered ----
    { name: "a block with no time is said as the time 0", edits: [[TIME, `            let time = update.time.unwrap_or(0);\n${SAY.replace(/^ {4}/gm, "")}`]] },
    { name: "a block's number is taken for its time where it has none", edits: [["            if let Some(time) = update.time {\n", "            if let Some(time) = Some(update.time.unwrap_or(update.block)) {\n"]] },
    { name: "a later time is not said to the page", edits: [["                    emit().chain_time_changed(time);\n", ""]] },
    { name: "the time is said to the host, not to the page", edits: [["Proxy(Notify::views())", `Proxy(Notify::new("host"))`]] },
    { name: "every block's time is said, later or not", edits: [[SAY, "                later(time);\n                emit().chain_time_changed(time);\n"]] },
    { name: "an earlier time is taken", edits: [[HELD, ""]] },
    { name: "the same time is said again", edits: [["time <= held", "time < held"]] },
    { name: "only the first time is ever taken", edits: [[HELD, "        if head.time.is_some() {\n            return false;\n        }\n"]] },
    { name: "a time is said and not kept", edits: [["        head.time = Some(time);\n        true\n", "        let _ = &mut head;\n        true\n"]] },
    { name: "the page is answered none whatever is known", edits: [["        Ok(HEAD.with(|head| head.borrow().time))\n", "        Ok(None)\n"]] },
    // ---- who is answered ----
    { name: "any caller is answered", edits: [[ASKED, FOLLOW]] },
    { name: "another caller is refused, and the head is followed for it all the same", edits: [[ASKED, `${FOLLOW}${GUARD}`]] },
    { name: "a caller is looked at only until the head is followed", edits: [[ASKED, `        if !HEAD.with(|head| head.borrow().followed) {\n    ${GUARD}        }\n${FOLLOW}`]] },
    { name: "nobody signed in is answered", edits: [[ASKED, `        if host::origin() != host::service() || !envelope::is_view(&host::sender()) {\n            return Err(Error::new("this is for the dock's own page"));\n        }\n${FOLLOW}`]] },
    // ---- a head stream that ended ----
    { name: "a head stream that ended is not asked for again", edits: [[STOP, "        let _ = told;\n        HEAD.with(|head| head.borrow_mut().followed = false);\n        return Ok(());\n"]] },
    { name: "a head stream that ended with no reason is not asked for again", edits: [["        let mut told = false;\n", "        let mut told = false;\n        let mut failed = false;\n"], ["            let Ok(update) = update else { break };\n", "            let Ok(update) = update else {\n                failed = true;\n                break;\n            };\n"], ["        if !told {\n", "        if !told || !failed {\n"]] },
    { name: "a head stream that told nothing is asked for again at once", edits: [[STOP, "        let _ = told;\n"]] },
    { name: "what one head stream told counts for the next", edits: [[BEGIN, "    let mut told = false;\n    loop {\n        let mut updates = host::subscribe_head();\n"]] },
    { name: "a block with no time does not count as told", edits: [[ITEM, "            let Ok(update) = update else { break };\n            told |= update.time.is_some();\n"]] },
    { name: "the plugin pauses before it asks for the head again", edits: [[STOP, `${STOP}        host::sleep(2_000).await?;\n`]] },
    { name: "a head stream that told nothing ends the following for good", edits: [["            HEAD.with(|head| head.borrow_mut().followed = false);\n", ""]] },
    { name: "the time known is forgotten when a head stream ends", edits: [[STOP, `        HEAD.with(|head| head.borrow_mut().time = None);\n${STOP}`]] },
];

const args = process.argv.slice(2);
const kept = args.find((arg) => arg.startsWith("--target-dir="))?.slice("--target-dir=".length);
const word = args.find((arg) => !arg.startsWith("--"));
const planted = FAULTS.filter((fault) => !word || fault.name.includes(word));
if (!planted.length) {
    console.error(`no fault is called "${word}"`);
    process.exit(2);
}

const source = readFileSync(path.join(tree, ...PLUGIN, PART), "utf8");
/** The part with a fault in it. Each text to change must stand in the part exactly once. */
const faulted = (fault) => {
    let text = source;
    for (const [find, put] of fault.edits) {
        const found = source.split(find).length - 1;
        if (found !== 1) throw new Error(`"${fault.name}": its place stands ${found} times in ${PART}, not once:\n${find}`);
        text = text.replace(find, () => put);
    }
    return text;
};
// (Every fault's place is looked for before anything is built.)
for (const fault of FAULTS) faulted(fault);

const PREFIX = path.join(os.tmpdir(), "home-plugin-faults-");
const scratch = mkdtempSync(PREFIX);
const clean = () => {
    if (scratch.startsWith(PREFIX) && scratch.length > PREFIX.length) rmSync(scratch, { recursive: true, force: true });
};
for (const signal of ["SIGINT", "SIGTERM", "SIGHUP"]) process.on(signal, () => (clean(), process.exit(130)));

/** The tree again, under `to`: links to the real files, but for the way down to the plugin, which is folders, and the plugin, which is a copy. */
const again = (from, to, down) => {
    mkdirSync(to, { recursive: true });
    for (const entry of readdirSync(from, { withFileTypes: true })) {
        const [real, mine] = [path.join(from, entry.name), path.join(to, entry.name)];
        if (entry.name === ".git") continue;
        if (entry.name !== down[0]) {
            // (The workspace's manifest and its lock: copies, so that the workspace is the one HERE, whatever a link is
            // read as, and nothing cargo could write goes through a link to the tree.)
            if (entry.name === "Cargo.lock" || entry.name === "Cargo.toml") copyFileSync(real, mine);
            else symlinkSync(real, mine);
        } else if (down.length === 1) cpSync(real, mine, { recursive: true });
        else again(real, mine, down.slice(1));
    }
};

const cargo = (root, target) =>
    spawnSync("cargo", ["test", "-r", "--locked", "--offline", "--no-fail-fast", "--manifest-path", path.join(root, "packages", "user", "Cargo.toml"), "--target-dir", target, "-p", CRATE, "--test", TESTS], {
        cwd: root,
        encoding: "utf8",
        timeout: 1_800_000,
        maxBuffer: 64 * 1024 * 1024,
    });
/** Each test's name and whether it passed; null where the tests were not built or did not run to their end. */
const results = (run) => {
    const tests = new Map();
    for (const [, name, how] of `${run.stdout}`.matchAll(/^test (\S+) \.\.\. (ok|FAILED)$/gm)) tests.set(name, how === "ok");
    return /^test result: /m.test(`${run.stdout}`) && tests.size ? tests : null;
};

let bad = 0;
try {
    const root = path.join(scratch, "tree");
    again(tree, root, PLUGIN);
    const target = kept ? path.resolve(kept) : path.join(scratch, "target");
    const part = path.join(root, ...PLUGIN, PART);

    const plain = results(cargo(root, target));
    if (!plain || [...plain.values()].some((ok) => !ok)) {
        console.log(`no fault planted: ${plain ? `RED ${[...plain].filter(([, ok]) => !ok).map(([name]) => name).join(", ")}` : "the tests were not built"}`);
        const again = cargo(root, target);
        console.log(`${again.stdout}\n${again.stderr}`.split("\n").slice(-60).join("\n"));
        process.exitCode = 1;
    } else {
        console.log(`${PART}  (tests/${TESTS}.rs)\nno fault planted: every test green (${plain.size})\n`);
        const reddened = new Map([...plain.keys()].map((name) => [name, 0]));
        for (const fault of planted) {
            writeFileSync(part, faulted(fault));
            const run = cargo(root, target);
            const got = results(run);
            writeFileSync(part, source);
            if (!got) {
                bad++;
                console.log(`NOT BUILT  ${fault.name}\n${`${run.stderr}`.split("\n").filter((line) => /^(error|warning: unused)/.test(line)).slice(0, 6).join("\n")}`);
                continue;
            }
            const red = [...got].filter(([, ok]) => !ok).map(([name]) => name);
            for (const name of red) reddened.set(name, (reddened.get(name) ?? 0) + 1);
            if (!red.length) bad++;
            console.log(`${red.length ? "RED  " : "GREEN"} ${fault.name}${red.map((name) => `\n        -> ${name}`).join("")}`);
        }
        const none = [...reddened].filter(([, n]) => n === 0).map(([name]) => name);
        console.log("");
        if (word) console.log(`(only the faults called "${word}" were planted: ${none.length} of the ${reddened.size} tests were turned red by none of THESE)`);
        else if (none.length) {
            bad += none.length;
            console.log(`TURNED RED BY NO FAULT:\n${none.map((name) => `   ${name}`).join("\n")}`);
        } else console.log(`every test was turned red by a planted fault (${reddened.size})`);
        console.log(bad ? `${bad} to look at` : `every planted fault turned a test red (${planted.length})`);
        if (bad) process.exitCode = 1;
    }
} finally {
    clean();
}
