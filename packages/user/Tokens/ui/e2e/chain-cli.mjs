// The command-line client for the browser scripts, pointed at the node a
// script drives: for what no page does (a service acting on its own
// account), and for the accounts and fuel a script needs on a chain that
// bills.
//
//   PSIBASE    the client (default ~/psibase-tokens-build/rust/release/psibase)
//   CHAIN_DIR  the node's directory, which holds its `socket` (default:
//              the /tmp/tokens-chain* whose psinode listens on the port)
//   NETWORK_TOKEN_ID  the number of the network's token, which fuel is
//              bought in and a new account is paid in: NAMED BY WHOEVER
//              RUNS THE SCRIPT, who made the token or knows which it is.
//              No service is asked for it. Not set: the chain has no such
//              token as far as this client knows, and it funds nothing
//              (`fuel`, `fund` and the payment of `account` send nothing).
//
// WHICH ACCOUNT BILLS IS ASKED OF THE CHAIN, and no account is named here:
// `transact`'s own setting, read once a run by the node's text query at
// `transact`'s host (`whoBills`, below). Where the chain names none,
// nobody bills, and no fuel is sent.
//   BOOT_KEY   the private key file of the producer's ACCOUNT (`prod`), on
//              a chain booted with a key (boot-chain.sh's BOOT_KEY). It
//              signs what is sent as `prod` and what is sent as the
//              producers': `root` and the services' own accounts
//              (`tokens` ...) end at the producers' authority, which the
//              producers' ACCOUNTS prove, and `psibase create` sends as
//              `root`. A chain booted without a key needs none.
//   BOOT_BLOCK_KEY  the producer's BLOCK-SIGNING key file (default:
//              `block.key` in CHAIN_DIR, where boot-chain.sh puts the one
//              it makes for a chain with BOOT_KEY). It signs blocks and
//              NOTHING ELSE: this client never signs a transaction with
//              it, except once, to see it refused (`producersSign`).
//
// EVERYTHING THIS CLIENT SENDS IS SIGNED. The accounts it makes
// (`cli.account`) authenticate with auth-sig and a key made for the run,
// and each push carries that key's signature and, where there is one, the
// producer's account's: so the same calls work on a chain with no
// `auth-any` (ProdDefault) and on one whose accounts sign with nothing
// (DevDefault, where a signature nobody asked for is checked and then not
// needed).
//
// A CHAIN WITH BOOT_KEY IS ASKED FIRST WHOSE SIGNATURE THE PRODUCERS'
// AUTHORITY TAKES (`producersSign`, below): the client is not made for a
// chain that answers otherwise.
import { execFileSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";

import { numberText } from "./names.mjs";

/**
 * The kind the network's billing service holds an account's fuel under:
 * its own (`psibase::services::virtual_server::KIND_FUEL`), and no kind
 * of the token service. (A number, and no account: which account bills is
 * the chain's to say, `whoBills`.)
 */
export const FUEL_KIND = 31;

/** A payment that WAITS for its receiver whatever the receiver takes in by itself (`TransferFlags::WAIT`). */
const WAIT = 2;

/**
 * WHICH SERVICE BILLS ON THE CHAIN, AS THE CHAIN SAYS IT: `transact`'s own
 * setting, read by the node's text query at `transact`'s host
 * (`query { billingService }`), over the node's socket. The account's
 * name; or `null` where the chain names none: nobody bills.
 *
 * AN ANSWER THAT IS NOT ONE IS NEVER TAKEN FOR "NOBODY BILLS": the node
 * not reached, the query refused, an answer that is no JSON or has no such
 * field each throw, in words that say the node did not answer. There is no
 * account to fall back to.
 *
 * `socket`: the node's socket; `host`: the network's host name; `token`:
 * who asks, as `psibase login` said it (the token alone). A NODE THAT
 * SERVES ONLY ITS OWN USERS ANSWERS NOBODY ELSE, over its socket as through
 * its port ("sign-in required"), so a chain booted by boot-chain.sh is
 * asked with one. The token goes to curl on its standard input: it is on
 * no command line and in no error's words.
 */
export function whoBills({ socket, host, token }) {
    const unanswered = (why) => new Error(`the node did not answer which service bills (query { billingService } at transact.${host}): ${why}`);
    // (curl's own file of options, read from its standard input: a value in quotes, `\` and `"` escaped.)
    const quoted = (text) => `"${text.replace(/\\/g, "\\\\").replace(/"/g, '\\"')}"`;
    const options = [
        `url = ${quoted(`http://transact.${host}/graphql`)}`,
        `unix-socket = ${quoted(socket)}`,
        'request = "POST"',
        'header = "Content-Type: application/graphql"',
        ...(token ? [`header = ${quoted(`Authorization: Bearer ${token}`)}`] : []),
        'data-binary = "query { billingService }"',
        "silent",
        "show-error",
        "max-time = 30",
    ];
    let said;
    try {
        said = execFileSync("curl", ["-K", "-"], { input: `${options.join("\n")}\n`, encoding: "utf8", stdio: ["pipe", "pipe", "pipe"] });
    } catch (e) {
        throw unanswered(`${e.stderr ?? ""}`.trim().split("\n").pop()?.slice(0, 160) || e.message);
    }
    const flat = said.replace(/\s+/g, " ").trim().slice(0, 160);
    let answer;
    try {
        answer = JSON.parse(said);
    } catch {
        throw unanswered(`it said ${JSON.stringify(flat)}`);
    }
    const data = answer?.data;
    if (answer?.errors || !data || typeof data !== "object" || !("billingService" in data)) throw unanswered(`it said ${JSON.stringify(flat)}`);
    const named = data.billingService;
    if (named === null) return null;
    if (typeof named !== "string" || !named) throw unanswered(`it said ${JSON.stringify(flat)}`);
    return named;
}

/**
 * The client for the node behind `port`, for a script that cannot do its
 * work without it. Where the client or the node's socket is missing the
 * script ENDS HERE, with one line that says which variable to set (exit
 * 2): a script that walked on would skip its set-up and fail later steps
 * for a reason that looks like the page's.
 */
export function requireCli(port) {
    const cli = findCli(port);
    if (cli) return cli;
    const bin = process.env.PSIBASE ?? path.join(os.homedir(), "psibase-tokens-build/rust/release/psibase");
    const dir = process.env.CHAIN_DIR;
    const why = !fs.existsSync(bin)
        ? `there is no psibase client at ${bin}: set PSIBASE to the client's path`
        : !dir
          ? `the node's directory is not known (no /tmp/tokens-chain* runs a node on port ${port}): set CHAIN_DIR to the directory that holds the node's socket`
          : `there is no socket at ${dir}/socket: set CHAIN_DIR to the directory that holds the node's socket`;
    console.error(`cannot run: ${why}`);
    process.exit(2);
}

/**
 * WHAT IS PUSHED AS `root` TO SEE WHOSE SIGNATURE THE PRODUCERS' AUTHORITY
 * TAKES: an action that changes nothing, that anybody may send, and that
 * every chain has, whatever it is booted with (`transact` asked which
 * service bills; what it answers is not read here).
 */
const ROOT_PROBE = JSON.stringify([{ sender: "root", service: "transact", method: "getBillingService", data: {} }]);

/**
 * ON A CHAIN BOOTED WITH A KEY, WHAT IS SENT AS THE PRODUCERS' NEEDS THE
 * SIGNATURE OF THE PRODUCER'S ACCOUNT, AND THE BLOCK KEY SIGNS NOTHING OF
 * IT (gofractally/psibase#2536). Four things are asked of the chain, and
 * what each answer other than the expected one means is said in the error
 * thrown:
 *
 *  1. a push as `root` with no signature (`ROOT_PROBE`, which changes
 *     nothing), over the node's socket, is REFUSED for want of `root`'s
 *     authorization. Taken: the producer's account takes anything (it is on
 *     auth-any: the chain was booted without `-k`).
 *  2. `psibase create` with no signature, through the https port as anybody
 *     can reach it, is REFUSED for want of authorization, and no such
 *     account exists afterwards (nobody can sign in as it). Made: as 1.
 *  3. the push of 1 signed with the BLOCK key alone is REFUSED for want of
 *     authorization. Taken: the chain's `producers` service counts
 *     block-signing keys, or the block key is the producer's account's too.
 *  4. the push of 1 signed with the producer's ACCOUNT's key is TAKEN.
 *     Refused: the key in the file is not the one the producer's account
 *     was booted with (`-k` named another, or the file is another
 *     chain's), and nothing here that acts as `root` or a service's
 *     account can work.
 *
 * `run` is the client's (arguments, standard input) over the socket; `bin`,
 * `host`, `port` are for the request through the port; `accountKey` is any
 * private key file (the account that must not come to exist would be on
 * it); `producerKey` and `blockKey` are the files of the producer's
 * account's key and of its block-signing key. Returns one line saying what
 * was seen.
 */
export function producersSign({ run, bin, host, port, accountKey, producerKey, blockKey }) {
    const probe = ROOT_PROBE;
    const said = (fn) => {
        try {
            fn();
            return null; // taken
        } catch (e) {
            return `${e.stderr ?? ""}${e.stdout ?? ""}`.trim() || e.message;
        }
    };
    const last = (text) => text.split("\n").filter(Boolean).pop()?.trim().slice(0, 160);
    const unauthorized = /Authorization for \S+ -> \S+ failed/;

    const unsigned = said(() => run(["push", "-"], probe));
    if (unsigned === null)
        throw new Error("an UNSIGNED push as `root` was taken: the producer's account takes anything (auth-any: this chain was booted without `-k`)");
    if (!unauthorized.test(unsigned)) throw new Error(`an unsigned push as \`root\` failed, but not for want of authorization: ${last(unsigned)}`);

    const name = `nokey${Array.from({ length: 5 }, () => String.fromCharCode(97 + Math.floor(Math.random() * 26))).join("")}`;
    const api = ["-a", `https://${host}:${port}/`];
    const created = said(() => execFileSync(bin, ["create", ...api, "-k", accountKey, name], { encoding: "utf8", stdio: ["ignore", "pipe", "pipe"] }));
    const signsIn = said(() => execFileSync(bin, ["login", ...api, "--sign", accountKey, name], { encoding: "utf8", stdio: ["ignore", "pipe", "pipe"] })) === null;
    if (created === null || signsIn)
        throw new Error(`an UNSIGNED \`psibase create ${name}\` through port ${port} made the account: the producer's account takes anything (auth-any: this chain was booted without \`-k\`)`);
    if (!unauthorized.test(created)) throw new Error(`an unsigned \`psibase create\` through port ${port} failed, but not for want of authorization: ${last(created)}`);

    const byBlockKey = said(() => run(["push", "--sign", blockKey, "-"], probe));
    if (byBlockKey === null)
        throw new Error(
            `a push as \`root\` signed with the BLOCK key alone (${blockKey}) was taken: this chain's \`producers\` service counts block-signing keys, or that key is the producer's account's too`,
        );
    if (!unauthorized.test(byBlockKey)) throw new Error(`a push as \`root\` signed with the block key alone failed, but not for want of authorization: ${last(byBlockKey)}`);

    const byAccount = said(() => run(["push", "--sign", producerKey, "-"], probe));
    if (byAccount !== null)
        throw new Error(
            `a push as \`root\` signed with the producer's account's key (${producerKey}) was refused: that key is not the one the producer's account was booted with (\`-k\` named another key, or the file is another chain's). ${last(byAccount)}`,
        );
    return `unsigned as root: "${last(unsigned)}"; unsigned create through the port: "${last(created)}", and no account ${name}; signed with the block key alone: "${last(byBlockKey)}"; signed with the producer's account's key: taken`;
}

/**
 * ON A CHAIN BOOTED WITHOUT A KEY (a test chain) the producer's account is
 * on auth-any, and it is that account's auth service which takes what is
 * sent as the producers' with no signature. Returns one line saying so;
 * throws if the chain refuses.
 */
export function producersOpen({ run }) {
    const probe = ROOT_PROBE;
    try {
        run(["push", "-"], probe);
    } catch (e) {
        throw new Error(`an unsigned push as \`root\` was refused on a chain booted without a key: ${`${e.stderr ?? ""}${e.stdout ?? ""}`.trim().split("\n").pop()?.slice(0, 160)}`);
    }
    return "unsigned as root: taken (the producer's account is on auth-any: a chain for tests)";
}

/** The client for the node behind `port`; `null` if it or the node's socket cannot be found. */
export function findCli(port) {
    const bin = process.env.PSIBASE ?? path.join(os.homedir(), "psibase-tokens-build/rust/release/psibase");
    let dir = process.env.CHAIN_DIR;
    if (!dir) {
        for (const name of fs.readdirSync("/tmp").filter((n) => n.startsWith("tokens-chain"))) {
            try {
                const pid = fs.readFileSync(`/tmp/${name}/psinode.pid`, "utf8").trim();
                const command = execFileSync("ps", ["-p", pid, "-o", "command="], { encoding: "utf8" });
                if (command.includes(`:${port} `) || command.trim().endsWith(`:${port}`)) dir = `/tmp/${name}`;
            } catch {
                // Not a running node's directory.
            }
        }
    }
    if (!dir || !fs.existsSync(bin) || !fs.existsSync(`${dir}/socket`)) return null;
    const run = (args, input) =>
        execFileSync(bin, [...args, "-a", `http://${process.env.PSIBASE_HOST ?? "psibase.localhost"}/`, "--proxy", `unix:${dir}/socket`], {
            input,
            encoding: "utf8",
            stdio: ["pipe", "pipe", "pipe"],
            // A trace of a billed transaction is some hundreds of kilobytes
            // an action; the default, 1 MB, is less than two actions' worth.
            maxBuffer: 256 * 1024 * 1024,
        });
    // The key of the accounts this client makes: one for the run, in a
    // file of its own that is removed when the script ends.
    const key = path.join(os.tmpdir(), `psibase-e2e-${process.pid}-${Date.now().toString(36)}.key`);
    execFileSync(bin, ["key", "generate", "-o", key], { stdio: ["ignore", "pipe", "pipe"] });
    process.on("exit", () => fs.rmSync(key, { force: true }));
    // The keys of a chain booted with a key: the producer's account's
    // (`prod`), which signs for the producers too (`root`, the services'
    // accounts), and its block-signing key, which this client uses only
    // to see it refused.
    const producerKey = process.env.BOOT_KEY;
    const blockKey = process.env.BOOT_BLOCK_KEY ?? (fs.existsSync(`${dir}/block.key`) ? `${dir}/block.key` : undefined);
    for (const [file, variable] of [
        [producerKey, "BOOT_KEY"],
        [blockKey, "BOOT_BLOCK_KEY"],
    ]) {
        if (file && !fs.existsSync(file)) {
            console.error(`cannot run: there is no key file at ${file} (${variable})`);
            process.exit(2);
        }
    }
    if (producerKey && !blockKey) {
        console.error(`cannot run: the chain has BOOT_KEY, and its block-signing key is not at ${dir}/block.key, where boot-chain.sh puts it: set BOOT_BLOCK_KEY to the file`);
        process.exit(2);
    }
    if (producerKey) {
        const what = "what is the producers' needs the producer's account's signature, and the block key signs nothing of it";
        try {
            console.log(`ok   ${what} — ${producersSign({ run, bin, host: process.env.PSIBASE_HOST ?? "psibase.localhost", port, accountKey: key, producerKey, blockKey })}`);
        } catch (e) {
            console.error(`FAIL ${what} — ${e.message}`);
            process.exit(1);
        }
    }
    const signing = ["--sign", key, ...(producerKey ? ["--sign", producerKey] : [])];
    /** A subcommand that sends a transaction, signed (see the top of this file). */
    const signed = ([sub, ...rest], input) => run([sub, ...signing, ...rest], input);
    const push = (actions) => signed(["push", "-"], JSON.stringify(actions));
    /**
     * Pushes actions and gives what `service`'s `method` returned to the
     * account that was pushed as its sender. (A trace has other calls of
     * the same method in it: a network that bills reads the sender's fuel
     * with the token service's own queries.)
     */
    const pushed = (actions, service, method) => {
        const trace = JSON.parse(signed(["push", "--trace", "json", "-"], JSON.stringify(actions)));
        if (trace.error) throw new Error(trace.error);
        // (A trace names an account by the text of its NUMBER, which for an account whose name is hashed is
        // `#...` and not the name it was pushed under: both are looked for. gofractally/psibase#2608)
        const senders = new Set(actions.filter((a) => a.service === service && a.method === method).flatMap((a) => [a.sender, numberText(a.sender)]));
        let found;
        const walk = (node) => {
            if (Array.isArray(node)) return node.forEach(walk);
            if (!node || typeof node !== "object") return;
            const action = node.action;
            if (senders.has(action?.sender) && action.service === service && action.method === method && node.retval !== undefined) found = node.retval;
            Object.values(node).forEach(walk);
        };
        walk(trace);
        return found;
    };
    const cli = { run, push, pushed, key };

    // THE NETWORK'S TOKEN IS NAMED BY WHOEVER RUNS THE SCRIPT
    // (NETWORK_TOKEN_ID): no service of the chain is asked which it is.
    // What is paid in it comes out of an ordinary account's OWN balance
    // (`prod`'s unless another payer is named), which whoever made the
    // token filled.
    /**
     * The network's token, which fuel is bought in, as NETWORK_TOKEN_ID
     * names it; 0 where it is not set: a chain with no such token, on
     * which this client funds nothing. A value that is no token's number
     * is an error, and never 0.
     */
    cli.networkToken = () => {
        const named = process.env.NETWORK_TOKEN_ID ?? "";
        if (named === "") return 0;
        if (!/^[1-9]\d*$/.test(named)) throw new Error(`NETWORK_TOKEN_ID is ${JSON.stringify(named)}: it names the network's token by its number`);
        return Number(named);
    };
    let billing;
    /**
     * The account the chain names as billing (`whoBills`), asked ONCE a
     * run; `null`: nobody bills. A chain that does not answer throws, each
     * time it is asked.
     *
     * ASKED AS `prod`, SIGNED IN FOR THE QUESTION (`psibase login`, with
     * the producer's account's key on a chain booted with one): a node that
     * serves only its own users answers a query of nobody else. The token
     * is kept nowhere and printed nowhere.
     */
    cli.billingService = () => {
        if (billing !== undefined) return billing;
        const host = process.env.PSIBASE_HOST ?? "psibase.localhost";
        let token;
        try {
            token = run(["login", ...(producerKey ? ["--sign", producerKey] : []), "prod"]).trim().split("\n").pop().replace(/^bearer\s+/i, "");
        } catch (e) {
            throw new Error(`the node was not asked which service bills: \`prod\` could not sign in to ask (${`${e.stderr ?? ""}`.trim().split("\n").pop()?.slice(0, 160) || "psibase login failed"})`);
        }
        billing = whoBills({ socket: `${dir}/socket`, host, token });
        return billing;
    };
    // (A tag is a number of 64 bits, which an action's JSON carries as its decimal digits in a text; "0": none.)
    const own = (account) => ({ trustee: account, beneficiary: account, kind: 0, tag: "0" });
    /**
     * Fuel for an account a script drives, out of `payer`'s own balance:
     * far more than the buffer a sign-up starts with, so that a script that
     * sends hundreds of transactions from one account tests the page it is
     * about and not what fuel costs. (What a new account can do on its own
     * gift is the store walk's and the sign-up steps' to show; this is not
     * how a person gets fuel.) `units` of the token's smallest unit;
     * default 5,000.0000.
     *
     * HELD BY THE ACCOUNT THE CHAIN NAMES AS BILLING (`cli.billingService`),
     * under its fuel kind. Nothing is sent, and nothing fails, where no
     * token is named (the chain is then not asked who bills) or where the
     * chain says that nobody bills.
     *
     * A BILLING SERVICE THAT WAS NOT TOLD THE TOKEN TAKES NO FUEL IN IT: the
     * token service refuses the payment ("the trustee does not offer one"),
     * which is said here as what it is, a set-up that was not made, and is
     * an error: the caller named this token as the one fuel is bought in.
     */
    cli.fuel = (account, units = 50_000_000, payer = "prod") => {
        const token = cli.networkToken();
        if (!token) return;
        const bills = cli.billingService();
        if (!bills) return;
        try {
            push([
                {
                    sender: payer,
                    service: "tokens",
                    method: "transfer",
                    data: { token_id: token, from: own(payer), to: { trustee: bills, beneficiary: account, kind: FUEL_KIND, tag: "0" }, amount: { value: units }, memo: "fuel for a test", data: "", flags: 0, terms: 0 },
                },
            ]);
        } catch (e) {
            if (!/the trustee does not offer one/.test(`${e.stderr ?? ""}`)) throw e;
            throw new Error(
                `@${bills}, which the chain names as billing, offers no fuel in token #${token} (NETWORK_TOKEN_ID): it was not set up to bill in that token, or the token named is not the one it bills in. No fuel was sent to ${account}`,
            );
        }
    };
    /**
     * Funds an account that exists: 100.0000 of the network's token that
     * WAIT for it (nothing is accepted for an account:
     * gofractally/psibase#2404), and fuel for a script's worth of
     * transactions. The payment is a plain transfer out of `payer`'s OWN
     * balance (`prod`'s unless another account is named), sent to wait: it
     * is held by the payer for the account until the account accepts the
     * token and claims it, and the wallet shows it as waiting from the
     * payer, with the memo "Welcome". The account has NO balance of its own
     * after this: for an account that is to act (it has fuel, where
     * somebody bills) and not to pay. Once for an account: the payment is
     * made each time it is asked for. Nothing is sent where no token is
     * named.
     */
    cli.fund = (name, payer = "prod") => {
        const token = cli.networkToken();
        if (!token) return;
        push([
            {
                sender: payer,
                service: "tokens",
                method: "transfer",
                data: { token_id: token, from: own(payer), to: own(name), amount: { value: 1_000_000 }, memo: "Welcome", data: "", flags: WAIT, terms: 0 },
            },
        ]);
        cli.fuel(name, undefined, payer);
    };
    /**
     * Makes an account the command line acts as (it authenticates with
     * auth-sig and this run's key, which signs what is pushed as it), and
     * gives it what a script's custodian or issuer needs: fuel, and
     * 100.0000 of the network's token IN ITS OWN BALANCE. Nothing lands in
     * a balance without its account's act, so the account acts, here, by
     * the command line that is its only hand: it accepts the token and
     * lets payments of it land, and then `prod` pays it out of its own
     * balance. (No welcome is asked for it: a welcome waits, and is claimed
     * by its tag, which a person's wallet reads and this client does not.)
     * Where no token is named the account is made and given nothing.
     */
    cli.account = (name) => {
        signed(["create", "-k", key, name]);
        const token = cli.networkToken();
        if (!token) return;
        cli.fuel(name);
        push([
            { sender: name, service: "tokens", method: "accept", data: { token_id: token } },
            { sender: name, service: "tokens", method: "setState", data: { token_id: token, state: 1 } },
        ]);
        push([
            {
                sender: "prod",
                service: "tokens",
                method: "transfer",
                data: { token_id: token, from: own("prod"), to: own(name), amount: { value: 1_000_000 }, memo: "for a test", data: "", flags: 0, terms: 0 },
            },
        ]);
    };
    return cli;
}
