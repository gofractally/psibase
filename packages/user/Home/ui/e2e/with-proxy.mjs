// with-proxy.mjs: ONE COMMAND FOR A WALK THAT NEEDS THE WALKS' PROXY (./walk-proxy.mjs), ON A CHAIN THAT IS RUNNING
// ON THIS MACHINE. What live.mjs and launcher.mjs need and no chain brings: the block file the walk writes
// (WALK_BLOCK) and the proxy that reads it; Chromium is given its relays (WALK_RELAYS), WebKit its CONNECT-only
// proxy (WALK_PROXY). figures.mjs and settings.mjs need neither in Chromium; in WebKit they take WALK_PROXY where
// no name server is to be asked, and are run by this the same way.
//
//   1. a run folder of its own, under the system's temporary folder: the block file is in it (the proxy makes it,
//      empty);
//   2. the proxy, in this process, on 127.0.0.1 (what it listens on and passes: the top of ./walk-proxy.mjs):
//      Chromium: a relay for every host ("*") and one for the App Store's (appstore.<host>, the one host the walks
//      refuse by itself); WebKit (WALK_BROWSER=webkit): the CONNECT-only proxy;
//   3. the walk, a process of its own, started as this was (the same node, the same options) with WALK_BLOCK and
//      WALK_RELAYS, or WALK_PROXY, added to this command's own environment: everything else the walk needs is
//      given to this command as it would be given to the walk (its header says what);
//   4. when the walk has ended, the proxy is closed and the run folder removed, and the exit status is the walk's.
//      A WALK THAT HAS NOT ENDED AFTER WALK_LIMIT_MINUTES [45] IS STOPPED, with all it started, and the status is
//      124. The same is done when this command is told to end (SIGINT, SIGTERM).
//
//   PSIBASE_HOST=<host> PSIBASE_CA=<the CA's directory> [the walk's own variables]
//   [WALK_PORTS=<port>,<port>: the ports the proxy listens on (Chromium: both; WebKit: the first); not named: free
//   ones] [WALK_LIMIT_MINUTES=<minutes>]
//       node with-proxy.mjs <walk>.mjs <https-port>
//
// It asks the chain nothing and changes nothing on it. It removes nothing but its own run folder.
import { spawn } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { startWalkProxy } from "./walk-proxy.mjs";

const [walk, port] = process.argv.slice(2);
const host = process.env.PSIBASE_HOST;
if (!walk || !fs.existsSync(walk) || !/^\d+$/.test(port ?? "") || !host) {
    console.error("usage: PSIBASE_HOST=<host> [the walk's own variables] node with-proxy.mjs <walk>.mjs <https-port>   (see the top of this file)");
    process.exit(2);
}
const WEBKIT = process.env.WALK_BROWSER === "webkit";
const [first = 0, second = 0] = (process.env.WALK_PORTS ?? "").split(",").filter(Boolean).map(Number);
const MINUTES = Number(process.env.WALK_LIMIT_MINUTES ?? 45);
/** The one host the walks refuse by itself (their STORE_APP): it has a relay of its own. */
const STORE = `appstore.${host}`;

const run = fs.mkdtempSync(path.join(os.tmpdir(), "home-walk-proxy-"));
const blockFile = path.join(run, "block");
let proxy, child, limit, over = false; // prettier-ignore
/** The end, once: the walk stopped if it is still going (it and all it started: the process group made for it below), the proxy closed, the run folder removed. */
const end = async (status) => {
    if (over) return;
    over = true;
    clearTimeout(limit);
    if (child?.pid && child.exitCode === null && child.signalCode === null)
        try {
            process.kill(-child.pid, "SIGKILL");
        } catch {
            // (It ended in this very moment: there is nothing left to stop.)
        }
    proxy?.close();
    fs.rmSync(run, { recursive: true, force: true });
    process.exit(status);
};
process.on("SIGINT", () => void end(130));
process.on("SIGTERM", () => void end(143));

try {
    proxy = await startWalkProxy({ chain: host, port: Number(port), blockFile, ...(WEBKIT ? { connect: first } : { relays: { "*": first, [STORE]: second } }) });
} catch (e) {
    console.error(`with-proxy: not started: ${e.message}`);
    await end(2);
}
const given = WEBKIT ? { WALK_PROXY: `http://127.0.0.1:${proxy.connect}` } : { WALK_RELAYS: Object.entries(proxy.relays).map(([name, at]) => `${name}=${at}`).join(",") };
console.error(`with-proxy: ${Object.entries(given).map(([name, value]) => `${name}=${value}`).join(" ")} WALK_BLOCK=${blockFile}; the walk has ${MINUTES} minutes`);
child = spawn(process.execPath, [...process.execArgv, walk, port], { stdio: "inherit", detached: true, env: { ...process.env, WALK_BLOCK: blockFile, ...given } });
limit = setTimeout(() => {
    console.error(`with-proxy: FAILED: the walk had not ended after ${MINUTES} minutes: stopped`);
    void end(124);
}, MINUTES * 60000);
child.on("error", (e) => {
    console.error(`with-proxy: the walk could not be started: ${e.message}`);
    void end(2);
});
child.on("exit", (status) => void end(status ?? 1));
