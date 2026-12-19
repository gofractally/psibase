// AN APP'S CLIENT PLUGIN IS UPGRADED ON THE NETWORK WHILE A BROWSER HAS THE NETWORK OPEN (gofractally/psibase#2705),
// walked on a node of its own, started as an operator starts one (no test flag), headless, one window size.
//
// THE DEFECT: the host of client plugins (src/host/host.ts) is one for all the tabs a person has open on a network.
// It asked the node for an app's `/client/client-plugin.wasm` once, and went on answering every page of the app with
// that module until the last tab of the network was closed, whatever the network had installed since.
//
// THE WALK
//   1. A person signs up by passkey from the network's front page, and is in Home.
//   2. They open the wallet at its own address in a tab, WHICH STAYS OPEN TO THE END: the browser never has the
//      network closed, so the host is never a new one. (The wallet's plugin follows the chain: the host has an event
//      connection, and hears of changed sites.)
//   2a. They open the Files app at its own address in a tab, and their folder in it; it stays open to the end.
//      Its plugin follows its own service (`ipfs`) from then on, and the node keeps one filter for a service on a
//      socket: the plugin's subscription is that filter, and what the host itself listens for on `ipfs` (that a
//      site changed) comes under the plugin's number. Everything after is walked in that state.
//   3. They open `nft` at its own address in two tabs. Each is answered by the plugin the chain was booted with.
//   4. THE OPERATOR UPGRADES nft's client plugin on the chain (`psibase install --reinstall`, signed with the key
//      the producer's account was handed over to): a package that differs in that one file. The node serves it.
//   5. The two tabs, not loaded again, are answered by the plugin they were built for: nothing is replaced under a
//      page.
//   6. THE DECIDING STEP. One nft tab is loaded again. It is answered by THE NEW PLUGIN. (Before the change: by
//      the old one, and the walk stops here.)
//   7. The nft tab that was left open was told once that the app was updated, when the node told of the change; and
//      now it is told to load again, and its calls are refused in those words (not answered by a plugin it was not
//      built for).
//      (WHERE THE BROWSER STARTS A HOST FOR EACH ADDRESS, which Playwright's WebKit does, nft's tabs have a host of
//      their own with no event connection: it hears nothing, so the open tab is told nothing before a page is loaded
//      again, and the step says that instead. Which of the two it is, the walk looks at: step 3, and the note there.)
//   8. It is loaded again: the new plugin; and the node was not asked for the file a second time.
//   9. The operator installs the package the chain was booted with again (a second upgrade), a tab is loaded again:
//      the plugin the chain serves now answers A REAL CALL.
//
// WHICH PLUGIN ANSWERS is asked of the broker through the page's own `clientPlugin()` (common-lib): a call of a
// method with no arguments is refused `no-method` where the module that runs for the app has no such method, and
// `bad-arguments` where it has. The plugin the chain is booted with has `offers`; THE NEW ONE IS A STAND-IN this
// walk makes: nft's own client plugin with that method's name changed to `offerz`, in the file's bytes (the name is
// there twice; same length, nothing else touched), put in a copy of the Nft package. A real new version is a new
// build of the plugin; nothing in this branch may touch that package, and to the host a new version is a file with
// another content id, which this is.
//
// THE PAGES of nft and of the wallet here are HARNESS PAGES, as in client-host.mjs: a small document the node serves
// at every app's origin (`/common/chainid`), in which this script starts the page's `clientPlugin()`. nft has no
// page of its own. In Chromium nothing is routed, and no request is changed; under Playwright's WebKit the walk's
// first-contact.mjs puts a few lines of its own in front of the supervisor's worker script (that file says why), and
// nothing else is. What the host asks the node for the plugin file is read, in Chromium, from the browser's own
// protocol (the host is a shared worker); WebKit does not show it.
//
// EVERY PRESS is made where the thing is drawn: shown, at rest, inside the window without scrolling, on top at its
// own centre; one that is not is a RED, and the walk fails. Counted: the presses, what was asked of the passkey,
// and the transactions the browser pushed.
//
// THE CHAIN is made by this script: packages/local/XAdmin/ui/e2e/production-walk.mjs, part 1 (the operator's
// passkey, the boot through the admin page, sign-up opened, the producer's account handed over), on the https port
// 8651 as `plugfresh.lvh.me`, with a CA made for the run. The operator's browser is always Chromium; the
// person's is WALK_BROWSER (where that is WebKit, the operator's is closed before it is started).
//
// THE CHAIN'S NAME IS lvh.me-SHAPED, AND NO NAME SERVER IS ASKED FOR IT. To WebKit every `*.localhost` host is a
// site of its own, and a sign-up does not finish there; under one registered name the network's hosts are one
// site, as on a real network. Nothing looks the name up: Chromium is told that the chain's names are this machine
// and that no other name is anywhere; WebKit and the command line go through this run's proxy
// (plugin-upgrade-proxy.mjs, on 127.0.0.1:8652), which takes the chain's names to the node, TLS untouched, and
// refuses and writes down every other name. A name it refused is a RED.
//
// EVERYTHING THE RUN MAKES IS IN ONE FOLDER, /tmp/plugin-fresh-walk, which this script
// removes when it ends: passed, failed, stopped by a signal or by its time limit (KEEP=1 leaves the folder, never
// the node or the proxy, which are stopped by the pids they were started with).
//
//   WALK_TOOLS=<a build-shaped directory: rust/rust-node-target/release/psinode-rs, rust/release/psibase,
//               share/psibase/packages>
//   PLAYWRIGHT=<a directory that holds node_modules/playwright-core>
//   [IPFS_PSI=<Ipfs.psi>]             installed over the booted one before the walk (the file store that tells
//                                     everybody of a changed site: packages/user/Ipfs)
//   [SUPERVISOR_PSI=<Supervisor.psi>] installed over the booted one before the walk: the Supervisor under test.
//                                     Without it the booted set's own Supervisor is walked
//   [WALK_BROWSER=webkit]             Playwright's WebKit with a software passkey (Vault e2e/soft-passkey.mjs). It
//                                     is not Safari
//   [LIMIT_MINUTES=30] [KEEP=1] [CHROME=<Chromium's executable>]
//       node plugin-upgrade.mjs
//
// NOT WALKED HERE (unit tests hold them: src/host/host-plugin-updated.test.ts): an app whose plugin is still served
// from `sites`; a site that was removed; a guest's host and a host with no event connection (every page connect
// asks); a new file that does not start; a plugin with no page of its own; two pages that connect at once.
import { execFile, execFileSync, spawn } from "node:child_process";
import { createHash } from "node:crypto";
import fs from "node:fs";
import { createRequire } from "node:module";
import os from "node:os";
import path from "node:path";
import tls from "node:tls";
import { fileURLToPath, pathToFileURL } from "node:url";
import { softPasskeys } from "../../../Vault/e2e/soft-passkey.mjs";
import { firstContact } from "./first-contact.mjs";

