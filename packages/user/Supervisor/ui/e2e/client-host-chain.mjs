// THE CLIENT-HOST WALK ON A CHAIN OF ITS OWN, UNDER ONE PROCESS: a TEST node (`--insecure-test-mode`) of a build folder,
// started here with a certificate of a CA made here, booted and set up over its own socket as
// tools/page-load/boot-chain.sh and tools/signup/open-signup.sh do it (their steps, with no shell, and with nothing
// waited for by the clock); then client-host.mjs beside this file on that chain; then the node ended and the run
// folder removed. OR, IN ITS SECOND MODE, ANOTHER PROGRAM IN THE WALK'S PLACE, on the same chain or on a bare one.
//
//   node client-host-chain.mjs <build folder> <https port>
//     THE WALK'S MODE. The chain: booted with DevDefault, the node's own services installed (XSignup, XIndex,
//     XEvents), sign-up open, the identity gate on. Then client-host.mjs on it.
//     PLAYWRIGHT_CORE  a directory that holds node_modules/playwright-core, as client-host.mjs takes it
//     SHOP_PLUGIN      clpsi's test plugin, built (client-host.mjs, "STANDING"): without it the walk skips those steps
//     VERIFY_WASM, VERIFY_SCHEMA   the test packages' verify service (client-host.mjs, "EVIDENCE"): both, or neither
//
//   node client-host-chain.mjs <build folder> <https port> [--bare] -- <program> [arguments...]
//     A PROGRAM'S MODE. Without `--bare` the chain is made exactly as for the walk; with it, THE BARE CHAIN: booted
//     with DevDefault, two blocks made, the network's token written to psi-token, the https port answering under the
//     run CA, and nothing more (no XSignup, XIndex or XEvents, no sign-up, no gate). Then the program on it, in the
//     walk's place: this program's own child, started by its argument array (no shell reads anything), what it says
//     passed on as it says it, its status this program's, and ended with the run on any end, as the walk is.
//     (What the program itself starts is the program's to end: only this program's own child is ended here.)
//     IN ITS ARGUMENTS (not in its name) four texts are replaced by the run's values, as a whole argument or inside
//     one, and nothing else is read into them:
//       {CHAIN_DIR}  the chain's folder          {BUILD}  the build folder, as a whole path
//       {HOST}       the network's name          {PORT}   the https port
//     The walk's own inputs (SHOP_PLUGIN, VERIFY_WASM, VERIFY_SCHEMA) are not looked at in this mode.
//
//   IN BOTH MODES:
//     PSIBASE_HOST     the network's name (default clienthost.localhost): one name under .localhost, which a test node
//                      takes and a browser finds on this machine with no name server asked
//     KEEP=<folder>    where the logs of a run that was not green are copied before the run folder goes: the node's
//                      log and what each tool said. Nothing is copied over a file that is there, and none of it is
//                      printed.
//   The rest of the environment is passed on to the walk, or to the program, as it is (CHROME, SHOTS, CONSOLE,
//   HELD_CAP_MS, ...).
//
// THE BUILD FOLDER holds rust/rust-node-target/release/psinode-rs, rust/release/psibase and share/psibase/packages
// (DevDefault with the Genesis package, so the network bills; XSignup, XIndex and XEvents for the node itself).
//
// THE SHARED LIBRARY'S BUILT ENTRY, common-lib's dist/tapos.js in this tree (the library's build makes it), is what
// the node's head is read with: without it nothing is made or started.
//
// THE WALK, OR THE PROGRAM, IS GIVEN: PSIBASE_HOST, PSIBASE (the build's psibase), CHAIN_DIR (the chain's folder: its
// socket, `psi-token`, and node.log, in which the node tells every request it answered: its loggers are set to debug
// before its first start), PSIBASE_CA (the run CA's folder), NODE_EXTRA_CA_CERTS (that CA's certificate) and TMPDIR (a
// folder in the run folder: what is left in the temporary directory goes with the run).
//
// WHAT IT MAKES AND REMOVES: one folder, /tmp/client-host-chain-XXXXXX, with everything of the run in it. It is made
// here and removed here, on any end this program can act at (the walk, or the program in its place, passed or failed,
// something thrown, a signal), once the node, this program's own child, has ended. The node is ended through its
// child handle and through nothing else; no process is looked for and nothing else is ever removed. THE LAST LINES SAY
// WHAT IS LEFT, if anything: the node (its pid), the folder.
//
// NO KEY IS IN THIS FILE, and none in the tree is used. The run CA's key and the key of the node's certificate are
// made in the run folder and go with it. The node is given no admin password: a test node's socket is its
// administrator. Nothing signs for `prod`: a boot with no key leaves it on auth-any. The inviting account's key is
// the node's own, in its vault: only its public half is read, for the account's creation.
//
// IT HOLDS NOTHING OF ITS OWN: every PASS and FAIL is the walk's. Its status is the walk's, or the program's where a
// program is run in the walk's place, and 1 where that was not run, was ended by a signal, or something is left.
import { execFile, spawn } from "node:child_process";
import fs from "node:fs";
import http from "node:http";
import https from "node:https";
import path from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

