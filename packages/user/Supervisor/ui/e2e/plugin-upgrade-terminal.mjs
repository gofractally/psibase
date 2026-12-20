// AN APP'S CLIENT PLUGIN IS UPGRADED ON THE NETWORK WHILE A TERMINAL HAS THE APP OPEN (gofractally/psibase#2717),
// walked on a real node: `clpsi` under a pseudo-terminal, signed in, with an app's view in front. The browser's
// walk of the same thing is plugin-upgrade.mjs, beside this file; what both must do is written in
// doc/src/specifications/app-architecture/client-plugins.md ("When an app's client plugin changes on the network").
//
// THE WALK (each step is something a person at the terminal sees, or something the node was asked)
//   1.  The person opens `clpsi`: Home lists their apps. They open Contacts and ask it for something its plugin
//       refuses: the view shows the plugin's own words, AS THE PLUGIN THE CHAIN WAS BOOTED WITH SAYS THEM.
//   1a. They leave to Home and come back: nothing was told of any change, so the plugin's file is not asked for,
//       and the view is as they left it.
//   2.  THE OPERATOR UPGRADES Contacts' client plugin on the chain (`psibase install --reinstall` of a package
//       that differs in that one file) while the view stays in front, and the terminal hears the chain go on past
//       the change: NOTHING on the screen changes, and the file is not asked for.
//   3.  THE DECIDING STEP. The person leaves to Home and comes back: the file is asked for ONCE;
//   3a. that request was CONDITIONAL (the tag of the file that runs, and the block the node told of), and the node
//       answered it with the new file;
//   3b. the bar tells the person that the app was updated and started again, and the view is a new one;
//   3c. asked the same thing, the view shows the words AS THE NEW PLUGIN SAYS THEM.
//   4a. The operator stores the site again with THE SAME PLUGIN FILE (another file of the site differs): coming
//       back asks once, with the new plugin's tag, the node answers "not modified", and nothing is started again.
//   4b. Coming back again asks nothing.
//   4c. The operator stores THE SAME BYTES compressed another way (the node gives them another tag): coming back
//       asks once, the node answers with the same bytes, and nothing is started again.
//   4d. The site changes once more with that file in it: the request carries THE TAG THE LAST ANSWER NAMED, and the
//       node answers "not modified".
//   5.  THE CONNECTION IS DROPPED (the relay below closes the terminal's event socket; nothing of the node's is
//       touched) and comes back: what was told meanwhile is not known, so the next entry asks once.
//   6.  Ctrl-C: the terminal leaves.
//
// WHICH PLUGIN ANSWERS is read off the screen. Contacts' view shows a refusal in its plugin's words: a name no
// account can have is refused, in the plugin the chain is booted with, as "... is not a name an account can
// have." THE NEW VERSION IS A STAND-IN this walk makes: Contacts' own client plugin with those words changed in
// the file's bytes to "... is not a name any account may use." (they are there once; same length, nothing else
// touched), put in a copy of the Contacts package. A real new version is a new build of the plugin; to the
// terminal a new version is a file of other bytes, which this is.
//
// WHAT THE NODE WAS ASKED is counted by A RELAY of this walk's own, and not by anything inside clpsi: the terminal
// is given the node as `-a http://<network>:<port> --proxy unix:<socket>`, clpsi's own way to a node behind a
// local socket, and this process listens on that socket and passes every request on to the node over TLS (the
// run's CA, the name it was asked for, the bytes as they are), writing down the method, the host, the path,
// `If-None-Match`, `Psibase-At-Least-Block`, and the node's status, `ETag` and `Psibase-Block`. The terminal has
// no other way to the node: its address is plain `http://` and the node's port speaks TLS only. The event socket
// goes through the same relay, which is how step 5 drops it. Nothing is added to clpsi for this, and no request
// is changed.
//
// THAT NOTHING WAS STARTED AGAIN (4a, 4c) has three witnesses, and the walk reads all three: the bar says nothing
// of an update; the form the person left open in the view is as they left it (a plugin that is started again
// starts its views again, and a new view has no form open: step 3b); and clpsi's own log ($CLPSI_LOG) has no
// further line "its client plugin changed on the network: it is started again". Only the last is about the
// plugin's instance itself, and it is clpsi's own word.
//
// THE PERSON'S ACCOUNT is made by the operator's command line with a key file (`psibase create -k`), and the
// terminal is signed in with that file (`clpsi key import`, `clpsi login`): the terminal's sign-in through a
// browser listens on plain http on this machine, which a walk here may not use. Every key the person presses in
// the terminal is one the screen offers at that moment (the app's number on Home, the keys of the last line): a
// key that is not offered there fails the step.
//
// THE CHAIN is the keeper's (packages/system/MultiAuth/ui/e2e/chain.mjs: a node started as an operator starts
// one, no test flag), which must be up; this walk asks it for the admin's token and nothing else. EVERYTHING THE
// RUN MAKES is in one folder inside the keeper's, <its run folder>/terminal-upgrade (the relay's socket, the
// terminal's home, the stand-in packages), which this script removes when it ends: passed, failed, stopped by a
// signal or by its time limit (KEEP=1 leaves it). The terminal's broker and vault processes are ended by clpsi's
// own `broker stop` and `vault stop`. clpsi's home, and $HOME, are in that folder: never the person's. THE CHAIN
// IS LEFT with the Contacts package it was booted with (installed again at the end, and at the start where a run
// that was killed left another); the account the run made stays on it.
//
//   CLPSI=<the clpsi under test; its vault.wasm beside it>
//   [IPFS_PSI=<Ipfs.psi>]   installed over the booted one before the walk (the file store that tells everybody of
//                           a changed site: packages/user/Ipfs)
//   [LIMIT_MINUTES=15] [KEEP=1]
//       node plugin-upgrade-terminal.mjs
//
// PLANTED FAULTS: plugin-upgrade-terminal-faults.mjs, beside this file.
import { execFile, execFileSync, spawn } from "node:child_process";
import { createHash } from "node:crypto";
import fs from "node:fs";
import http from "node:http";
import https from "node:https";
import path from "node:path";
import tls from "node:tls";
import { fileURLToPath } from "node:url";
import zlib from "node:zlib";
import { CA, HOST, PORT, ROOT, RUN, cli, handOff, keeper } from "../../../../system/MultiAuth/ui/e2e/chain-lib.mjs";
import { freeName } from "../../../../system/MultiAuth/ui/e2e/free-name.mjs";

