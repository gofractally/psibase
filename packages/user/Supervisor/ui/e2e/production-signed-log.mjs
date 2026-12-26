// THE PRODUCTION WALK'S PART 1, THEN A WALK ON THE CHAIN IT LEAVES, UNDER ONE PROCESS: a node started as a person
// starts one (no test flag), its chain booted from the admin console and sign-up opened (packages/local/XAdmin/ui/e2e/
// production-walk.mjs, `partOne`); then, on that chain, signed-log.mjs beside this file: a passkey sign-up, one
// transfer signed in the browser, the log's row for it and its proof.
//
// WHY ONE PROCESS: a node that is not a test node is stopped by nobody but whoever started it (its socket lets nobody
// in). Part 1 starts it, and PART 1'S OWN `close()` ENDS IT: nothing here ends it in any other way.
//
//   PSIBASE_CA=<the DIRECTORY of a CA made for the walk> node production-signed-log.mjs <build-dir> <https-port>
//     PSIBASE_HOST     the network's name (part 1's own default where none is given)
//     PLAYWRIGHT_CORE  a directory that holds node_modules/playwright-core, as signed-log.mjs takes it. Part 1 takes
//                      what it can import under the same name: it is handed that package's own file.
//     PART_ONE         the file of part 1 (default: this tree's)
//     WALK             the walk run on the chain part 1 leaves (default: signed-log.mjs beside this file); "none":
//                      part 1 alone. Started as `node <WALK> <https-port>` with PSIBASE_HOST, PSIBASE_CA and
//                      NODE_EXTRA_CA_CERTS (that CA's certificate), and with CHAIN_DIR (the node's directory, where
//                      its socket is) and PSIBASE (the build's command-line client), both as part 1 hands them over,
//                      for a walk that has a check by the command line; the rest of the environment is passed on as
//                      it is (LAST_STEP, CHROME, SHOTS, ...).
//     HAND_OVER=1, PACKAGE_SET   as part 1's own program takes them
//     NODE_LOG_FILTER  the filter of the node's own log, set as an operator sets one: in the node's config file before
//                      its first start (part 1's `logFilter`). "Severity >= debug" has the node write a line of every
//                      request it answered: the host, the target, the status, the bytes and the time. Not set: the
//                      node's log as it is, which says nothing of a request that was answered.
//     KEEP=<dir>       where what a failure left is copied before the run folder goes: part 1's picture and text of
//                      each failed step, and the node's log. Nothing is copied over a file that is there. What is
//                      copied is for reading where the walk ran: none of it is printed. (A log at "Severity >= debug"
//                      holds the target of every request, as it came.)
//     KEEP_HEALTH=1    KEEP takes the node's health record too (the chain folder's health.ring: a second-by-second
//                      record of the node, which the node's own tools read). NOT BY DEFAULT: the record is a file of
//                      its full length from the node's start, 232 MB as the node is set up here, and every failed run
//                      would leave one.
//
// WHAT IT MAKES AND REMOVES: one folder, /tmp/next-walk-XXXXXX, with the chain's database in it. It is made here and
// removed here, on any end this program can act at (its steps passed or failed, something thrown, a signal), once
// part 1's `close()` has returned and no process of the node's id is there. Nothing else is ever removed. THE LAST
// LINES SAY WHAT IS LEFT, if anything: the node (its pid), the folder.
//
// IT HOLDS NOTHING OF ITS OWN: every "ok" and "FAIL" is part 1's or the walk's. Its status is 0 when part 1 had no
// failure, the walk ended with 0, and nothing is left.
import { spawn } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

