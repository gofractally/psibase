// THE WALKS' PROXY (./walk-proxy.mjs) AND ITS ONE COMMAND (./with-proxy.mjs), CHECKED WITHOUT A CHAIN AND WITHOUT A
// BROWSER. The node is a stand-in: a TLS server on a socket of this run's folder, with a certificate made here,
// which says back the name each connection asked for and counts every connection it hears, TLS or not. What a
// browser would do is done by hand: a TLS connection to a relay; `CONNECT`, then TLS, to the proxy.
//
//   1-7    THE RELAYS (Chromium's side): through to the node with NO CERTIFICATE TRUSTED BUT THE NODE'S OWN (the relay
//          has no part in the TLS); the one host named in the block file is refused at its own relay and the others
//          pass; "*" refuses all; named no longer, they pass again; a connection that is OPEN when its host is named
//          is cut, and another stays; what is not TLS is not passed on; closed, the proxy ends whatever is open;
//   8-11   THE CONNECT-ONLY PROXY (WebKit's side): the same, by the name the CONNECT gave, and a refused host is
//          never told that its tunnel is up; a name that is not the chain's, another port, a request that is not
//          CONNECT, a head that does not end and a tunnel that does not begin as TLS are closed without an answer,
//          and the node hears nothing;
//   12-17  THE COMMAND: a stand-in walk is given the block file and the relays (WebKit: the proxy), listening; its
//          exit status is the command's; the run folder is gone afterwards, whether the walk passed or failed; a
//          walk that never ends is stopped at the limit, with what it started, and the status is 124; told to end
//          itself (SIGINT, SIGTERM), the command stops the walk and what it started, and removes its folder; a port
//          that is taken is said, with status 2.
//
//   [WALK_PORTS=<port>,<port>: the two ports it listens on, 127.0.0.1; not named: free ones]
//       node walk-proxy.selftest.mjs
// It needs `openssl` (the stand-in's certificate), as the walks do. Its run folder is removed when it ends, passed,
// failed or out of time.
import { execFileSync, spawn } from "node:child_process";
import fs from "node:fs";
import net from "node:net";
import os from "node:os";
import path from "node:path";
import tls from "node:tls";
import { fileURLToPath } from "node:url";
import { startWalkProxy } from "./walk-proxy.mjs";

const here = path.dirname(fileURLToPath(import.meta.url));
const [portA = 0, portB = 0] = (process.env.WALK_PORTS ?? "").split(",").filter(Boolean).map(Number);
const CHAIN = "walks.test", PORT = 8631; // prettier-ignore
const HOME = `home.${CHAIN}`, STORE = `appstore.${CHAIN}`; // prettier-ignore
/** No answer is waited for longer than this (ms); the whole run no longer than WHOLE. */
const LIMIT = 5000, WHOLE = 120000; // prettier-ignore

const run = fs.mkdtempSync(path.join(os.tmpdir(), "walk-proxy-selftest-"));
const started = new Set();
const tidy = () => {
    for (const one of started) one.kill("SIGTERM");
    fs.rmSync(run, { recursive: true, force: true });
};
const whole = setTimeout(() => {
    console.log(`FAIL walk-proxy.selftest: not ended in ${WHOLE / 1000} s`);
    tidy();
    process.exit(1);
}, WHOLE);
const check = (ok, what) => {
    if (!ok) throw new Error(what);
};
const within = (promise, what, ms = LIMIT) => {
    let timer;
    return Promise.race([promise, new Promise((_, late) => (timer = setTimeout(() => late(new Error(`${what}: not in ${ms / 1000} s`)), ms)))]).finally(() => clearTimeout(timer));
};

// ------------------------------------------------------------------ the stand-in node
const key = path.join(run, "node.key"), cert = path.join(run, "node.pem"), sock = path.join(run, "n.sock"); // prettier-ignore
execFileSync("openssl", ["req", "-x509", "-newkey", "rsa:2048", "-nodes", "-keyout", key, "-out", cert, "-days", "2", "-subj", "/CN=the stand-in node"], { stdio: "ignore" });
const certPem = fs.readFileSync(cert);
/** Every connection the node heard, TLS or not; and what each TLS connection said after its name. */
let heard = 0;
const node = tls.createServer({ key: fs.readFileSync(key), cert: certPem }, (socket) => {
    socket.on("error", () => socket.destroy());
    socket.write(`heard ${socket.servername}\n`);
    socket.on("data", (said) => socket.write(`again ${said}`));
});
node.on("connection", () => (heard += 1));
node.on("tlsClientError", () => {});
await new Promise((up) => node.listen(sock, up));