const OWN = path.join(RUN, "terminal-upgrade");
const SOCKET = path.join(OWN, "relay.sock");
const HOME = path.join(OWN, "home");
const LOG = path.join(OWN, "clpsi.log");
const APP = "contacts";
const TITLE = "Contacts";
const PLUGIN_PATH = "/client/client-plugin.wasm";
const PLUGIN_IN_PACKAGE = `site/${APP}/client/client-plugin.wasm.br`;
const OLD_WORDS = "is not a name an account can have.";
const NEW_WORDS = "is not a name any account may use.";
/** What the person types for an account: a name no account can have. The plugin refuses it and asks nobody. */
const TYPED = "no!";
const UPDATED = `${APP} was updated on the network: it was started again`;
const STARTED_AGAIN = `${APP}: its client plugin changed on the network: it is started again`;
const COLS = 150, ROWS = 40; // prettier-ignore
const T = 60000;
const PASSPHRASE = "a passphrase of this walk's own";
/** The node, as every clpsi of this walk is given it: the relay's socket, and nothing else. */
const NODE = ["-a", `http://${ROOT}`, "--proxy", `unix:${SOCKET}`];

const here = path.dirname(fileURLToPath(import.meta.url));
const tree = path.resolve(here, "../../../../..");
const PTY = path.join(here, "plugin-upgrade-terminal-pty.py");
const CLPSI = process.env.CLPSI;
if (!CLPSI || !fs.existsSync(CLPSI)) {
    console.error("not started: CLPSI names the clpsi under test (see the top of this file)");
    process.exit(2);
}
let hand;
try {
    hand = handOff();
} catch (e) {
    console.error(`not started: ${e.message}`);
    process.exit(2);
}
if (fs.existsSync(OWN)) {
    console.error(`not started: ${OWN} is there. A walk is running, or one was killed and left it: look, and remove that folder by hand.`);
    process.exit(2);
}
const PSIBASE = hand.tools.psibase;
const PACKAGES = hand.tools.packages;
const BOOTED = path.join(PACKAGES, `${TITLE}.psi`);
const NAME = freeName("tu");
const quoted = (tag) => `"${tag}"`;
const words = (text) => (text ?? "").replace(/\s+/g, " ").trim();
const sha256 = (bytes) => createHash("sha256").update(bytes).digest("hex");

// ------------------------------------------------------------------ what a terminal shows of the bytes written to it
/**
 * Enough of a terminal to read clpsi's screen back (rust/clpsi/tests/pty_test.py `Screen`, in this language):
 * characters go where the cursor is; the cursor is moved (CSI H, A to D, G, d; CR, LF, BS); the screen and lines
 * are cleared (CSI J, K); the alternate screen is noted (CSI ? h / l). Colours, styles and everything else are
 * read and ignored.
 */
