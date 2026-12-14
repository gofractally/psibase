// THE PRODUCTION WALK, both parts in ONE process (a virtual authenticator's passkey cannot be moved to another
// browser with its secret, so the admin's touches of part 2 are made by part 1's own browser):
//   part 1  packages/local/XAdmin/ui/e2e/production-walk.mjs: a node started as a person starts one, the admin's
//           passkey, the chain booted, sign-up opened. It returns the hand-off and keeps its node and browser.
//   part 2  packages/user/Home/ui/e2e/production-walk-person.mjs (a person signs up by passkey, pays, signs out
//           and in again, pays) and production-walk-terminal.mjs (that person's terminal, its vault locked).
// No flag anywhere: part 2 refuses a hand-off whose vault was unlocked for development.
//
// THIS IS THE ONLY ENTRY of part 2: what only the node's operator may ask is asked by the admin's own page, and the
// admin's passkey is in part 1's browser, so no second process can go on from a hand-off kept in a file.
//
//   node production-walk.mjs <build-dir> <https-port> <chain-dir> [person:<fault> | terminal:<fault>]
//   A FAULT (production-walk-person-faults.mjs, production-walk-terminal-faults.mjs) is planted in part 2 after a
//   part 1 of its own: the run must then FAIL, at the step the fault's own line names.
//   PSIBASE_HOST  the network's host name, under .localhost
//   PSIBASE_CA    a directory with ca.pem and ca.key of a CA made FOR THE WALK (required: no default, so that
//                 nobody's own CA is used by accident)
//   KEEP_RUNNING=1 leave the node running at the end
// Run from a directory that holds node_modules/playwright-core and copies of the files named above (and the two
// files of faults), part 1's as production-walk-node.mjs (production-walk.sh makes it). The hand-off is written to <chain-dir>.handoff.json.
//
// NOT YET WALKED, part 2 (C), the host's key on a real vault. It waits until x-files AND the admin page's vault door
// are both on head (today each is on a line without the other). The steps, in a script of its own:
//   1. `GET /config` at x-files (the node's socket): vault unlocked, `published` true, `key` the one the chain's
//      Hosts registry holds for the host's account.
//   2. prepare("x-files.host") by the admin's touch: `next_key` appears, `key` and `published` unchanged.
//   3. activate("x-files.host") by the admin's touch: `key` is the next one, `epoch` one more, `published` false.
//   4. THE HOST'S ACCOUNT publishes it (`hosts.setKey`, signed by that account's own key, not the producers'):
//      `published` true, the chain's key the new one, a root stored before the rotation read back signed by it.
//   5. setSecret("x-files.relay", s) by the admin's touch: `GET /v1/ice` with a session answers a credential equal
//      to base64(HMAC-SHA1(s, username)); before it, and after removeSecret, 503 `no-relay-secret`.
//      (Needs an x-files session: no browser or terminal path to one is known yet.)
//   Installing Hosts and x-files and making and funding the host's account go through asProducer
//   (production-walk-producer.mjs), which has no implementation yet.
import fs from "node:fs";
const [build, port, chainDir, planted] = process.argv.slice(2);
const [, plantedIn, fault] = /^(person|terminal):(.+)$/.exec(planted ?? "") ?? [];
if (!build || !/^\d+$/.test(port ?? "") || !chainDir || !process.env.PSIBASE_CA || (planted !== undefined && !plantedIn)) {
    console.error("usage: PSIBASE_CA=<the walk's own CA directory> node production-walk.mjs <build-dir> <https-port> <chain-dir> [person:<fault> | terminal:<fault>]");
    process.exit(2);
}
// (A fault nobody wrote is refused before a node is started for it.)
const faultsOf = plantedIn === "person" ? (await import("./production-walk-person-faults.mjs")).personFaults : plantedIn === "terminal" ? (await import("./production-walk-terminal-faults.mjs")).terminalFaults : undefined;
if (faultsOf && !Object.hasOwn(faultsOf({ signup: {}, admin: {}, tools: {} }), fault)) {
    console.error(`no such fault: ${planted}`);
    process.exit(2);
}
const one = await import("./production-walk-node.mjs");
const handOff = await one.partOne({ build, port, chainDir, host: process.env.PSIBASE_HOST, ca: process.env.PSIBASE_CA, packageSet: process.env.PACKAGE_SET ?? "prod", openSignup: true });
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
// What only the node's operator may ask is asked by the admin's own page (part 1's browser): the socket of a node
// that is not a test node is nobody's way in.
const operator = async (service, target) => {
    const said = await one.pageAskNode(service, target);
    if (said.status !== 200) throw new Error(`${service}${target}, asked as the node's admin: ${said.status} ${said.text.slice(0, 200)}`);
    return JSON.parse(said.text);
};
const the = faultsOf?.(handOff)[fault];
if (the) console.log(`\nPLANTED: ${planted}\n`);
if (plantedIn === "person") the.before?.();
const { people, accounts, lib, done } = await personWalk(handOff, { operator, plant: plantedIn === "person" ? the.plant : undefined }).catch((e) => {
    console.log(`REFUSED: ${e.message}`);
    process.exit(1);
});
await terminalWalk(handOff, { person: people[0], name: accounts[0], other: people[1], otherName: accounts[1], lib, plant: plantedIn === "terminal" ? the : undefined });
await done();
