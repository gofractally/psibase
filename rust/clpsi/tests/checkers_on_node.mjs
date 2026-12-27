// `clpsi checkers` MEETS A REAL NODE (gofractally/psibase#3275).
//
// The command prints the node's list of key checkers (GET /common/checkers):
// which checker account holds which code now. Its own tests
// (rust/clpsi/tests/checkers_command.rs) play the node; here the node is a
// real one, and what the command prints is compared with what this program
// read from that node ITSELF, by a road that is not the command's.
//
// WHAT IT HOLDS, each a PASS or a FAIL line (status 1 on any FAIL):
//   1. This program reads the chain's own list, not through clpsi: GET
//      /common/checkers of transact's host over the node's socket, asking
//      for bytes; the bytes as they come, 16 for each entry (the account's
//      number, its 8 bytes least significant first, then the id's 8).
//   2. `clpsi ... checkers`: its lines are exactly that list, entry for
//      entry, in the node's order: `<account> <16 lowercase hex digits>`.
//   3. For every account of the list: `clpsi ... checkers <account>` prints
//      that entry's 16 hex digits and nothing else.
//   4. For every account: `clpsi ... checkers <account> --as-account-text`
//      prints the text of the account whose number is the id's 8 bytes read
//      least significant first. The text is compared with the one the
//      tree's own name codec writes for that number (packages/shared-ui/lib/
//      account-codec.ts, `accountName`: a name, or `#` and 13 characters,
//      `+n` for a low byte), and it is read back through the codec to the
//      same number.
//   5. An account that is not in the list, and a name no account has (it
//      holds no code): nothing printed, exit 1, and the command's sentence.
//   6. The command made no home: the folder it was told is its home does
//      not exist after all these runs.
// It prints the list it read and how many entries that is. It holds NO
// count and NO order of its own: whatever the node lists is the list.
//
// HOW IT IS RUN. By a keeper that has booted a chain and runs this program
// as its child (the client-host keeper of the Supervisor's page tests, in
// its mode that boots a bare test chain from a build folder and runs one
// program on it). Nothing is typed by hand. In its environment:
//   PSIBASE_HOST  the network's name; transact's host is `transact.<name>`
//   CHAIN_DIR     the chain's folder; the node listens on `<CHAIN_DIR>/socket`
//                 (a test node: plain http on the socket, the service named
//                 by the Host header)
//   CLPSI         the path of the clpsi program
//   PSIBASE_CA, NODE_EXTRA_CA_CERTS
//                 the run's CA; handed on to clpsi as they are. This program
//                 opens no TLS connection and reads no key.
//   CODEC         (not needed) another path of the name codec
//   TMPDIR        the run's temporary folder. This program writes nothing;
//                 the home it names for clpsi lies under it and is never
//                 made (step 6).
//
//   node rust/clpsi/tests/checkers_on_node.mjs
//
// Node 22.18 or later (it imports the codec's TypeScript as it is). No
// shell, no wait of a fixed length, no key.
import { spawnSync } from "node:child_process";
import fs from "node:fs";
import http from "node:http";
import os from "node:os";
import path from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

const here = path.dirname(fileURLToPath(import.meta.url));

function given(name) {
    const value = process.env[name];
    if (!value) {
        console.error(`checkers_on_node: ${name} is not set (the head of this file says how it is run)`);
        process.exit(2);
    }
    return value;
}

const HOST = given("PSIBASE_HOST");
const SOCKET = path.join(given("CHAIN_DIR"), "socket");
const CLPSI = given("CLPSI");
const CODEC = path.resolve(process.env.CODEC ?? path.join(here, "../../../packages/shared-ui/lib/account-codec.ts"));
const { accountName, accountNumberFromString } = await import(pathToFileURL(CODEC).href);

// A home for clpsi that does not exist. `clpsi checkers` reads and writes
// nothing under its home, so it is still not there at the end (step 6).
const HOME = path.join(os.tmpdir(), `clpsi-checkers-on-node-${process.pid}`);

let failed = 0;
function hold(step, what, held, otherwise) {
    if (held) {
        console.log(`PASS ${step} ${what}`);
    } else {
        ++failed;
        console.log(`FAIL ${step} ${what}: ${otherwise}`);
    }
}

function finish() {
    console.log(failed ? `checkers_on_node: ${failed} FAILED` : "checkers_on_node: all held");
    process.exit(failed ? 1 : 0);
}

// ---------------------------------------------------------------------
// 1. The chain's own list, read here.

/** One GET of transact's host over the node's socket, asking for bytes. */
function asked(pathname) {
    return new Promise((resolve) => {
        const request = http.request(
            {
                socketPath: SOCKET,
                method: "GET",
                path: pathname,
                headers: { Host: `transact.${HOST}`, Accept: "application/octet-stream" },
            },
            (reply) => {
                const parts = [];
                reply.on("data", (part) => parts.push(part));
                reply.on("end", () =>
                    resolve({
                        status: reply.statusCode,
                        type: reply.headers["content-type"] ?? "",
                        body: Buffer.concat(parts),
                    }),
                );
                reply.on("error", (error) => resolve({ error: String(error) }));
            },
        );
        request.setTimeout(30_000, () => request.destroy(new Error("the node did not answer in 30 s")));
        request.on("error", (error) => resolve({ error: String(error) }));
        request.end();
    });
}

