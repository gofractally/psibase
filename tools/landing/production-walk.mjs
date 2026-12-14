// THE PRODUCTION WALK, both parts in ONE process (a virtual authenticator's passkey cannot be moved to another
// browser with its secret, so the admin's touches of part 2 are made by part 1's own browser):
//   part 1  packages/local/XAdmin/ui/e2e/production-walk.mjs: a node started as a person starts one, the admin's
//           passkey, the chain booted, sign-up opened. It returns the hand-off and keeps its node and browser.
//   part 2  packages/user/Home/ui/e2e/production-walk-person.mjs (a person signs up by passkey, pays, signs out
//           and in again, pays) and production-walk-terminal.mjs (that person's terminal, its vault locked).
// No flag anywhere: part 2 refuses a hand-off whose vault was unlocked for development.
//
//   node production-walk.mjs <build-dir> <https-port> <chain-dir>
//   PSIBASE_HOST  the network's host name, under .localhost
//   PSIBASE_CA    a directory with ca.pem and ca.key of a CA made FOR THE WALK (required: no default, so that
//                 nobody's own CA is used by accident)
//   KEEP_RUNNING=1 leave the node running at the end
// Run from a directory that holds node_modules/playwright-core and copies of the files named above, part 1's as
// production-walk-node.mjs (production-walk.sh makes it). The hand-off is written to <chain-dir>.handoff.json.
import fs from "node:fs";
const [build, port, chainDir] = process.argv.slice(2);
if (!build || !/^\d+$/.test(port ?? "") || !chainDir || !process.env.PSIBASE_CA) {
    console.error("usage: PSIBASE_CA=<the walk's own CA directory> node production-walk.mjs <build-dir> <https-port> <chain-dir>");
    process.exit(2);
}
const one = await import("./production-walk-node.mjs");
const handOff = await one.partOne({ build, port, chainDir, host: process.env.PSIBASE_HOST, ca: process.env.PSIBASE_CA, packageSet: process.env.PACKAGE_SET ?? "prod" });
fs.writeFileSync(`${chainDir}.handoff.json`, `${JSON.stringify(handOff, null, 2)}\n`);
// However part 2 ends (a failed step ends the process), the node part 1 started is stopped by its PID.
process.on("exit", () => {
    if (process.env.KEEP_RUNNING === "1") return void console.log(`the node is left running (pid ${handOff.node.pid}); the hand-off is in ${chainDir}.handoff.json`);
    try {
        process.kill(handOff.node.pid);
    } catch {}
});
if (handOff.walk.failed.length) {
    console.log(`part 1 failed (${handOff.walk.failed.join("; ")}): part 2 is not run`);
    process.exit(1);
}
if (!handOff.signup.open) {
    console.log(`part 2 is not run: sign-up is not open on this chain (${handOff.signup.openWhy})`);
    process.exit(1);
}
const { personWalk } = await import("./production-walk-person.mjs");
const { terminalWalk } = await import("./production-walk-terminal.mjs");
const { people, accounts, lib, done } = await personWalk(handOff);
await terminalWalk(handOff, { person: people[0], name: accounts[0], other: people[1], otherName: accounts[1], lib });
await done();