const RUN = "/tmp/plugin-fresh-walk";
const HOST = "plugfresh.lvh.me";
const PORT = 8651;
const PROXY_PORT = 8652;
const PROXY = `http://127.0.0.1:${PROXY_PORT}`;
const REFUSALS = path.join(RUN, "proxy-refused.log");
const ROOT = `${HOST}:${PORT}`;
const CA = path.join(RUN, "ca");
const CHAIN = path.join(RUN, "chain");
const APP = "nft";
const WALLET = "tokens";
// The Files app: its plugin follows its own service once its page has opened the person's folder, with this query
// (packages/user/Ipfs/client-plugin/src/node.rs `HEAD_QUERY`, lib.rs `follow`).
const FILES = "ipfs";
const FILES_FOLLOWS = "query { have(handles: []) }";
const PLUGIN_PATH = "/client/client-plugin.wasm";
const HARNESS_PATH = "/common/chainid";
/** The method the booted plugin has, and what the stand-in for its new version calls it. */
const OLD_METHOD = "offers";
const NEW_METHOD = "offerz";

const TOOLS = process.env.WALK_TOOLS;
const PLAYWRIGHT = process.env.PLAYWRIGHT;
const ENGINE = process.env.WALK_BROWSER === "webkit" ? "webkit" : "chromium";
// (Part 1 reads WALK_BROWSER for the OPERATOR's browser: that one is always Chromium here.)
delete process.env.WALK_BROWSER;
const here = path.dirname(fileURLToPath(import.meta.url));
const tree = path.resolve(here, "../../../../..");
if (!TOOLS || !fs.existsSync(path.join(TOOLS, "rust/rust-node-target/release/psinode-rs")) || !PLAYWRIGHT || !fs.existsSync(path.join(PLAYWRIGHT, "node_modules/playwright-core"))) {
    console.error("not started: WALK_TOOLS names a build-shaped directory with psinode-rs, PLAYWRIGHT a directory that holds node_modules/playwright-core (see the top of this file)");
    process.exit(2);
}
for (const [name, file] of [["IPFS_PSI", process.env.IPFS_PSI], ["SUPERVISOR_PSI", process.env.SUPERVISOR_PSI]])
    if (file && !fs.existsSync(file)) {
        console.error(`not started: ${name}=${file} is not there`);
        process.exit(2);
    }
if (fs.existsSync(RUN)) {
    console.error(`not started: ${RUN} is there. A walk is running, or one was killed and left it: look, and remove that folder by hand.`);
    process.exit(2);
}
const PSIBASE = path.join(TOOLS, "rust/release/psibase");
const PACKAGES = path.join(TOOLS, "share/psibase/packages");
const W = 1280, H = 800; // prettier-ignore
const T = 60000;
const tag = `[${ENGINE} ${W}x${H}]`;
const origin = (app) => `https://${app}.${ROOT}`;
const words = (text) => (text ?? "").replace(/\s+/g, " ").trim();
// (A free name: eight characters with a digit.)
const NAME = `plug${Array.from({ length: 2 }, () => "aeinorst"[Math.floor(Math.random() * 8)]).join("")}${Math.floor(Math.random() * 90) + 10}`;

// ------------------------------------------------------------------ the end: the node by its pid, the folder by its constant
let one, browser, proxy, ending = false; // prettier-ignore
const nodePid = () => one?.walk()?.pid;
/** The names the proxy was asked for and refused, one line each: none is expected. */
const refusedNames = () => (fs.existsSync(REFUSALS) ? fs.readFileSync(REFUSALS, "utf8").split("\n").filter(Boolean) : []);
const removeRun = () => {
    // (The one folder this script made, by the constant it was made by.)
    if (process.env.KEEP === "1") console.log(`${RUN} is left (KEEP=1); the node is stopped`);
    else if (RUN === "/tmp/plugin-fresh-walk" && path.resolve(RUN) === RUN) fs.rmSync(RUN, { recursive: true, force: true });
};
const end = async (status, why) => {
    if (ending) return;
    ending = true;
    if (why) console.log(`the walk ends: ${why}`);
    await browser?.close().catch(() => {});
    await one?.walk()?.browser?.close().catch(() => {});
    const pid = nodePid();
    if (pid) {
        try {
            process.kill(pid, "SIGTERM");
        } catch {
            /* gone */
        }
        for (let i = 0; i < 100; i += 1) {
            try {
                process.kill(pid, 0);
            } catch {
                break;
            }
            await new Promise((next) => setTimeout(next, 200));
        }
    }
    // (The proxy, by the pid this process started.)
    proxy?.kill("SIGTERM");
    removeRun();
    process.exit(status);
};
for (const signal of ["SIGINT", "SIGTERM", "SIGHUP"]) process.on(signal, () => void end(1, signal));
// (A process that is ended some other way, a fault nothing caught among them: the same two things, at its exit.)
process.on("exit", () => {
    if (ending) return;
    const pid = nodePid();
    try {
        if (pid) process.kill(pid, "SIGTERM");
    } catch {
        /* gone */
    }
    proxy?.kill("SIGTERM");
    removeRun();
});
const MINUTES = Number(process.env.LIMIT_MINUTES ?? 30);
setTimeout(() => {
    console.log(`FAIL ${tag} the walk did not end in ${MINUTES} minutes: it is stopped`);
    void end(1, "its time limit");
}, MINUTES * 60000).unref();

// ------------------------------------------------------------------ the count
let passed = 0, failed = 0, presses = 0; // prettier-ignore
const reds = [];
/** Every request a page made of the passkey: { op, at }. */
const asked = [];
/** Every transaction the person's browser pushed: the node's status. */
const pushes = [];
/** What the pages said (warnings, errors), for a failure's report. */
const said = [];
/** Every request the person's browser made for nft's plugin file: { at, ifNoneMatch, atLeast, status, etag }. */
const fileAsked = [];
/** What the host sent on its event socket (Chromium): how many frames, and when one held the Files plugin's query. */
const frames = { sent: 0, follows: [] };
const check = (ok, what) => {
    if (!ok) throw new Error(what);
};
const red = (what) => {
    reds.push(what);
    console.log(`     RED  ${what}`);
};
let context;
const until = async (what, fn, ms = T) => {
    const stop = Date.now() + ms;
    let last;
    for (;;) {
        const got = await fn().catch((e) => void (last = e?.message));
        if (got) return got;
        check(Date.now() < stop, `${what}: not in ${ms / 1000} s${last ? ` (${String(last).slice(0, 300)})` : ""}`);
        await new Promise((next) => setTimeout(next, 150));
    }
};
const finish = async () => {
    // (Before the run folder, which holds the list, is removed.)
    const refused = refusedNames();
    for (const line of refused) red(`A NAME THAT IS NOT THE CHAIN'S WAS ASKED OF THE PROXY, which refused it: ${line}`);
    console.log(`${tag} the proxy was asked for no name but the chain's: ${refused.length === 0 ? "it refused nothing" : `NO, it refused ${refused.length}`}`);
    // (A walk that failed: what the pages said in the whole run, each line once, the last 150. A failed step printed its own already.)
    if (failed || reds.length) {
        const seen = new Set();
        const lines = said.filter((line) => !seen.has(line.slice(13)) && seen.add(line.slice(13))).slice(-150);
        console.log(`${tag} what the pages said in the whole run (each line at its first time; ${lines.length} lines):`);
        for (const line of lines) console.log(`     ${line}`);
    }
    console.log(`${tag} ${passed} ok, ${failed} FAIL, ${reds.length} RED; the person: ${presses} presses, ${pushes.length} transactions pushed, the passkey asked: ${asked.map((a) => `${a.op}@${a.at}`).join(", ") || "never"}`);
    await end(failed || reds.length ? 1 : 0);
};
/** A step. `fatal`: the walk cannot go on without it. Otherwise the walk goes on, and fails at its end. */
const step = async (label, fn, { fatal = true } = {}) => {
    const from = { presses, asked: asked.length, pushes: pushes.length, said: said.length, at: Date.now() };
    const took = () => `${presses - from.presses} presses, passkey [${asked.slice(from.asked).map((a) => `${a.op}@${a.at}`).join(", ")}], ${pushes.length - from.pushes} transactions, ${((Date.now() - from.at) / 1000).toFixed(1)} s`;
    try {
        const out = await fn();
        passed += 1;
        console.log(`ok   ${tag} ${label}${out ? ` — ${out}` : ""} (${took()})`);
        return true;
    } catch (e) {
        failed += 1;
        console.log(`FAIL ${tag} ${label} — ${String(e?.message ?? e).slice(0, 3000)} (${took()})`);
        for (const p of context?.pages() ?? []) console.log(`     at ${p.url().replace(/#.*/, "#<fragment>").slice(0, 200)}: "${words(await p.locator("body").innerText().catch(() => "")).slice(0, 300)}"`);
        for (const line of said.slice(from.said).slice(-30)) console.log(`     ${line}`);
        if (fatal) await finish();
        return false;
    }
};

