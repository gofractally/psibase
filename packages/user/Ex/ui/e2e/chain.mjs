// THE WALK'S CHAIN, AND ITS KEEPER. One node, started as an operator starts one (no test flag, no development
// secret): the tree's own production walk, part 1 (packages/local/XAdmin/ui/e2e/production-walk.mjs), makes the
// admin's passkey, unlocks the node's vault with it, boots the chain through the admin page, opens sign-up and
// hands the producer's account over to keys the walk makes (the stand-in for a person's key, with which the
// command line installs a package: `psibase install --sign`). Nothing of that walk is changed or copied here.
//
// THEN IT STAYS, as the chain's keeper: the admin's passkey is in this process's browser and cannot move, and a
// chain that asks every visitor to sign in answers the command line only as the admin. The walks ask the keeper
// over a UNIX socket in the run folder (chain-lib.mjs `keeper`): `token` (the admin's chain token), `ask` (a
// service of the chain, asked as the admin), `refused` (the names the proxy was asked for and refused), `stop`.
//
// WHEN IT ENDS (asked to stop, a signal, a failure, its time limit) it stops the node BY THE PID IT STARTED and
// removes the run folder, which is a constant (chain-lib.mjs `RUN`); KEEP=1 leaves the folder (never the node).
//
//   EX_TOOLS=<a build-shaped directory: rust/rust-node-target/release/psinode-rs, rust/release/psibase,
//             share/psibase/packages> PLAYWRIGHT=<a directory that holds node_modules/playwright-core>
//   [LIMIT_HOURS=8] [KEEP=1]
//       node chain.mjs
import { execFileSync, spawn } from "node:child_process";
import fs from "node:fs";
import net from "node:net";
import path from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";
import { CA, CHAIN, HANDOFF, HOST, KEEPER, ONLY_THIS_MACHINE, OTHERS, PORT, PROXY, PROXY_PORT, RUN } from "./chain-lib.mjs";

// (The folder this keeper removes when it ends is only ever its own constant: chain-lib.mjs, "ANOTHER'S CHAIN".)
if (OTHERS) {
    console.error("not started: the environment names another's chain (EX_WALK_...). The keeper boots and keeps only its own: run it without them.");
    process.exit(2);
}

const TOOLS = process.env.EX_TOOLS;
const PLAYWRIGHT = process.env.PLAYWRIGHT;
if (!TOOLS || !fs.existsSync(path.join(TOOLS, "rust/rust-node-target/release/psinode-rs")) || !PLAYWRIGHT || !fs.existsSync(path.join(PLAYWRIGHT, "node_modules/playwright-core"))) {
    console.error("not started: EX_TOOLS names a build-shaped directory with psinode-rs, PLAYWRIGHT a directory that holds node_modules/playwright-core (see the top of this file)");
    process.exit(2);
}
if (fs.existsSync(RUN)) {
    console.error(`not started: ${RUN} is there. A keeper is running (ask it: node chain-ask.mjs stop), or one was killed and left it: look, and remove that folder by hand.`);
    process.exit(2);
}
const here = path.dirname(fileURLToPath(import.meta.url));
const tree = path.resolve(here, "../../../../..");
const WALK = path.join(RUN, "walk");
const started = Date.now();