/** Where a run folder is made, and the only beginning of a path this program removes. */
const RUN_PREFIX = "/tmp/client-host-chain-";
/** The account the sign-up service invites as, and what the treasury sends it (the figures of tools/signup/open-signup.sh). */
const INVITER = "signupsvc";
const INVITER_FUEL = 10000000;
const INVITER_BALANCE = 1000000000;

// THE ARGUMENTS: the build folder and the port; then nothing (the walk's mode), or `--` and a program with its own
// arguments (a program's mode), with `--bare` before the `--` for the bare chain. Everything after the first `--` is
// the program's, a later `--` too. Anything else is refused: a `--bare` nothing reads would be a chain nobody asked for.
const argv = process.argv.slice(2);
const dash = argv.indexOf("--");
const [buildGiven, port, ...flags] = dash < 0 ? argv : argv.slice(0, dash);
const [program, ...programArgs] = dash < 0 ? [] : argv.slice(dash + 1);
const bare = flags.length === 1 && flags[0] === "--bare";
if (!buildGiven || !/^\d+$/.test(port ?? "") || (flags.length > 0 && !bare) || (bare && dash < 0) || (dash >= 0 && !program)) {
    console.error(
        "usage: node client-host-chain.mjs <build folder> <https port>\n" +
            "         (the walk, on a chain of its own)\n" +
            "       node client-host-chain.mjs <build folder> <https port> [--bare] -- <program> [arguments...]\n" +
            "         (a program in the walk's place; --bare: on the bare chain)\n" +
            "       (there is no default port: a default would be somebody's chain)",
    );
    process.exit(2);
}
const here = path.dirname(fileURLToPath(import.meta.url));
const build = path.resolve(buildGiven);
const host = process.env.PSIBASE_HOST ?? "clienthost.localhost";
const walkFile = path.join(here, "client-host.mjs");
/** What is run on the chain, in words: the walk, or the program in its place. */
const whatRuns = program ? "the program" : "the walk";
const tools = { node: path.join(build, "rust/rust-node-target/release/psinode-rs"), psibase: path.join(build, "rust/release/psibase"), packages: path.join(build, "share/psibase/packages") };
// The node's head is one packed record: it is read by the shared library's own reader, which is the format library's.
// A plain node loads no source that takes the format library, so the reader comes from the library's BUILT entry
// `./tapos` (replay-modes.mjs beside this file takes it the same way).
const taposEntry = path.join(here, "../../../CommonApi/common/packages/common-lib/dist/tapos.js");

// (Whatever is missing is said before anything is made or started.)
const refuse = (why) => {
    console.error(`client-host-chain.mjs: ${why}. Nothing was made or started.`);
    process.exit(2);
};
const given = (name) => (process.env[name] ? [[name, process.env[name]]] : []);
if (!/^[a-z][a-z0-9-]*\.localhost$/.test(host)) refuse(`PSIBASE_HOST is not one name under .localhost: ${host}`);
// (The reader, before a chain is made for it: an entry that is not built, or that holds no reader, is said here and
// not at the first head.)
if (!fs.existsSync(taposEntry)) refuse(`the shared library's built entry is not there (the library's build makes it): ${taposEntry}`);
const { readSigningHead } = await import(pathToFileURL(taposEntry).href);
if (typeof readSigningHead !== "function") refuse(`the shared library's built entry holds no reader of a head: ${taposEntry}`);
// (The walk's own inputs are looked at where the walk is run, and only there.)
const walkNeeds = program ? [] : [...given("SHOP_PLUGIN"), ...given("VERIFY_WASM"), ...given("VERIFY_SCHEMA")];
if (!program && !process.env.VERIFY_WASM !== !process.env.VERIFY_SCHEMA) refuse("VERIFY_WASM and VERIFY_SCHEMA are given together or not at all");
for (const [what, file] of [...(program ? [] : [["the walk", walkFile]]), ["the build's node", tools.node], ["the build's psibase", tools.psibase], ["the build's packages", tools.packages], ...walkNeeds])
    if (!fs.existsSync(file)) refuse(`${what} is not there: ${file}`);