// ------------------------------------------------------------------ what a browser does, by hand
/**
 * TLS as `name`, over `socket` or to the port `at`, WITH NO CERTIFICATE TRUSTED BUT THE NODE'S OWN (a relay that took
 * a part in the TLS could not answer): `{ line, socket, closed }` once the node's first line is here, or
 * `{ refused }` where the connection ended before that.
 */
const asBrowser = (name, { at, socket }) =>
    within(
        new Promise((done) => {
            const s = tls.connect({ ...(socket ? { socket } : { host: "127.0.0.1", port: at }), servername: name, ca: certPem, checkServerIdentity: () => undefined });
            const closed = new Promise((gone) => s.on("close", gone));
            s.on("error", (e) => done({ refused: e.code ?? e.message }));
            s.on("close", () => done({ refused: "closed" }));
            s.once("data", (line) => done({ line: String(line).trim(), socket: s, closed }));
        }),
        `TLS as ${name}`,
    );
/** One more line by a connection that is through: what the node says back. */
const again = (one, word) =>
    within(
        new Promise((done) => {
            one.socket.once("data", (line) => done(String(line).trim()));
            one.socket.on("close", () => done("(closed)"));
            one.socket.write(`${word}\n`);
        }),
        "the node's answer",
    );
/** What is written to the port `at` first, as it is: `{ answer, socket }` when the other side has said something or closed. */
const plainly = (at, text, what = "what was written") =>
    within(
        new Promise((done) => {
            const s = net.connect(at, "127.0.0.1");
            let answer = "";
            // (Once it has answered, the connection is the caller's: nothing here reads it any more.)
            const more = (chunk) => {
                answer += chunk;
                if (!answer.includes("\r\n\r\n")) return;
                s.off("data", more);
                done({ answer, socket: s });
            };
            s.on("connect", () => s.write(text));
            s.on("data", more);
            s.on("error", () => done({ answer, closed: true }));
            s.on("close", () => done({ answer, closed: true }));
        }),
        `${what}: an answer, or the end`,
    );
/** `CONNECT name:port`, then TLS as `name` through the tunnel where it is said to be up. */
const byConnect = async (at, name, to = PORT) => {
    const said = await plainly(at, `CONNECT ${name}:${to} HTTP/1.1\r\nHost: ${name}:${to}\r\n\r\n`);
    if (said.closed) return { refused: "closed", answer: said.answer };
    check(said.answer.startsWith("HTTP/1.1 200 "), `the proxy answered "${said.answer.split("\r\n")[0]}"`);
    return { ...(await asBrowser(name, { socket: said.socket })), answer: said.answer };
};
const through = (one, name) => one.line === `heard ${name}`;
const say = (one) => (one.refused ? `refused (${one.refused})` : `"${one.line}"`);

// ------------------------------------------------------------------ the cases
const counts = { ok: 0, fail: 0 };
/** Why the cases that follow cannot be made (the proxy they need is not up), until it is said otherwise. */
let notUp;
const test = async (name, fn) => {
    const from = Date.now();
    try {
        check(!notUp, `the proxy is not up: ${notUp}`);
        const said = await fn();
        counts.ok += 1;
        console.log(`ok   ${name} — ${said} (${((Date.now() - from) / 1000).toFixed(1)} s)`);
    } catch (e) {
        counts.fail += 1;
        console.log(`FAIL ${name} — ${String(e?.message ?? e).split("\n")[0].slice(0, 600)}`);
    }
};
const blockFile = path.join(run, "block");
const names = (text) => fs.writeFileSync(blockFile, text);