const answer = await asked("/common/checkers");
const isTheList =
    !answer.error &&
    answer.status === 200 &&
    answer.type.split(";")[0].trim().toLowerCase() === "application/octet-stream" &&
    answer.body.length % 16 === 0;
hold(
    1,
    "the node answers its list of key checkers: 200, bytes, 16 for each entry",
    isTheList,
    answer.error ?? `status ${answer.status}, content type "${answer.type}", ${answer.body.length} bytes`,
);
if (!isTheList) {
    // Nothing to compare the command with.
    finish();
}

const entries = [];
for (let at = 0; at < answer.body.length; at += 16) {
    const number = answer.body.readBigUInt64LE(at);
    const id = answer.body.subarray(at + 8, at + 16);
    entries.push({ number, account: accountName(number), id, hex: id.toString("hex") });
}
console.log(`the node's list: ${entries.length} entries, ${answer.body.length} bytes`);
for (const entry of entries) {
    console.log(`  ${entry.account} ${entry.hex}`);
}

// ---------------------------------------------------------------------
// The command, run as a person runs it against a node on a socket.

function clpsi(...args) {
    const run = spawnSync(CLPSI, ["-a", `http://${HOST}`, "--proxy", `unix:${SOCKET}`, ...args], {
        env: { ...process.env, CLPSI_HOME: HOME },
        encoding: "utf8",
        stdio: ["ignore", "pipe", "pipe"],
        timeout: 60_000,
    });
    return { exit: run.status, printed: run.stdout ?? "", said: run.stderr ?? "", error: run.error ? String(run.error) : undefined };
}
const ran = (run, exit, printed, said) =>
    !run.error && run.exit === exit && run.printed === printed && run.said === said;
const shown = (run) => JSON.stringify(run);

/** What the command says of one entry, as its contract has it: the id, or
 *  why it gives none (an account listed twice; an id that names no code). */
function saidOf(entry, id) {
    if (entries.filter((other) => other.number === entry.number).length > 1) {
        return [1, "", `clpsi: the node's list of key checkers holds ${entry.account} twice\n`];
    }
    if (entry.id.every((byte) => byte === 0)) {
        return [1, "", `clpsi: ${entry.account} holds no code\n`];
    }
    return [0, `${id}\n`, ""];
}

// 2. The whole list.
const whole = clpsi("checkers");
hold(
    2,
    "`clpsi checkers` prints the node's list, entry for entry, in the node's order",
    ran(whole, 0, entries.map((entry) => `${entry.account} ${entry.hex}\n`).join(""), ""),
    shown(whole),
);

for (const entry of entries) {
    // 3. One account: its id's bytes in their order, alone.
    const one = clpsi("checkers", entry.account);
    hold(3, `\`clpsi checkers ${entry.account}\` prints its id alone`, ran(one, ...saidOf(entry, entry.hex)), shown(one));

    // 4. The id as an account's text: the number its 8 bytes are, least
    // significant first, as the tree's codec writes it; and read back.
    const idNumber = entry.id.readBigUInt64LE(0);
    const text = accountName(idNumber);
    const asText = clpsi("checkers", entry.account, "--as-account-text");
    hold(
        4,
        `\`clpsi checkers ${entry.account} --as-account-text\` prints the text of its id's number`,
        ran(asText, ...saidOf(entry, text)),
        `${shown(asText)}, the codec writes ${JSON.stringify(text)}`,
    );
    if (asText.exit === 0) {
        const back = accountNumberFromString(asText.printed.replace(/\n$/, ""));
        hold(
            4,
            `the text printed for ${entry.account} reads back to its id's 8 bytes`,
            back === idNumber,
            `${JSON.stringify(asText.printed)} reads back as ${back}, the id's number is ${idNumber}`,
        );
    }
}
if (!entries.length) {
    console.log("the list is empty: steps 3 and 4 had no account to ask for");
}

// 5. No entry: an account that holds code and checks no key, and a name no
// account has. (Each is taken only if the node does not list it.)
const listed = new Set(entries.map((entry) => entry.account));
const probes = [
    ["an account that is not a key checker", ["transact", "accounts", "setcode"]],
    ["a name no account has", ["no-such-checker", "nobody-checks", "not-a-checker"]],
];
for (const [what, names] of probes) {
    const name = names.find((candidate) => !listed.has(candidate));
    if (name === undefined) {
        hold(5, `${what}: a name the node does not list`, false, `it lists all of ${names.join(", ")}`);
        continue;
    }
    const none = [1, "", `clpsi: the node's list of key checkers holds no entry for ${name}\n`];
    for (const form of [[], ["--as-account-text"]]) {
        const run = clpsi("checkers", name, ...form);
        hold(
            5,
            `${what} (${["checkers", name, ...form].join(" ")}): nothing printed, exit 1, "holds no entry"`,
            ran(run, ...none),
            shown(run),
        );
    }
}

// 6. No home was made. (What a faulty clpsi made of it is taken away, the
// two files it could write and the folder, by name.)
const made = fs.existsSync(HOME);
hold(6, "the command made no home", !made, `${HOME} exists`);
if (made) {
    for (const name of ["session.json", "session.tmp"]) {
        fs.rmSync(path.join(HOME, name), { force: true });
    }
    try {
        fs.rmdirSync(HOME);
    } catch (error) {
        console.log(`could not be taken away (${error.code}): ${HOME}`);
    }
}

finish();