const WIDE = /[ᄀ-ᅟ⺀-〾ぁ-㏿㐀-䶿一-鿿ꀀ-꓏가-힣豈-﫿︰-﹏＀-｠￠-￦]|[\u{1f300}-\u{1f64f}\u{1f900}-\u{1f9ff}\u{20000}-\u{3fffd}]/u;
const COMBINING = /\p{Mn}|\p{Me}/u;
class Screen {
    constructor(cols, rows) {
        this.decoder = new TextDecoder("utf-8");
        this.pending = "";
        this.transcript = "";
        this.alternate = false;
        this.cols = cols;
        this.rows = rows;
        this.clear();
        this.x = this.y = 0;
    }
    clear() {
        this.cells = Array.from({ length: this.rows }, () => new Array(this.cols).fill(" "));
    }
    feed(data) {
        const text = this.pending + this.decoder.decode(data, { stream: true });
        this.pending = "";
        const chars = Array.from(text);
        let i = 0;
        const rest = () => chars.slice(i).join("");
        while (i < chars.length) {
            const ch = chars[i];
            if (ch === "\x1b") {
                if (i + 1 >= chars.length) {
                    this.pending = rest();
                    break;
                }
                if (chars[i + 1] === "[") {
                    const tail = rest();
                    const m = /^\x1b\[([?<>=]?)([0-9;:]*)([ -/]*)([@-~])/.exec(tail);
                    if (!m) {
                        if (/^\x1b\[[?<>=]?[0-9;:]*[ -/]*$/.test(tail)) {
                            this.pending = tail;
                            break;
                        }
                        i += 2;
                        continue;
                    }
                    this.csi(m[1], m[2], m[4]);
                    i += Array.from(m[0]).length;
                    continue;
                }
                if (chars[i + 1] === "]") {
                    const tail = rest();
                    const ends = [tail.indexOf("\x07"), tail.indexOf("\x1b\\")].filter((e) => e >= 0);
                    if (!ends.length) {
                        this.pending = tail;
                        break;
                    }
                    i += Array.from(tail.slice(0, Math.min(...ends) + 1)).length;
                    continue;
                }
                i += 2;
                continue;
            }
            if (ch === "\r") this.x = 0;
            else if (ch === "\n") this.y = Math.min(this.y + 1, this.rows - 1);
            else if (ch === "\b") this.x = Math.max(0, this.x - 1);
            else if (ch >= " " && ch !== "\x7f") this.put(ch);
            i += 1;
        }
        this.transcript += this.pending ? text.slice(0, text.length - this.pending.length) : text;
    }
    put(ch) {
        if (COMBINING.test(ch)) return;
        const width = WIDE.test(ch) ? 2 : 1;
        const x = Math.min(this.x, this.cols - 1);
        this.cells[this.y][x] = ch;
        if (width === 2 && x + 1 < this.cols) this.cells[this.y][x + 1] = "";
        this.x = x + width;
    }
    csi(priv, params, final) {
        const numbers = params ? params.split(/[;:]/).map((p) => (/^\d+$/.test(p) ? Number(p) : 0)) : [];
        const first = numbers[0] ?? 0;
        if (priv === "?" && (final === "h" || final === "l")) {
            for (const mode of numbers) {
                if (![47, 1047, 1049].includes(mode)) continue;
                this.alternate = final === "h";
                this.clear();
                this.x = this.y = 0;
            }
            return;
        }
        if (priv) return;
        if (final === "H" || final === "f") {
            this.y = Math.min(numbers[0] || 1, this.rows) - 1;
            this.x = Math.min(numbers[1] || 1, this.cols) - 1;
        } else if (final === "A") this.y = Math.max(0, this.y - (first || 1));
        else if (final === "B") this.y = Math.min(this.rows - 1, this.y + (first || 1));
        else if (final === "C") this.x = Math.min(this.cols - 1, this.x + (first || 1));
        else if (final === "D") this.x = Math.max(0, this.x - (first || 1));
        else if (final === "G") this.x = Math.min(this.cols, first || 1) - 1;
        else if (final === "d") this.y = Math.min(this.rows, first || 1) - 1;
        else if (final === "J") {
            if (first === 2 || first === 3) this.clear();
            else if (first === 0) {
                this.erase(this.y, this.x, this.cols);
                for (let y = this.y + 1; y < this.rows; y += 1) this.erase(y, 0, this.cols);
            } else if (first === 1) {
                for (let y = 0; y < this.y; y += 1) this.erase(y, 0, this.cols);
                this.erase(this.y, 0, this.x + 1);
            }
        } else if (final === "K") {
            const [start, end] = { 0: [this.x, this.cols], 1: [0, this.x + 1], 2: [0, this.cols] }[first] ?? [0, 0];
            this.erase(this.y, start, end);
        }
    }
    erase(y, start, end) {
        for (let x = Math.max(0, start); x < Math.min(this.cols, end); x += 1) this.cells[y][x] = " ";
    }
    row(y) {
        return this.cells[y].join("").trimEnd();
    }
}

// ------------------------------------------------------------------ the end: what this process started, the folder by its constant
/** What clpsi is run with: a home, and a $HOME, of this run's own; nothing of the environment this script was started in but PATH. */
const personEnv = (more = {}) => ({ PATH: process.env.PATH ?? "/usr/bin:/bin", HOME: path.join(OWN, "person"), TERM: "xterm-256color", LANG: "en_US.UTF-8", CLPSI_HOME: HOME, CLPSI_PASSPHRASE_STORE: "file", CLPSI_NO_BROWSER: "1", CLPSI_LOG: LOG, ...more });
let term, relay, ending = false; // prettier-ignore
const removeOwn = () => {
    // (The one folder this script made, by the constant it was made by.)
    if (process.env.KEEP === "1") console.log(`${OWN} is left (KEEP=1); the terminal, its broker and its vault are stopped`);
    else if (OWN === "/tmp/create-accounts-walk/terminal-upgrade" && path.resolve(OWN) === OWN) fs.rmSync(OWN, { recursive: true, force: true });
};
/** The terminal's window is closed (a hang-up): clpsi ends by itself, or the helper this process started is ended by its pid. */
const closeTerminal = async () => {
    if (!term || term.ended) return;
    term.leaving = true;
    term.child.stdin.end();
    for (const stop = Date.now() + 10000; !term.ended && Date.now() < stop; ) await new Promise((next) => setTimeout(next, 50));
    if (!term.ended) term.child.kill("SIGKILL");
};
/** The processes clpsi started for this run's home (its broker, its vault) are ended by clpsi's own commands: what it says of each after. */
let stopped;
const stopDaemons = () => {
    if (stopped !== undefined || !fs.existsSync(HOME)) return stopped ?? "";
    const said = [];
    for (const which of ["broker", "vault"]) {
        try {
            execFileSync(CLPSI, [...NODE, which, "stop"], { env: personEnv(), timeout: 20000, stdio: "ignore" });
        } catch {
            /* none runs */
        }
        try {
            said.push(words(execFileSync(CLPSI, [...NODE, which, "status"], { env: personEnv(), timeout: 20000, encoding: "utf8", stdio: ["ignore", "pipe", "pipe"] })).slice(0, 70));
        } catch (e) {
            said.push(`${which} status: ${words(String(e?.message ?? e)).slice(0, 80)}`);
        }
    }
    return (stopped = said.join("; "));
};
const end = async (status, why) => {
    if (ending) return;
    ending = true;
    if (why) console.log(`the walk ends: ${why}`);
    await closeTerminal();
    const before = stopped;
    const left = stopDaemons();
    if (before === undefined && left) console.log(`the terminal's processes after clpsi's own stop: ${left}`);
    relay?.close();
    removeOwn();
    process.exit(status);
};
for (const signal of ["SIGINT", "SIGTERM", "SIGHUP"]) process.on(signal, () => void end(1, signal));
// (A process that is ended some other way, a fault nothing caught among them: the same, at its exit.)
process.on("exit", () => {
    if (ending) return;
    if (term && !term.ended) term.child.kill("SIGKILL");
    stopDaemons();
    removeOwn();
});
const MINUTES = Number(process.env.LIMIT_MINUTES ?? 15);
setTimeout(() => {
    console.log(`FAIL the walk did not end in ${MINUTES} minutes: it is stopped`);
    void end(1, "its time limit");
}, MINUTES * 60000).unref();

// ------------------------------------------------------------------ the count
let passed = 0, failed = 0, keys = 0, sources = 0; // prettier-ignore
/** Every request the terminal made of the node, as the relay saw it: { n, method, name, path, inm, atLeast, status, etag, block, module }. */
const requests = [];
/** Every socket the terminal opened through the relay: { n, name, path, open, drop }. */
const sockets = [];
const check = (ok, what) => {
    if (!ok) throw new Error(what);
};
const until = async (what, fn, ms = T) => {
    const stop = Date.now() + ms;
    for (;;) {
        const got = fn();
        if (got) return got;
        check(!term?.ended || term.leaving, `${what}: the terminal ended (${JSON.stringify(term?.ended)}) ${words(term?.errors).slice(0, 300)}`);
        check(Date.now() < stop, `${what}: not in ${ms / 1000} s`);
        await new Promise((next) => setTimeout(next, 50));
    }
};
const isPluginFile = (r) => r.method === "GET" && r.name === `${APP}.${HOST}` && r.path === PLUGIN_PATH;
/** The terminal's requests for the app's plugin file since `from` (a place in `requests`). */
const fileAsks = (from) => requests.slice(from).filter(isPluginFile);
const asAsked = (r) => `GET ${r.inm ? `If-None-Match ${r.inm}` : "(unconditional)"}${r.atLeast ? `, Psibase-At-Least-Block ${r.atLeast}` : ""} → ${r.status ?? "no answer yet"}${r.etag ? ` ${r.etag}` : ""}${r.block ? ` of block ${r.block}` : ""}`;
const asksSaid = (asks) => (asks.length ? asks.map(asAsked).join("; ") : "none");
const screenText = () => (term ? Array.from({ length: ROWS }, (_, y) => term.screen.row(y)).filter((row) => row.trim()) : []);
const finish = async () => {
    // (Before the run folder, which holds the log, is removed.)
    if (failed) {
        console.log("the screen at the end:");
        for (const row of screenText()) console.log(`     | ${row}`);
        const log = fs.existsSync(LOG) ? fs.readFileSync(LOG, "utf8").split("\n").filter(Boolean).slice(-25) : [];
        console.log(`clpsi's own log, its last ${log.length} lines:`);
        for (const line of log) console.log(`     ${line}`);
    }
    await closeTerminal();
    console.log(`the terminal's processes after clpsi's own stop: ${stopDaemons() || "none was started"}`);
    // The chain is left with the package it was booted with, for whoever walks on it next.
    const back = await install(BOOTED).then(() => fileNow()).then((now) => now.etag).catch((e) => `NOT DONE: ${words(e.message).slice(0, 200)}`);
    console.log(`the operator installs the booted ${TITLE} again: the node serves ${back}`);
    const pushes = requests.filter((r) => r.method === "POST" && r.path.startsWith("/push_transaction")).length;
    const logins = requests.filter((r) => r.method === "POST" && r.path === "/login").length;
    console.log(`${passed} ok, ${failed} FAIL; the person: ${keys} keys pressed in the terminal, the passphrase given 3 times before it (vault unlock, key import, login); the terminal made ${requests.length} requests and opened ${sockets.length} sockets through the relay, pushed ${pushes} transactions, signed in ${logins} times`);
    await end(failed ? 1 : 0);
};
/** A step. The walk cannot go on without it: one that fails ends the walk. */
const step = async (label, fn) => {
    const from = { keys, requests: requests.length, at: Date.now() };
    const took = () => `${keys - from.keys} keys, ${requests.length - from.requests} requests, ${((Date.now() - from.at) / 1000).toFixed(1)} s`;
    try {
        const out = await fn();
        passed += 1;
        console.log(`ok   ${label}${out ? ` — ${out}` : ""} (${took()})`);
    } catch (e) {
        failed += 1;
        console.log(`FAIL ${label} — ${String(e?.message ?? e).slice(0, 3000)} (${took()})`);
        console.log(`     the terminal's requests for ${APP}'s ${PLUGIN_PATH} in this step: ${asksSaid(fileAsks(from.requests))}`);
        await finish();
    }
};

// ------------------------------------------------------------------ the relay: the terminal's one way to the node
fs.mkdirSync(path.join(OWN, "person"), { recursive: true });
const caPem = fs.readFileSync(path.join(CA, "ca.pem"));
const pairs = (raw) => {
    const out = {};
    for (let i = 0; i < raw.length; i += 2) out[raw[i]] = out[raw[i]] === undefined ? raw[i + 1] : [].concat(out[raw[i]], raw[i + 1]);
    return out;
};
const nameOf = (req) => String(req.headers.host ?? "").replace(/:\d+$/, "");
relay = http.createServer((req, res) => {
    const name = nameOf(req);
    const record = { n: requests.length + 1, method: req.method, name, path: req.url, inm: req.headers["if-none-match"], atLeast: Number(req.headers["psibase-at-least-block"] ?? 0), status: null, etag: "", block: 0, module: "" };
    requests.push(record);
    const up = https.request({ host: "127.0.0.1", port: PORT, servername: name, ca: caPem, method: req.method, path: req.url, headers: pairs(req.rawHeaders), agent: false }, (reply) => {
        res.writeHead(reply.statusCode, reply.statusMessage, reply.rawHeaders);
        // (A plugin file that came whole: what module it is, as clpsi says it, by the SHA-256 of its bytes.)
        const kept = req.url === PLUGIN_PATH && reply.statusCode === 200 ? [] : undefined;
        reply.on("data", (chunk) => kept?.push(chunk));
        reply.on("end", () => {
            if (kept) {
                const body = Buffer.concat(kept);
                record.module = sha256(reply.headers["content-encoding"] === "br" ? zlib.brotliDecompressSync(body) : body);
            }
            record.etag = String(reply.headers.etag ?? "");
            record.block = Number(reply.headers["psibase-block"] ?? 0);
            record.status = reply.statusCode;
        });
        reply.pipe(res);
    });
    up.on("error", (e) => {
        record.status = `no answer (${e.message})`;
        res.destroy();
    });
    req.pipe(up);
});
relay.on("upgrade", (req, client, head) => {
    const name = nameOf(req);
    const entry = { n: sockets.length + 1, name, path: req.url, open: true };
    sockets.push(entry);
    const node = tls.connect({ host: "127.0.0.1", port: PORT, servername: name, ca: caPem }, () => {
        let text = `${req.method} ${req.url} HTTP/${req.httpVersion}\r\n`;
        for (let i = 0; i < req.rawHeaders.length; i += 2) text += `${req.rawHeaders[i]}: ${req.rawHeaders[i + 1]}\r\n`;
        node.write(`${text}\r\n`);
        if (head.length) node.write(head);
        client.pipe(node);
        node.pipe(client);
    });
    const over = () => {
        entry.open = false;
        client.destroy();
        node.destroy();
    };
    for (const side of [node, client]) side.on("close", over).on("error", over);
    entry.drop = over;
});
await new Promise((up, fail) => relay.once("error", fail).listen(SOCKET, up));

// ------------------------------------------------------------------ the operator: the command line, and the node asked as the admin
/** `psibase install --reinstall` of one package file, signed with the key the producer's account was handed over to. */
const install = async (file) => {
    // A package source of this one file: the file, and an index that names it (its meta.json, its SHA-256, and its
    // handle in Files, which is what names the file to the chain). What it depends on: the packages the node was booted from.
    const source = path.join(OWN, "source", String((sources += 1)));
    fs.mkdirSync(source, { recursive: true });
    const meta = JSON.parse(execFileSync("unzip", ["-p", file, "meta.json"], { encoding: "utf8" }));
    const name = `${meta.name}.psi`;
    fs.copyFileSync(file, path.join(source, name));
    const ipfs = execFileSync(PSIBASE, ["files", "id", path.join(source, name)], { encoding: "utf8" }).split(/\s/)[0];
    fs.writeFileSync(path.join(source, "index.json"), JSON.stringify([{ ...meta, file: name, sha256: sha256(fs.readFileSync(file)).toUpperCase(), ipfs }]));
    const r = await cli(["install", "--package-source", source, "--package-source", PACKAGES, "-y", "--sign", hand.keys.active, "--reinstall", meta.name]);
    check(r.code === 0, `psibase install --reinstall ${meta.name} was refused: ${words(r.said).slice(-600)}`);
    return meta.name;
};
/** The app's plugin file as the node gives it now, asked by this program as the admin, and not through the relay: `{ etag, block }`. */
const fileNow = async () => {
    const { token } = await keeper({ cmd: "token" });
    const reply = await new Promise((resolve, reject) => {
        // (As a client asks for it: the file is kept compressed.)
        const ask = https.request({ host: "127.0.0.1", port: PORT, servername: `${APP}.${HOST}`, ca: caPem, method: "GET", path: PLUGIN_PATH, headers: { Host: `${APP}.${ROOT}`, Authorization: `Bearer ${token}`, "Accept-Encoding": "br" }, agent: false }, (answer) => {
            answer.resume();
            answer.on("end", () => resolve(answer));
        });
        ask.on("error", reject);
        ask.end();
    });
    check(reply.statusCode === 200, `the node answers ${reply.statusCode} for ${APP}'s ${PLUGIN_PATH}`);
    return { etag: String(reply.headers.etag ?? ""), block: Number(reply.headers["psibase-block"] ?? 0) };
};
/**
 * A Contacts package made from the one the chain was booted with. `said`: the plugin's words are the new ones;
 * `quality`: how its file is compressed (the same bytes compressed another way are another file to the node);
 * `note`: a file beside it in the site (a site that differs in nothing is not stored again, and nobody is told).
 * `{ file, tag, module }`: the package, the tag the node gives the plugin's file (its content id, worked out here
 * by the tree's own tool), and the SHA-256 of the module.
 */
const make = (name, { said, quality, note }) => {
    const stage = path.join(OWN, "packages", name, "stage");
    fs.mkdirSync(stage, { recursive: true });
    execFileSync("unzip", ["-q", BOOTED, "-d", stage]);
    const compressed = path.join(stage, PLUGIN_IN_PACKAGE);
    const plain = compressed.replace(/\.br$/, "");
    const module = execFileSync("brotli", ["-d", "-c", compressed], { maxBuffer: 64 << 20 });
    const places = [];
    for (let at = module.indexOf(OLD_WORDS); at !== -1; at = module.indexOf(OLD_WORDS, at + 1)) places.push(at);
    check(places.length === 1 && !module.includes(NEW_WORDS), `the stand-in for a new version cannot be made: "${OLD_WORDS}" is in ${APP}'s client plugin ${places.length} times (once is expected)`);
    if (said === NEW_WORDS) Buffer.from(NEW_WORDS).copy(module, places[0]);
    if (quality !== undefined) {
        fs.writeFileSync(plain, module);
        fs.rmSync(compressed);
        execFileSync("brotli", ["-q", String(quality), "-o", compressed, plain]);
        fs.rmSync(plain);
    }
    if (note) fs.writeFileSync(path.join(stage, "site", APP, "walk-note.txt"), note);
    const tag = execFileSync(PSIBASE, ["files", "id", compressed], { encoding: "utf8" }).split(/\s/)[0];
    const file = path.join(OWN, "packages", name, `${TITLE}.psi`);
    execFileSync("python3", ["-I", path.join(tree, "libraries/psibase/sdk/pack_psi.py"), file, stage, "meta.json", "service", "site", "script"], { stdio: "ignore" });
    return { file, tag, module: sha256(module) };
};

// ------------------------------------------------------------------ the person: clpsi, and its screen
/** clpsi, one command, as the person: `{ code, said }`. */
const clpsi = (args, { input = "", env } = {}) =>
    new Promise((resolve) => {
        const child = execFile(CLPSI, [...NODE, ...args], { env: personEnv(env), encoding: "utf8", timeout: 120000 }, (error, out, err) => resolve({ code: error ? (error.code ?? 1) : 0, said: words(`${out}${err}`) }));
        child.stdin.end(input);
    });
const row = (y) => term.screen.row(y);
const shows = (text) => screenText().some((line) => line.includes(text));
/** The bar: which app is in front, and the block the terminal last heard of (none while it is not live). */
const front = () => /^ clpsi {2}(\S+) │/.exec(row(0))?.[1];
const live = () => {
    const m = /● live #(\d+)$/.exec(row(0));
    return m ? Number(m[1]) : null;
};
/** The last line: the keys the screen offers. */
const offers = (text) => row(ROWS - 1).includes(text);
/** Everything under the bar (the bar counts blocks). */
const body = () => Array.from({ length: ROWS - 1 }, (_, y) => row(y + 1)).join("\n");
/** The number Home shows beside the app. */
const numberAtHome = () => screenText().map((line) => new RegExp(`^\\s*(?:▸\\s*)?(\\d+)\\s+${TITLE}(?:\\s|$)`).exec(line)?.[1]).find(Boolean);
/** What the view shows after the name that was typed, in the plugin's words. */
const saidOf = (typed) => screenText().map((line) => line.split(`“${typed}” `)[1]).find(Boolean);
/** A key the screen offers at this moment (`offered`), pressed. One that is not offered fails the step. */
const press = (bytes, named, offered) => {
    check(offered, `${named} is not offered on the screen: nothing a person sees there says to press it`);
    term.child.stdin.write(bytes);
    keys += Array.from(bytes.startsWith("\x1b") ? "1" : bytes).length;
};
const answered = () => until("the node's answers to the terminal are read", () => requests.filter(isPluginFile).every((r) => r.status !== null), 15000);
/** The terminal hears `blocks` more blocks, and every answer is in: what it was going to ask because of what happened before, it has asked. */
const quiet = async (blocks = 3) => {
    await answered();
    const from = await until("the bar is live", () => live());
    await until(`the terminal hears ${blocks} more blocks`, () => (live() ?? 0) >= from + blocks);
    await answered();
};
const atHome = () => front() === "www" && numberAtHome();
const inApp = () => front() === APP && shows("Your contacts");
/** Home, by the key the app's last line names. */
const leave = async () => {
    press("\x1bOP", "F1", offers("F1 or ^G home"));
    await until("Home is in front", atHome);
};
/** The app, by the number Home shows beside it. */
const comeBack = async () => {
    const number = numberAtHome();
    press(String(number), `the number beside ${TITLE}`, Boolean(number));
    await until(`${TITLE} is in front`, inApp);
};
/** The person asks for a contact of a name no account can have: what the view answers, in the plugin's words. */
const ask = async () => {
    press("a", "a", offers("a add"));
    await until("the form to add a contact", () => shows("Add a contact") && offers("Enter save"));
    press(TYPED, `"${TYPED}"`, shows("Account"));
    await until("what was typed is in the form", () => screenText().some((line) => /^\s*Account\s/.test(line) && line.trimEnd().endsWith(TYPED)));
    press("\r", "Enter", offers("Enter save"));
    return until("the view shows what the plugin answered", () => saidOf(TYPED));
};
/** The screen under the bar when it has been the same over two blocks: what it is compared with later was at rest. */
const atRest = async () => {
    for (let i = 0; i < 10; i += 1) {
        const was = body();
        const from = await until("the bar is live", () => live());
        await until("the terminal hears two more blocks", () => (live() ?? 0) >= from + 2);
        if (body() === was) return was;
    }
    throw new Error("the screen under the bar does not come to rest");
};
const startedAgain = () => (fs.existsSync(LOG) ? fs.readFileSync(LOG, "utf8").split("\n").filter((line) => line === STARTED_AGAIN).length : 0);
/** Why the plugin was started again since the screen was `was` and the log had `starts` such lines; nothing: it was not. */
const startedSince = (was, starts) => {
    if (row(0).includes(UPDATED)) return `the bar says "${UPDATED}"`;
    if (body() !== was) return `the view is not as the person left it: ${words(screenText().slice(1, -1).join(" / ")).slice(0, 400)}`;
    if (startedAgain() !== starts) return `clpsi's log has ${startedAgain()} lines "${STARTED_AGAIN}", ${starts} before`;
    return "";
};
/** What the operator did to the site: the node asked before and after, around the install. */
const change = async (made, expected) => {
    const before = await fileNow();
    await install(made.file);
    const after = await fileNow();
    check(after.etag === quoted(expected), `after the install the node gives ${APP}'s plugin file as ${after.etag}; ${quoted(expected)} is the file of the package that was installed`);
    // The terminal has heard the chain past the block the node answered of: what the node tells of the change, it has told.
    await until(`the terminal hears block ${after.block + 2}`, () => (live() ?? 0) >= after.block + 2);
    return { before, after };
};

// ------------------------------------------------------------------ the walk
let v1, v2, v2note, v2again, v2againNote;
await step("0. the operator: the packages under test are installed, the stand-ins are made, and the node serves Contacts' plugin as the package the chain was booted with has it", async () => {
    const done = process.env.IPFS_PSI ? `installed again: ${await install(process.env.IPFS_PSI)}; ` : "";
    v1 = make("booted", {});
    v2 = make("upgrade", { said: NEW_WORDS, quality: 11 });
    v2note = make("upgrade-note", { said: NEW_WORDS, quality: 11, note: "a note beside the plugin\n" });
    v2again = make("upgrade-again", { said: NEW_WORDS, quality: 5, note: "a note beside the plugin\n" });
    v2againNote = make("upgrade-again-note", { said: NEW_WORDS, quality: 5, note: "another note beside the plugin\n" });
    check(v2.tag !== v1.tag && v2.module !== v1.module, "the stand-in is the booted file");
    check(v2note.tag === v2.tag, "the package with a note beside the plugin has another plugin file");
    check(v2again.tag !== v2.tag && v2again.module === v2.module, `the same bytes compressed another way are not another file to the node (${v2again.tag}): step 4c cannot be walked`);
    check(v2againNote.tag === v2again.tag, "the second package of the bytes compressed another way has another plugin file");
    let now = await fileNow();
    let put = "";
    if (now.etag !== quoted(v1.tag)) {
        put = ` (a run before left ${now.etag}: the booted package was installed again)`;
        await install(BOOTED);
        now = await fileNow();
    }
    check(now.etag === quoted(v1.tag), `the node gives ${APP}'s plugin file as ${now.etag}; the booted package's is ${quoted(v1.tag)}`);
    return `${done}the node's file: ${now.etag}${put}; the new version's: "${v2.tag}"; the same bytes compressed another way: "${v2again.tag}"`;
});

await step(`0a. ${NAME} has an account (the operator's command line, with a key file) and a terminal signed in to it through the relay`, async () => {
    const key = path.join(OWN, "person.wif");
    execFileSync(PSIBASE, ["key", "generate", "-o", key], { stdio: "ignore" });
    const made = await cli(["create", "-k", key, "-S", hand.chain.producer, "--sign", hand.keys.active, NAME]);
    check(made.code === 0, `psibase create ${NAME} was refused: ${made.said.slice(-400)}`);
    const unlocked = await clpsi(["vault", "unlock", "--password-stdin"], { input: `${PASSPHRASE}\n` });
    check(unlocked.code === 0, `clpsi vault unlock: ${unlocked.said.slice(-300)}`);
    const imported = await clpsi(["key", "import", key, "--name", NAME], { env: { CLPSI_PASSPHRASE: PASSPHRASE } });
    check(imported.code === 0, `clpsi key import: ${imported.said.slice(-300)}`);
    const signedIn = await clpsi(["login", NAME], { env: { CLPSI_PASSPHRASE: PASSPHRASE } });
    check(signedIn.code === 0 && signedIn.said.includes(`signed in as ${NAME}`), `clpsi login: ${signedIn.said.slice(-300)}`);
    const who = await clpsi(["whoami"]);
    check(who.said.startsWith(`${NAME} on http://${ROOT}`), `clpsi whoami: ${who.said.slice(0, 200)}`);
    const login = requests.find((r) => r.method === "POST" && r.path === "/login");
    check(login?.status === 200, `the relay saw no sign-in answered 200 (${requests.map((r) => `${r.method} ${r.path} → ${r.status}`).join(", ")})`);
    return `${signedIn.said.slice(0, 120)}; clpsi whoami: "${who.said.slice(0, 80)}"; the relay passed on ${requests.length} requests, the sign-in among them (POST ${login.name}${login.path} → 200)`;
});

await step(`1. ${NAME} opens clpsi: Home lists their apps; they open ${TITLE} and ask for a contact of a name no account can have: the view shows what the plugin the chain was booted with says`, async () => {
    const screen = new Screen(COLS, ROWS);
    const child = spawn("python3", ["-I", PTY, String(COLS), String(ROWS), CLPSI, ...NODE], { env: personEnv(), stdio: ["pipe", "pipe", "pipe"] });
    term = { screen, child, ended: null, leaving: false, errors: "" };
    child.stdout.on("data", (data) => screen.feed(data));
    child.stderr.on("data", (data) => (term.errors += data));
    child.stdin.on("error", () => undefined);
    // (When its output is read to the end: what it drew last is on the screen this walk reads.)
    child.on("close", (code, signal) => (term.ended = { code, signal }));
    await until(`Home, as ${NAME}, with ${TITLE} among the apps`, () => atHome() && row(0).includes(`${NAME} @ ${HOST}`) && shows("Your apps"));
    await until("Home is live", () => live());
    await comeBack();
    const said = await ask();
    check(said === OLD_WORDS, `the view shows “${TYPED}” ${said}; the plugin the chain was booted with says: ${OLD_WORDS}`);
    await answered();
    const asks = fileAsks(0);
    check(asks.length >= 1 && !asks[0].inm && asks[0].status === 200 && asks[0].etag === quoted(v1.tag) && asks[0].module === v1.module, `the terminal's first request for the file was not answered with the booted file ${quoted(v1.tag)}: ${asksSaid(asks)}`);
    await atRest();
    return `the view: “${TYPED}” ${said}; the terminal's requests for the file so far: ${asksSaid(asks)}`;
});

await step(`1a. ${NAME} leaves to Home and comes back: nothing was told of a change, the file is not asked for, and the view is as they left it`, async () => {
    // (A terminal that fetched a file before its event connection said from which block it hears asks for it once,
    // conditionally, the first time a view is entered: what it could not hear it does not assume. So the rounds.)
    const rounds = [];
    for (let round = 1; round <= 3; round += 1) {
        const was = body();
        const from = requests.length;
        await leave();
        await comeBack();
        await quiet();
        const asks = fileAsks(from);
        rounds.push(asksSaid(asks));
        check(body() === was, `the view is not as ${NAME} left it: ${words(screenText().slice(1).join(" / ")).slice(0, 500)}`);
        if (asks.length === 0) return `${round === 1 ? "at once" : `at the ${round}. visit`}: ${rounds.map((r, i) => `visit ${i + 1}: ${r}`).join("; ")}; the form is as it was left`;
    }
    throw new Error(`the file is asked for at every entry, though the node told of no change: ${rounds.map((r, i) => `visit ${i + 1}: ${r}`).join("; ")}`);
});

let upgrade, mark;
await step(`2. THE OPERATOR UPGRADES ${TITLE}' client plugin on the chain while its view is in front, and the terminal hears the chain go on past the change: nothing on the screen changes, and the file is not asked for`, async () => {
    const was = body();
    const heard = live();
    mark = requests.length;
    upgrade = await change(v2, v2.tag);
    await quiet(2);
    const asks = fileAsks(mark);
    check(asks.length === 0, `the terminal asked for the file with the view in front: ${asksSaid(asks)}`);
    check(front() === APP && body() === was && !row(0).includes(UPDATED), `the screen changed under ${NAME}: ${words(screenText().join(" / ")).slice(0, 600)}`);
    return `the node's file: ${upgrade.before.etag} (block ${upgrade.before.block}) → ${upgrade.after.etag} (block ${upgrade.after.block}); the bar went from #${heard} to #${live()}; the view still shows “${TYPED}” ${saidOf(TYPED)}; requests for the file: none`;
});

let deciding;
await step(`3. THE DECIDING STEP: ${NAME} leaves to Home and comes back: the file is asked for ONCE`, async () => {
    await leave();
    await quiet(2);
    const atHomeAsks = fileAsks(mark).length;
    await comeBack();
    await quiet();
    const asks = fileAsks(mark);
    check(asks.length === 1, `${asks.length} requests for the file since the upgrade (${atHomeAsks} of them on the way to Home), one is expected: ${asksSaid(asks)}`);
    [deciding] = asks;
    return `${asAsked(deciding)}; it was made when ${TITLE} was entered again (on the way to Home: ${atHomeAsks})`;
});

await step("3a. that request was conditional (the tag of the file that runs, and a block the node told of), and the node answered it with the new file", async () => {
    check(deciding.inm === quoted(v1.tag), `If-None-Match was ${deciding.inm ?? "not sent"}; the file that runs is ${quoted(v1.tag)}`);
    check(deciding.atLeast > upgrade.before.block && deciding.atLeast <= upgrade.after.block, `Psibase-At-Least-Block was ${deciding.atLeast || "not sent"}; the change is of a block after ${upgrade.before.block} and no later than ${upgrade.after.block}`);
    check(deciding.status === 200 && deciding.etag === quoted(v2.tag) && deciding.module === v2.module, `the node's answer was ${deciding.status} ${deciding.etag}; the new file is ${quoted(v2.tag)}`);
    return `If-None-Match ${deciding.inm}, Psibase-At-Least-Block ${deciding.atLeast} (the node's file changed after block ${upgrade.before.block}, by block ${upgrade.after.block}) → 200 ${deciding.etag} of block ${deciding.block}, the stand-in's bytes`;
});

await step(`3b. the bar tells ${NAME} that ${TITLE} was updated and started again, and the view is a new one`, async () => {
    await until(`the bar says "${UPDATED}"`, () => row(0).includes(UPDATED), 30000);
    await until("the new view is drawn, with no form open", () => inApp() && offers("a add") && !shows("Add a contact"), 30000);
    return `the bar: "${words(row(0))}"; clpsi's log has ${startedAgain()} line "${STARTED_AGAIN}"`;
});

await step(`3c. asked the same thing, the view shows what THE NEW PLUGIN says`, async () => {
    const said = await ask();
    check(said === NEW_WORDS, `the view shows “${TYPED}” ${said}; the new plugin says: ${NEW_WORDS}`);
    await atRest();
    return `the view: “${TYPED}” ${said}`;
});

await step(`4a. the operator stores ${TITLE}' site again with THE SAME PLUGIN FILE (a note beside it): coming back asks once, with the new plugin's tag; the node answers "not modified", and nothing is started again`, async () => {
    const was = body();
    const starts = startedAgain();
    const from = requests.length;
    const changed = await change(v2note, v2.tag);
    await leave();
    await comeBack();
    await quiet();
    const asks = fileAsks(from);
    check(asks.length === 1 && asks[0].inm === quoted(v2.tag) && asks[0].status === 304, `one request with If-None-Match ${quoted(v2.tag)}, answered 304, is expected: ${asksSaid(asks)}`);
    const why = startedSince(was, starts);
    check(!why, `the plugin was started again: ${why}`);
    return `${asAsked(asks[0])} (the site changed after block ${changed.before.block}); the bar says nothing of an update, the form is as it was left, clpsi's log has no new line`;
});

await step("4b. coming back again asks nothing", async () => {
    const from = requests.length;
    await leave();
    await comeBack();
    await quiet();
    const asks = fileAsks(from);
    check(asks.length === 0, `the file is asked for again, though nothing was told since the last answer: ${asksSaid(asks)}`);
    return "requests for the file: none";
});

await step("4c. the operator stores THE SAME BYTES compressed another way (another tag): coming back asks once, the node answers with the same bytes, and nothing is started again", async () => {
    const was = body();
    const starts = startedAgain();
    const from = requests.length;
    await change(v2again, v2again.tag);
    await leave();
    await comeBack();
    await quiet();
    const asks = fileAsks(from);
    check(asks.length === 1 && asks[0].inm === quoted(v2.tag) && asks[0].status === 200 && asks[0].etag === quoted(v2again.tag) && asks[0].module === v2.module, `one request with If-None-Match ${quoted(v2.tag)}, answered 200 ${quoted(v2again.tag)} with the bytes that run, is expected: ${asksSaid(asks)}`);
    const why = startedSince(was, starts);
    check(!why, `the plugin was started again for the bytes that ran already: ${why}`);
    return `${asAsked(asks[0])}, the module's SHA-256 is the running one's; the bar says nothing of an update, the form is as it was left, clpsi's log has no new line`;
});

await step('4d. the site changes once more with that file in it: the request carries THE TAG THE LAST ANSWER NAMED, and the node answers "not modified"', async () => {
    const from = requests.length;
    await change(v2againNote, v2again.tag);
    await leave();
    await comeBack();
    await quiet();
    const asks = fileAsks(from);
    check(asks.length === 1 && asks[0].inm === quoted(v2again.tag) && asks[0].status === 304, `one request with If-None-Match ${quoted(v2again.tag)}, answered 304, is expected: ${asksSaid(asks)}`);
    return asAsked(asks[0]);
});

await step("5. THE CONNECTION IS DROPPED and comes back: what the node told meanwhile is not known, so the next entry asks once, conditionally", async () => {
    const open = sockets.filter((s) => s.open);
    check(open.length === 1, `${open.length} sockets of the terminal are open through the relay; its one event socket is expected`);
    const had = sockets.length;
    const drawn = term.screen.transcript.length;
    const from = requests.length;
    open[0].drop();
    await until('the bar says "reconnecting"', () => term.screen.transcript.slice(drawn).includes("reconnecting"));
    await until("the terminal has a new event socket, and the bar is live", () => sockets.length > had && sockets.at(-1).open && live());
    await quiet(2);
    const inFront = fileAsks(from).length;
    await leave();
    await comeBack();
    await quiet();
    const asks = fileAsks(from);
    const others = requests.slice(from).filter((r) => r.method === "GET" && r.path === PLUGIN_PATH && !isPluginFile(r));
    check(asks.length === 1 && asks[0].inm === quoted(v2again.tag) && asks[0].status === 304, `one request with If-None-Match ${quoted(v2again.tag)}, answered 304, is expected (with the view in front, before any entry: ${inFront}): ${asksSaid(asks)}`);
    return `the relay closed ${open[0].name}${open[0].path} (socket ${open[0].n}); the bar said "reconnecting", then live again on socket ${sockets.at(-1).n}; then ${asAsked(asks[0])}; at those two entries the terminal also asked for ${others.length} other apps' plugin files (${others.filter((r) => r.inm && r.status === 304).length} of them conditionally, answered 304)`;
});

await step("6. Ctrl-C: the terminal leaves", async () => {
    press("\x03", "Ctrl-C", offers("Ctrl-C leaves"));
    term.leaving = true;
    const ended = await until("the terminal ends", () => term.ended, 30000);
    check(ended.code === 0 && !term.screen.alternate, `clpsi ended with ${JSON.stringify(ended)}${term.screen.alternate ? ", the screen not given back" : ""}: ${words(term.errors).slice(0, 300)}`);
    return "clpsi ended with status 0 and gave the screen back";
});

await finish();
