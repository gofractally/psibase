#!/usr/bin/env node
// Gives ONE account something for the home page (www.<root>) to show: two
// tokens with a balance in the tokens2 service, and one transfer waiting for
// it. Small on purpose (the home page's card lists a few balances; the long
// history seed-wallet.mjs makes is for the wallet's pages).
//
//   node seed-home.mjs [--build ~/psibase-tokens2-build] --chain <the node's directory>
//        --target https://psibase.localhost:<port> [--user NAME] [--out /tmp/page-load-home-<port>]
//
// The account is secured by a key this script generates and keeps in
// <out>/<user>.pem; page-load.mjs signs in as it with --account/--key-file.
// The counterparty is created with `psibase create -i` (no key).
//
// The CLI reads service schemas, which the identity gate refuses to a client
// that is not signed in; the gate is switched off while this runs and put
// back as it was at the end (also when the script fails).
import { execFileSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";

const args = process.argv.slice(2);
const opt = (name, fallback) => {
    const i = args.indexOf("--" + name);
    return i < 0 ? fallback : args[i + 1];
};
// The chain is named by whoever runs this: there is no default target.
if (!opt("target", "")) {
    console.error("usage: --target https://psibase.localhost:<port> is required (there is no default)");
    process.exit(2);
}
const target = new URL(opt("target", ""));
const PORT = target.port || "443";
const HOST = target.hostname;
const BUILD = opt("build", path.join(os.homedir(), "psibase-tokens2-build"));
const CHAIN = opt("chain", "");
if (!CHAIN) {
    console.error("usage: --chain <the node's directory> is required (there is no default)");
    process.exit(2);
}
const OUT = opt("out", `/tmp/page-load-home-${PORT}`);
const rand = () => Array.from({ length: 5 }, () => String.fromCharCode(97 + Math.floor(Math.random() * 26))).join("");
const USER = opt("user", "plh" + rand());
const OTHER = `${USER}c`;
const CLI = path.join(BUILD, "rust/release/psibase");
const NODE = ["-a", `http://${HOST}/`, "--proxy", `unix:${CHAIN}/socket`];
fs.mkdirSync(OUT, { recursive: true });

const cli = (...a) => execFileSync(CLI, a, { encoding: "utf8", stdio: ["pipe", "pipe", "pipe"] });
// (An admin's request: over the node's socket, which needs no sign-in; the service is named by the Host of the URL.)
const curl = (...a) => execFileSync("curl", ["-sS", "--unix-socket", `${CHAIN}/socket`, ...a], { encoding: "utf8" });
const gateUrl = `http://x-http.${HOST}/identity_gate`;
// What `sender`'s action `method` returned, from a pushed transaction's
// trace. (A new token's number is read here: the query that lists an
// account's tokens answers that account's session only, and this script
// has none.)
const returned = (trace, sender, method) => {
    const walk = (x) => {
        if (!x || typeof x !== "object") return undefined;
        if (x.action?.sender === sender && x.action?.method === method && x.retval != null) return x.retval;
        for (const v of Object.values(x)) {
            const found = walk(v);
            if (found !== undefined) return found;
        }
        return undefined;
    };
    return walk(trace);
};

const KEY = path.join(OUT, `${USER}.wif`);
const KEY_PEM = path.join(OUT, `${USER}.pem`);
let n = 0;
/** Pushes one transaction and gives its trace. */
const push = (actions, sign) => {
    const file = path.join(OUT, `tx-${++n}.json`);
    fs.writeFileSync(file, JSON.stringify(actions));
    let trace;
    try {
        trace = JSON.parse(cli("push", ...NODE, "--trace", "json", ...(sign ? ["-s", KEY] : []), file));
    } catch (e) {
        throw new Error(`transaction ${n} (first action ${JSON.stringify(actions[0])}) failed:\n${(e.stderr || e.message).slice(-1500)}`);
    }
    fs.unlinkSync(file);
    return trace;
};
const act = (sender, method, data) => ({ sender, service: "tokens2", method, data });

const gateBefore = curl(gateUrl);
curl("-X", "PUT", gateUrl, "-H", "Content-Type: application/json", "-d", '{"required":false}', "-o", "/dev/null");
try {
    cli("key", "generate", "-o", KEY);
    fs.writeFileSync(KEY_PEM, cli("key", "show", "--private", "--pem", KEY), { mode: 0o600 });
    cli("create", ...NODE, "-k", KEY, USER);
    cli("create", ...NODE, "-i", OTHER);

    // Two tokens, 4 and 2 decimal places, one transaction each: `create` gives the new token's number.
    const tokens = [4, 2].map((precision) => {
        const id = returned(push([act(USER, "create", { precision, max_issued: String(10n ** 12n) })], true), USER, "create");
        if (!Number.isInteger(id)) throw new Error(`creating a token with ${precision} decimal places gave no number: ${JSON.stringify(id)}`);
        return { id, precision };
    });
    tokens.sort((a, b) => a.id - b.id);
    const units = (t, whole) => String(BigInt(whole) * 10n ** BigInt(t.precision));
    // 1,204.5 of the first and 300 of the second in the account's balance.
    push(tokens.map((t, i) => act(USER, "mint", { token_id: t.id, amount: units(t, i ? 400 : 1305), memo: "seed mint" })), true);
    // The counterparty accepts the first token (which opens its balance of it), is sent 100.5 of it and
    // 100 of the other (which waits for it: it has no balance of that one), and sends 7.5 back, which
    // waits for the account (it has not said that it accepts its own token from others).
    const own = (account) => ({ trustee: account, beneficiary: account, kind: 0, tag: "" });
    const send = (from, to, t, amount, memo) => act(from, "transfer", { token_id: t.id, from: own(from), to: own(to), amount, memo, data: "", flags: 0, terms: 0 });
    push([act(OTHER, "setState", { token_id: tokens[0].id, state: 1 })], false);
    push([send(USER, OTHER, tokens[0], String(1005000), "funding"), send(USER, OTHER, tokens[1], units(tokens[1], 100), "waits for them")], true);
    push([send(OTHER, USER, tokens[0], String(75000), "waiting for you")], false);
    const record = { target: target.origin, user: USER, keyFile: KEY_PEM, counterparty: OTHER, tokens, expected: { [`Token #${tokens[0].id}`]: "1,204.5000", [`Token #${tokens[1].id}`]: "300.00", "Waiting for you": "1" } };
    fs.writeFileSync(path.join(OUT, "seed.json"), JSON.stringify(record, null, 1));
    console.log(JSON.stringify(record));
} finally {
    curl("-X", "PUT", gateUrl, "-H", "Content-Type: application/json", "-d", gateBefore.trim() || '{"required":true}', "-o", "/dev/null");
    console.error(`identity gate put back: ${curl(gateUrl)}`);
}
