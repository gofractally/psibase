#!/usr/bin/env node
// Gives ONE account a realistic wallet in both token services, so that the
// page-load figures are taken on pages that have something to show.
//
//   node seed-wallet.mjs [--build ~/psibase-tokens2-build] [--chain /tmp/tokens2-chain]
//        [--target https://psibase.localhost:8563] [--services tokens2,tokens]
//        [--user NAME] [--transfers 1000] [--out /tmp/page-load-seed-<port>]
//
// What it creates (the same in `tokens2` and in the old `tokens` service):
//   - the measured account (default: a new name), secured by a secp256k1 key
//     this script generates and KEEPS in <out>/<user>.wif (and .pem). The browser signs in
//     as it by importing that key file (page-load.mjs --account/--key-file,
//     wallet-activity.mjs --seed), so the chain's sign-in is not weakened;
//   - 5 counterparties that accept transfers automatically (in tokens2 that
//     is said for each token, `setState`; in the old service once, for all)
//     and 1 that does not, created with `psibase create -i` (no key: anyone
//     may act as them, which is what lets one script send "their" transfers);
//   - 5 tokens with 0, 2, 4, 6 and 8 decimal places, created and minted by the
//     measured account (1,000,000 whole tokens each; in the old service the
//     account first takes the NFT that carries each token's ownership);
//   - 25 funding transfers (each token to each automatic counterparty);
//   - 3 transfers TO the measured account that stay waiting for it (sent
//     before it turns automatic acceptance on), on three tokens;
//   - automatic acceptance turned on for the measured account;
//   - --transfers (default 1000) transfers minus the 25 above, alternating
//     sent and received, spread over the 5 tokens and the 5 counterparties,
//     a third of them with a memo;
//   - 3 transfers FROM the measured account to the counterparty that does not
//     accept automatically, which stay waiting, on three tokens.
// Actions go 50 to a transaction through the `psibase` CLI over the node's
// unix socket, signed with the measured account's key.
//
// The CLI reads service schemas, which the identity gate refuses to a client
// that is not signed in; the gate is therefore switched off while this runs
// and put back as it was at the end (also when the script fails).
//
// It records what it sent in <out>/seed.json. What the chain then holds is
// checked by wallet-activity.mjs --seed ... --verify, signed in as the account.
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
const CHAIN = opt("chain", "/tmp/tokens2-chain");
const OUT = opt("out", `/tmp/page-load-seed-${PORT}`);
const SERVICES = opt("services", "tokens2,tokens").split(",");
const TRANSFERS = Number(opt("transfers", 1000));
const BATCH = Number(opt("batch", 50));
const rand = () => Array.from({ length: 5 }, () => String.fromCharCode(97 + Math.floor(Math.random() * 26))).join("");
const USER = opt("user", "plu" + rand());
const PRECISIONS = [0, 2, 4, 6, 8];
const CLI = path.join(BUILD, "rust/release/psibase");
const NODE = ["-a", `http://${HOST}/`, "--proxy", `unix:${CHAIN}/socket`];
fs.mkdirSync(OUT, { recursive: true });

const cli = (...a) => execFileSync(CLI, a, { encoding: "utf8", stdio: ["pipe", "pipe", "pipe"], maxBuffer: 64 << 20 });
// (An admin's request: over the node's socket, which needs no sign-in; the service is named by the Host of the URL.)
const curl = (...a) => execFileSync("curl", ["-sS", "--unix-socket", `${CHAIN}/socket`, ...a], { encoding: "utf8" });
const gateUrl = `http://x-http.${HOST}/identity_gate`;
const gql = (service, query) =>
    JSON.parse(execFileSync("curl", ["-sS", "--unix-socket", `${CHAIN}/socket`, `http://${service}.${HOST}/graphql`, "-H", "Content-Type: application/graphql", "-d", query], { encoding: "utf8" }));