// ------------------------------------------------------------------ the end: the node by its pid, the folder by its constant
let nodePid, server, proxy, ending = false;
const end = async (status, why) => {
    if (ending) return;
    ending = true;
    console.log(`keeper: ending (${why})`);
    if (nodePid) {
        try {
            process.kill(nodePid, "SIGTERM");
        } catch {
            /* gone */
        }
        for (let i = 0; i < 100; i += 1) {
            try {
                process.kill(nodePid, 0);
            } catch {
                break;
            }
            await new Promise((next) => setTimeout(next, 200));
        }
    }
    server?.close();
    // (The proxy, by the pid this process started.)
    proxy?.kill("SIGTERM");
    // (The one folder this script made, by the constant it was made by.)
    if (process.env.KEEP === "1") console.log(`keeper: ${RUN} is left (KEEP=1); the node is stopped`);
    else if (RUN === "/tmp/ex-walk-h5" && path.resolve(RUN) === RUN) fs.rmSync(RUN, { recursive: true, force: true });
    process.exit(status);
};
for (const signal of ["SIGINT", "SIGTERM", "SIGHUP"]) process.on(signal, () => void end(1, signal));
// (A process that is ended some other way, a fault nothing caught among them: the same two things, at its exit.)
process.on("exit", () => {
    if (ending) return;
    const pid = nodePid ?? walkPid?.();
    if (pid) {
        try {
            process.kill(pid, "SIGTERM");
            for (let i = 0; i < 100; i += 1) {
                process.kill(pid, 0);
                Atomics.wait(new Int32Array(new SharedArrayBuffer(4)), 0, 0, 100);
            }
        } catch {
            /* gone */
        }
    }
    proxy?.kill("SIGTERM");
    if (process.env.KEEP !== "1" && RUN === "/tmp/ex-walk-h5") fs.rmSync(RUN, { recursive: true, force: true });
});
let walkPid;
setTimeout(() => void end(1, "its time limit"), Number(process.env.LIMIT_HOURS ?? 8) * 3600000).unref();

// ------------------------------------------------------------------ the run folder
fs.mkdirSync(WALK, { recursive: true });
fs.mkdirSync(CA);
// A CA of this run's own, which no keychain knows.
execFileSync("openssl", ["ecparam", "-name", "prime256v1", "-genkey", "-noout", "-out", path.join(CA, "ca.key")], { stdio: "ignore" });
execFileSync("openssl", ["req", "-x509", "-new", "-key", path.join(CA, "ca.key"), "-days", "7", "-subj", "/CN=ex walk h5 scratch CA", "-addext", "basicConstraints=critical,CA:TRUE", "-addext", "keyUsage=critical,keyCertSign,cRLSign", "-out", path.join(CA, "ca.pem")], { stdio: "ignore" });
// Home's walk library takes playwright-core from beside itself: a copy, beside a link to the cached one.
fs.symlinkSync(path.join(PLAYWRIGHT, "node_modules"), path.join(WALK, "node_modules"));
fs.copyFileSync(path.join(tree, "packages/user/Home/ui/e2e/lib.mjs"), path.join(WALK, "lib.mjs"));
fs.copyFileSync(path.join(tree, "packages/user/Supervisor/ui/e2e/first-contact.mjs"), path.join(WALK, "first-contact.mjs"));
// Part 1 launches its Chromium with the CA's key and nothing else. Here it is also told that the chain's names are
// this machine and that no other name is anywhere: the module it takes its browser from adds that, and nothing more.
fs.writeFileSync(
    path.join(WALK, "playwright-local.mjs"),
    `import { createRequire } from "node:module";\nconst pw = createRequire(${JSON.stringify(path.join(WALK, "/"))})("playwright-core");\nexport const chromium = { launch: (options = {}) => pw.chromium.launch({ ...options, args: [...(options.args ?? []), ${JSON.stringify(ONLY_THIS_MACHINE)}, "--disable-features=LocalNetworkAccessChecks"] }) };\nexport const webkit = pw.webkit;\n`,
);

// ------------------------------------------------------------------ the proxy: a process of its own (part 1 runs the command line and waits for it: this process could not answer it meanwhile)
const REFUSALS = path.join(RUN, "proxy-refused.log");
fs.writeFileSync(REFUSALS, "");
proxy = spawn(process.execPath, [path.join(here, "proxy.mjs"), REFUSALS], { stdio: ["ignore", "pipe", "inherit"] });
await new Promise((up, fail) => {
    proxy.once("exit", (status) => fail(new Error(`the proxy stopped at its start (${status}): is port ${PROXY_PORT} taken?`)));
    proxy.stdout.once("data", up);
}).catch(async (e) => {
    console.log(`FAIL ${e.message}`);
    await end(1, "no proxy");
});