{
    names("");
    const proxy = (await startWalkProxy({ chain: CHAIN, port: PORT, node: { path: sock }, blockFile, relays: { "*": portA, [STORE]: portB } }).catch((e) => void (notUp = e.message))) ?? { relays: {}, close: () => {} };
    const all = proxy.relays["*"], store = proxy.relays[STORE]; // prettier-ignore
    await test('1. nothing named: a connection by the relay "*" and one by the App Store\'s own are through, with the node\'s own certificate', async () => {
        const [a, b] = [await asBrowser(HOME, { at: all }), await asBrowser(STORE, { at: store })];
        check(through(a, HOME) && through(b, STORE), `by "*": ${say(a)}; by the App Store's relay: ${say(b)}`);
        return `"${a.line}", "${b.line}"`;
    });
    await test('2. the App Store\'s host named: its own relay refuses; the relay "*" passes', async () => {
        names(`${STORE}\n`);
        const b = await asBrowser(STORE, { at: store });
        check(b.refused, `by the App Store's relay: ${say(b)}`);
        const a = await asBrowser(HOME, { at: all });
        check(through(a, HOME), `by "*": ${say(a)}`);
        return `refused (${b.refused}); "${a.line}"`;
    });
    await test('3. "*" named: both relays refuse', async () => {
        names("*\n");
        const [a, b] = [await asBrowser(HOME, { at: all }), await asBrowser(STORE, { at: store })];
        check(a.refused && b.refused, `by "*": ${say(a)}; by the App Store's relay: ${say(b)}`);
        return `refused (${a.refused}), refused (${b.refused})`;
    });
    await test("4. named no longer: both pass again", async () => {
        names("");
        const [a, b] = [await asBrowser(HOME, { at: all }), await asBrowser(STORE, { at: store })];
        check(through(a, HOME) && through(b, STORE), `by "*": ${say(a)}; by the App Store's relay: ${say(b)}`);
        return `"${a.line}", "${b.line}"`;
    });
    await test('5. a connection that is OPEN when its host is named is cut, and another stays; "*" cuts that one too', async () => {
        names("");
        const [a, b] = [await asBrowser(HOME, { at: all }), await asBrowser(STORE, { at: store })];
        check(through(a, HOME) && through(b, STORE), `by "*": ${say(a)}; by the App Store's relay: ${say(b)}`);
        names(`${STORE}\n`);
        await within(b.closed, "the App Store's connection was not cut when its host was named");
        const still = await again(a, "still");
        check(still === "again still", `the other connection, after the cut: ${still}`);
        names("*\n");
        await within(a.closed, 'the other connection was not cut when "*" was named');
        return "cut when named; the other answered after it, and was cut by \"*\"";
    });
    await test("6. what does not begin as TLS is not passed on: a request written to a relay is closed, and the node hears nothing", async () => {
        names("");
        const before = heard;
        const said = await plainly(all, "GET / HTTP/1.1\r\nHost: home.walks.test\r\n\r\n");
        check(said.closed && said.answer === "" && heard === before, `${said.closed ? "closed" : "not closed"}, answered "${said.answer.slice(0, 60)}"; the node heard ${heard - before} connection(s)`);
        return "closed with no answer; the node heard nothing";
    });
    await test("7. the proxy closed with a connection that is through and one that has said nothing still open: both are closed, and nothing listens any more", async () => {
        names("");
        const a = await asBrowser(HOME, { at: all });
        check(through(a, HOME), say(a));
        const silent = net.connect(all, "127.0.0.1");
        const gone = new Promise((closed) => silent.on("close", closed).on("error", () => {}));
        await within(new Promise((up) => silent.on("connect", up)), "a connection to the relay");
        proxy.close();
        await within(a.closed, "the connection that was through was not closed");
        await within(gone, "the connection that had said nothing was not closed");
        const taken = await plainly(all, "", "a connection to the relay's port after the close").then((one) => one.closed !== true, () => true);
        check(!taken, "the relay's port still takes a connection");
        return "both closed; the port takes no connection";
    });
    proxy.close();
    notUp = undefined;
}
{
    names("");
    const proxy = (await startWalkProxy({ chain: CHAIN, port: PORT, node: { path: sock }, blockFile, connect: portA }).catch((e) => void (notUp = e.message))) ?? { close: () => {} };
    const at = proxy.connect;
    await test("8. the CONNECT-only proxy, nothing named: a tunnel for a name of the chain is through, with the node's own certificate", async () => {
        const a = await byConnect(at, HOME);
        check(through(a, HOME), say(a));
        // (What comes in one piece with the CONNECT is the tunnel's first bytes: a handshake record goes to the node.)
        const reached = new Promise((one) => node.once("connection", one));
        const early = await plainly(at, `CONNECT ${HOME}:${PORT} HTTP/1.1\r\n\r\n\x16\x03\x01\x00\x04\x01\x00\x00\x00`, "a CONNECT with a handshake record behind it");
        check(early.answer.startsWith("HTTP/1.1 200 "), `the tunnel: "${early.answer.split("\r\n")[0]}"`);
        await within(reached, "the bytes that came with the CONNECT did not reach the node");
        early.socket?.destroy();
        return `"${a.line}"; the bytes that came with a CONNECT reached the node`;
    });
    await test('9. a host named: its tunnel is refused and never said to be up; another host passes; "*": every host is refused', async () => {
        names(`${STORE}\n`);
        const b = await byConnect(at, STORE);
        check(b.refused && b.answer === "", `the named host: ${say(b)}, answered "${(b.answer ?? "").split("\r\n")[0]}"`);
        const a = await byConnect(at, HOME);
        check(through(a, HOME), `another host: ${say(a)}`);
        names("*\n");
        const c = await byConnect(at, HOME);
        check(c.refused && c.answer === "", `with "*": ${say(c)}, answered "${(c.answer ?? "").split("\r\n")[0]}"`);
        return `the named host refused with no answer; "${a.line}"; with "*" refused`;
    });
    await test("10. a name that is not the chain's, another port, a request that is not CONNECT, a head that does not end, a tunnel that does not begin as TLS: closed, and the node hears nothing", async () => {
        names("");
        const before = heard;
        // (Each differs from the CONNECT of case 8 in the one thing it is named for.)
        const wrong = {
            "another name": `CONNECT elsewhere.test:${PORT} HTTP/1.1\r\n\r\n`,
            "a name that only ends like the chain's": `CONNECT not${CHAIN}:${PORT} HTTP/1.1\r\n\r\n`,
            "another port": `CONNECT ${HOME}:22 HTTP/1.1\r\n\r\n`,
            "a request that is not CONNECT": `GET ${HOME}:${PORT} HTTP/1.1\r\n\r\n`,
            "a head of 9000 bytes that does not end": `CONNECT ${"x".repeat(9000)}`,
        };
        const said = [];
        for (const [what, text] of Object.entries(wrong)) {
            const one = await plainly(at, text, what);
            if (!one.closed || one.answer !== "") said.push(`${what}: answered "${one.answer.split("\r\n")[0]}"`);
        }
        check(!said.length, said.join("; "));
        const up = await plainly(at, `CONNECT ${HOME}:${PORT} HTTP/1.1\r\n\r\n`);
        check(!up.closed && up.answer.startsWith("HTTP/1.1 200 "), `the tunnel: "${up.answer.split("\r\n")[0]}"`);
        const gone = new Promise((closed) => up.socket.on("close", closed));
        up.socket.write(`GET / HTTP/1.1\r\nHost: ${HOME}\r\n\r\n`);
        await within(gone, "a tunnel that began with a request was not closed");
        check(heard === before, `the node heard ${heard - before} connection(s)`);
        return `${Object.keys(wrong).length} closed with no answer; the tunnel that began with a request closed; the node heard nothing`;
    });
    await test("11. an OPEN tunnel is cut when its host is named, and another stays", async () => {
        names("");
        const [a, b] = [await byConnect(at, HOME), await byConnect(at, STORE)];
        check(through(a, HOME) && through(b, STORE), `${say(a)}; ${say(b)}`);
        names(`${STORE}\n`);
        await within(b.closed, "the tunnel was not cut when its host was named");
        const still = await again(a, "still");
        check(still === "again still", `the other tunnel, after the cut: ${still}`);
        return "cut when named; the other answered after it";
    });
    proxy.close();
    notUp = undefined;
}