// ------------------------------------------------------------------ the run folder, and part 1: the node, the chain, sign-up, the hand-over
fs.mkdirSync(path.join(RUN, "walk"), { recursive: true });
fs.mkdirSync(CA);
// A CA of this run's own, which no keychain knows.
execFileSync("openssl", ["ecparam", "-name", "prime256v1", "-genkey", "-noout", "-out", path.join(CA, "ca.key")], { stdio: "ignore" });
execFileSync("openssl", ["req", "-x509", "-new", "-key", path.join(CA, "ca.key"), "-days", "7", "-subj", "/CN=plugin upgrade walk scratch CA", "-addext", "basicConstraints=critical,CA:TRUE", "-addext", "keyUsage=critical,keyCertSign,cRLSign", "-out", path.join(CA, "ca.pem")], { stdio: "ignore" });
const caPem = fs.readFileSync(path.join(CA, "ca.pem"));
/** Chromium: the chain's names are this machine, and no other name is any address (nothing is looked up). */
const ONLY_THIS_MACHINE = `--host-resolver-rules=MAP ${HOST} 127.0.0.1, MAP *.${HOST} 127.0.0.1, MAP * ~NOTFOUND, EXCLUDE 127.0.0.1`;
// Part 1 takes its browser from a module: this one, which adds that rule to its Chromium and nothing more.
fs.symlinkSync(path.join(PLAYWRIGHT, "node_modules"), path.join(RUN, "walk", "node_modules"));
fs.writeFileSync(
    path.join(RUN, "walk", "playwright-local.mjs"),
    `import { createRequire } from "node:module";\nconst pw = createRequire(${JSON.stringify(path.join(RUN, "walk", "/"))})("playwright-core");\nexport const chromium = { launch: (options = {}) => pw.chromium.launch({ ...options, args: [...(options.args ?? []), ${JSON.stringify(ONLY_THIS_MACHINE)}, "--disable-features=LocalNetworkAccessChecks"] }) };\nexport const webkit = pw.webkit;\n`,
);
process.env.PLAYWRIGHT_CORE = pathToFileURL(path.join(RUN, "walk", "playwright-local.mjs")).href;
// THE PROXY, a process of its own (part 1 runs the command line and waits for it: this process could not answer it
// meanwhile). The command line, part 1's and this script's, goes through it, so that the chain's name is not looked up.
fs.writeFileSync(REFUSALS, "");
proxy = spawn(process.execPath, [path.join(here, "plugin-upgrade-proxy.mjs"), HOST, String(PORT), String(PROXY_PORT), REFUSALS], { stdio: ["ignore", "pipe", "inherit"] });
await new Promise((up, fail) => {
    proxy.once("exit", (status) => fail(new Error(`the proxy stopped at its start (${status}): is port ${PROXY_PORT} taken?`)));
    proxy.stdout.once("data", up);
}).catch(async (e) => {
    console.log(`FAIL ${e.message}`);
    await end(1, "no proxy");
});
process.env.HTTPS_PROXY = PROXY;
process.env.https_proxy = PROXY;
const started = Date.now();
one = await import(pathToFileURL(path.join(tree, "packages/local/XAdmin/ui/e2e/production-walk.mjs")).href);
let hand;
try {
    hand = await one.partOne({ build: TOOLS, port: PORT, chainDir: CHAIN, host: HOST, ca: CA, packageSet: "prod", openSignup: true, handOver: true });
} catch (e) {
    console.log(`FAIL part 1 stopped: ${e?.stack ?? e}`);
    await end(1, "part 1 stopped");
}
console.log(`part 1: ${hand.walk.passed} passed, ${hand.walk.failed.length} failed${hand.walk.failed.length ? `: ${hand.walk.failed.join("; ")}` : ""} in ${Math.round((Date.now() - started) / 1000)} s; touches of the operator's passkey: ${JSON.stringify(hand.walk.touches)}`);
if (!hand.signup.open || hand.chain.producerStanding !== "handed-over") await end(1, `part 1 left no chain to walk on (sign-up open: ${hand.signup.open}; the producer's account: ${hand.chain.producerStanding})`);
const KEY = path.join(CHAIN, "walk-person-active.pem");

// ------------------------------------------------------------------ the operator: the command line, as the admin
/** The chain's command line, asked as the admin (a chain that asks every visitor to sign in answers nobody else). `{ code, said }`. */
const cli = async (args) => {
    const token = await one.adminToken("chain").catch(() => undefined);
    if (!token) return { code: 1, said: "the operator's page gives no admin token (where the person's browser is WebKit it was closed before that one was started, and the token it gave is held for three minutes)" };
    return new Promise((resolve) => {
        execFile(PSIBASE, [...args, "-a", `https://${ROOT}/`, "--ca", path.join(CA, "ca.pem"), "--token", token], { encoding: "utf8", timeout: 600000, maxBuffer: 64 << 20 }, (error, out, err) => resolve({ code: error ? (error.code ?? 1) : 0, said: `${out}${err}` }));
    });
};
let sources = 0;
/** `psibase install --reinstall` of one package file, signed with the key the producer's account was handed over to. */
const install = async (file) => {
    // A package source of this one file: the file, and an index that names it (its meta.json, its SHA-256, and its
    // handle in Files, which is what names the file to the chain). What it depends on: the packages the node was booted from.
    const source = path.join(RUN, "source", String(++sources));
    fs.mkdirSync(source, { recursive: true });
    const meta = JSON.parse(execFileSync("unzip", ["-p", file, "meta.json"], { encoding: "utf8" }));
    const name = `${meta.name}.psi`;
    fs.copyFileSync(file, path.join(source, name));
    const ipfs = execFileSync(PSIBASE, ["files", "id", path.join(source, name)], { encoding: "utf8" }).slice(0, 59);
    fs.writeFileSync(path.join(source, "index.json"), JSON.stringify([{ ...meta, file: name, sha256: createHash("sha256").update(fs.readFileSync(file)).digest("hex").toUpperCase(), ipfs }]));
    const r = await cli(["install", "--package-source", source, "--package-source", PACKAGES, "-y", "--sign", KEY, "--reinstall", meta.name]);
    check(r.code === 0, `psibase install --reinstall ${meta.name} was refused: ${words(r.said).slice(-600)}`);
    return meta.name;
};
/** The content id the node gives `app`'s client plugin file with, asked by this program as the admin. */
const fileNow = async (app) => {
    // (As a browser asks for it: the file is kept compressed. A GET: the node's answer to a HEAD is not one this program's reader takes.)
    const reply = await one.askChain(`${app}.${HOST}`, PLUGIN_PATH, { headers: { "Accept-Encoding": "br" } });
    check(reply.status === 200, `the node answers ${reply.status} for ${app}'s ${PLUGIN_PATH}`);
    return String(reply.headers.etag ?? "");
};