/** Where a run folder is made, and the only beginning of a path this program removes. */
const RUN_PREFIX = "/tmp/next-walk-";
const [build, port] = process.argv.slice(2);
const ca = process.env.PSIBASE_CA;
if (!build || !/^\d+$/.test(port ?? "") || !ca) {
    console.error("usage: PSIBASE_CA=<the directory of a CA made for the walk> node production-signed-log.mjs <build-dir> <https-port>");
    process.exit(2);
}
const here = path.dirname(fileURLToPath(import.meta.url));
const partOneFile = path.resolve(process.env.PART_ONE ?? path.join(here, "../../../../local/XAdmin/ui/e2e/production-walk.mjs"));
const walkFile = process.env.WALK === "none" ? undefined : path.resolve(process.env.WALK ?? path.join(here, "signed-log.mjs"));
const core = process.env.PLAYWRIGHT_CORE;
// (Whatever is missing is said before anything is made or started.)
for (const [what, file] of [["part 1", partOneFile], ["the walk", walkFile], ["the CA's certificate", path.join(ca, "ca.pem")], ["the build folder", build]])
    if (file && !fs.existsSync(file)) {
        console.error(`production-signed-log.mjs: ${what} is not there: ${file}. Nothing was started.`);
        process.exit(2);
    }

const started = Date.now();
const run = fs.mkdtempSync(RUN_PREFIX);
const chainDir = path.join(run, "chain");
console.log(`started ${new Date(started).toISOString()}; the run folder: ${run}`);

/** `one`: part 1's module. `pid`: the node's, as part 1 last had it. `red`: why the run is not green. */
const state = { one: undefined, pid: undefined, red: [], child: undefined, closed: false, kept: false, removed: false, finishing: undefined };
/** Whether a process of that id is there: asked of the system with NO signal sent. */
const alive = (pid) => {
    try {
        process.kill(pid, 0);
        return true;
    } catch (e) {
        return e.code === "EPERM";
    }
};
/** What a failure left, copied to KEEP: never over a file that is there. Once. The node's health record only where KEEP_HEALTH=1 asks for it. */
const keep = () => {
    const to = process.env.KEEP;
    if (state.kept || !to) return;
    state.kept = true;
    const said = [];
    try {
        fs.mkdirSync(to, { recursive: true });
        const health = process.env.KEEP_HEALTH === "1" ? [path.join(chainDir, "health.ring")] : [];
        const from = [...fs.readdirSync(run).filter((name) => name.startsWith("chain.failed-")).map((name) => path.join(run, name)), path.join(chainDir, "node.log"), ...health].filter((file) => fs.existsSync(file));
        for (const file of from) {
            try {
                // (As a clone where the two folders are of one volume that has them: the health record is a file of its full length from the node's start.)
                fs.copyFileSync(file, path.join(to, path.basename(file)), fs.constants.COPYFILE_EXCL | fs.constants.COPYFILE_FICLONE);
                said.push(path.basename(file));
            } catch (e) {
                said.push(`(${path.basename(file)} was not copied: ${e.code ?? e.message})`);
            }
        }
    } catch (e) {
        said.push(`(nothing could be copied: ${e.message})`);
    }
    console.log(`what the failure left is kept in ${to}: ${said.join(", ") || "there was nothing to keep"}`);
};
/** What is still there of this run: the node, the folder. */
const left = () => [...(state.pid && alive(state.pid) ? [`the node, pid ${state.pid}`] : []), ...(fs.existsSync(run) ? [`the run folder ${run}`] : [])];
/**
 * THE END, once, whichever way the run went: part 1's own `close()` (its browser, then the node by its pid: part 1's
 * way and no other); what a failure left is copied out; and the run folder, made above, is removed, if the node is
 * gone and the folder's path begins as every run folder's does.
 */
const finish = () =>
    (state.finishing ??= (async () => {
        state.pid = state.one?.walk?.()?.pid ?? state.pid;
        await state.one?.close?.().catch((e) => console.log(`part 1's close: ${e?.message ?? e}`));
        state.closed = true;
        if (state.red.length) keep();
        if (state.pid && alive(state.pid)) return;
        if (!run.startsWith(RUN_PREFIX)) return;
        fs.rmSync(run, { recursive: true, force: true });
        state.removed = !fs.existsSync(run);
    })());