// ------------------------------------------------------------------ the command
// A STAND-IN WALK: it says what it was given (and whether each port it was told takes a connection), and ends as it
// is told to (STAND_IN=pass|fail|stay). One that stays keeps a connection to this test's own socket open, and starts
// a process of its own that does the same: when either ends, the test hears it.
const standIn = path.join(run, "stand-in-walk.mjs");
fs.writeFileSync(
    standIn,
    `import { spawn } from "node:child_process";
import fs from "node:fs";
import net from "node:net";
const takes = (port) => new Promise((yes) => { const s = net.connect(Number(port), "127.0.0.1"); s.on("connect", () => (s.destroy(), yes(true))); s.on("error", () => yes(false)); });
const relays = Object.fromEntries((process.env.WALK_RELAYS ?? "").split(",").filter(Boolean).map((one) => one.split("=")));
const proxy = process.env.WALK_PROXY ?? null;
const block = process.env.WALK_BLOCK ?? null;
const listening = {};
for (const [name, port] of Object.entries(relays)) listening[name] = await takes(port);
if (proxy) listening.proxy = await takes(new URL(proxy).port);
console.log(JSON.stringify({ args: process.argv.slice(2), block, blockSays: block && fs.existsSync(block) ? fs.readFileSync(block, "utf8") : null, relays, proxy, listening, other: process.env.STAND_IN_OTHER ?? null }));
if (process.env.STAND_IN === "stay") {
    const stay = 'const s = require("node:net").connect(process.env.STAND_IN_SOCKET); s.on("connect", () => s.write(process.pid + " " + process.env.STAND_IN_AS + "\\\\n")); setInterval(() => {}, 1 << 30);';
    spawn(process.execPath, ["-e", stay], { stdio: "ignore", env: { ...process.env, STAND_IN_AS: "what the walk started" } });
    const s = net.connect(process.env.STAND_IN_SOCKET);
    s.on("connect", () => s.write(process.pid + " the walk\\n"));
    await new Promise(() => {});
}
process.exit(process.env.STAND_IN === "fail" ? 3 : 0);
`,
);
/** The command, with a stand-in walk: `{ status, said, told }` (`told`: what the walk printed; `said`: the command's own words). `runs.at(-1)`: its process. */
const runs = [];
const command = (env) =>
    within(
        new Promise((done) => {
            const one = spawn(process.execPath, [path.join(here, "with-proxy.mjs"), standIn, String(PORT)], { stdio: ["ignore", "pipe", "pipe"], env: { ...process.env, PSIBASE_HOST: CHAIN, WALK_PORTS: `${portA},${portB}`, STAND_IN_OTHER: "kept", ...env } });
            started.add(one);
            runs.push(one);
            let out = "", said = ""; // prettier-ignore
            one.stdout.on("data", (chunk) => (out += chunk));
            one.stderr.on("data", (chunk) => (said += chunk));
            one.on("exit", (status) => {
                started.delete(one);
                let told;
                try {
                    told = JSON.parse(out.split("\n")[0]);
                } catch {
                    told = undefined;
                }
                done({ status, said, told });
            });
        }),
        "the command's end",
        30000,
    );