// (The program: a file that can be run, where the system will look for it: the path given, or, for a bare name, the
// folders of PATH.)
if (program) {
    const runnable = (file) => {
        try {
            fs.accessSync(file, fs.constants.X_OK);
            return fs.statSync(file).isFile();
        } catch {
            return false;
        }
    };
    const places = program.includes("/") ? [path.resolve(program)] : (process.env.PATH ?? "").split(path.delimiter).filter(Boolean).map((dir) => path.join(dir, program));
    if (!places.some(runnable)) refuse(`the program is not there, or is not a file that can be run: ${program}`);
}
/** The program's arguments with the run's values in them: the four texts of the header, in one pass, and nothing else. */
const filled = (values) => programArgs.map((text) => text.replace(/\{(CHAIN_DIR|BUILD|HOST|PORT)\}/g, (_, name) => values[name]));

const started = Date.now();
const run = fs.mkdtempSync(RUN_PREFIX);
const dirs = { ca: path.join(run, "ca"), tls: path.join(run, "tls"), chain: path.join(run, "chain"), log: path.join(run, "log"), tmp: path.join(run, "tmp") };
for (const dir of Object.values(dirs)) fs.mkdirSync(dir, { mode: 0o700 });
const socket = path.join(dirs.chain, "socket");
const caPem = path.join(dirs.ca, "ca.pem");
console.log(`started ${new Date(started).toISOString()}; the run folder: ${run}`);

/** `node`, `tool`, `walk` (the walk, or the program in its place): this program's own children, as it last had them. `red`: why the run is not green. */
const state = { node: undefined, nodeWhy: undefined, tool: undefined, walk: undefined, red: [], kept: false, finished: false, finishing: undefined };
/** Whether a child of this program's is still there, by its own handle. */
const running = (child) => !!child && child.pid !== undefined && child.exitCode === null && child.signalCode === null;
/** Whether a process of that id is there: asked of the system with NO signal sent. */
const alive = (pid) => {
    try {
        process.kill(pid, 0);
        return true;
    } catch (e) {
        return e.code === "EPERM";
    }
};
/** A child's end, awaited for at most `ms`: whether it came. */
const ended = (child, ms) =>
    new Promise((resolve) => {
        if (!running(child)) return void resolve(true);
        const timer = setTimeout(() => resolve(false), ms);
        child.once("exit", () => {
            clearTimeout(timer);
            resolve(true);
        });
    });
/** Ends a child of this program's through its handle: asked to stop, and stopped outright if it has not ended in 20 s. */
const end = async (child) => {
    if (!running(child)) return;
    child.kill("SIGTERM");
    if (await ended(child, 20000)) return;
    child.kill("SIGKILL");
    await ended(child, 10000);
};
/** The logs, copied to KEEP: never over a file that is there. Once. */
const keep = () => {
    const to = process.env.KEEP;
    if (state.kept || !to) return;
    state.kept = true;
    const said = [];
    try {
        fs.mkdirSync(to, { recursive: true });
        const from = [path.join(dirs.chain, "node.log"), ...fs.readdirSync(dirs.log).map((name) => path.join(dirs.log, name))].filter((file) => fs.existsSync(file));
        for (const file of from) {
            try {
                fs.copyFileSync(file, path.join(to, path.basename(file)), fs.constants.COPYFILE_EXCL);
                said.push(path.basename(file));
            } catch (e) {
                said.push(`(${path.basename(file)} was not copied: ${e.code ?? e.message})`);
            }
        }
    } catch (e) {
        said.push(`(nothing could be copied: ${e.message})`);
    }
    console.log(`the logs of the run are kept in ${to}: ${said.join(", ") || "there was nothing to keep"}`);
};
/** What is still there of this run: the node, the folder. */
const left = () => [...(running(state.node) && alive(state.node.pid) ? [`the node, pid ${state.node.pid}`] : []), ...(fs.existsSync(run) ? [`the run folder ${run}`] : [])];
/**
 * THE END, once, whichever way the run went: this program's children are ended (the walk, a tool that is running, the
 * node), the logs of a run that was not green are copied out, and the run folder, made above, is removed, if the node
 * is gone and the path is a folder directly under /tmp that begins as every run folder's does.
 */
