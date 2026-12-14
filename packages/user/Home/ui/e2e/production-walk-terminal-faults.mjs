// PLANTED FAULTS for the production walk's part 2 (B), the terminal: each must make the walk FAIL at the step named.
//   node production-walk-terminal-faults.mjs <hand-off.json> <fault>
//   wrong-code     the person types another code than the terminal shows  -> the first step at the Vault's page
//   no-passkey     the browser has no passkey when the link is opened     -> the first step at the Vault's page
//   password-first the vault has a password before the first hand-off     -> the step before it (the new terminal's vault has no password)
//   never-unlocked the vault's password is lost after it is chosen        -> the unlock step
//   not-sent       the terminal says "sent" and pushes nothing            -> the step where B's session reads the chain
import { execFileSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { personWalk } from "./production-walk-person.mjs";
import { terminalWalk } from "./production-walk-terminal.mjs";
const handOff = JSON.parse(fs.readFileSync(process.argv[2], "utf8"));
const faults = {
    // The vault is not one without a password when the first hand-off comes: it takes the keys in.
    "password-first": async (state) => {
        const run = (args, input) => execFileSync(handOff.tools.clpsi, [...state.node, ...args], { env: state.env, input, timeout: 60000, stdio: ["pipe", "ignore", "ignore"] });
        run(["vault", "unlock", "--password-stdin"], "a password before its time\n");
        run(["vault", "lock"]);
    },
    "wrong-code": async (state) => void (state.typed = "AAAA-AAAA-AAAA"),
    "no-passkey": async (state) => void (await state.person.cdp.send("WebAuthn.clearCredentials", { authenticatorId: state.person.authenticatorId })),
    // What the walk keeps as the vault's password is not what the vault was given.
    "never-unlocked": async (state) => {
        Object.defineProperty(state, "password", { get: () => "another password altogether", set: () => {} });
    },
    // A terminal client that answers a send with a receipt and sends nothing (everything else is the real one's).
    "not-sent": async (state) => {
        const real = handOff.tools.clpsi;
        const fake = path.join(state.home, "clpsi-that-sends-nothing");
        fs.writeFileSync(fake, `#!/bin/sh\ncase " $* " in *" call tokens send "*) echo '{"transaction":"${"ab".repeat(32)}"}'; exit 0;; esac\nexec "${real}" "$@"\n`, { mode: 0o700 });
        // The locked vault's refused send must still be the real one's: the fake stands in only once the terminal is signed in.
        Object.defineProperty(state, "clpsi", { get: () => (fs.existsSync(path.join(state.home, "session.json")) && /"user": "/.test(fs.readFileSync(path.join(state.home, "session.json"), "utf8")) ? fake : real) });
    },
};
const fault = process.argv[3];
if (!faults[fault]) throw new Error(`no such fault: ${fault}`);
const { people, accounts, lib, done } = await personWalk(handOff);
await terminalWalk(handOff, { person: people[0], name: accounts[0], other: people[1], otherName: accounts[1], lib, plant: faults[fault] });
await done();