// The key as the CLI takes it (WIF, signing for the compressed public key, the
// form the sign-in page also claims) and as the sign-in page imports it (PEM).
const KEY = path.join(OUT, `${USER}.wif`);
const KEY_PEM = path.join(OUT, `${USER}.pem`);
let n = 0;
/** Pushes one transaction; with `traced`, gives its trace. */
const push = (actions, sign = true, traced = false) => {
    const file = path.join(OUT, `tx-${++n}.json`);
    fs.writeFileSync(file, JSON.stringify(actions));
    let out;
    try {
        out = cli("push", ...NODE, ...(traced ? ["--trace", "json"] : []), ...(sign ? ["-s", KEY] : []), file);
    } catch (e) {
        throw new Error(`transaction ${n} (${actions.length} actions, first ${JSON.stringify(actions[0])}) failed:\n${(e.stderr || e.message).slice(-1500)}`);
    }
    fs.unlinkSync(file);
    return traced ? JSON.parse(out) : undefined;
};
// What `sender`'s action `method` returned, from a pushed transaction's
// trace. (A new tokens2 token's number is read here: the query that lists
// an account's tokens answers that account's session only, and this
// script has none.)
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
const pushAll = (actions, what) => {
    for (let i = 0; i < actions.length; i += BATCH) push(actions.slice(i, i + BATCH));
    console.error(`  ${what}: ${actions.length} actions in ${Math.ceil(actions.length / BATCH)} transaction(s)`);
};

// How each service spells the same things. `act(sender, method, data)` is
// an action of the service.
const own = (account) => ({ trustee: account, beneficiary: account, kind: 0, tag: "" });
const SPEC = {
    tokens2: {
        amount: (units) => String(units),
        // The tokens, created one transaction each: `create` gives the new
        // token's number.
        createAll: (act, user, max) =>
            PRECISIONS.map((precision) => {
                const id = returned(push([act(user, "create", { precision, max_issued: String(max(precision)) })], true, true), user, "create");
                if (!Number.isInteger(id)) throw new Error(`tokens2: creating a token with ${precision} decimal places gave no number: ${JSON.stringify(id)}`);
                return { id, precision };
            }),
        extraBeforeMint: () => [],
        // Accepting is said per token (state 1), and is what opens an
        // account's balance of it: until then what it is sent waits.
        accept: (act, names, tokens) => names.flatMap((name) => tokens.map((t) => act(name, "setState", { token_id: t.id, state: 1 }))),
        // From one account's own balance to another's; flags 0: no merkle
        // event, and it waits only where the receiver does not accept.
        transfer: (act, from, to, t, units, memo) =>
            act(from, "transfer", { token_id: t.id, from: own(from), to: own(to), amount: String(units), memo, data: "", flags: 0, terms: 0 }),
    },
    tokens: {
        amount: (units) => ({ value: String(units) }),
        // Every token of the service that was not there before (ids are
        // consecutive from 1): a new token's ownership is an NFT that waits
        // for its creator to take it, so "owned by" says nothing until
        // extraBeforeMint has run. Created one transaction each so that
        // their order is known.
        createAll: (act, user, max) => {
            const all = () => {
                const found = [];
                for (let id = 1; ; id++) {
                    const t = gql("tokens", `{ token(tokenId: "${id}") { id precision nftId } }`).data.token;
                    if (!t) return found;
                    found.push(t);
                }
            };
            const before = new Set(all().map((t) => t.id));
            for (const precision of PRECISIONS) push([act(user, "create", { precision, max_issued_supply: { value: String(max(precision)) } })]);
            let tokens = [];
            for (let i = 0; i < 20 && tokens.length < PRECISIONS.length; i++) {
                execFileSync("sleep", ["1"]);
                tokens = all().filter((t) => !before.has(t.id));
            }
            return tokens;
        },
        extraBeforeMint: (tokens, user) => tokens.map((t) => ({ sender: user, service: "nft", method: "debit", data: { nftId: t.nftId, memo: "token ownership" } })),
        // Accepting is said once for every token (flag 0 of the user settings).
        accept: (act, names) => names.map((name) => act(name, "setUserConf", { index: 0, enabled: true })),
        transfer: (act, from, to, t, units, memo) => act(from, "credit", { token_id: t.id, debitor: to, amount: { value: String(units) }, memo }),
    },
};