// The package the chain was booted with, and the stand-in for its new version (see the head): nft's own client
// plugin with the name of one method changed, in a copy of the package.
const BOOTED = path.join(PACKAGES, "Nft.psi");
const UPGRADE = path.join(RUN, "upgrade", "Nft.psi");
{
    const stage = path.join(RUN, "upgrade", "stage");
    fs.mkdirSync(stage, { recursive: true });
    execFileSync("unzip", ["-q", BOOTED, "-d", stage]);
    const compressed = path.join(stage, "site", APP, "client", "client-plugin.wasm.br");
    const plain = path.join(stage, "site", APP, "client", "client-plugin.wasm");
    const module = execFileSync("brotli", ["-d", "-c", compressed], { maxBuffer: 64 << 20 });
    const from = Buffer.from(OLD_METHOD), to = Buffer.from(NEW_METHOD); // prettier-ignore
    const places = [];
    for (let at = module.indexOf(from); at !== -1; at = module.indexOf(from, at + 1)) places.push(at);
    if (places.length !== 2 || module.includes(to)) {
        console.log(`FAIL the stand-in for a new version cannot be made: "${OLD_METHOD}" is in nft's client plugin ${places.length} times (2 are expected: the method's name and its full name)`);
        await end(1, "no stand-in");
    }
    for (const at of places) to.copy(module, at);
    fs.writeFileSync(plain, module);
    fs.rmSync(compressed);
    execFileSync("brotli", ["-q", "11", "-o", compressed, plain]);
    fs.rmSync(plain);
    execFileSync("python3", ["-I", path.join(tree, "libraries/psibase/sdk/pack_psi.py"), UPGRADE, stage, "meta.json", "service", "site", "script"], { stdio: "ignore" });
}

await step("0. the operator installs the packages under test over the booted ones", async () => {
    const done = [];
    for (const file of [process.env.IPFS_PSI, process.env.SUPERVISOR_PSI]) if (file) done.push(await install(file));
    return done.length ? `installed again: ${done.join(", ")}` : "none given: the booted set is walked as it is";
});

// ONE BROWSER ENGINE AT A TIME. The operator's browser is Chromium (part 1 is walked in it). Where the person's is
// WebKit, the operator's is closed before that one is started: what the operator still does (the installs) is by
// the command line, with the admin token its page gave last, which part 1 holds for three minutes
// (production-walk.mjs `adminToken`).
if (ENGINE === "webkit") {
    await one.adminToken("chain");
    await one.walk().browser.close();
}

// ------------------------------------------------------------------ the person's browser
const pw = createRequire(path.join(PLAYWRIGHT, "/"))("playwright-core");
// Chromium is told the public key of the node's own certificate, which is first CHECKED AGAINST THE CA here, and
// that the network's names are this machine and no other name is anywhere. WebKit cannot be told a key or a name:
// its pages accept the node's certificate (checked against the CA all the same), and everything it asks for goes
// through the run's proxy, which knows the chain's names and no other.
const nodeKey = await new Promise((resolve, reject) => {
    const socket = tls.connect({ host: "127.0.0.1", port: PORT, servername: `home.${HOST}`, ca: caPem }, () => {
        const key = socket.getPeerX509Certificate().publicKey.export({ type: "spki", format: "der" });
        socket.end();
        resolve(key);
    });
    socket.on("error", (e) => reject(new Error(`the node's certificate is not of this run's CA for home.${HOST}: ${e.message}`)));
});
if (ENGINE === "webkit") {
    browser = await pw.webkit.launch({ headless: true });
    context = await browser.newContext({ ignoreHTTPSErrors: true, proxy: { server: PROXY }, viewport: { width: W, height: H } });
    await firstContact(context, "webkit");
} else {
    const exe = process.env.CHROME ?? path.join(os.homedir(), "Library/Caches/ms-playwright/chromium-1255/chrome-mac-arm64", "Google Chrome for Testing.app/Contents/MacOS/Google Chrome for Testing");
    browser = await pw.chromium.launch({ executablePath: exe, headless: true, args: [`--ignore-certificate-errors-spki-list=${createHash("sha256").update(nodeKey).digest("base64")}`, ONLY_THIS_MACHINE, "--disable-features=LocalNetworkAccessChecks"] });
    context = await browser.newContext({ viewport: { width: W, height: H } });
}

// THE PASSKEY. WebKit: one software device for the browser. Chromium: its own virtual device for each window, given
// the passkeys the windows before it hold.
const soft = ENGINE === "webkit" ? await softPasskeys(context, { prf: true }) : undefined;
const devices = new Map();
const equip = async (p) => {
    if (soft) return;
    const cdp = await context.newCDPSession(p);
    await cdp.send("WebAuthn.enable");
    const { authenticatorId } = await cdp.send("WebAuthn.addVirtualAuthenticator", {
        options: { protocol: "ctap2", ctap2Version: "ctap2_1", transport: "internal", hasResidentKey: true, hasUserVerification: true, isUserVerified: true, hasPrf: true, hasLargeBlob: true, automaticPresenceSimulation: true },
    });
    const has = new Set();
    for (const [other, device] of devices) {
        if (other.isClosed()) continue;
        const held = await device.cdp.send("WebAuthn.getCredentials", { authenticatorId: device.authenticatorId }).catch(() => ({ credentials: [] }));
        for (const credential of held.credentials) {
            if (has.has(credential.credentialId)) continue;
            has.add(credential.credentialId);
            await cdp.send("WebAuthn.addCredential", { authenticatorId, credential }).catch(() => {});
        }
    }
    devices.set(p, { cdp, authenticatorId });
};
// Every request a page makes of the passkey is counted where the page makes it, in both engines.
await context.exposeBinding("__walkPasskey", (_source, text) => void asked.push(JSON.parse(text)));
await context.addInitScript(() => {
    if (!navigator.credentials) return;
    const where = Object.getPrototypeOf(navigator.credentials);
    if (where.__walkEars) return;
    where.__walkEars = true;
    for (const op of ["create", "get"]) {
        const real = where[op];
        where[op] = function (options) {
            if (options?.publicKey) {
                try {
                    window.__walkPasskey(JSON.stringify({ op, at: location.host.split(".")[0] }));
                } catch {
                    // The walk is gone.
                }
            }
            return real.call(this, options);
        };
    }
});
// THE HARNESS PAGE (see the head): the page's own `clientPlugin()`, every state it is told, and every time the host
// tells this page that its app was updated on the network (a message of the supervisor's frame, which the library
// of today's pages does not read).
await context.addInitScript(
    ([harnessPath, supervisor]) => {
        if (window.top !== window || window.location.pathname !== harnessPath) return;
        window.updated = [];
        window.addEventListener("message", (e) => {
            if (e.origin === supervisor && e.data?.payload?.kind === "app-updated") window.updated.push(e.data.payload.block);
        });
        const start = async () => {
            // (By its whole address: WebKit reads a relative one against the address of this added script, not the page's.)
            const lib = await import(new URL("/common/common-lib.js", window.location.href).href);
            const plugin = lib.clientPlugin();
            window.states = [];
            plugin.onState((s) => window.states.push({ status: s.status, reason: s.reason ?? "", user: s.user }));
            window.plugin = plugin;
            window.ready = true;
        };
        const run = () => start().catch((e) => console.error("harness:", e));
        // (The supervisor's frame is appended to the body: not before there is one.)
        if (document.body) run();
        else document.addEventListener("DOMContentLoaded", run);
    },
    [HARNESS_PATH, origin("supervisor")],
);

