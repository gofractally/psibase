// THE TERMINAL'S HOME (./production-walk-terminal.mjs) GOES WITH THE WALK, HOWEVER THE WALK ENDS: CHECKED WITHOUT A
// CHAIN, A BROWSER OR A TERMINAL CLIENT. The walk's own function is run, in a process of its own for each ending, with
// two stand-ins: for the terminal client, a script that answers nothing and writes down each call and whether the home
// was there when it came; for the walks' library, a `step` that ends the way the ending needs.
//
//   1. PASSED: the stand-in library runs the walk's LAST step only (the one that ends the terminal's processes): when
//      the step has said so the home is gone, and it is gone when the process has ended;
//   2. A STEP FAILED: the walk's first step fails by itself (the stand-in client's vault says nothing) and the
//      library ends the process as lib.mjs does (status 1): the home is gone;
//   3. TOLD TO END while a step waits (SIGTERM, SIGINT, SIGHUP: a limit of whoever runs the walk): the status is 128
//      and the signal's number, and the home is gone;
//   in each: the terminal's processes were told to stop WHILE THE HOME WAS STILL THERE (the broker, then the vault);
//   4. KEEP_TERMINAL_HOME=1: the home is left, the walk says where, and this check removes it.
//
//       node production-walk-terminal.selftest.mjs
// Its run folder, and any home a run left behind, are removed when it ends: passed, failed or out of time.
import { spawn } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";

const me = fileURLToPath(import.meta.url);
const LAST = /the terminal's processes are ended/;

// ------------------------------------------------------------------ one ending, in a process of its own
if (process.argv[2] === "walk") {
    const [ending, standIn] = process.argv.slice(3);
    const { terminalWalk } = await import("./production-walk-terminal.mjs");
    const check = (ok, what) => {
        if (!ok) throw new Error(what);
    };
    let ran = 0;
    const step = async (_person, label, fn) => {
        if (ending === "told") {
            console.log("WAITING");
            setInterval(() => {}, 1000);
            return new Promise(() => {});
        }
        if (ending === "passed" && !LAST.test(label)) return true;
        try {
            const said = await fn();
            ran += 1;
            console.log(`STEP ${label} — ${said}`);
            return true;
        } catch (e) {
            // (As lib.mjs ends a walk at a step that failed.)
            console.log(`FAIL ${label} — ${e.message}`);
            process.exit(1);
        }
    };
    const handOff = { network: { host: "walks.test", httpsPort: 1, caCert: path.join(path.dirname(standIn), "ca.pem") }, tools: { clpsi: standIn }, chain: { tokenId: 1 } };
    const lib = { step, check, frameOf: () => undefined, root: "walks.test:1", HOME: "https://home.walks.test:1", T: 1000 };
    const state = await terminalWalk(handOff, { person: {}, name: "walker1", other: {}, otherName: "walker2", lib, plant: async (s) => console.log(`HOME ${s.home}`) });
    console.log(`RETURNED after ${ran} step(s); the home is ${fs.existsSync(state.home) ? "there" : "gone"}`);
    // (As lib.mjs's `done` ends a walk that passed.)
    process.exit(0);
}

// ------------------------------------------------------------------ the check
const WHOLE = 120000, LIMIT = 30000; // prettier-ignore
const run = fs.mkdtempSync(path.join(os.tmpdir(), "pw-terminal-selftest-"));
const calls = path.join(run, "calls");
const standIn = path.join(run, "clpsi-stand-in");
fs.writeFileSync(standIn, `#!/bin/sh\nif [ -d "$CLPSI_HOME" ]; then echo "$* : home there" >> "${calls}"; else echo "$* : home gone" >> "${calls}"; fi\nexit 0\n`, { mode: 0o700 });
const started = new Set();
/** The homes the runs said they made: whatever is left of them is removed at the end (each a directory of its own right under /tmp). */
const homes = new Set();
const tidy = () => {
    for (const one of started) one.kill("SIGKILL");
    for (const home of homes) if (path.dirname(home) === "/tmp" && path.basename(home).startsWith("pw-") && fs.lstatSync(home, { throwIfNoEntry: false })?.isDirectory()) fs.rmSync(home, { recursive: true, force: true }); // prettier-ignore
    fs.rmSync(run, { recursive: true, force: true });
};
const whole = setTimeout(() => {
    console.log(`FAIL production-walk-terminal.selftest: not ended in ${WHOLE / 1000} s`);
    tidy();
    process.exit(1);
}, WHOLE);
const check = (ok, what) => {
    if (!ok) throw new Error(what);
};
/** The walk, to `ending`; `signal`: sent once it waits. `{ status, said, home, calls }` when its process has ended. */
const walk = (ending, { signal, env = {} } = {}) =>
    new Promise((resolve, failed) => {
        fs.writeFileSync(calls, "");
        const child = spawn(process.execPath, [...process.execArgv, me, "walk", ending, standIn], { stdio: ["ignore", "pipe", "pipe"], env: { ...process.env, KEEP_TERMINAL_HOME: "", ...env } });
        started.add(child);
        let said = "", told = false; // prettier-ignore
        const late = setTimeout(() => {
            child.kill("SIGKILL");
            failed(new Error(`${ending}: the walk's process had not ended after ${LIMIT / 1000} s; it said: ${said.slice(-300)}`));
        }, LIMIT);
        const heard = (text) => {
            said += text;
            const home = /^HOME (.+)$/m.exec(said)?.[1];
            if (home) homes.add(home);
            if (signal && !told && /^WAITING$/m.test(said)) {
                told = true;
                child.kill(signal);
            }
        };
        child.stdout.on("data", heard);
        child.stderr.on("data", heard);
        child.on("exit", (status, by) => {
            clearTimeout(late);
            started.delete(child);
            const home = /^HOME (.+)$/m.exec(said)?.[1];
            resolve({ status: status ?? `killed by ${by}`, said, home, calls: fs.readFileSync(calls, "utf8").trim().split("\n").filter(Boolean) });
        });
    });