const folderOf = (one) => path.dirname(one.told?.block ?? "/");
await test("12. a walk that passes was given the block file, empty, and the two relays, listening; its other variables and its port are as given; status 0; the run folder is gone", async () => {
    const one = await command({ STAND_IN: "pass" });
    const t = one.told;
    check(t, `the walk said nothing; the command: ${one.said.slice(0, 300)}`);
    check(t.blockSays === "", `WALK_BLOCK=${t.block}, which says ${JSON.stringify(t.blockSays)}`);
    check(Object.keys(t.relays).sort().join(",") === ["*", STORE].sort().join(",") && t.listening["*"] === true && t.listening[STORE] === true && t.proxy === null, `WALK_RELAYS=${JSON.stringify(t.relays)}, listening ${JSON.stringify(t.listening)}, WALK_PROXY=${t.proxy}`);
    check(t.args.join(" ") === String(PORT) && t.other === "kept", `the walk's arguments: ${t.args.join(" ")}; a variable of the command's own: ${t.other}`);
    check(one.status === 0, `status ${one.status}`);
    check(!fs.existsSync(folderOf(one)), `the run folder is still there: ${folderOf(one)}`);
    return `WALK_RELAYS ${Object.entries(t.relays).map(([name, at]) => `${name}=${at}`).join(",")}; status 0; folder gone`;
});
await test("13. a walk that fails: its status is the command's, and the run folder is gone", async () => {
    const one = await command({ STAND_IN: "fail" });
    check(one.told, `the walk said nothing; the command: ${one.said.slice(0, 300)}`);
    check(one.status === 3, `status ${one.status}, the walk's was 3`);
    check(!fs.existsSync(folderOf(one)), `the run folder is still there: ${folderOf(one)}`);
    return "status 3; folder gone";
});
await test("14. WALK_BROWSER=webkit: the walk is given the CONNECT-only proxy, listening, and no relays", async () => {
    const one = await command({ STAND_IN: "pass", WALK_BROWSER: "webkit" });
    const t = one.told;
    check(t, `the walk said nothing; the command: ${one.said.slice(0, 300)}`);
    check(/^http:\/\/127\.0\.0\.1:\d+$/.test(t.proxy ?? "") && t.listening.proxy === true && !Object.keys(t.relays).length, `WALK_PROXY=${t.proxy}, listening ${JSON.stringify(t.listening)}, WALK_RELAYS=${JSON.stringify(t.relays)}`);
    check(one.status === 0 && !fs.existsSync(folderOf(one)), `status ${one.status}; the run folder ${fs.existsSync(folderOf(one)) ? "is still there" : "is gone"}`);
    return `WALK_PROXY ${t.proxy}; status 0; folder gone`;
});
/**
 * A STAND-IN WALK THAT STAYS, under the command: `up`, the walk and the process it started, once both have said so
 * (each with its number, and `gone` when its connection here has ended); `ended`, the command's end; `runner`, the
 * command's process. `sweep`: what a faulty command left going is this test's to stop, each by the number it gave.
 */