// ------------------------------------------------------------------ ears
const at = () => new Date().toISOString().slice(11, 23);
context.on("response", async (response) => {
    const request = response.request();
    const url = new URL(response.url());
    if (response.status() >= 400) said.push(`${at()} [http ${response.status()}] ${request.method()} ${response.url().slice(0, 160)}`);
    if (request.method() === "POST" && url.pathname.endsWith("/push_transaction")) pushes.push({ status: response.status() });
});
// WHAT THE HOST ASKS THE NODE FOR nft's PLUGIN FILE. The host is a shared worker, and Playwright shows no shared
// worker's requests: in Chromium they are read from the browser's own protocol (each worker of the supervisor's
// origin is attached to when it is made, and what it asks for that one address is noted, with the node's answer).
// Nothing is held, changed or answered here. In WebKit they are not shown.
if (ENGINE === "chromium") {
    const cdp = await browser.newBrowserCDPSession();
    const lower = (headers) => Object.fromEntries(Object.entries(headers ?? {}).map(([name, value]) => [name.toLowerCase(), String(value)]));
    const open = new Map();
    let n = 0;
    cdp.on("Target.targetCreated", ({ targetInfo }) => {
        if (targetInfo.type !== "shared_worker" || !targetInfo.url.startsWith(origin("supervisor"))) return;
        void cdp
            .send("Target.attachToTarget", { targetId: targetInfo.targetId, flatten: false })
            .then(({ sessionId }) => cdp.send("Target.sendMessageToTarget", { sessionId, message: JSON.stringify({ id: ++n, method: "Network.enable" }) }))
            .catch((e) => void said.push(`${at()} [walk] a worker's requests are not read: ${e.message}`));
    });
    cdp.on("Target.receivedMessageFromTarget", ({ sessionId, message }) => {
        const m = JSON.parse(message);
        if (m.method === "Network.requestWillBeSent") {
            const url = new URL(m.params.request.url);
            if (m.params.request.method !== "GET" || url.host !== `${APP}.${ROOT}` || url.pathname !== PLUGIN_PATH) return;
            const sent = lower(m.params.request.headers);
            const entry = { at: Date.now(), ifNoneMatch: sent["if-none-match"] ?? null, atLeast: sent["psibase-at-least-block"] ?? null, status: null, etag: null };
            open.set(`${sessionId}:${m.params.requestId}`, entry);
            fileAsked.push(entry);
        } else if (m.method === "Network.responseReceived") {
            const entry = open.get(`${sessionId}:${m.params.requestId}`);
            if (!entry) return;
            entry.status = m.params.response.status;
            entry.etag = lower(m.params.response.headers).etag ?? null;
        } else if (m.method === "Network.webSocketFrameSent") {
            // (The host's event socket. A request is packed; a query's text is in it as it is.)
            frames.sent += 1;
            if (Buffer.from(m.params.response.payloadData, "base64").includes(FILES_FOLLOWS)) frames.follows.push(Date.now());
        }
    });
    await cdp.send("Target.setDiscoverTargets", { discover: true });
}
context.on("requestfailed", (r) => said.push(`${at()} [request failed] ${r.method()} ${r.url().slice(0, 160)} (${r.failure()?.errorText ?? "no reason"})`));
/** The tab a line is of, by the app at whose address it is now. */
const tabOf = (p) => {
    try {
        return new URL(p.url()).host.split(".")[0] || "?";
    } catch {
        return "?";
    }
};
const listen = (p) => {
    p.on("console", (m) => (m.type() === "error" || m.type() === "warning") && said.push(`${at()} [console.${m.type()} in the tab of ${tabOf(p)}] ${m.text().slice(0, 300)}`));
    p.on("pageerror", (e) => said.push(`${at()} [page error in the tab of ${tabOf(p)}] ${String(e?.message ?? e).slice(0, 300)}`));
};
let opened;
let giving = Promise.resolve();
context.on("page", (p) => {
    listen(p);
    opened = p;
    // (A window a page opens has the device before its first script asks for it.)
    giving = giving.then(() => equip(p)).catch((e) => void said.push(`${at()} [walk] a window was given no passkey device: ${e.message}`));
});
const newTab = async () => {
    const tab = await context.newPage();
    await giving;
    return tab;
};

// ------------------------------------------------------------------ looking, then pressing where it is drawn
const atRest = async (p, loc) => {
    let box = await loc.boundingBox();
    for (const stop = Date.now() + 3000; Date.now() < stop; ) {
        await p.evaluate(() => new Promise((drawn) => requestAnimationFrame(() => requestAnimationFrame(drawn)))).catch(() => {});
        const next = await loc.boundingBox();
        const still = !!box && !!next && box.x === next.x && box.y === next.y && box.width === next.width && box.height === next.height;
        box = next;
        if (still) break;
    }
    return box;
};
/** A press, where the thing is drawn: shown, at rest, inside the window without scrolling, on top at its own centre. */
const press = async (p, selector, what) => {
    const loc = typeof selector === "string" ? p.locator(selector).first() : selector;
    await loc.waitFor({ state: "visible", timeout: T });
    const label = words(await loc.innerText().catch(() => "")) || words(await loc.getAttribute("aria-label").catch(() => "")) || "(no words)";
    let box = await atRest(p, loc);
    const vp = p.viewportSize();
    if (!box || box.y < 0 || box.y + box.height > vp.height + 0.5 || box.x < 0 || box.x + box.width > vp.width + 0.5) {
        red(`NOT IN THE WINDOW without scrolling: ${what}: "${label}": at y ${Math.round(box?.y ?? -1)} to ${Math.round((box?.y ?? 0) + (box?.height ?? 0))} of ${vp.height}`);
        await loc.scrollIntoViewIfNeeded().catch(() => {});
        box = await atRest(p, loc);
    }
    check(box, `${what}: "${label}" is not drawn`);
    const over = await loc
        .evaluate((el) => {
            const r = el.getBoundingClientRect();
            const top = document.elementFromPoint(r.x + r.width / 2, r.y + r.height / 2);
            if (top && (el === top || el.contains(top) || top.contains(el))) return "";
            return top ? `${top.tagName.toLowerCase()}${top.id ? `#${top.id}` : ""}` : "nothing of the page";
        })
        .catch(() => "");
    if (over) red(`SOMETHING ELSE IS DRAWN OVER IT: ${what}: "${label}" (on top: ${over})`);
    await p.mouse.click(box.x + box.width / 2, box.y + box.height / 2);
    presses += 1;
    return label;
};
const hostOf = (p) => {
    try {
        return new URL(p.url()).host;
    } catch {
        return "";
    }
};
const homeState = (p) => p.evaluate(() => ({ account: window.__home?.account ?? null, active: window.__home?.active ?? null, known: window.__home?.welcomeKnown ?? null })).catch(() => ({}));