/** What every ending holds: the walk made a home under /tmp, it is gone, and the broker and the vault were told to stop while it was there. */
const gone = (one, ending) => {
    check(one.home && path.dirname(one.home) === "/tmp", `${ending}: the walk named no home under /tmp; it said: ${one.said.slice(-300)}`);
    check(!fs.existsSync(one.home), `${ending}: the terminal's home is still there: ${one.home}`);
    // (The first two: a walk that passed stops them at its last step, and is told to again as its process ends, the home gone by then.)
    const stops = one.calls.filter((call) => / (broker|vault) stop : /.test(call)).map((call) => call.replace(/^.* (broker|vault) stop : /, "$1 stop, "));
    check(stops.slice(0, 2).join("; ") === "broker stop, home there; vault stop, home there", `${ending}: the first calls that stopped the terminal's processes: ${stops.slice(0, 2).join("; ") || "none"}`);
};
const counts = { ok: 0, fail: 0 };
const test = async (label, fn) => {
    try {
        const said = await fn();
        counts.ok += 1;
        console.log(`ok   ${label}${said ? ` — ${said}` : ""}`);
    } catch (e) {
        counts.fail += 1;
        console.log(`FAIL ${label} — ${e.message}`);
    }
};

await test("1. the walk passed: its last step says the home is gone, and it is gone when the process has ended", async () => {
    const one = await walk("passed");
    check(one.status === 0, `status ${one.status}; it said: ${one.said.slice(-300)}`);
    check(/^STEP the terminal's processes are ended, and its home is removed — \/tmp\/pw-\S+ is gone$/m.test(one.said), `the last step said: ${/^STEP .*$/m.exec(one.said)?.[0] ?? "nothing"}`);
    check(/^RETURNED after 1 step\(s\); the home is gone$/m.test(one.said), `after the last step: ${/^RETURNED .*$/m.exec(one.said)?.[0] ?? "the walk did not return"}`);
    gone(one, "passed");
    return `${one.home} gone at the last step and after the process`;
});

await test("2. a step failed (the library ends the process, status 1): the home is gone", async () => {
    const one = await walk("failed");
    check(one.status === 1 && /^FAIL a terminal with a home of its own/m.test(one.said), `status ${one.status}; it said: ${one.said.slice(-300)}`);
    gone(one, "a failed step");
    return `${one.home} gone`;
});

await test("3. told to end while a step waits: the status is 128 and the signal's number, and the home is gone", async () => {
    const said = [];
    for (const [signal, status] of [["SIGTERM", 143], ["SIGINT", 130], ["SIGHUP", 129]]) { // prettier-ignore
        const one = await walk("told", { signal });
        check(one.status === status, `${signal}: status ${one.status}, not ${status}; it said: ${one.said.slice(-300)}`);
        gone(one, signal);
        said.push(`${signal}: status ${one.status}, ${one.home} gone`);
    }
    return said.join("; ");
});

await test("4. KEEP_TERMINAL_HOME=1: the home is left and the walk says where", async () => {
    const one = await walk("failed", { env: { KEEP_TERMINAL_HOME: "1" } });
    check(one.status === 1, `status ${one.status}; it said: ${one.said.slice(-300)}`);
    check(one.home && fs.existsSync(one.home), `the home is not there: ${one.home}`);
    check(one.said.includes(`the terminal's home is left (KEEP_TERMINAL_HOME=1): ${one.home}`), `the walk did not say where its home is left: ${one.said.slice(-300)}`);
    return `${one.home} left (and removed by this check)`;
});

clearTimeout(whole);
tidy();
console.log(`production-walk-terminal.selftest: ${counts.ok} ok, ${counts.fail} failed`);
process.exit(counts.fail ? 1 : 0);