const staying = async (env) => {
    const ears = path.join(run, `e${runs.length}.sock`);
    const up = [];
    const both = new Promise((there) => {
        const server = net.createServer((s) => {
            s.once("data", (said) => {
                const [, pid, who] = /^(\d+) (.*)$/.exec(String(said).trim()) ?? [];
                const one = { who, pid: Number(pid), left: false };
                one.gone = new Promise((gone) => s.on("close", () => ((one.left = true), gone())));
                up.push(one);
                if (up.length === 2) there(server);
            });
            s.on("error", () => {});
        });
        server.listen(ears);
    });
    const ended = command({ STAND_IN: "stay", STAND_IN_SOCKET: ears, ...env });
    ended.catch(() => {});
    const sweep = () => {
        for (const each of up)
            if (!each.left)
                try {
                    process.kill(each.pid, "SIGKILL");
                } catch {
                    // (Gone meanwhile.)
                }
    };
    try {
        (await within(both, "the walk and what it started were not both up", 20000)).close();
    } catch (e) {
        sweep();
        throw e;
    }
    return { up, ended, runner: runs.at(-1), sweep };
};
await test("15. a walk that never ends is stopped at the limit, with what it started: status 124, both gone, and the run folder gone", async () => {
    const { up, ended, sweep } = await staying({ WALK_LIMIT_MINUTES: "0.1" });
    try {
        const one = await ended;
        check(one.status === 124 && one.said.includes("had not ended"), `status ${one.status}; the command said: ${one.said.split("\n").slice(-2).join(" ").slice(0, 200)}`);
        for (const each of up) await within(each.gone, `${each.who} was not stopped`);
        check(!fs.existsSync(folderOf(one)), `the run folder is still there: ${folderOf(one)}`);
        return `status 124; stopped: ${up.map((each) => each.who).join(", ")}; folder gone`;
    } finally {
        sweep();
    }
});
await test("16. the command told to end while its walk is going (SIGINT, then SIGTERM): the walk and what it started are stopped, and the run folder is gone", async () => {
    const said = [];
    for (const [signal, status] of [["SIGINT", 130], ["SIGTERM", 143]]) {
        const { up, ended, runner, sweep } = await staying({});
        try {
            runner.kill(signal);
            const one = await ended;
            check(one.status === status, `${signal}: the command ended with status ${one.status}, not ${status}`);
            for (const each of up) await within(each.gone, `${signal}: ${each.who} was not stopped`);
            check(!fs.existsSync(folderOf(one)), `${signal}: the run folder is still there: ${folderOf(one)}`);
            said.push(`${signal}: status ${status}`);
        } finally {
            sweep();
        }
    }
    return `${said.join("; ")}; each time both stopped and the folder gone`;
});

await test("17. a port that is taken: the command says so, its status is 2, no walk is started and no run folder is left", async () => {
    const holder = net.createServer();
    await new Promise((up, failed) => holder.once("error", failed).listen({ host: "127.0.0.1", port: portA }, up));
    try {
        const folders = () => fs.readdirSync(os.tmpdir()).filter((name) => name.startsWith("home-walk-proxy-"));
        const before = new Set(folders());
        const one = await command({ STAND_IN: "pass", WALK_PORTS: `${holder.address().port},${portB}` });
        check(one.status === 2 && one.said.includes("cannot listen on 127.0.0.1:") && !one.told, `status ${one.status}; the walk ${one.told ? "was started" : "was not started"}; the command said: ${one.said.split("\n")[0].slice(0, 200)}`);
        const left = folders().filter((name) => !before.has(name));
        check(!left.length, `a run folder was left: ${left.join(", ")}`);
        return `status 2: ${one.said.trim().split("\n")[0].slice(0, 120)}`;
    } finally {
        holder.close();
    }
});

clearTimeout(whole);
node.close();
tidy();
console.log(`walk-proxy.selftest: ${counts.ok} ok, ${counts.fail} failed`);
process.exit(counts.fail ? 1 : 0);