// ------------------------------------------------------------------ the harness pages
/** Every state the page has been told since it was loaded, in order, in words. */
const toldStates = (tab) => tab.evaluate(() => (window.states ?? []).map((s) => `${s.status}${s.user ? ` as ${s.user}` : " as nobody"}${s.reason ? ` (${s.reason})` : ""}`).join(" → ")).catch(() => "");
/**
 * The state the page SETTLES in: live, as the person. Asked until it is so, and no longer than a step waits: a page
 * is told "starting" first, and it may be told another state on its way in (under WebKit it is; `toldStates` says
 * which). A page that does not get there is given as it is then, for the step to say.
 */
const settled = async (tab) => {
    const read = () =>
        tab.evaluate(() => {
            if (window.ready !== true) return undefined;
            const s = window.plugin.state();
            return { status: s.status, reason: s.reason ?? "", user: s.user, service: s.service };
        });
    return until("the page's plugin is live for the person", async () => {
        const s = await read();
        return s?.status === "live" && s.user === NAME ? s : undefined;
    }).catch(async () => (await read().catch(() => undefined)) ?? { status: "the harness page did not start", reason: "", user: "", service: "" });
};
/**
 * WHICH HOST A TAB IS ON: the number its host told it (common-lib `state().session`: a host numbers itself when it is
 * started, and tells every page on it that number). Two tabs that are told one number are on one host.
 */
const hostNumber = (tab) => tab.evaluate(() => window.plugin.state().session);
/** How a call of `method` with no arguments is refused, with the refusal's words: `{ how: "host/no-method", message }`. */
const refusal = (tab, method) =>
    tab.evaluate(
        async ([method]) => {
            const r = await Promise.race([window.plugin.attempt(method, {}), new Promise((done) => setTimeout(() => done({ ok: false, error: { source: "walk", code: "no-answer-in-30-s", message: "" } }), 30000))]);
            return r.ok ? { how: "ok", message: "" } : { how: `${r.error.source}/${r.error.code}`, message: String(r.error.message ?? "") };
        },
        [method],
    );
const HAS = "host/bad-arguments";
const HAS_NOT = "host/no-method";
/** Which plugin answers the page: "old" (it has `offers`, not `offerz`), "new" (the other way), or what was said instead. */
const answeredBy = async (tab) => {
    const [a, b] = [await refusal(tab, OLD_METHOD), await refusal(tab, NEW_METHOD)];
    const which = a.how === HAS && b.how === HAS_NOT ? "old" : a.how === HAS_NOT && b.how === HAS ? "new" : "neither";
    return { which, said: `${OLD_METHOD}({}) → ${a.how}${a.how.endsWith("/unavailable") ? ` "${a.message}"` : ""}, ${NEW_METHOD}({}) → ${b.how}`, message: a.message };
};
const PAGE1 = { page: { first: 20, after: null, last: null, before: null } };
/** A REAL CALL of the booted plugin's method, with arguments it takes: "ok <its answer>", or how it was refused. */
const realCall = (tab) =>
    tab
        .evaluate(([method, args]) => window.plugin.attempt(method, args).then((r) => (r.ok ? `ok ${JSON.stringify(r.value).slice(0, 80)}` : `${r.error.source}/${r.error.code} ${r.error.message}`)), [OLD_METHOD, PAGE1])
        .catch((e) => String(e.message));
/** `app` at its own address, entered as the person: the sign-in page's question ("Continue as"), where it asks one, is answered once. */
const enter = async (tab, app) => {
    const questions = [];
    await tab.goto(`${origin("supervisor")}/sign-in.html?step=account&app=${app}&path=${encodeURIComponent(HARNESS_PATH)}`);
    await until(`${app}'s own address, entered as ${NAME}`, async () => {
        const u = new URL(tab.url());
        if (u.host === `${app}.${ROOT}` && u.pathname === HARNESS_PATH) return true;
        const go = tab.locator("button", { hasText: new RegExp(`^\\s*Continue as ${NAME}\\s*$`) }).first();
        if (u.host === `supervisor.${ROOT}` && !questions.length && (await go.isVisible().catch(() => false))) questions.push(await press(tab, go, `the sign-in page's question for ${app}`));
        return false;
    });
    return questions;
};
/** What the browser asked the node for nft's plugin file since `from`, in words. */
const asksSince = (from) => fileAsked.slice(from).map((r) => `GET ${r.ifNoneMatch ? `If-None-Match ${r.ifNoneMatch}` : "(unconditional)"}${r.atLeast ? `, Psibase-At-Least-Block ${r.atLeast}` : ""} → ${r.status ?? "no answer yet"}${r.etag ? ` ${r.etag}` : ""}`);
/** Waits until the node's answer to each request noted since `from` has been read (the reader hears of an answer a moment after the page has it). */
const answered = (from) => until("the node's answers are read", async () => fileAsked.slice(from).every((r) => r.status !== null), 5000).catch(() => undefined);

// ====================================================================== the walk
let page = await newTab();
await step(`1. ${NAME} signs up by passkey from the network's front page: in Home as ${NAME}`, async () => {
    await page.goto(`${origin("www")}/`);
    await page.waitForFunction(() => [...document.querySelectorAll("[data-sign-in]")].some((a) => a.href.includes("/sign-in.html?")), null, { timeout: T });
    await press(page, page.locator("[data-sign-in] >> visible=true").first(), "the front page: Sign in");
    await page.waitForURL((u) => u.host === `supervisor.${ROOT}`, { timeout: T });
    await press(page, "#view-welcome:not([hidden]) #start-providers button >> nth=0", "the sign-in page: a new account");
    await page.waitForURL((u) => u.host === `x-signup.${ROOT}`, { timeout: T });
    await press(page, "#providers button >> nth=0", "the sign-up service's page");
    await page.waitForURL((u) => u.host === `invite.${ROOT}` && u.pathname.startsWith("/i/"), { timeout: T });
    await press(page, "form #handle:not([disabled])", "the invite's page: the name's field");
    await page.keyboard.type(NAME, { delay: 15 });
    await page.waitForFunction((want) => document.getElementById("handle-says")?.textContent?.includes(`${want} is free`), NAME, { timeout: T });
    opened = undefined;
    await press(page, 'form button[type="submit"]', "the invite's page: its button");
    let home, acted = ""; // prettier-ignore
    for (const stop = Date.now() + 150000; !home; ) {
        check(Date.now() < stop, `the sign-up did not end in Home as ${NAME} in 150 s; windows: ${context.pages().map((p) => p.url().slice(0, 80)).join(" | ")}`);
        for (const each of context.pages()) if (!each.isClosed() && hostOf(each) === `home.${ROOT}` && (await homeState(each)).account === NAME) home = each;
        const v = opened && !opened.isClosed() ? opened : undefined;
        if (!home && v && hostOf(v) === `vault.${ROOT}`) {
            const title = words(await v.locator("#title").innerText().catch(() => ""));
            if (title !== "The account was not created" && (await v.locator("#act:not([hidden])").isVisible().catch(() => false))) {
                const label = words(await v.locator("#act").innerText().catch(() => ""));
                // (The vault's window offers its one button once per screen.)
                if (`${title}/${label}` !== acted) {
                    acted = `${title}/${label}`;
                    await press(v, "#act", `the vault's window, "${title}"`);
                }
            } else if (await v.locator("#fb-keep:not([hidden]) #fb-kept").isVisible().catch(() => false)) await press(v, "#fb-kept", "the vault's window: the passkey is kept");
        }
        if (!home) await new Promise((next) => setTimeout(next, 150));
    }
    for (const each of context.pages()) if (each !== home) await each.close().catch(() => {});
    page = home;
    return `Home: ${JSON.stringify(await homeState(page))}`;
});