// ------------------------------------------------------------------ part 1: the node, the admin's passkey, the chain, sign-up, the hand-over
process.env.PLAYWRIGHT_CORE = pathToFileURL(path.join(WALK, "playwright-local.mjs")).href;
// (The command line part 1 runs, and ours: through the proxy, so that the chain's name is not looked up.)
process.env.HTTPS_PROXY = PROXY;
process.env.https_proxy = PROXY;
const one = await import(pathToFileURL(path.join(tree, "packages/local/XAdmin/ui/e2e/production-walk.mjs")).href);
walkPid = () => one.walk()?.pid;
let hand;
try {
    hand = await one.partOne({ build: TOOLS, port: PORT, chainDir: CHAIN, host: HOST, ca: CA, packageSet: "prod", openSignup: true, handOver: true });
} catch (e) {
    console.log(`FAIL part 1 stopped: ${e?.stack ?? e}`);
    nodePid = one.walk()?.pid;
    await end(1, "part 1 stopped");
}
nodePid = hand.node.pid;
const partOneSeconds = Math.round((Date.now() - started) / 1000);
console.log(`part 1: ${hand.walk.passed} passed, ${hand.walk.failed.length} failed${hand.walk.failed.length ? `: ${hand.walk.failed.join("; ")}` : ""} in ${partOneSeconds} s; touches of the admin's passkey: ${JSON.stringify(hand.walk.touches)}`);
// (A step of part 1 that failed is said above and in the hand-off. The chain is kept where it can be walked on: sign-up open, the producer's account handed over.)
if (!hand.signup.open || hand.chain.producerStanding !== "handed-over") await end(1, `part 1 left no chain to walk on (sign-up open: ${hand.signup.open}; the producer's account: ${hand.chain.producerStanding})`);

// ------------------------------------------------------------------ the keeper
const answer = async (question) => {
    if (question.cmd === "token") return { token: await one.adminToken("chain") };
    if (question.cmd === "ask") {
        const reply = await one.askChain(`${question.service}.${HOST}`, question.target, { method: question.method ?? "GET", headers: question.headers ?? {}, body: question.body });
        return { status: reply.status, text: reply.text };
    }
    if (question.cmd === "node") {
        const reply = await one.pageAskNode(question.service, question.target, { method: question.method ?? "GET", body: question.body });
        return { status: reply.status, text: reply.text };
    }
    if (question.cmd === "refused") return { refused: fs.readFileSync(REFUSALS, "utf8").split("\n").filter(Boolean) };
    if (question.cmd === "stop") return { stopping: true };
    throw new Error(`no such question: ${question.cmd}`);
};
server = net.createServer({ allowHalfOpen: true }, (socket) => {
    let text = "";
    socket.on("data", async (chunk) => {
        text += chunk;
        if (!text.includes("\n")) return;
        let said, stop = false;
        try {
            const question = JSON.parse(text);
            stop = question.cmd === "stop";
            said = { ok: true, ...(await answer(question)) };
        } catch (e) {
            said = { ok: false, error: String(e?.message ?? e) };
        }
        socket.end(JSON.stringify(said), () => stop && void end(0, "asked to stop"));
    });
    socket.on("error", () => undefined);
});
await new Promise((up, fail) => server.once("error", fail).listen(KEEPER, up));
fs.writeFileSync(
    HANDOFF,
    `${JSON.stringify({ ...hand, keys: { active: path.join(CHAIN, "walk-person-active.pem"), owner: path.join(CHAIN, "walk-person-owner.pem") }, proxy: PROXY, playwright: PLAYWRIGHT, walk: { ...hand.walk, seconds: partOneSeconds }, keeper: { pid: process.pid, socket: KEEPER } }, null, 2)}\n`,
);
console.log(`keeper: the chain is up at https://${HOST}:${PORT} (node pid ${nodePid}, keeper pid ${process.pid}); ${HANDOFF}`);
