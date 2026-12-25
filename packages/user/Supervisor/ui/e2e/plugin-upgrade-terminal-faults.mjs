// PLANTED FAULTS for the terminal's walk of a plugin upgraded on the network (plugin-upgrade-terminal.mjs, beside
// this file). Each is ONE fault IN clpsi'S OWN CODE (rust/clpsi/src): not in the walk, not in what the walk is
// given, and none changes an API. Each must make the walk FAIL FIRST AT THE STEP IT IS PLANTED FOR: a step that no
// fault turns red has shown nothing.
//
// ONE FAULT, ONE BUILD. `plant <fault>` writes that one fault into the committed sources (and refuses where they
// are not as committed); the clpsi is built, in a target directory of its own, and kept as <dir>/<fault>/clpsi
// with the tree's vault.wasm beside it; `unplant <fault>` takes the fault out again, text for text, and says
// whether rust/clpsi/src is as committed. `run` walks each of those clpsi (the keeper's chain up, as for the walk)
// and says at which step each walk failed first. NOTHING PLANTED IS EVER COMMITTED, and a clpsi built with a fault
// planted is not one to ship, or to walk as the tree's.
//
//   node plugin-upgrade-terminal-faults.mjs list
//   node plugin-upgrade-terminal-faults.mjs plant <fault>
//   cargo build --locked --offline -p clpsi --manifest-path rust/Cargo.toml --target-dir <a directory of its own>
//   node plugin-upgrade-terminal-faults.mjs unplant <fault>
//   CLPSI_PLANTED=<dir> [IPFS_PSI=<Ipfs.psi>] node plugin-upgrade-terminal-faults.mjs run [<fault> ...]
//
// NO FAULT IS PLANTED FOR steps 0 and 0a (the operator's and the person's preparations), step 1 (the state the
// walk starts from: any clpsi that shows Home and runs a plugin passes it) and step 6 (Ctrl-C leaves: not this
// change's).
import { execFileSync, spawn } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const here = path.dirname(fileURLToPath(import.meta.url));
const tree = path.resolve(here, "../../../../..");
const SOURCES = "rust/clpsi/src";

/** The faults, by name: the step each must turn red first, what it is, and the one place it is written (a text that is in the file exactly once, and what stands there while it is planted). */
const FAULTS = {
    "asks-at-every-entry": {
        step: "1a",
        what: "a view that is entered asks for the file whether or not the node told of anything",
        file: "driver.rs", // `may_have_changed`
        from: `            || running.as_of < self.need(app)
`,
        to: `            || running.as_of < u32::MAX
`,
    },
    "fetches-at-the-event": {
        step: "2",
        what: "the file is asked for when the node tells of the change, under the view that is open",
        file: "driver.rs", // `site_changed`
        from: `        let told = self.sites_changed.entry(app).or_insert(0);
        *told = (*told).max(block);
`,
        to: `        let told = self.sites_changed.entry(app.clone()).or_insert(0);
        *told = (*told).max(block);
        self.entered(&app);
`,
    },
    "event-not-noted": {
        step: "3",
        what: "what the node tells of a changed site is not noted",
        file: "driver.rs", // `site_changed`
        from: `        *told = (*told).max(block);
`,
        to: `        *told = (*told).max(block.min(0));
`,
    },
    unconditional: {
        step: "3a",
        what: "the file is asked for without the tag of the one that runs",
        file: "apps.rs", // `plugin_again`
        from: `        let answered = self.fetch(service, PLUGIN_FILE, was.etag.as_deref(), at_least)?;
`,
        to: `        let answered = self.fetch(service, PLUGIN_FILE, None, at_least)?;
`,
    },
    "not-told": {
        step: "3b",
        what: "no terminal is told that a plugin was started again",
        file: "driver.rs", // `plugin_started_again`
        from: `                for terminal in self.terminals.values_mut() {
                    terminal.restarted.push_back(app.to_string());
`,
        to: `                for terminal in self.terminals.values_mut().take(0) {
                    terminal.restarted.push_back(app.to_string());
`,
    },
    "old-module-kept": {
        step: "3c",
        what: "the new module is started, and the old one goes on answering",
        file: "driver.rs", // `plugin_started_again`
        from: `                self.broker.add_plugin(app, Box::new(module));
                let ended: Vec<u32> = self
`,
        to: `                drop(module);
                let ended: Vec<u32> = self
`,
    },
    "new-file-not-recorded": {
        step: "4a",
        what: "the file the new plugin was started from is not recorded as the one that runs",
        file: "driver.rs", // `asked`
        from: `                if started.is_ok() {
                    self.apps.runs(app, running);
`,
        to: `                if started.is_err() {
                    self.apps.runs(app, running);
`,
    },
    "same-not-settled": {
        step: "4b",
        what: 'an answer that says "the same file" settles nothing',
        file: "driver.rs", // `asked`
        from: `                self.apps.same_as_of(app, etag, as_of(block))
`,
        to: `                let _ = (etag, as_of(block));
`,
    },
    "same-bytes-restart": {
        step: "4c",
        what: "the bytes that run, come under another tag, are taken for another file",
        file: "apps.rs", // `plugin_again`
        from: `        if hash == was.hash {
`,
        to: `        if hash == was.hash && etag == was.etag {
`,
    },
    "tag-not-replaced": {
        step: "4d",
        what: "the tag held is not replaced by the one the answer names",
        file: "apps.rs", // `same_as_of`
        from: `            running.etag = etag;
            running.as_of = running.as_of.max(block);
`,
        to: `            drop(etag);
            running.as_of = running.as_of.max(block);
`,
    },
    "unheard-assumed-unchanged": {
        step: "5",
        what: "what the terminal could not hear (a connection that dropped) is assumed unchanged",
        file: "driver.rs", // `need`
        from: `        self.heard_from().unwrap_or(0).max(told)
`,
        to: `        self.heard_from().map_or(told, |_| told)
`,
    },
};