let wallet;
await step(`2. ${NAME} opens the wallet at its own address in a tab, which stays open to the end: its plugin is live as ${NAME}`, async () => {
    wallet = await newTab();
    const questions = await enter(wallet, WALLET);
    const state = await settled(wallet);
    check(state.status === "live" && state.user === NAME && state.service === WALLET, `the wallet's page is told ${JSON.stringify(state)}; it was told, in order: ${await toldStates(wallet)}`);
    return `${JSON.stringify(state)}; it was told, in order: ${await toldStates(wallet)}; ${questions.length ? `asked ${JSON.stringify(questions)}` : "no question"}`;
});

// THE FILES APP OPEN. The node keeps ONE filter for a service on a socket (packages/local/XEvents/src/XEvents.cpp:
// a `subscribe` or a `query` for a service replaces what the socket had for it). The Files plugin's subscription
// to its own service is a query on the host's one event socket: from here on IT is that socket's filter for `ipfs`,
// and what the host itself listens for there (that a site changed) arrives under the plugin's number. The steps
// after this one are walked in that state: with the Files app open, an upgrade must reach the page all the same.
// (Where the browser starts a host for each address, that state is of the Files tab's host alone, and nft's host is
// another: the step's line says which.)
let files;
await step(`2a. ${NAME} opens the Files app at its own address in a tab, which stays open to the end, and opens their folder: its plugin follows its own service, so its subscription is the one filter the node keeps for ${FILES} on the host's event socket`, async () => {
    files = await newTab();
    const questions = await enter(files, FILES);
    const state = await settled(files);
    check(state.status === "live" && state.user === NAME && state.service === FILES, `the Files page is told ${JSON.stringify(state)}`);
    const opened = await files
        .evaluate(() => window.plugin.attempt("open_folder", { account: "", path: "/" }).then((r) => (r.ok ? "ok" : `${r.error.source}/${r.error.code} ${r.error.message}`)))
        .catch((e) => String(e.message));
    check(opened === "ok", `open_folder of the Files plugin: ${opened}`);
    // (Where the engine shows the host's socket: the plugin's query was sent on it. The socket may be made for this very subscription: waited for.)
    let socket = "the host's socket is not shown by this engine";
    if (ENGINE === "chromium") {
        await until("the Files plugin's subscription is sent on the host's event socket", async () => frames.follows.length > 0, 15000).catch(() => undefined);
        check(frames.follows.length > 0 || frames.sent === 0, `the Files plugin's subscription was not sent on the host's event socket (${frames.sent} frames were sent on it)`);
        if (frames.sent > 0) socket = `the plugin's query was sent on the host's event socket (${frames.follows.length} time(s), of ${frames.sent} frames sent)`;
    }
    const [f, w] = [await hostNumber(files), await hostNumber(wallet)];
    return `${JSON.stringify(state)}; open_folder → ${opened}; ${socket}; ${f === w ? "on the wallet's host" : `on a host of its own (${f}; the wallet's: ${w})`}; ${questions.length ? `asked ${JSON.stringify(questions)}` : "no question"}`;
}, { fatal: false });

// ONE HOST FOR THE NETWORK, OR ONE FOR EACH ADDRESS. The host is a shared worker of the supervisor's origin, named by
// the chain and the user: in Chromium that is one for all the person's tabs, and the wallet's plugin, which follows
// the chain, gives it its event connection. Playwright's WebKit starts one worker of that name FOR EACH ADDRESS a
// tab is at (seen 19 Dec, with a line put in the worker for one run: four workers of one name for Home, the wallet,
// Files and nft, the two tabs of nft on one of them, and no socket made by nft's: its plugin subscribes to nothing).
// Which it is, is LOOKED AT here and not taken from the engine's name: the two tabs of nft must be on one host
// (`appHost`: what steps 6, 8 and 9 hold the tabs to), and that host is the wallet's or it is not (`ownHost`). A host
// of nft's own hears nothing of the node, so step 7 expects of it what the rule says of what is not heard: the open
// page is told nothing while no page connects, and everything at the next page connect.
let first, second, bootedFile, firstLoadShown, appHost, ownHost;
await step(`3. ${NAME} opens ${APP} at its own address in two tabs: both on one host, each is answered by the plugin the chain was booted with, and a real call is answered`, async () => {
    bootedFile = await fileNow(APP);
    const from = fileAsked.length;
    first = await newTab();
    const questions = await enter(first, APP);
    const state = await settled(first);
    check(state.status === "live" && state.user === NAME && state.service === APP, `${APP}'s page is told ${JSON.stringify(state)}`);
    second = await newTab();
    await second.goto(`${origin(APP)}${HARNESS_PATH}`);
    const other = await settled(second);
    check(other.status === "live" && other.user === NAME, `${APP}'s second page is told ${JSON.stringify(other)}`);
    for (const tab of [first, second]) {
        const by = await answeredBy(tab);
        check(by.which === "old", `a page of ${APP} is not answered by the booted plugin: ${by.said}`);
    }
    const offers = await realCall(first);
    check(offers.startsWith("ok "), `${OLD_METHOD}(page) of the booted plugin: ${offers}`);
    await answered(from);
    firstLoadShown = fileAsked.length - from;
    const [a, b, w] = [await hostNumber(first), await hostNumber(second), await hostNumber(wallet)];
    check(a !== 0 && a === b, `the two tabs of ${APP} are not on one host (they are told the hosts ${a} and ${b}): what the steps after this one say of a tab that was left open would be of another host`);
    appHost = a;
    ownHost = a !== w;
    const host = ownHost
        ? `both tabs are on one host (${a}), WHICH IS NOT THE WALLET'S (${w}): this browser starts a host for each address, and in ${APP}'s nothing subscribes (it is expected to hear nothing of the node)`
        : `both tabs are on one host (${a}), the wallet's: one host for the network, which the wallet's plugin gives its event connection`;
    return `the node's file: ${bootedFile}; ${OLD_METHOD}(page) → ${offers}; ${host}; ${questions.length ? `asked ${JSON.stringify(questions)}` : "no question"}; the browser's requests for the file: ${asksSince(from).join(" | ") || "none shown by this engine"}`;
});

let upgradedFile;
await step(`4. THE OPERATOR UPGRADES ${APP}'s client plugin on the chain (psibase install --reinstall of a package that differs in that file): the node serves the new file`, async () => {
    await install(UPGRADE);
    upgradedFile = await until("the node serves another file", async () => {
        const now = await fileNow(APP);
        return now !== bootedFile ? now : undefined;
    });
    return `${bootedFile} → ${upgradedFile}`;
});

let toldBefore = [];
await step(`5. the two tabs of ${APP}, not loaded again, are answered by the plugin they were built for: nothing is replaced under a page`, async () => {
    // (Where the host hears the node, it tells the app's open pages; waited for, for what step 7 says of it. A host that does not tell is no failure of this step.)
    await until("the open page is told", async () => (await second.evaluate(() => window.updated.length)) > 0, 10000).catch(() => undefined);
    toldBefore = await second.evaluate(() => [...window.updated]);
    for (const tab of [first, second]) {
        const by = await answeredBy(tab);
        check(by.which === "old", `a page of ${APP} that was not loaded again is answered otherwise: ${by.said}`);
        const state = await tab.evaluate(() => window.plugin.state().status);
        check(state === "live", `a page of ${APP} that was not loaded again is told ${state}`);
    }
    return `both: ${OLD_METHOD} is there, ${NEW_METHOD} is not; both live`;
});

let asksAtReload = [];
await step(`6. THE DECIDING STEP: one tab of ${APP} is loaded again while the other tabs are open (its host is the one it was on before, not a new one): it is answered by THE NEW PLUGIN`, async () => {
    const from = fileAsked.length;
    await first.reload();
    const state = await settled(first);
    const by = await answeredBy(first);
    await answered(from);
    asksAtReload = fileAsked.slice(from);
    const shown = asksSince(from).join(" | ") || (firstLoadShown ? "NONE" : "none shown by this engine");
    check(by.which === "new", `THE PAGE THAT WAS LOADED AGAIN IS ANSWERED BY THE OLD PLUGIN (${by.said}); the node serves ${upgradedFile}; the page is told ${JSON.stringify(state)}; the browser's requests for the file at this load: ${shown}`);
    check(state.status === "live" && state.user === NAME, `the page that was loaded again is told ${JSON.stringify(state)}`);
    // (A NEW host would have asked for the file anyway: the step says something only of the host that had the old one.)
    const on = await hostNumber(first);
    check(on === appHost, `the page that was loaded again is on ANOTHER HOST (${on}; it was on ${appHost}): a new host asks for the file in any case, and this step says nothing`);
    // (Where the engine shows a worker's requests: the file was asked for ONCE, conditionally, and the new one came.)
    if (firstLoadShown) check(asksAtReload.length === 1 && asksAtReload[0].ifNoneMatch === bootedFile && asksAtReload[0].status === 200 && asksAtReload[0].etag === upgradedFile, `the host asked the node for the file otherwise than once, with the content id it had: ${shown}`);
    return `${by.said}; live, on the host it was on (${on}); the browser's requests for the file at this load: ${shown}`;
});

// (What the open page was told BEFORE any page was loaded again: once, where its host hears the node; nothing, where
// its host is nft's own and has no event connection. See step 3.)
const toldOnce = () => (ownHost ? 0 : 1);
const step7 = () =>
    ownHost
        ? `7. the tab of ${APP} that was left open was told NOTHING before a page was loaded again (its host is ${APP}'s own and hears nothing of the node: nothing is assumed of what is not heard); now it is told to load again, and its calls are refused in those words`
        : `7. the tab of ${APP} that was left open was told ONCE that the app was updated, before any page was loaded again; now it is told to load again, and its calls are refused in those words`;
await step(step7(), async () => {
    const WORDS = `${APP} was updated on the network: reload this page`;
    // (All of it is looked at before any of it is judged: a failure says the whole of what the open page has.)
    const now = () => second.evaluate(() => ({ status: window.plugin.state().status, reason: window.plugin.state().reason ?? "" }));
    const state = await until(
        "the open page is told to load again",
        async () => {
            const s = await now();
            return s.status === "stale" ? s : undefined;
        },
        20000,
    ).catch(now);
    const by = await answeredBy(second);
    const told = await second.evaluate(() => [...window.updated]);
    check(
        toldBefore.length === toldOnce(),
        `before any page was loaded again the open page had been told ${toldBefore.length} times that ${APP} was updated (blocks: ${JSON.stringify(toldBefore)}; expected of ${ownHost ? `a host of ${APP}'s own, which hears nothing: 0` : "the network's one host, which hears the node: 1"}): the host did not hear the node tell of the change, or told it otherwise than once. Now, after another page of ${APP} was loaded again: it is told ${JSON.stringify(state)}, it has been told of an update ${told.length} times (blocks: ${JSON.stringify(told)}), and its call: ${by.said}`,
    );
    check(state.status === "stale" && state.reason === WORDS, `the open page is told ${JSON.stringify(state)}`);
    check(by.said.startsWith(`${OLD_METHOD}({}) → host/unavailable "${WORDS}"`), `a call of the page that was left open: ${by.said}`);
    check(told.length === toldOnce(), `the open page was told ${told.length} times that ${APP} was updated`);
    const on = await hostNumber(second);
    check(on === appHost, `the page that was left open is on another host (${on}; it was on ${appHost})`);
    return `${ownHost ? `told nothing in the 10 s after the node served the new file` : `told at block ${toldBefore[0]}`}; then "${state.reason}"; ${by.said}`;
}, { fatal: false });

await step(`8. the tab that was left open is loaded again: the new plugin; where the host heard the node, the file is not asked for a second time`, async () => {
    const from = fileAsked.length;
    await second.reload();
    const state = await settled(second);
    const by = await answeredBy(second);
    check(by.which === "new" && state.status === "live", `the page is told ${JSON.stringify(state)}; ${by.said}`);
    check((await hostNumber(second)) === appHost, `the page is on another host (${await hostNumber(second)}; it was on ${appHost})`);
    await answered(from);
    const heard = asksAtReload.length === 1 && asksAtReload[0].atLeast !== null;
    if (heard) check(fileAsked.length === from, `the file was asked for again though nothing changed since: ${asksSince(from).join(" | ")}`);
    // (The page loaded again in step 6 goes on with the plugin that runs: it is the one it was built for.)
    const still = await answeredBy(first);
    check(still.which === "new" && (await first.evaluate(() => window.plugin.state().status)) === "live", `the page loaded again in step 6: ${still.said}`);
    return `${by.said}; the browser's requests for the file at this load: ${asksSince(from).join(" | ") || (firstLoadShown ? "none" : "none shown by this engine")}${heard ? " (the host heard the node: the answer of step 6 was of the change's block)" : ""}`;
}, { fatal: false });

await step(`9. the operator installs the package the chain was booted with again (a second upgrade), a tab of ${APP} is loaded again: the plugin the chain serves now answers a real call`, async () => {
    await install(BOOTED);
    await until("the node serves the booted file again", async () => (await fileNow(APP)) === bootedFile);
    const from = fileAsked.length;
    await first.reload();
    const state = await settled(first);
    const by = await answeredBy(first);
    check(by.which === "old" && state.status === "live", `the page is told ${JSON.stringify(state)}; ${by.said}`);
    check((await hostNumber(first)) === appHost, `the page is on another host (${await hostNumber(first)}; it was on ${appHost})`);
    const offers = await realCall(first);
    check(offers.startsWith("ok "), `${OLD_METHOD}(page) of the plugin installed last: ${offers}`);
    await answered(from);
    const wstate = await wallet.evaluate(() => window.plugin.state().status);
    check(wstate === "live", `the wallet's tab, open all along, is told ${wstate}`);
    const fstate = files ? await files.evaluate(() => window.plugin.state().status) : "not opened";
    check(fstate === "live", `the Files tab, open all along, is told ${fstate}`);
    return `${by.said}; ${OLD_METHOD}(page) → ${offers}; the browser's requests for the file at this load: ${asksSince(from).join(" | ") || (firstLoadShown ? "none" : "none shown by this engine")}; the wallet's and the Files tab are live`;
}, { fatal: false });

await finish();