const finish = () =>
    (state.finishing ??= (async () => {
        for (const child of [state.walk, state.tool, state.node]) await end(child);
        if (state.red.length) keep();
        if (!running(state.node) && run.startsWith(RUN_PREFIX) && run.length > RUN_PREFIX.length && path.dirname(run) === path.dirname(RUN_PREFIX)) fs.rmSync(run, { recursive: true, force: true });
        state.finished = true;
    })());
// THE LAST LINES, on every end. (An end that did not pass through `finish`: the children are stopped outright, which
// cannot be waited for here, and what is left then is said.)
process.on("exit", () => {
    if (!state.finished) {
        state.red.push("the run ended before its own end was made");
        for (const child of [state.walk, state.tool, state.node]) if (running(child)) child.kill("SIGKILL");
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
// A SIGNAL THIS PROGRAM CAN CATCH: a walk that is running (or the program in its place), its own child, is passed the
// signal and the run goes on to its end from there; with none running, the end is made at once.
for (const signal of ["SIGINT", "SIGTERM", "SIGHUP"])
    process.on(signal, () => {
        state.red.push(`ended by ${signal}`);
        if (running(state.walk)) return void state.walk.kill(signal);
        void finish()
            .catch(() => undefined)
            .then(() => process.exit(1));
    });
// (A fault of this program's own that nothing catches: the same end.)
for (const kind of ["uncaughtException", "unhandledRejection"])
    process.on(kind, (e) => {
        state.red.push(`the run itself: ${String(e?.message ?? e).split("\n")[0]}`);
        console.log(`FAIL the run itself stopped: ${e?.stack ?? e}`);
        void finish()
            .catch(() => undefined)
            .then(() => process.exit(1));
    });

let toolsRun = 0;
/**
 * A program run to its end: an argument array, no shell. What it said goes to a file of the run folder's `log` (not
 * with `quiet`), and none of it is printed but the last lines of its complaint where it failed. Its standard output.
 */
const tool = (what, file, args, { input, quiet = false } = {}) =>
    new Promise((resolve, reject) => {
        const name = `${String(++toolsRun).padStart(2, "0")}-${path.basename(file)}-${args[0].replace(/[^a-z0-9]/gi, "")}.log`;
        const child = execFile(file, args, { maxBuffer: 1 << 26 }, (error, stdout, stderr) => {
            state.tool = undefined;
            try {
                if (!quiet) fs.writeFileSync(path.join(dirs.log, name), `${stdout}${stderr}`);
            } catch {
                /* the run folder is gone: the run is ending */
            }
            if (!error) return void resolve(stdout);
            reject(new Error(`${what} failed (${error.signal ? `ended by ${error.signal}` : `status ${error.code}`}): ${String(stderr).trim().split("\n").slice(-5).join(" | ").slice(0, 600)}`));
        });
        state.tool = child;
        // (A program that does not read what it is given ends first: that is not a failure of its own.)
        child.stdin?.on("error", () => undefined);
        child.stdin?.end(input ?? "");
    });
/** The build's psibase, over the node's socket. */
const psibase = (what, args, options) => tool(what, tools.psibase, [...args, "-a", `http://${host}/`, "--proxy", `unix:${socket}`], options);
/** What an action returned, from a pushed transaction's trace. */
const returned = (trace, method) => {
    const seen = [trace];
    while (seen.length) {
        const x = seen.pop();
        if (!x || typeof x !== "object") continue;
        if (!Array.isArray(x) && x.action?.method === method && x.retval !== undefined && x.retval !== null) return x.retval;
        seen.push(...Object.values(x));
    }
    return undefined;
};
const read = (reply, resolve) => {
    const chunks = [];
    reply.on("data", (c) => chunks.push(c));
    reply.on("end", () => resolve({ status: reply.statusCode, bytes: Buffer.concat(chunks), text: Buffer.concat(chunks).toString() }));
};
/**
 * A request over the node's own socket, which on a test node (and on no other) is its administrator's: plain http on
 * the socket, the service named by Host. A body is JSON.
 */
const ask = (name, target, { method = "GET", headers = {}, body } = {}) =>
    new Promise((resolve, reject) => {
        const sized = body === undefined ? {} : { "Content-Type": "application/json", "Content-Length": Buffer.byteLength(body) };
        const request = http.request({ socketPath: socket, path: target, method, agent: false, headers: { Host: name, ...sized, ...headers } }, (reply) => read(reply, resolve));
        request.on("error", reject);
        request.setTimeout(15000, () => request.destroy(new Error("no answer in 15 s")));
        request.end(body);
    });
/** A request to the node's https port as a visitor's program on this machine makes it, taking only a certificate under the run CA. */
const askPort = (name, target, headers = {}) =>
    new Promise((resolve, reject) => {
        const request = https.request({ host: "127.0.0.1", port: Number(port), servername: name, path: target, agent: false, ca: fs.readFileSync(caPem), headers: { Host: `${name}:${port}`, ...headers } }, (reply) => read(reply, resolve));
        request.on("error", reject);
        request.setTimeout(15000, () => request.destroy(new Error("no answer in 15 s")));
        request.end();
    });
/**
 * WAITS FOR WHAT IS AWAITED, never for a length of time: `look` is asked again, a quarter of a second after each "not
 * yet" (it answered nothing, or threw), until it answers; when `seconds` have passed its last words are the failure's,
 * and a node that has ended is the failure at once.
 */
const until = async (what, seconds, look) => {
    const deadline = Date.now() + seconds * 1000;
    for (let last = "not yet"; ; ) {
        if (state.node && !running(state.node)) throw new Error(`${what}: the node is gone (${state.nodeWhy ?? "it did not start"}); what it said is in its node.log, which KEEP=<folder> keeps`);
        try {
            const got = await look();
            if (got !== undefined && got !== false) return got;
        } catch (e) {
            last = String(e?.message ?? e).split("\n")[0];
        }
        if (Date.now() > deadline) throw new Error(`${what}: not in ${seconds} s (${last})`);
        await new Promise((again) => setTimeout(again, 250));
    }
};
/** The number of the chain's head block. */
const headNum = async () => {
    const reply = await ask(`transact.${host}`, "/common/tapos/head", { headers: { Accept: "application/octet-stream" } });
    if (reply.status !== 200) throw new Error(`the chain's head: ${reply.status} ${reply.text.slice(0, 120)}`);
    return readSigningHead(new Uint8Array(reply.bytes)).headNum;
};
/** Waits until the chain has made `n` more blocks than it has now. */
const blocks = async (what, n) => {
    const from = await until(`${what}: the chain's head`, 60, headNum);
    await until(`${what}: ${n} blocks after block ${from}`, 60, async () => (await headNum()) >= from + n);
};
/** One part of making the chain ready, said when it is done with how long it took. */
const stage = async (what, make) => {
    const from = Date.now();
    const said = await make();
    console.log(`chain: ${what}${said ? ` (${said})` : ""}, ${((Date.now() - from) / 1000).toFixed(1)} s`);
};

/**
 * A CA of this run's own and the node's certificate under it, by openssl, THE DIGEST NAMED in every signature (an
 * openssl that is left to choose may sign with SHA-1, which Node refuses). What the node presents is its certificate
 * AND the CA's after it: the walk's browser trusts the CA by its key, which it finds in what the node sends.
 */
const certificates = async () => {
    const caKey = path.join(dirs.ca, "ca.key");
    const caCnf = path.join(dirs.ca, "ca.cnf");
    fs.writeFileSync(caCnf, "[req]\ndistinguished_name = dn\nprompt = no\nx509_extensions = v3_ca\n[dn]\nCN = client-host walk, the CA of one run\n[v3_ca]\nbasicConstraints = critical, CA:TRUE, pathlen:0\nkeyUsage = critical, keyCertSign\nsubjectKeyIdentifier = hash\n");
    await tool("the run CA's key", "openssl", ["ecparam", "-name", "prime256v1", "-genkey", "-noout", "-out", caKey]);
    fs.chmodSync(caKey, 0o600);
    await tool("the run CA's certificate", "openssl", ["req", "-x509", "-new", "-sha256", "-key", caKey, "-days", "2", "-config", caCnf, "-out", caPem]);
    const [key, cnf, csr, leaf, cert] = ["tls.key", "tls.cnf", "tls.csr", "tls.leaf.pem", "tls.pem"].map((name) => path.join(dirs.tls, name));
    fs.writeFileSync(cnf, `[req]\ndistinguished_name = dn\nprompt = no\n[dn]\nCN = ${host}\n[v3_leaf]\nbasicConstraints = critical, CA:FALSE\nkeyUsage = critical, digitalSignature\nextendedKeyUsage = serverAuth\nsubjectAltName = DNS:${host}, DNS:*.${host}\nauthorityKeyIdentifier = keyid\n`);
    await tool("the key of the node's certificate", "openssl", ["ecparam", "-name", "prime256v1", "-genkey", "-noout", "-out", key]);
    fs.chmodSync(key, 0o600);
    await tool("the request for the node's certificate", "openssl", ["req", "-new", "-sha256", "-key", key, "-config", cnf, "-out", csr]);
    await tool("the node's certificate", "openssl", ["x509", "-req", "-sha256", "-in", csr, "-CA", caPem, "-CAkey", caKey, "-CAserial", path.join(dirs.tls, "tls.srl"), "-CAcreateserial", "-days", "2", "-extfile", cnf, "-extensions", "v3_leaf", "-out", leaf]);
    fs.writeFileSync(cert, fs.readFileSync(leaf, "utf8") + fs.readFileSync(caPem, "utf8"));
    return { cert, key };
};
/**
 * The node's config file, written before its first start as an operator writes one (and as production-walk.mjs
 * `partOne` writes it for `logFilter`): every logger of the node at `Severity >= debug`. The walk reads in node.log
 * what the node ANSWERED a request (its step "A SIGN-IN RENEWED"), and a node tells an answered request only at debug
 * (rust/node/psinode/src/http.rs `request_level`: below 500 it is counted, not told).
 */
const NODE_CONFIG = `# (the line a node writes for itself: where its packages are)\nmount    = $PSIBASE_DATADIR/packages\n\n[logger.stderr]\ntype   = console\nfilter = Severity >= debug\nformat = [{TimeStamp}] [{Severity}]{?: [{Service}]}{?: [{RemoteEndpoint}]}: {Message}{?: {TransactionId}}{?: {BlockId}}{?RequestMethod:: {RequestMethod} {RequestHost}{RequestTarget}{?: {ResponseStatus}{?: {ResponseBytes}}}}{?: {ResponseTime} µs}{Indent:4:{TraceConsole}}\n`;
/** The node, started as this program's own child: a test node, its https port on this machine only, its socket, no admin password. */
const startNode = async (tls) => {
    fs.writeFileSync(path.join(dirs.chain, "config"), NODE_CONFIG);
    const out = fs.openSync(path.join(dirs.chain, "node.log"), "a");
    const env = { ...process.env, PSINODE_RS_PREFIX: build };
    delete env.PSIBASE_ADMIN_ENROLL_PASSWORD;
    state.node = spawn(tools.node, [dirs.chain, "--producer", "prod", "--host", host, "--listen", `https://127.0.0.1:${port}`, "--listen", socket, "--tls-cert", tls.cert, "--tls-key", tls.key, "--insecure-test-mode"], { stdio: ["ignore", out, out], env });
    fs.closeSync(out);
    state.node.on("error", (e) => (state.nodeWhy = `it could not be started: ${e.message}`));
    state.node.on("exit", (code, signal) => (state.nodeWhy = signal ? `it was ended by ${signal}` : `it ended with status ${code}`));
    await until("the node's socket", 60, () => fs.existsSync(socket));
    await until("the node's answer on its socket", 60, async () => {
        const reply = await ask(`x-admin.${host}`, "/native/admin/status");
        if (reply.status !== 200) throw new Error(`x-admin's /native/admin/status: ${reply.status}`);
        return true;
    });
    return `pid ${state.node.pid}, https://${host}:${port}`;
};
/**
 * SIGN-UP OPENED, as an operator opens it (tools/signup/open-signup.sh): the service's configuration with the
 * development provider; the inviting account, created with the key the node signs as it with; fuel for it from the
 * treasury; its acceptance of the network's token, which only the node can sign; and tokens for it to give.
 */
const openSignup = async (token) => {
    const signup = `x-signup.${host}`;
    const own = (who) => ({ trustee: who, beneficiary: who, kind: 0, tag: "0" });
    const pay = (to, amount, memo) =>
        psibase(`the payment "${memo}"`, ["push", "-"], { input: JSON.stringify([{ sender: "prod", service: "tokens", method: "transfer", data: { token_id: token, from: own("prod"), to, amount: { value: amount }, memo, data: "", flags: 0, terms: 0 } }]) });
    const inviter = async () => {
        const reply = await ask(signup, "/inviter");
        if (reply.status !== 200) throw new Error(`x-signup's /inviter: ${reply.status} ${reply.text.slice(0, 120)}`);
        return JSON.parse(reply.text);
    };
    const config = await ask(signup, "/config", { method: "PUT", body: JSON.stringify({ open: true, inviter: INVITER, dev_provider: true }) });
    if (config.status !== 200) throw new Error(`the sign-up configuration was refused (${config.status}): ${config.text.slice(0, 200)}`);
    // (The PUBLIC half of the key the node holds for the account: all that leaves the node.)
    const pem = path.join(run, "inviter.pem");
    fs.writeFileSync(pem, (await inviter()).key);
    await psibase(`creating the account ${INVITER}`, ["create", "-k", pem, INVITER]);
    // (What the billing service, `vserver`, holds for an account as fuel: its kind 31.)
    await pay({ trustee: "vserver", beneficiary: INVITER, kind: 31, tag: "0" }, INVITER_FUEL, "fuel for the sign-up service");
    // The node sees the account once it has the block.
    await until(`the account ${INVITER} on the chain with this node's key`, 60, async () => (await inviter()).ready === true);
    const accept = await ask(signup, "/inviter/accept", { method: "POST", body: "{}" });
    if (accept.status !== 200) throw new Error(`${INVITER} could not accept the network's token (${accept.status}): ${accept.text.slice(0, 200)}`);
    // THE ACCEPTANCE IS IN A BLOCK BEFORE THE PAYMENT IS SENT: a payment to an account that has not accepted the token
    // waits, and would have to be claimed. The node was handed the acceptance when it answered, and no route says
    // that it was applied: two blocks are waited for, and that the payment landed is then read in the balance.
    await blocks(`${INVITER}'s acceptance of the token`, 2);
    await pay(own(INVITER), INVITER_BALANCE, "for the sign-up service to give");
    await until(`the payment in ${INVITER}'s balance`, 60, async () => {
        const balance = (await inviter()).balance;
        if (!(Number(balance) > 0)) throw new Error(`its balance is ${balance}: a payment that came before the acceptance waits to be claimed`);
        return true;
    });
    const open = await until("sign-up open", 30, async () => {
        const reply = await ask(signup, "/status");
        if (reply.status !== 200 || JSON.parse(reply.text).open !== true) throw new Error(`x-signup's /status: ${reply.status} ${reply.text.slice(0, 200)}`);
        return reply.text;
    });
    return open.slice(0, 200);
};

/**
 * The walk's status (or the program's, in its place): undefined while it has not ended with one. `ready`: the chain
 * was made ready and the walk, or the program, was started on it.
 */
let status;
let ready = false;
try {
    let tls;
    await stage("a CA of this run and the node's certificate under it, SHA-256 named", async () => void (tls = await certificates()));
    await stage("the node, a test node and this program's own child", () => startNode(tls));
    await stage("booted with DevDefault, and two blocks made after it", async () => {
        await psibase("the boot", ["boot", "-p", "prod", "--package-source", tools.packages, "DevDefault"]);
        await blocks("after the boot", 2);
    });
    // (The node's own services, as boot-chain.sh and tools/tokens-demo/demo-chain.sh install them: sign-up, the
    // history indexer, the event socket. The wallet and the home page are in DevDefault: nothing is installed on the
    // chain after its boot. THE BARE CHAIN has none of the three, and with them goes what needs them: sign-up, and
    // the gate, which sends a visitor to a sign-in nobody could get through.)
    if (!bare)
        await stage("the node's own services installed: XSignup, XIndex, XEvents", async () => {
            await psibase("the install of XSignup", ["install", "--package-source", tools.packages, "--local", "-y", "XSignup"]);
            await psibase("the install of XIndex and XEvents", ["install", "--package-source", tools.packages, "--local", "-y", "XIndex", "XEvents"]);
        });
    let token;
    // (The network's token, made by the boot: the walk reads it in <chain>/psi-token. It is printed nowhere.)
    await stage("the network's token read and written to psi-token", async () => {
        const trace = await psibase("the network's token", ["push", "--trace", "json", "-"], { input: JSON.stringify([{ sender: "prod", service: "genesis", method: "get_token", data: {} }]), quiet: true });
        token = returned(JSON.parse(trace), "get_token");
        if (!Number.isInteger(token)) throw new Error("the chain has no network token: is the Genesis package in the build's DevDefault?");
        fs.writeFileSync(path.join(dirs.chain, "psi-token"), `${token}\n`);
    });
    if (!bare) {
        await stage("sign-up opened", () => openSignup(token));
        // (From here a signed-out visit to an app is sent to the sign-in page, as it is on a deployment.)
        await stage("the identity gate on", async () => {
            const reply = await ask(`x-http.${host}`, "/identity_gate", { method: "PUT", body: JSON.stringify({ required: true }) });
            if (reply.status < 200 || reply.status > 299) throw new Error(`x-http's /identity_gate: ${reply.status} ${reply.text.slice(0, 200)}`);
        });
    }
    // (Asked as a visitor would, through the port: what the node presents there is taken by Node under the run CA. The
    // bare chain has no sign-up service to ask: there the chain's head is asked for, which a visitor may read where no
    // gate is on, and read as it is read over the socket.)
    await stage("the https port answers a visitor with a certificate under the run CA", async () => {
        if (bare) {
            const reply = await askPort(`transact.${host}`, "/common/tapos/head", { Accept: "application/octet-stream" });
            if (reply.status !== 200) throw new Error(`https://transact.${host}:${port}/common/tapos/head: ${reply.status} ${reply.text.slice(0, 200)}`);
            return `the chain's head, block ${readSigningHead(new Uint8Array(reply.bytes)).headNum}`;
        }
        const reply = await askPort(`x-signup.${host}`, "/status");
        if (reply.status !== 200 || JSON.parse(reply.text).open !== true) throw new Error(`https://x-signup.${host}:${port}/status: ${reply.status} ${reply.text.slice(0, 200)}`);
        return undefined;
    });
    console.log(`chain: ready ${Math.round((Date.now() - started) / 1000)} s after the start${bare ? " (the bare chain: no XSignup, XIndex or XEvents, no sign-up, no gate)" : ""}`);

    const env = { ...process.env, PSIBASE_HOST: host, PSIBASE: tools.psibase, CHAIN_DIR: dirs.chain, PSIBASE_CA: dirs.ca, NODE_EXTRA_CA_CERTS: caPem, TMPDIR: dirs.tmp };
    // WHAT IS RUN ON THE CHAIN: the walk beside this file, by this Node; or the program in its place, by its name and
    // its arguments as they were given, the run's values put into the arguments. (The program's arguments are the
    // caller's and are not repeated here: only their number is said.)
    let file = process.execPath;
    let args = [...process.execArgv, walkFile, String(port)];
    if (program) {
        file = program;
        args = filled({ CHAIN_DIR: dirs.chain, BUILD: build, HOST: host, PORT: String(port) });
        console.log(`the program on that chain, in the walk's place: ${program}, with ${args.length} argument${args.length === 1 ? "" : "s"}\n`);
    } else {
        const mode = `SHOP_PLUGIN ${env.SHOP_PLUGIN ? "given" : "not given"}; ${env.VERIFY_WASM ? "VERIFY_WASM and VERIFY_SCHEMA given: the mode WITH the verify service" : "VERIFY_WASM and VERIFY_SCHEMA not given: the mode WITHOUT the verify service"}`;
        console.log(`the walk on that chain: node ${path.basename(walkFile)} ${port} (${mode})\n`);
    }
    ready = true;
    const walked = await new Promise((resolve) => {
        state.walk = spawn(file, args, { stdio: "inherit", env });
        state.walk.on("error", (e) => resolve({ why: `it could not be started: ${e.message}` }));
        state.walk.on("exit", (code, signal) => resolve(signal ? { why: `it was ended by ${signal}` } : { code, why: code === 0 ? undefined : `it ended with status ${code}` }));
    });
    state.walk = undefined;
    status = walked.code;
    if (walked.why) state.red.push(`${whatRuns} on the chain: ${walked.why}`);
} catch (e) {
    state.red.push(`${ready ? `${whatRuns} on the chain could not be run` : `the chain was not made ready, and ${program ? "the program was not" : "no walk was"} run on it`}: ${String(e?.message ?? e).split("\n")[0]}`);
}
await finish().catch((e) => state.red.push(`the end itself: ${String(e?.message ?? e).split("\n")[0]}`));
// (The walk's status, or the program's; 1 where it has none, and where it passed but the run is not green or something is left.)
process.exit(state.red.length === 0 && left().length === 0 ? (status ?? 1) : status || 1);