const gateBefore = curl(gateUrl);
console.error(`identity gate was ${gateBefore}; off while seeding`);
curl("-X", "PUT", gateUrl, "-H", "Content-Type: application/json", "-d", '{"required":false}', "-o", "/dev/null");
const record = { target: target.origin, user: USER, keyFile: KEY_PEM, keyWif: KEY, date: new Date().toISOString(), services: {} };
try {
    const autos = [1, 2, 3, 4, 5].map((i) => `${USER}c${i}`);
    const manual = `${USER}m`;
    record.counterparties = { automatic: autos, manual };
    if (!fs.existsSync(KEY)) cli("key", "generate", "-o", KEY);
    fs.writeFileSync(KEY_PEM, cli("key", "show", "--private", "--pem", KEY), { mode: 0o600 });
    cli("create", ...NODE, "-k", KEY, USER);
    for (const name of [...autos, manual]) cli("create", ...NODE, "-i", name);
    console.error(`accounts: ${USER} (key ${KEY_PEM}), ${autos.join(", ")} (automatic), ${manual} (manual)`);

    for (const service of SERVICES) {
        const S = SPEC[service];
        console.error(`${service}:`);
        const act = (sender, method, data) => ({ sender, service, method, data });
        const whole = (precision) => 10n ** BigInt(precision);
        const sent = { tokens: [], funding: 0, sends: 0, receipts: 0, pendingIn: 0, pendingOut: 0, mints: 0, memos: 0 };

        const tokens = S.createAll(act, USER, (precision) => 10_000_000n * whole(precision));
        if (tokens.length !== PRECISIONS.length) throw new Error(`${service}: ${tokens.length} of ${PRECISIONS.length} tokens are owned by ${USER}: ${JSON.stringify(tokens)}`);
        tokens.sort((a, b) => a.id - b.id);
        sent.tokens = tokens.map((t) => ({ id: t.id, precision: t.precision }));
        console.error(`  tokens: ${tokens.map((t) => `#${t.id} (${t.precision} dp)`).join(", ")}`);
        pushAll([...S.extraBeforeMint(tokens, USER), ...tokens.map((t) => act(USER, "mint", { token_id: t.id, amount: S.amount(1_000_000n * whole(t.precision)), memo: "seed mint" }))], "mint 1,000,000 of each");
        sent.mints = tokens.length;
        // counterparties: automatic acceptance on
        pushAll(S.accept(act, autos, tokens), "automatic acceptance for the counterparties");

        const credit = (from, to, t, units, memo) => S.transfer(act, from, to, t, units, memo);
        // funding: 10,000 whole tokens of each to each automatic counterparty
        const funding = [];
        for (const t of tokens) for (const name of autos) funding.push(credit(USER, name, t, 10_000n * whole(t.precision), "funding"));
        pushAll(funding, "funding transfers (sent)");
        sent.funding = funding.length;
        // waiting for the measured account: sent while it does not accept automatically
        const waitingIn = [0, 1, 2].map((i) => credit(autos[i], USER, tokens[i], 7n * whole(tokens[i].precision) + 1n, `waiting for you ${i + 1}`));
        pushAll(waitingIn, "transfers left waiting for the account");
        sent.pendingIn = waitingIn.length;
        pushAll(S.accept(act, [USER], tokens), "automatic acceptance for the account");
        // the bulk: alternately sent and received
        const bulk = [];
        const count = Math.max(0, TRANSFERS - funding.length);
        for (let i = 0; i < count; i++) {
            const t = tokens[(i * 7 + (i >> 3)) % tokens.length];
            const other = autos[(i * 3 + (i >> 5)) % autos.length];
            // 0.01 to 9.99 whole tokens where the precision allows, else 1 to 9 units
            const units = t.precision >= 2 ? BigInt(1 + ((i * 37) % 999)) * 10n ** BigInt(t.precision - 2) : BigInt(1 + (i % 9));
            const memo = i % 3 === 0 ? `seed ${i + 1}` : "";
            if (memo) sent.memos++;
            // received first, so that after the 25 funding sends the totals come out even
            if (sent.receipts < TRANSFERS / 2 && (i % 2 === 0 || sent.sends + funding.length >= TRANSFERS / 2)) {
                bulk.push(credit(other, USER, t, units, memo));
                sent.receipts++;
            } else {
                bulk.push(credit(USER, other, t, units, memo));
                sent.sends++;
            }
        }
        pushAll(bulk, "transfers, alternately received and sent");
        const waitingOut = [2, 3, 4].map((i) => credit(USER, manual, tokens[i], 3n * whole(tokens[i].precision) + 2n, `awaiting acceptance ${i + 1}`));
        pushAll(waitingOut, "transfers left waiting for the manual counterparty");
        sent.pendingOut = waitingOut.length;
        record.services[service] = sent;
        console.error(`  ${service}: sent by ${USER}: ${sent.funding} funding + ${sent.sends}; received: ${sent.receipts}; waiting in ${sent.pendingIn}, out ${sent.pendingOut}; mints ${sent.mints}`);
    }
} finally {
    curl("-X", "PUT", gateUrl, "-H", "Content-Type: application/json", "-d", gateBefore.trim(), "-o", "/dev/null");
    console.error(`identity gate put back: ${curl(gateUrl)}`);
    fs.writeFileSync(path.join(OUT, "seed.json"), JSON.stringify(record, null, 1));
    console.error(`written ${path.join(OUT, "seed.json")}`);
}
