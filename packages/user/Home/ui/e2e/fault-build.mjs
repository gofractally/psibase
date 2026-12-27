// THE BUILD STEP OF A FAULT RUN: the one step that every fault run of this folder builds by (mock-faults.mjs,
// visitor-asks-faults.mjs, launcher-chain-faults.mjs, background-node-faults.mjs), and the one rule it answers by.
//
// A fault run plants a fault, builds, and walks what was built. A BUILD THAT FAILED IS NEVER TAKEN AS BUILT
// (`unbuilt`): one that ends with anything but 0, one that is ended by a signal (the run's own limit among them) and
// one that cannot be started, WHETHER OR NOT IT SAID ANYTHING; and, where the run can look at the page the build is to
// write, one that ends with 0 and wrote no page. That page's folder is emptied before the build, so a page that is
// there afterwards was written by THIS build, never by one before it. The reason is never empty: a run that is told
// one says the fault by name, walks nothing for it, and ends with 1.
//
// Held by mock-faults.selftest.mjs, which runs each of the four with stand-ins for its builds and its walks. A run
// that is handed stand-ins by FAULT_STAND_INS says so in its first line (`standIns`): what it prints is about the
// stand-ins, and is never to be read as a run of the file's own faults.
import { spawn } from "node:child_process";
import { existsSync, rmSync } from "node:fs";
import path from "node:path";

/**
 * THE STAND-INS A RUN IS HANDED (FAULT_STAND_INS: for mock-faults.selftest.mjs and nobody else): their folder, or
 * undefined where none is handed. Where one is, THIS SAYS SO, IN CAPITALS, and a run asks this before it prints
 * anything: the line is the first of whatever such a run prints. A run of the file's own faults does not print it.
 */
export const standIns = () => {
    const folder = process.env.FAULT_STAND_INS || undefined;
    if (folder) console.log("STAND-INS ARE IN USE (FAULT_STAND_INS IS SET): THIS IS NOT A RUN OF THIS FILE'S OWN FAULTS");
    return folder;
};

/**
 * A command to its end: what it printed (`out`), and how it ended: `status`; `signal`, what ended it (`limit`, in
 * milliseconds, is the caller's own: the command is ended when it has run that long); `error`, it could not be
 * started. `running`: a set the command is in while it runs (whoever stops the run ends what is in it). `shell`: the
 * command is a line for the shell.
 */
export const toItsEnd = (command, argv, { cwd, env, limit, running, shell } = {}) =>
    new Promise((done) => {
        const child = spawn(command, argv, { cwd, env: { ...process.env, ...env }, stdio: ["ignore", "pipe", "pipe"], shell });
        running?.add(child);
        let out = "";
        let error;
        child.stdout.on("data", (chunk) => (out += chunk));
        child.stderr.on("data", (chunk) => (out += chunk));
        const tooLong = limit ? setTimeout(() => child.kill("SIGKILL"), limit) : undefined;
        child.on("error", (failed) => (error = String(failed?.message ?? failed)));
        child.on("close", (status, signal) => {
            clearTimeout(tooLong);
            running?.delete(child);
            done({ out, status, signal, error });
        });
    });

/**
 * WHY A COMMAND DID NOT DO ITS PART; null where it did. It did: it ended by itself with 0 (or with one of `well`),
 * and nothing it was to leave is `lacking`. Whatever else has a reason, AND THE REASON IS NEVER EMPTY, whatever the
 * command did or did not say. `what`: what the command is called in the reason. `made`: what `toItsEnd` gives.
 */
export const notDone = (what, made, { well = [0], lacking } = {}) => {
    const said = made.out.trim().split("\n").slice(-6).join(" | ");
    const how = made.error ? `could not be started (${made.error})` : made.signal ? `was ended by ${made.signal}` : !well.includes(made.status) ? `ended with ${made.status}` : lacking ? `ended with ${made.status} and ${lacking}` : null;
    return how === null ? null : `${what} ${how}${said ? `: ${said}` : ", and said nothing"}`;
};

/** WHY A BUILD IS NOT TAKEN AS BUILT; null where it is. Built: the command ended by itself with 0, and the page is there. */
export const unbuilt = (made, pageThere) => notDone("the build", made, { lacking: pageThere ? undefined : "wrote no page" });

/**
 * THE BUILD STEP. The command is run to its end, and the answer is null (built) or why it is not taken as built
 * (`unbuilt`). `page`: the file the build is to write. ITS FOLDER IS EMPTIED FIRST (it is the build's own: nothing
 * else is kept there), and the build is built only if the page is there when it has ended. No `page`: what is built
 * is put where this run cannot look (a chain), and how the command ended is all that is known.
 */
export const buildStep = async ({ command, argv, cwd, env, limit, running, page }) => {
    if (page) rmSync(path.dirname(page), { recursive: true, force: true });
    const made = await toItsEnd(command, argv, { cwd, env, limit, running });
    return unbuilt(made, page ? existsSync(page) : true);
};