const asCommitted = () => {
    try {
        execFileSync("git", ["-C", tree, "diff", "--quiet", "--", SOURCES], { stdio: "ignore" });
        return true;
    } catch {
        return false;
    }
};
/** One fault's text, one way or the other: it must be there exactly once. */
const rewrite = (fault, was, becomes) => {
    const file = path.join(tree, SOURCES, fault.file);
    const text = fs.readFileSync(file, "utf8");
    const places = text.split(fault[was]).length - 1;
    if (places !== 1) throw new Error(`${SOURCES}/${fault.file} holds this text ${places} times, once is expected:\n${fault[was]}`);
    fs.writeFileSync(file, text.replace(fault[was], () => fault[becomes]));
};
const named = (name) => {
    if (!(name in FAULTS)) {
        console.error(`no such fault: ${name ?? ""} (there are: ${Object.keys(FAULTS).join(", ")})`);
        process.exit(2);
    }
    return FAULTS[name];
};

const [cmd, ...names] = process.argv.slice(2);
if (cmd === "list") {
    for (const [name, fault] of Object.entries(FAULTS)) console.log(process.stdout.isTTY ? `${name.padEnd(26)} step ${fault.step.padEnd(3)} ${fault.what} (${fault.file})` : name);
} else if (cmd === "plant") {
    const fault = named(names[0]);
    if (!asCommitted()) {
        console.error(`not planted: ${SOURCES} is not as committed (git diff). A fault is planted in the committed code only, one at a time.`);
        process.exit(2);
    }
    rewrite(fault, "from", "to");
    console.log(`planted in ${SOURCES}/${fault.file}: ${names[0]} (${fault.what}). Build that clpsi in a directory of its own, then: unplant ${names[0]}`);
} else if (cmd === "unplant") {
    rewrite(named(names[0]), "to", "from");
    const clean = asCommitted();
    console.log(`unplanted ${names[0]}: ${SOURCES} is ${clean ? "as committed again" : `NOT as committed (git diff -- ${SOURCES})`}`);
    process.exit(clean ? 0 : 1);
} else if (cmd === "run") {
    const DIR = process.env.CLPSI_PLANTED;
    if (!DIR || !fs.existsSync(DIR)) {
        console.error("not started: CLPSI_PLANTED names the directory that holds <fault>/clpsi for each fault (see the top of this file)");
        process.exit(2);
    }
    names.forEach(named);
    let child;
    for (const signal of ["SIGINT", "SIGTERM", "SIGHUP"])
        process.on(signal, () => {
            // (The walk this process started, by its pid: it stops its own terminal and removes its own folder.)
            child?.kill("SIGTERM");
            process.exit(1);
        });
    /** The walk, once, of one clpsi: `{ code, lines }`. */
    const walk = (clpsi) =>
        new Promise((resolve) => {
            let out = "";
            child = spawn(process.execPath, [path.join(here, "plugin-upgrade-terminal.mjs")], { env: { ...process.env, CLPSI: clpsi }, stdio: ["ignore", "pipe", "ignore"] });
            child.stdout.on("data", (data) => (out += data));
            child.on("close", (code) => resolve({ code, lines: out.split("\n") }));
        });
    const stepOf = (line) => /^(?:ok {3}|FAIL )(\d+[a-z]?)\. /.exec(line)?.[1];
    let wrong = 0;
    for (const name of names.length ? names : Object.keys(FAULTS)) {
        const fault = FAULTS[name];
        const clpsi = path.join(DIR, name, "clpsi");
        if (!fs.existsSync(clpsi)) {
            wrong += 1;
            console.log(`NOT BUILT      ${name}: ${clpsi} is not there`);
            continue;
        }
        const from = Date.now();
        const { code, lines } = await walk(clpsi);
        const seconds = Math.round((Date.now() - from) / 1000);
        const fails = lines.filter((line) => line.startsWith("FAIL "));
        const oks = lines.filter((line) => line.startsWith("ok   ")).map(stepOf);
        const first = fails.length ? (stepOf(fails[0]) ?? "?") : undefined;
        const asPlanted = code !== 0 && first === fault.step;
        if (!asPlanted) wrong += 1;
        const where = fails.length ? `the walk fails first at step ${first}` : `the walk does not fail (status ${code})`;
        console.log(`${asPlanted ? "red           " : "NOT AS PLANTED"} ${name} (${fault.what}): ${where}; it is planted for step ${fault.step}; ok before it: ${oks.join(", ") || "none"} [${seconds} s]`);
        console.log(`     ${(fails[0] ?? lines.filter(Boolean).at(-1) ?? "").slice(0, 1200)}`);
    }
    process.exit(wrong ? 1 : 0);
} else {
    console.error("usage: see the top of this file");
    process.exit(2);
}