// THE LAST LINES, on every end. (An end that did not pass through `finish` is part 1's own stop of the process on a
// fault nothing caught, which sends the node its stop and ends at once: what is left then is said here, and what the
// failure left is copied here. A walk still running is this program's own child, and goes with it.)
process.on("exit", () => {
    if (!state.closed) {
        state.pid = state.one?.walk?.()?.pid ?? state.pid;
        state.red.push("the run ended before part 1's close");
        state.child?.kill();
        try {
            keep();
        } catch {
            /* said by `keep` where it can be */
        }
    }
    for (const why of state.red) console.log(`NOT GREEN: ${why}`);
    const there = left();
    console.log(`ended ${new Date().toISOString()}, ${Math.round((Date.now() - started) / 1000)} s after its start`);
    console.log(there.length ? `LEFT BEHIND: ${there.join("; ")}` : `nothing is left: the node is stopped and ${run} is removed`);
    if (there.length && !process.exitCode) process.exitCode = 1;
});
// A SIGNAL THIS PROGRAM CAN CATCH: the walk on the chain, its own child, is passed the signal and the run goes on to
// its end from there; with no walk running, the end is made at once.
for (const signal of ["SIGINT", "SIGTERM", "SIGHUP"])
    process.on(signal, () => {
        state.red.push(`ended by ${signal}`);
        if (state.child) return void state.child.kill(signal);
        void finish().then(() => process.exit(1));
    });

let green = false;
try {
    // (Part 1 imports what PLAYWRIGHT_CORE names; the walk after it is given the directory again.)
    if (core) process.env.PLAYWRIGHT_CORE = pathToFileURL(path.join(core, "node_modules/playwright-core/index.mjs")).href;
    state.one = await import(pathToFileURL(partOneFile).href);
    const handOff = await state.one.partOne({ build, port, chainDir, host: process.env.PSIBASE_HOST, ca, packageSet: process.env.PACKAGE_SET ?? "prod", openSignup: true, handOver: process.env.HAND_OVER === "1", ...(process.env.NODE_LOG_FILTER ? { logFilter: process.env.NODE_LOG_FILTER } : {}) });
    console.log(`\npart 1: ${handOff.walk.passed} passed, ${handOff.walk.failed.length} failed`);
    if (handOff.walk.failed.length) state.red.push(`part 1 failed (${handOff.walk.failed.join("; ")}): no walk was run on its chain`);
    else if (!walkFile) green = true;
    else if (!handOff.signup.open) state.red.push(`sign-up is not open on this chain (${handOff.signup.openWhy}): no walk was run on it`);
    else {
        const env = { ...process.env, PSIBASE_HOST: handOff.network.host, PSIBASE_CA: ca, NODE_EXTRA_CA_CERTS: handOff.network.caCert, CHAIN_DIR: handOff.network.chainDir, PSIBASE: handOff.tools.psibase, ...(core ? { PLAYWRIGHT_CORE: core } : {}) };
        console.log(`the walk on that chain: node ${path.basename(walkFile)} ${port}\n`);
        const ended = await new Promise((resolve) => {
            state.child = spawn(process.execPath, [...process.execArgv, walkFile, String(port)], { stdio: "inherit", env });
            state.child.on("error", (e) => resolve(`it could not be started: ${e.message}`));
            state.child.on("exit", (code, signal) => resolve(code === 0 ? undefined : signal ? `it was ended by ${signal}` : `it ended with status ${code}`));
        });
        state.child = undefined;
        if (ended) state.red.push(`the walk on the chain: ${ended}`);
        else green = true;
    }
} catch (e) {
    state.red.push(`the run itself: ${String(e?.message ?? e).split("\n")[0]}`);
    console.log(`FAIL the run itself stopped: ${e?.stack ?? e}`);
}
await finish();
process.exit(green && state.red.length === 0 && left().length === 0 ? 0 : 1);
