// A NODE AS A PERSON STARTS ONE, walked in a browser: no --insecure-test-mode,
// https, a one-time password in the environment, and a passkey device with
// the PRF extension (Chromium's virtual authenticator). Nothing is stood in
// for on the node's side: the node, its vault, x-admin and its page are this
// tree's build.
//
//   node production-walk.mjs <build-dir> <https-port> [chain-dir]
//
//   PSIBASE_HOST   the network's host name (default vault1213.localhost); a
//                  name under .localhost, so that it is this machine's
//   PSIBASE_CA     a CA's directory: ca.pem, and either the host's own
//                  certificate (<host>.pem, <host>.key) or the CA's key,
//                  ca.key, to make one with (the developer CA, or
//                  one made for the run: the walk's browser trusts exactly
//                  this CA, whatever the keychain holds; `trustOnly`). REQUIRED,
//                  with no default, so that a walk never takes a CA nobody
//                  named. A certificate for the host is made in the chain
//                  directory and goes with it
//   PACKAGE_SET    prod (ProdDefault, the default) or dev (DevDefault)
//   OPEN_SIGNUP=1  also press "Open sign-up" (two more touches)
//   STALL_LAST_PUSH=1  the answer to the boot's last transaction never
//                  reaches the page (the node takes the transaction): the
//                  page has to come to the boot's end all the same
//   DELAY_MS       every request of the admin's browser to the node is held
//                  this long before it is sent: a browser far from the node
//   DROP_WATCH=1   while the boot runs, one of the page's questions "who am I
//                  to this node" gets no answer, and one of its readings of
//                  the vault is answered 503, as from a node too busy to
//                  answer: the boot has to go on to its end all the same
//   OPENING_FAILS=1  A TEST-ONLY PLANT, on a chain of its own: the node's
//                  answer to "which account signs people up" is changed on
//                  its way to the page to name an account a package already
//                  made, so that the boot's own last step ("Opening the
//                  network") is refused by the chain. (First, the node's
//                  own setting is given such a name: Create is then
//                  stopped at Boot, before anything is sent.) The walk holds the
//                  page to what it says then (this network cannot be
//                  finished: start over) and ENDS THERE: nothing after
//                  Create is walked
//   HAND_OVER=1    at the end, also pay the miner's pot and HAND THE PRODUCER'S
//                  ACCOUNT OVER to keys the walk makes (standing for the keys of
//                  a person's passkey), at Configuration → Sign-up, "Producer
//                  account" (two more touches). Needs OPEN_SIGNUP=1 before it:
//                  after it the page opens no sign-up
//   CREATE_GIFT, CREATE_FUND, CREATE_POT   the sign-up choices typed on Create's
//                  summary before Boot is pressed: the gift to each new
//                  person, what is paid into the sign-up account, what is
//                  paid into the miner's pot (default: nothing is typed, the
//                  fields are left as the page fills them). With any of them
//                  the walk also types amounts the page must refuse
//   SIGNUP_GIFT    the gift to each new account, typed at the Sign-up settings
//                  before they are saved (default: what the page has)
//   SIGNUP_FUNDS   the amount "To hand out", typed before "Open sign-up"
//                  (default: what the page has)
//   PSINODE_BIN    the node to start (default the build's psinode-rs)
//   PSINODE_ARGS   more options for the node, which are then in the hand-off's
//                  command line (a person's start has none)
//   BEHIND_PROXY=1 THE NODE BEHIND A PROXY, as a server runs one: the node is
//                  started with --host and its UNIX socket and nothing else
//                  (no https listener, no --tls-cert, no --tls-key), and the
//                  walk starts Caddy (the `caddy` on PATH: nothing is
//                  installed) in front of it on <https-port>, on 127.0.0.1
//                  alone, with a Caddyfile it writes in the chain directory:
//                  `admin off`, `auto_https off`, one site for the host and
//                  `*.<host>` with the certificate the walk has for the host
//                  (PSIBASE_CA), and everything sent on to the socket
//                  (`proxyFile`; HTTP/1.1 and HTTP/2 over TCP, no UDP port).
//                  What the walk and its browser ask of <https-port> then
//                  goes through the proxy; what the walk asks over the
//                  socket reaches the node as before. Caddy runs on while
//                  the node is restarted and is stopped at the end BY ITS
//                  PID (caddy.pid in the chain directory, beside
//                  psinode.pid); with KEEP_RUNNING=1 it is left running with
//                  the node and is in the hand-off (`proxy`)
//   KEEP_RUNNING=1 leave the node running at the end and write the hand-off
//                  beside the chain directory (<chain-dir>.handoff.json);
//                  default: the node is stopped by its PID and the chain
//                  directory removed
//
// THE SHARED LIBRARY MUST BE BUILT: the walk reads the chain's head with
// the library's own reader, from its built entry (`headReader`). That is
// tapos.mjs beside this file, or, in this tree,
// packages/user/CommonApi/common/packages/common-lib/dist/tapos.js. A COPY
// OF THIS WALK IN A RUN FOLDER NEEDS tapos.mjs BESIDE IT (a copy of that
// dist/tapos.js), as it needs apps.txt: tools/landing/production-walk.sh
// lays out both. Where it is in neither place, nothing is made or started.
//
// NO KEY AND NO SECRET IS WRITTEN TO DISK BY THIS WALK, but the TLS
// listener's own key (which the node reads from a file and which signs
// nothing of the chain; with BEHIND_PROXY=1 it is the proxy that reads it,
// and the node reads none). The producer's account and its blocks are on keys
// of the node's vault. (With HAND_OVER=1 the walk's OWN stand-in for a
// person's key is written in the chain directory, for the command line to
// sign with, and goes with that directory: it is no key of the node's.)
//
// VISITORS: a chain booted from the page asks every visitor to sign in (the
// node's identity gate, x-http's `/identity_gate`), and the operator turns
// that off and on at the Sign-up settings (the admin's session is what
// changes it: no touch of the passkey, which the node's vault takes only
// for what is done to the vault). The walk asks the chain's own
// services as the admin (the token the admin page uses), because a program
// that is signed in to nothing is answered nothing by such a chain.
//
// SIGN-UP is opened from the admin page: its settings (open, the
// development provider), and "Open sign-up", which makes and pays the
// sign-up account as the producer's account with two touches. Where that
// does not finish the hand-off says signup.open = false and why.
//
// AS A MODULE (tools that go on from where this ends, in the same process,
// because a virtual authenticator's passkey cannot be moved to another
// browser with its secret): `partOne(options)` does all of the above,
// returns the hand-off object and KEEPS the browser and the node; the
// functions below it drive this walk's own browser for an admin's touches
// (`setSecret`, `removeSecret`, `prepare`, `activate`, `lock`, `unlock`),
// and `pageAskNode` asks one of the node's own services (`x-…`) what only
// its admin may ask, as the admin page does (on such a node the socket is
// nobody's way in);
// `close()` stops the node by its PID and cleans up.
//
// WHAT THE WALK STILL ASKS OF APPS THIS TREE DOES NOT CARRY. The steps
// named here are as they were written, for a chain that has both; none of
// them was rewritten when the apps left, and on a chain of this tree's
// packages alone they were run nowhere:
//   - THE MINING SERVICE (kept in a repository of its own), for the miner's
//     pot: Create's third sign-up choice and its payment by the boot
//     (CREATE_POT), `payMinerPot`, and with HAND_OVER=1 the steps "before
//     the hand-over the operator can still pay the miner's pot", "after the
//     hand-over the page offers none of what the chain would refuse" and "a
//     transaction as the producer's account SIGNED THROUGH THE NODE'S VAULT
//     is refused by the chain".
//   - A NODE'S INVITES: the chain's invite service (one of the packages a
//     launched network adds), through which the node's sign-up service
//     (x-signup) invites. The sign-up account that the boot makes and pays
//     (Create's gift and what is paid in: CREATE_GIFT, CREATE_FUND), what
//     x-signup's `/inviter` says of it (ready, what one invitation takes,
//     how many it is enough for) in "WHAT THE SUMMARY SAID BEFORE THE BOOT
//     IS WHAT THE NODE SAYS AFTER IT", "THE BOOT OPENED SIGN-UP BY ITSELF"
//     and the steps at the Sign-up settings after them, "Open sign-up"
//     (OPEN_SIGNUP=1, SIGNUP_GIFT, SIGNUP_FUNDS), and the hand-off's
//     `signup` and its token.
// The store's two lists (the step "the store of the new chain lists the
// apps…") ARE this tree's: the accounts of the two sets' packages that
// carry a listing, written by reading the packages, run nowhere.
//
// WHAT IS NOT SHOWN: a real passkey device (the authenticator is
// Chromium's virtual one), Safari, a real sign-in provider (GitHub cannot
// be reached from a test: the development provider is turned on at the
// admin page instead), a node on a public name.
//
// Each step says the fault it is there to catch.
import { execFileSync, spawn } from "node:child_process";
import { createHash, generateKeyPairSync, sign } from "node:crypto";
import fs from "node:fs";
import https from "node:https";
import http from "node:http";
import os from "node:os";
import path from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

const T = 30000;
const pause = (ms) => new Promise((done) => setTimeout(done, ms));
const expect = (ok, message) => {
    if (!ok) throw new Error(message);
};
const same = (got, want, what) => expect(JSON.stringify(got) === JSON.stringify(want), `${what}: ${JSON.stringify(got)}, expected ${JSON.stringify(want)}`);

/** The state of one walk: set by `partOne`, used by the functions after it. */
let W;

const results = { passed: 0, failed: [] };
/**
 * WHAT THE PAGE SHOWED WHEN A STEP FAILED, kept beside the chain directory
 * (which the walk removes): a picture of the page, and a text file with the
 * page's address, its console and the requests that failed or were refused
 * since the walk began. The paths are printed. One place, for every step.
 *
 * THE WINDOW AS THE PAGE HAS IT is read FIRST, before the picture (taking a picture makes the browser draw the page
 * again, and what was so at the failure may not be so after it): the window's size as the page says it and as the
 * walk set it, whether the page is shown and has the focus, and, where the failed action names what it was done to
 * (`error`: Playwright's "waiting for locator('...')"), that element's box and what is on top at its centre. Text
 * only, in the text file. (For a WebKit walk whose click after a change of the window's size was refused with
 * "<html> intercepts pointer events", twice on 2026-12-15 while this machine's display was off and never while it
 * was on: the cause is not established.)
 */
const theWindowAtTheFailure = async (error) => {
    const lines = [];
    try {
        const set = W.page.viewportSize();
        lines.push(`the window's size as the walk set it: ${set ? `${set.width}x${set.height}` : "not set"}`);
        const page = await W.page.evaluate(() => ({ inner: `${window.innerWidth}x${window.innerHeight}`, visual: window.visualViewport ? `${window.visualViewport.width}x${window.visualViewport.height} at scale ${window.visualViewport.scale}` : "none", shown: document.visibilityState, focus: document.hasFocus() }));
        lines.push(`as the page says it: innerWidth x innerHeight ${page.inner}; the visual viewport ${page.visual}; document.visibilityState ${page.shown}; document.hasFocus() ${page.focus}`);
        // (Playwright writes a plain selector as locator('...'); a target written any other way is not read back.)
        const selector = /waiting for locator\('((?:[^'\\]|\\.)*)'\)\s*(?:\u001b\[[0-9;]*m)*$/m.exec(String(error?.message ?? ""))?.[1]?.replace(/\\(.)/g, "$1");
        if (!selector) lines.push("the failed action's target: none that can be read from the error");
        else {
            lines.push(`the failed action's target: ${selector}`);
            const target = W.page.locator(selector).first();
            if ((await target.count()) === 0) lines.push("  it is not in the page now");
            else
                lines.push(
                    `  ${await target.evaluate((el) => {
                        const said = (e) => (e ? `<${e.tagName.toLowerCase()}${e.id ? ` id="${e.id}"` : ""}${typeof e.className === "string" && e.className ? ` class="${e.className}"` : ""}>` : "nothing");
                        const r = el.getBoundingClientRect();
                        const x = r.left + r.width / 2;
                        const y = r.top + r.height / 2;
                        return `its box: left ${r.left}, top ${r.top}, width ${r.width}, height ${r.height}; elementFromPoint at its centre (${x}, ${y}): ${said(document.elementFromPoint(x, y))}; the element itself: ${said(el)}${el.disabled ? " (disabled)" : ""}`;
                    }, undefined, { timeout: 2000 })}`,
                );
        }
    } catch (e) {
        lines.push(`(the window could not be read: ${String(e?.message ?? e).split("\n")[0]})`);
    }
    return lines;
};
const keepWhatThePageShowed = async (name, error) => {
    if (!W?.page || !W.chainDir) return;
    W.kept = (W.kept ?? 0) + 1;
    const base = `${W.chainDir}.failed-${W.kept}`;
    const said = [];
    const windowWas = await theWindowAtTheFailure(error);
    try {
        await W.page.screenshot({ path: `${base}.png`, fullPage: true, timeout: 10000 });
        said.push(`${base}.png`);
    } catch (e) {
        said.push(`(no picture: ${String(e?.message ?? e).split("\n")[0]})`);
    }
    try {
        const seen = W.seen ?? { console: [], requests: [] };
        fs.writeFileSync(`${base}.txt`, [`step: ${name}`, `the page is at: ${W.page.url()}`, "", "console:", ...seen.console, "", "requests that failed or were answered 400 or more:", ...seen.requests, "", "the window at the failure, read before the picture was taken:", ...windowWas, ""].join("\n"));
        said.push(`${base}.txt`);
    } catch (e) {
        said.push(`(no text: ${e?.message ?? e})`);
    }
    console.log(`     what the page showed is kept: ${said.join(", ")}`);
};

const step = async (name, run) => {
    try {
        await run();
        results.passed += 1;
        console.log(`ok   ${name}`);
    } catch (e) {
        results.failed.push(name);
        console.log(`FAIL ${name}\n     ${String(e?.message ?? e).split("\n").join("\n     ")}`);
        await keepWhatThePageShowed(name, e).catch(() => undefined);
    }
};

/** A request to the node's https port as a program on this machine makes it: `name` is the host asked for. The answer as text, and as the bytes it came in. */
export const ask = (name, target, { method = "GET", headers = {}, body } = {}) =>
    new Promise((resolve, reject) => {
        const request = https.request(
            { host: "127.0.0.1", port: W.port, servername: name, path: target, method, ca: fs.readFileSync(W.caCert), headers: { Host: `${name}:${W.port}`, ...headers } },
            (reply) => {
                const chunks = [];
                reply.on("data", (c) => chunks.push(c));
                reply.on("end", () => resolve({ status: reply.statusCode, headers: reply.headers, text: Buffer.concat(chunks).toString(), bytes: Buffer.concat(chunks) }));
            },
        );
        request.on("error", reject);
        request.setTimeout(15000, () => request.destroy(new Error("no answer in 15 s")));
        if (body !== undefined) request.write(body);
        request.end();
    });

/** The same over the node's UNIX socket. */
const askSocket = (name, target, { method = "GET", headers = {}, body } = {}) =>
    new Promise((resolve, reject) => {
        const request = http.request({ socketPath: W.socket, path: target, method, headers: { Host: name, ...headers } }, (reply) => {
            const chunks = [];
            reply.on("data", (c) => chunks.push(c));
            reply.on("end", () => resolve({ status: reply.statusCode, headers: reply.headers, text: Buffer.concat(chunks).toString() }));
        });
        request.on("error", reject);
        request.setTimeout(15000, () => request.destroy(new Error("no answer in 15 s")));
        if (body !== undefined) request.write(body);
        request.end();
    });

/**
 * THE WALK'S BROWSER TRUSTS THE CA OF PSIBASE_CA AND NO OTHER THING, for this
 * run only, whether or not any keychain knows that CA: Chromium is told the
 * hash of the CA's public key, and takes a chain of certificates that does
 * not check out (the CA is unknown to it) where one of the certificates the
 * server sent has that key. The node sends the CA's certificate after its
 * own (`makeCertificate`). Nothing is added to a keychain or a trust store,
 * and no certificate error is ignored for a server that does not present
 * that key.
 *
 * Its limits: Chromium does not check the chain it is shown for such a key
 * (a server that sends the CA's certificate, which is public, is taken
 * whatever its own certificate is), so this is for a browser that a test
 * starts, with a profile of its own, that asks only this machine. Playwright
 * starts every browser with a new profile directory, which the option
 * needs.
 */
export const trustOnly = (ca) => {
    const key = execFileSync("openssl", ["x509", "-in", path.join(ca, "ca.pem"), "-pubkey", "-noout"]);
    const der = execFileSync("openssl", ["pkey", "-pubin", "-outform", "der"], { input: key });
    return [`--ignore-certificate-errors-spki-list=${createHash("sha256").update(der).digest("base64")}`];
};

export const makeCertificate = (dir, host, ca) => {
    const cert = path.join(dir, "tls.pem");
    const key = path.join(dir, "tls.key");
    const cnf = path.join(dir, "tls.cnf");
    fs.writeFileSync(
        cnf,
        `[req]\ndistinguished_name = dn\nprompt = no\n[dn]\nCN = ${host}\n[v3_leaf]\nbasicConstraints = critical, CA:FALSE\nkeyUsage = critical, digitalSignature\nextendedKeyUsage = serverAuth\nsubjectAltName = DNS:${host}, DNS:*.${host}\nauthorityKeyIdentifier = keyid\n`,
    );
    execFileSync("openssl", ["ecparam", "-name", "prime256v1", "-genkey", "-noout", "-out", key], { stdio: "ignore" });
    const csr = path.join(dir, "tls.csr");
    execFileSync("openssl", ["req", "-new", "-key", key, "-config", cnf, "-out", csr], { stdio: "ignore" });
    const leaf = path.join(dir, "tls.leaf.pem");
    // SIGNED WITH SHA-256, BY NAME. Which `openssl` this is depends on the PATH of whoever runs the walk, and with
    // no digest named the answer differs: LibreSSL 3.3 signs with an EC key as ecdsa-with-SHA1, and a client of
    // today refuses such a leaf ("CA signature digest algorithm too weak"), which looks like a node that never
    // answered.
    execFileSync("openssl", ["x509", "-req", "-sha256", "-in", csr, "-CA", path.join(ca, "ca.pem"), "-CAkey", path.join(ca, "ca.key"), "-CAserial", path.join(dir, "tls.srl"), "-CAcreateserial", "-days", "30", "-extfile", cnf, "-extensions", "v3_leaf", "-out", leaf], { stdio: "ignore" });
    // What the node presents is its certificate AND the CA's after it: the
    // walk's browser trusts the CA by its key, which it finds in what the
    // node sends (`trustOnly`); every other client is given the CA's
    // certificate to check with, as before.
    fs.writeFileSync(cert, fs.readFileSync(leaf, "utf8") + fs.readFileSync(path.join(ca, "ca.pem"), "utf8"));
    return { cert, key };
};

/**
 * The certificate the node serves `host` with. Where the CA's directory
 * already holds one for the host (`<host>.pem` and `<host>.key`, as the
 * developer CA's tools leave them), it is that one, and THE CA'S KEY IS NOT
 * NEEDED: a CA whose key is kept on another machine is used as it is.
 * Otherwise one is made (`makeCertificate`), which takes the CA's key; where
 * that is missing the walk says which file it wants.
 */
const hostCertificate = (dir, host, ca) => {
    const given = { cert: path.join(ca, `${host}.pem`), key: path.join(ca, `${host}.key`) };
    if (fs.existsSync(given.cert) && fs.existsSync(given.key)) {
        // What the node presents is the certificate and the CA's after it (see `trustOnly`), whether or not the file given has it already
        const leaf = fs.readFileSync(given.cert, "utf8");
        const authority = fs.readFileSync(path.join(ca, "ca.pem"), "utf8");
        const served = path.join(dir, "tls.pem");
        fs.writeFileSync(served, leaf.includes(authority.trim()) ? leaf : `${leaf.trimEnd()}\n${authority}`);
        return { cert: served, key: given.key };
    }
    expect(
        fs.existsSync(path.join(ca, "ca.key")),
        `a certificate for ${host} has to be made, and the CA's key is not there: ${path.join(ca, "ca.key")} is missing. (Or give the host's own certificate, made elsewhere: ${given.cert} and ${given.key}; the CA's key is then not needed.)`,
    );
    return makeCertificate(dir, host, ca);
};

/** Starts the node with `W.commandLine`, as a person does; resolves when its socket is there. */
const startNode = async () => {
    try {
        fs.unlinkSync(W.socket);
    } catch {
        /* none */
    }
    const log = fs.openSync(path.join(W.chainDir, "node.log"), "a");
    const child = spawn(W.commandLine[0], W.commandLine.slice(1), { env: W.env, stdio: ["ignore", log, log], detached: true });
    child.unref();
    W.pid = child.pid;
    fs.writeFileSync(path.join(W.chainDir, "psinode.pid"), `${child.pid}\n`);
    for (let i = 0; i < 120; i += 1) {
        if (fs.existsSync(W.socket)) break;
        if (child.exitCode !== null) throw new Error(`the node stopped at its start (status ${child.exitCode}): see ${W.chainDir}/node.log`);
        await pause(500);
    }
    expect(fs.existsSync(W.socket), `the node made no socket in 60 s: see ${W.chainDir}/node.log`);
    // (The https listener is up with the socket; one answer shows it. WHAT THE LAST TRY FAILED WITH IS SAID: a
    // certificate this client refuses is not a node that is silent, and the two read the same without it.)
    let last;
    for (let i = 0; i < 40; i += 1) {
        try {
            const answer = await ask(`x-admin.${W.host}`, "/admin-login/state");
            // (BEHIND_PROXY: a 502 is the proxy's own answer while the node's socket takes no connection yet. Waited
            // out as no answer is.)
            if (W.proxy && answer.status === 502) throw new Error("the proxy answers 502: the node's socket does not take its connection");
            return;
        } catch (e) {
            last = e;
            await pause(500);
        }
    }
    throw new Error(`the node's https port did not answer (${String(last?.message ?? last).split("\n")[0].slice(0, 200)})`);
};

const stopNode = async () => {
    if (!W?.pid) return;
    try {
        process.kill(W.pid, "SIGTERM");
    } catch {
        /* gone */
    }
    for (let i = 0; i < 60; i += 1) {
        try {
            process.kill(W.pid, 0);
        } catch {
            break;
        }
        await pause(500);
    }
    W.pid = undefined;
    W.tokens = {};
};

/**
 * BEHIND_PROXY=1. THE PROXY'S FILE, as a server's is. Nothing of Caddy's own is on but its listener (`admin off`: no
 * admin port; `auto_https off`: no certificate is asked of anybody, and no port 80 is opened to redirect from). ONE
 * site answers for the network's name and for every name one label under it, with the one certificate that covers
 * both (the walk's: its leaf and the CA's certificate after it, which Caddy sends as the node does), and sends every
 * request on to the node's UNIX socket.
 *
 * The rest is Caddy's own way with `reverse_proxy`, and is what a page and a terminal need of a proxy: the Host is
 * passed on as the browser sent it; the node is told the visitor's scheme (`X-Forwarded-Proto: https`, which a node
 * hears on its UNIX socket and nowhere else) and that the request was passed on (`X-Forwarded-For`); no other header
 * of a request or of an answer is taken away or changed (Cookie, Set-Cookie, Origin, Sec-Fetch-*,
 * Content-Security-Policy, Cache-Control); nothing is kept to answer with later (this proxy has no cache); an
 * upgrade to a WebSocket is passed on, and no timer of the proxy's ends such a connection; a request's body has no
 * limit of the proxy's.
 *
 * THREE LINES MORE ARE THE WALK'S OWN: `bind 127.0.0.1` (the walk's node listens on this machine alone, and so does
 * what stands in front of it); `handle_errors`, which makes the proxy's OWN answer, the 502 while the node is
 * down, one that no browser keeps; and `servers { protocols h1 h2 }`, so that the proxy speaks HTTP/1.1 and HTTP/2
 * and binds NO UDP PORT (Caddy by itself also offers HTTP/3, on the same port's number over UDP). A browser is then
 * offered HTTP/2, where the node by itself speaks HTTP/1.1.
 */
export const proxyFile = ({ host, port, cert, key, socket }) => {
    // (A name in the file is one quoted word: what would end the word or be read as something of Caddy's is refused.)
    const word = (name) => {
        expect(!/["\\{}\r\n]/.test(name), `the proxy's file cannot name ${name}: a quote, a backslash, a brace or a line's end is in it`);
        return `"${name}"`;
    };
    return [
        "{",
        "\tadmin off",
        "\tauto_https off",
        "\tservers {",
        "\t\tprotocols h1 h2",
        "\t}",
        "}",
        "",
        `https://${host}:${port}, https://*.${host}:${port} {`,
        "\tbind 127.0.0.1",
        `\ttls ${word(cert)} ${word(key)}`,
        `\treverse_proxy ${word(`unix/${socket}`)}`,
        "\thandle_errors {",
        "\t\theader Cache-Control no-store",
        '\t\trespond "{err.status_code} {err.status_text}"',
        "\t}",
        "}",
        "",
    ].join("\n");
};

/**
 * BEHIND_PROXY=1. Starts Caddy in front of the node's socket with `proxyFile`; resolves when it answers on the
 * walk's https port. Started ONCE, before the node, and not again when the node is restarted: a server's proxy runs
 * on while its node is down. What Caddy keeps for itself (its own copy of the file it runs, its storage) is put in
 * the chain directory and goes with it: nothing is written in the home directory.
 */
const startProxy = async () => {
    const file = path.join(W.chainDir, "Caddyfile");
    fs.writeFileSync(file, proxyFile({ host: W.host, port: W.port, cert: W.proxy.cert, key: W.proxy.key, socket: W.socket }));
    const own = path.join(W.chainDir, "caddy");
    const log = fs.openSync(path.join(W.chainDir, "caddy.log"), "a");
    W.proxy.commandLine = ["caddy", "run", "--config", file, "--adapter", "caddyfile"];
    let gone;
    const child = spawn(W.proxy.commandLine[0], W.proxy.commandLine.slice(1), { env: { ...process.env, XDG_DATA_HOME: own, XDG_CONFIG_HOME: own }, stdio: ["ignore", log, log], detached: true });
    child.once("error", (e) => (gone = `it could not be started (${e.message}): is \`caddy\` on PATH?`));
    child.once("exit", (code, signal) => (gone = `it stopped with ${signal ?? `status ${code}`}`));
    child.unref();
    if (child.pid) {
        W.proxy.pid = child.pid;
        fs.writeFileSync(path.join(W.chainDir, "caddy.pid"), `${child.pid}\n`);
    }
    // (The node is not up yet: the proxy's own 502 is the answer that shows the proxy. WHAT THE LAST TRY FAILED WITH
    // IS SAID, as for the node.)
    let answer;
    let last;
    for (let i = 0; i < 80 && !answer; i += 1) {
        await pause(250);
        expect(!gone, `the proxy did not start: ${gone}: see ${W.chainDir}/caddy.log`);
        try {
            answer = await ask(`x-admin.${W.host}`, "/admin-login/state");
        } catch (e) {
            last = e;
        }
    }
    expect(answer, `the proxy's https port did not answer in 20 s (${String(last?.message ?? last).split("\n")[0].slice(0, 200)}): see ${W.chainDir}/caddy.log`);
    // (The faults: a port that another program holds, which answers in the proxy's place while Caddy is still on its
    // way out; a Caddy that stopped right after its first answer.)
    await pause(500);
    expect(!gone, `the proxy did not stay: ${gone}: see ${W.chainDir}/caddy.log`);
    expect(/caddy/i.test(String(answer.headers.server ?? "")), `what answers on port ${W.port} is not the proxy: its Server is "${answer.headers.server ?? ""}", status ${answer.status}`);
};

/** BEHIND_PROXY=1. Stops the proxy BY ITS PID: asked to end, and killed where it has not ended in 10 s (a Caddy that is asked to end waits for the connections it holds). */
const stopProxy = async () => {
    const pid = W?.proxy?.pid;
    if (!pid) return;
    const there = () => {
        try {
            process.kill(pid, 0);
            return true;
        } catch {
            return false;
        }
    };
    for (const [signal, tries] of [["SIGTERM", 40], ["SIGKILL", 8]]) {
        try {
            process.kill(pid, signal);
        } catch {
            /* gone */
        }
        for (let i = 0; i < tries && there(); i += 1) await pause(250);
        if (!there()) break;
        console.log(`     the proxy (pid ${pid}) did not end on ${signal}`);
    }
    W.proxy.pid = undefined;
};

/** What the passkey was asked, counted where the page asks: one `create` or `get` is one touch. */
const touches = () => ({ ...W.touched });

const adminPages = () => W.page.waitForSelector('[data-sidebar="sidebar"], [data-slot="sidebar"]', { timeout: T });
const adminUrl = (hash = "") => `https://x-admin.${W.host}:${W.port}/${hash}`;

/** The vault as the page's own session reads it. */
const vaultView = () => W.page.evaluate(async () => (await fetch("/vault", { credentials: "same-origin", cache: "no-store" })).json());
/** A request of the page's own, with its session. */
const pageGet = (target) => W.page.evaluate(async (t) => {
    const r = await fetch(t, { credentials: "same-origin", cache: "no-store" });
    return { status: r.status, text: await r.text() };
}, target);

/**
 * The admin's two tokens, as the admin page asks for them (src/lib/admin-requests.ts):
 * `node` for the node's own services (`x-…`), from POST /admin-login/token;
 * `chain` for the chain's services, from POST /admin_login. Kept for three
 * minutes (the node keeps only a few per session), and forgotten when the
 * node stops.
 */
export const adminToken = async (kind) => {
    W.tokens ??= {};
    const held = W.tokens[kind];
    if (held && Date.now() - held.since < 180000) return held.value;
    const value = await W.page.evaluate(async (kind) => {
        if (kind === "node") {
            const r = await fetch("/admin-login/token", { method: "POST", credentials: "same-origin", cache: "no-store", headers: { "Content-Type": "application/json" }, body: "{}" });
            return r.ok ? `padm.${(await r.json()).token}` : null;
        }
        const r = await fetch("/admin_login", { method: "POST", credentials: "same-origin", cache: "no-store", headers: { Accept: "application/json" } });
        return r.ok ? (await r.json()).access_token : null;
    }, kind);
    expect(value, `the node gave the admin page no ${kind} token`);
    W.tokens[kind] = { value, since: Date.now() };
    return value;
};
/** A request to one of the chain's services as the admin: a chain that asks visitors to sign in answers nobody else. */
export const askChain = async (name, target, init = {}) => {
    const asked = async () => ask(name, target, { ...init, headers: { ...init.headers, Authorization: `Bearer ${await adminToken("chain")}` } });
    const reply = await asked();
    if (reply.status !== 401) return reply;
    // (The node keeps a few chain tokens for a session and the admin page takes one at each load: the walk's own
    // may have given way to a newer one. Asked once more with a new token; a second 401 is the answer.)
    delete W.tokens.chain;
    return asked();
};
/**
 * THE READER OF THE CHAIN'S SIGNING HEAD: the shared library's own (common-lib `readSigningHead`, which is the
 * format library's reader), and no cutting by hand. A walk is run by plain node, which takes that reader from the
 * library's BUILT entry `./tapos`: the file tapos.mjs beside this walk (a walk that is run from a copy has it copied
 * beside it, as apps.txt is), else common-lib's dist/tapos.js at its place in the walk's tree (the library's build
 * makes it). Looked for and loaded once. Throws, in words, where the file is in neither place or holds no reader:
 * `partOne` asks for it before anything is made.
 */
let headReading;
const headReader = () =>
    (headReading ??= (async () => {
        const here = path.dirname(fileURLToPath(import.meta.url));
        const places = [path.join(here, "tapos.mjs"), path.join(here, "../../../../user/CommonApi/common/packages/common-lib/dist/tapos.js")];
        const file = places.find((f) => fs.existsSync(f));
        expect(file, `the walk reads the chain's head with the shared library's built entry, and it is neither beside this walk as tapos.mjs (${places[0]}; a walk that is run from a copy has it copied beside it) nor at its place in the walk's tree (${places[1]}; common-lib's build makes it)`);
        const { readSigningHead } = await import(pathToFileURL(file).href);
        expect(typeof readSigningHead === "function", `the shared library's built entry holds no reader of a head: ${file}`);
        return readSigningHead;
    })());
/**
 * THE CHAIN'S SIGNING HEAD, as `GET /common/tapos/head` answers it (doc/consensus/claims.md, section 8): one packed
 * record, read by `headReader`, which takes a head that gained a member and refuses bytes that are no head. The
 * members are that reader's: `headNum`, `refBlockIndex` and `refBlockNum` numbers, `headTime` whole seconds as a
 * bigint, `refBlockId` 32 bytes, `isFinal`, and the pair a budget for proofs is counted in. `reply`: an answer of
 * `ask` or `askChain`.
 */
export const signingHead = async (reply) => {
    const read = await headReader();
    try {
        return read(new Uint8Array(reply.bytes));
    } catch (e) {
        throw new Error(`the chain's head was not read (${e.message}): ${reply.bytes.length} byte(s), "${reply.text.slice(0, 120)}"`);
    }
};
/**
 * THE NODE'S LIST OF KEY CHECKERS, as `GET /common/checkers` answers it (doc/consensus/claims-build.md, 3.4), cut
 * here by hand as a program that is not the page would: 40 bytes for each checker account, the account's number (8
 * bytes) and then the hash of the code it holds now (32 bytes), nothing before, between or after. Each as lowercase
 * hex, in the bytes' order. `reply`: an answer of `ask` or `askChain`.
 */
export const checkersOf = (reply) => {
    const b = reply.bytes;
    expect(reply.status === 200 && b.length > 0 && b.length % 40 === 0, `the node's list of key checkers is not 40 bytes for each checker: status ${reply.status}, ${b.length} byte(s), "${reply.text.slice(0, 120)}"`);
    return Array.from({ length: b.length / 40 }, (_, i) => ({ account: b.subarray(40 * i, 40 * i + 8).toString("hex"), codeHash: b.subarray(40 * i + 8, 40 * i + 40).toString("hex") }));
};
/**
 * THE ONE CLAIM OF A TRANSACTION THE PAGE PUSHED, cut by hand from the body of its push (the packed signed
 * transaction; doc/consensus/claims-build.md, H.2), as a program that is not the page would: `names`, the 32 bytes
 * by which the claim names what checks it, and `key`, the DER bytes of the public key; both lowercase hex.
 *
 * The signed transaction is `08000000`, the places of its two members (8, and where the proofs begin, both counted
 * from after those first four bytes), then the packed transaction: `15000000`, the 13 bytes of its header, the
 * places of its actions and of its claims (counted from the header's first byte). The claims are one 4-byte place
 * for each and then the claims themselves, each `24000000`, its 32 bytes, `24000000` and the key.
 */
export const claimOfPushed = (body) => {
    const b = Buffer.from(body ?? []);
    expect(b.length > 16 && b.readUInt32LE(0) === 8 && b.readUInt32LE(4) === 8, `what the page pushed is not a packed signed transaction: ${b.length} byte(s)`);
    const transaction = b.subarray(12, 4 + b.readUInt32LE(8));
    expect(transaction.length > 25 && transaction.readUInt32LE(0) === 21, `what the page pushed holds no packed transaction: ${transaction.length} byte(s)`);
    const claims = transaction.subarray(4 + transaction.readUInt32LE(21));
    expect(claims.length > 44 && claims.readUInt32LE(0) === 4, `the transaction the page pushed does not have exactly one claim: ${claims.length} byte(s) of claims`);
    const claim = claims.subarray(4);
    expect(claim.readUInt32LE(0) === 36 && claim.readUInt32LE(36) === 36, "the claim of the transaction the page pushed is not in a claim's form");
    return { names: claim.subarray(4, 36).toString("hex"), key: claim.subarray(40).toString("hex") };
};
/** A request of the admin page's to another of the node's own services (`x-…`), made by the page itself: its origin, the node token, and the browser's own rules for reading the answer. */
export const pageAskNode = async (service, target, { method = "GET", body } = {}) => {
    const token = await adminToken("node");
    return W.page.evaluate(
        async ({ address, method, body, token }) => {
            const r = await fetch(address, { method, cache: "no-store", headers: { Authorization: `Bearer ${token}`, ...(body === undefined ? { Accept: "application/json" } : { "Content-Type": "application/json" }) }, body });
            return { status: r.status, text: await r.text() };
        },
        { address: `https://${service}.${W.host}:${W.port}${target}`, method, body, token },
    );
};

/**
 * What somebody who is signed in to nothing is answered at an app's address
 * that holds a page (`tokens`): `asked`, what a script or a program gets;
 * `page`, what a browser opening the address gets, and where it is sent.
 */
const visitor = async () => {
    // (Asked as a browser asks: a page is stored compressed and is sent only to somebody who takes it so.)
    const asked = await ask(`tokens.${W.host}`, "/", { headers: { Accept: "application/json", "Accept-Encoding": "br, gzip" } });
    const page = await ask(`tokens.${W.host}`, "/", { headers: { Accept: "text/html", "Accept-Encoding": "br, gzip", "Sec-Fetch-Mode": "navigate", "Sec-Fetch-Dest": "document" } });
    return { asked: asked.status, page: page.status, to: page.headers.location ?? null, ...(asked.status === 200 ? {} : { words: asked.text.slice(0, 120) }) };
};
const visitorRefused = async (when) => {
    const v = await visitor();
    // (The faults: a chain that hands its apps' pages and answers to anybody; a refusal that still sends the page.)
    expect(v.asked === 401 && v.page === 302 && v.to, `${when}, a visitor who is signed in to nothing must be refused (401 to a request, the sign-in page for a browser): ${JSON.stringify(v)}`);
};
const visitorServed = async (when) => {
    const v = await visitor();
    // (The fault: the switch turned off and the node still refusing.)
    expect(v.page === 200 && v.asked !== 401, `${when}, a visitor who is signed in to nothing must be served the page: ${JSON.stringify(v)}`);
};
/** The switch at the Sign-up settings: what it shows the gate to be, read from the node. */
const gateSwitch = async () => {
    await openTab("Sign-up");
    const control = W.page.locator('[data-testid="visitor-gate"]:not([disabled])');
    await control.waitFor({ timeout: T });
    return control;
};
/** Presses the switch and waits for the page to say what the node now does. */
const turnGate = async (on) => {
    const control = await gateSwitch();
    same(await control.getAttribute("aria-checked"), on ? "false" : "true", `the switch before it is turned ${on ? "on" : "off"}`);
    await control.click();
    await W.page.waitForSelector(`[data-testid="visitor-gate"][aria-checked="${on}"]:not([disabled])`, { timeout: T });
    await W.page.waitForSelector('[data-testid="visitor-gate-said"]', { timeout: T });
};
/** The gate as x-http says it to the admin page. */
const gateAsked = async () => {
    const reply = await pageAskNode("x-http", "/identity_gate");
    expect(reply.status === 200, `x-http's answer to the admin page about the gate: ${reply.status} ${reply.text.slice(0, 120)}`);
    const said = JSON.parse(reply.text).required;
    expect(typeof said === "boolean", `x-http's answer about the gate is not one: ${reply.text.slice(0, 120)}`);
    return said;
};

const openTab = async (name) => {
    if (!W.page.url().includes("#/configuration")) {
        await W.page.goto(adminUrl("#/configuration"));
        await adminPages();
    }
    await W.page.getByRole("tab", { name, exact: true }).click();
};

/** One change at Service secrets or through the page's own client code, with one touch counted. */
const changed = async (what, run) => {
    const before = touches();
    await run();
    const after = touches();
    same({ create: after.create - before.create, get: after.get - before.get }, { create: 0, get: 1 }, `${what}: touches of the passkey`);
};

export const setSecret = async (label, value) => {
    await openTab("Service secrets");
    await changed(`set ${label}`, async () => {
        await W.page.click('[data-testid="secret-add"]');
        await W.page.fill('[data-testid="secret-name"]', label);
        await W.page.fill('[data-testid="secret-value"]', value);
        await W.page.click('[data-testid="secret-save"]');
        await W.page.waitForSelector('[data-testid="secret-said"]', { timeout: T });
        const said = (await W.page.locator('[data-testid="secret-said"]').innerText()).trim();
        if (said !== `${label} is set.`) {
            await W.page.keyboard.press("Escape");
            throw new Error(`the page said: ${said}`);
        }
        await W.page.waitForSelector(`[data-testid="secret-state-${label}"]:text-is("Set")`, { timeout: T });
    });
    const view = await vaultView();
    expect(view.secrets.includes(label), `${label} is not among the vault's secrets: ${JSON.stringify(view.secrets)}`);
};

export const removeSecret = async (label) => {
    await openTab("Service secrets");
    await changed(`remove ${label}`, async () => {
        await W.page.click(`[data-testid="secret-remove-${label}"]`);
        await W.page.waitForFunction(async (l) => !(await (await fetch("/vault", { credentials: "same-origin", cache: "no-store" })).json()).secrets.includes(l), label, { timeout: T });
    });
};

/**
 * THE FAUCET: the operator pays the miner's pot at Sign-up ("Pay the miner's pot"), `amount` of the network's
 * token from the producer's account, with ONE touch. Answers what the page says the pot holds before and after
 * (the mining service's own word, which the page reads), and `pushed`: the body of every transaction the page
 * pushed for it, as the page sent it (`claimOfPushed` reads one).
 */
export const payMinerPot = async (amount) => {
    await openTab("Sign-up");
    await W.page.waitForSelector('[data-testid="miner-pot-pay"]:not([disabled])', { timeout: T });
    const holds = async () => (await W.page.locator('[data-testid="miner-pot-holds"]').innerText()).trim();
    const before = await holds();
    const pushed = [];
    const push = (r) => r.method() === "POST" && new URL(r.url()).pathname === "/push_transaction" && pushed.push(r.postDataBuffer());
    W.page.on("request", push);
    try {
        await changed(`pay ${amount} to the miner's pot`, async () => {
            await W.page.fill('[data-testid="miner-pot-amount"]', String(amount));
            await W.page.click('[data-testid="miner-pot-pay"]');
            try {
                await W.page.waitForSelector('[data-testid="miner-pot-said"]:text-is("The pot is paid.")', { timeout: 120000 });
            } catch (e) {
                throw new Error(`the page said: ${(await W.page.locator('[data-testid="miner-pot-said"]').innerText().catch(() => "")) || e.message}`);
            }
        });
    } finally {
        W.page.off("request", push);
    }
    // (The page asks the mining service again every few seconds, and at once after the payment.)
    let after = await holds();
    for (const until = Date.now() + 30000; Date.now() < until && after === before; ) {
        await pause(500);
        after = await holds();
    }
    return { before, after, pushed };
};

/**
 * THE PRODUCER ACCOUNT's block at Sign-up (the hand-over), driven for a walk that has the person's half elsewhere:
 * `producerStanding()` what the page reads from the chain ("held", "handed-over", "other") and says of it;
 * the hand-over itself goes by "Take" and a return with keys and their proofs (`heldKey`, `provenBlock`).
 */
export const producerStanding = async () => {
    await openTab("Sign-up");
    const block = W.page.locator('[data-testid="producer-account"]');
    await block.waitFor({ timeout: T });
    return { standing: await block.getAttribute("data-standing"), said: (await W.page.locator('[data-testid="producer-standing"]').innerText()).trim() };
};
/** From here on the operator's tab reaches the network's sign-in page (until now it was kept from it, and counted). */
export const letSignInThrough = () => W.context.unroute(W.signInPage, W.signInKept);
/** The chain's id, as the chain says it to a page (64 hex digits). */
export const chainId = async () => {
    const said = String(JSON.parse((await askChain(`transact.${W.host}`, "/common/chainid")).text)).toLowerCase();
    expect(/^[0-9a-f]{64}$/.test(said), `the chain's id: ${said.slice(0, 100)}`);
    return said;
};
const K1_ORDER = BigInt("0xfffffffffffffffffffffffffffffffebaaedce6af48a03bbfd25e8cd0364141");
/**
 * A secp256k1 key of a walk's own that SOMEBODY HOLDS (the walk), as the network's Vault writes one (DER, the point
 * compressed, lowercase hex), its proof for a request (its signature over
 * SHA-256("psibase handover v1" 00 chain-id len account len state), r then s, s in the lower half, lowercase hex),
 * and its private half as a key file's text. Worked out here apart from the pages and the node.
 */
export const heldKey = () => {
    const pair = generateKeyPairSync("ec", { namedCurve: "secp256k1" });
    const jwk = pair.publicKey.export({ format: "jwk" });
    const x = Buffer.from(jwk.x, "base64url"), y = Buffer.from(jwk.y, "base64url");
    const key = Buffer.concat([Buffer.from("3036301006072a8648ce3d020106052b8104000a032200", "hex"), Buffer.from([2 | (y.at(-1) & 1)]), x]).toString("hex");
    const proof = (chain, account, state) => {
        const signed = Buffer.concat([Buffer.from("psibase handover v1"), Buffer.from([0]), Buffer.from(chain, "hex"), Buffer.from([account.length]), Buffer.from(account), Buffer.from([state.length]), Buffer.from(state)]);
        // (`sign` hashes what it is given with SHA-256: the signature is over the digest itself.)
        const rs = sign("sha256", signed, { key: pair.privateKey, dsaEncoding: "ieee-p1363" });
        let low = BigInt(`0x${rs.subarray(32).toString("hex")}`);
        if (low > K1_ORDER / 2n) low = K1_ORDER - low;
        return rs.subarray(0, 32).toString("hex") + low.toString(16).padStart(64, "0");
    };
    // (The key file, as the Vault's "Export signing key" writes one: PKCS#8 whose public key is the COMPRESSED point.
    // The command line claims the public key in the form it finds in the file, and the chain holds the compressed one.)
    const pem = () => {
        const der = Buffer.concat([
            Buffer.from("30640201003010" + "06072a8648ce3d0201" + "06052b8104000a" + "044d304b020101" + "0420", "hex"),
            Buffer.from(pair.privateKey.export({ format: "jwk" }).d, "base64url"),
            Buffer.from("a124032200", "hex"),
            Buffer.from(key.slice(46), "hex"),
        ]);
        return `-----BEGIN PRIVATE KEY-----\n${der.toString("base64").match(/.{1,64}/g).join("\n")}\n-----END PRIVATE KEY-----\n`;
    };
    return { key, proof, pem };
};
/** The block a return carries: two keys and each one's proof (`by`: whose proofs they are, where not their own). */
export const provenBlock = (chain, account, state, owner, active, by = { owner, active }) =>
    JSON.stringify({ account, owner: { key: owner.key, seq: "0" }, active: { key: active.key, seq: "0" }, proof: { owner: by.owner.proof(chain, account, state), active: by.active.proof(chain, account, state) } });

/** `prepare` and `activate` have no control on the page yet: the page's own session and a touch through the page's own passkey, sent as the page's client code sends them. */
const labelled = async (method, label) => {
    await changed(`${method} ${label}`, async () => {
        const answer = await W.page.evaluate(
            async ({ method, label }) => {
                const b64 = (bytes) => btoa(String.fromCharCode(...new Uint8Array(bytes))).replace(/\+/g, "-").replace(/\//g, "_").replace(/=+$/, "");
                const un = (text) => Uint8Array.from(atob(text.replace(/-/g, "+").replace(/_/g, "/")), (c) => c.charCodeAt(0));
                const post = (path, body) => fetch(path, { method: "POST", credentials: "same-origin", headers: { "Content-Type": "application/json" }, body: JSON.stringify(body) });
                const c = await (await post("/vault/challenge", {})).json();
                const used = await navigator.credentials.get({
                    publicKey: { challenge: un(c.nonce), rpId: c.rpId, allowCredentials: [{ type: "public-key", id: un(c.credentialId) }], userVerification: "required", extensions: { prf: { eval: { first: new TextEncoder().encode("psibase node vault v1") } } } },
                });
                const prf = new Uint8Array(used.getClientExtensionResults().prf.results.first);
                // The unlock secret and its box, as src/lib/vault-box.ts makes them (rust/node/psinode/VAULT.md, section 2)
                const text = (s) => new TextEncoder().encode(s);
                const hkdf = async (ikm, salt, info) => new Uint8Array(await crypto.subtle.deriveBits({ name: "HKDF", hash: "SHA-256", salt, info }, await crypto.subtle.importKey("raw", ikm, "HKDF", false, ["deriveBits"]), 256));
                const secret = await hkdf(prf, new Uint8Array(), text("psibase node vault unlock v1"));
                const to = un(c.publicKey);
                const nonce = un(c.nonce);
                const pair = await crypto.subtle.generateKey({ name: "ECDH", namedCurve: "P-256" }, true, ["deriveBits"]);
                const mine = new Uint8Array(await crypto.subtle.exportKey("raw", pair.publicKey));
                const theirs = await crypto.subtle.importKey("raw", to, { name: "ECDH", namedCurve: "P-256" }, false, []);
                const shared = new Uint8Array(await crypto.subtle.deriveBits({ name: "ECDH", public: theirs }, pair.privateKey, 256));
                const purpose = text("psibase node vault unlock box v1");
                const info = new Uint8Array([...purpose, ...mine, ...to]);
                const key = await crypto.subtle.importKey("raw", await hkdf(shared, nonce, info), "AES-GCM", false, ["encrypt"]);
                const iv = crypto.getRandomValues(new Uint8Array(12));
                const sealed = new Uint8Array(await crypto.subtle.encrypt({ name: "AES-GCM", iv, additionalData: nonce }, key, secret));
                const box = new Uint8Array([...mine, ...iv, ...sealed]);
                const reply = await post(`/vault/${method}`, { label, touch: { nonce: c.nonce, box: b64(box) } });
                return { status: reply.status, text: await reply.text() };
            },
            { method, label },
        );
        expect(answer.status === 200, `${method} ${label}: ${answer.status} ${answer.text}`);
    });
};
export const prepare = (label) => labelled("prepare", label);
export const activate = (label) => labelled("activate", label);

/** Locks the node's vault from the admin's session: the node answers only x-admin again. */
export const lock = async () => {
    const answer = await W.page.evaluate(async () => {
        const r = await fetch("/vault/lock", { method: "POST", credentials: "same-origin", headers: { "Content-Type": "application/json" }, body: "{}" });
        return r.status;
    });
    expect(answer === 200, `lock: ${answer}`);
    await W.page.waitForSelector('[data-testid="admin-login-sign-in"]', { timeout: T });
};

/** Signs in with the passkey at the sign-in screen, which unlocks the vault: one touch. */
export const unlock = async () => {
    await W.page.goto(adminUrl());
    await W.page.waitForSelector('[data-testid="admin-login-sign-in"]', { timeout: T });
    const before = touches();
    await W.page.click('button:has-text("Sign in with your passkey")');
    await adminPages();
    const after = touches();
    same({ create: after.create - before.create, get: after.get - before.get }, { create: 0, get: 1 }, "the sign-in that unlocks: touches of the passkey");
    same((await vaultView()).state, "unlocked", "the vault after the sign-in");
};

/** Stops the node by its PID (and the proxy of BEHIND_PROXY by its own), closes the browser, and removes the chain directory (unless it is to be kept). */
export const close = async ({ keep = false } = {}) => {
    if (!W) return;
    await W.browser?.close().catch(() => undefined);
    if (keep) return;
    await stopNode();
    // (BEHIND_PROXY: after the node, as a server's proxy outlives its node. Nothing where there is none.)
    await stopProxy();
    if (W.madeDir) fs.rmSync(W.chainDir, { recursive: true, force: true });
};

// (The command line trusts the CA it is told of, `--ca` or PSIBASE_CA, a directory or the file; on macOS it does not
// read SSL_CERT_FILE. A walk that starts part 1 from its own script (partOne({ ca })) has no PSIBASE_CA of its own.)
const cli = (args, input) =>
    execFileSync(W.tools.psibase, [...args, "-a", `https://${W.host}:${W.port}/`], { input, encoding: "utf8", stdio: ["pipe", "pipe", "pipe"], env: { ...process.env, SSL_CERT_FILE: W.caCert, PSIBASE_CA: W.caCert }, timeout: 120000 });
const cliRefused = (args, input) => {
    try {
        cli(args, input);
        return undefined;
    } catch (e) {
        return `${e.stdout ?? ""}${e.stderr ?? ""}`.trim() || String(e.message);
    }
};

/** For a walk that goes on from this one in the same process (production-join.mjs): this walk's state, its steps and its checks. */
export const walk = () => W;
export { step, results, expect, same, pause };

/**
 * WEBKIT UNDER PLAYWRIGHT ONLY, as Home's safari-walk.mjs has it (this is that walk's `firstContact`, word for word):
 * the browser is told to accept the node's certificate (`ignoreHTTPSErrors`), and WebKit under Playwright does not
 * extend that to a SHARED WORKER's first contact with a host. The host of client plugins runs in a shared worker, so
 * on a fresh network name its first requests have no answer ("Load failed"; seen as Home saying "The App Store could
 * not be read just now" for the producer, 2026-12-15). Here a request of the worker's that has no answer has a
 * document of the same origin ask that host once, and is made again. A browser that trusts the certificate never
 * takes this path; nothing of it is in the product.
 */
const firstContact = async (context) => {
    const inWorker = () => {
        const channel = new BroadcastChannel("walk-first-contact");
        const waiting = new Map();
        let n = 0;
        channel.onmessage = (e) => waiting.get(e.data?.done)?.();
        // (The host's socket, which the worker opens later: its host is asked now. And what becomes of each socket is said.)
        channel.postMessage({ ask: ++n, origin: self.location.origin.replace("//supervisor.", "//x-events.") });
        const Socket = self.WebSocket;
        self.WebSocket = class extends Socket {
            constructor(...args) {
                super(...args);
                this.addEventListener("error", () => channel.postMessage({ note: `the worker's socket to ${args[0]} failed` }));
            }
        };
        const real = self.fetch;
        self.fetch = async (...args) => {
            try {
                return await real(...args);
            } catch (e) {
                // (A request that failed, and not one the node refused: it has no answer at all.)
                const url = String(args[0]?.url ?? args[0]);
                const origin = new URL(url, self.location.href).origin;
                const mine = ++n;
                await new Promise((done) => {
                    waiting.set(mine, done);
                    setTimeout(done, 5000);
                    channel.postMessage({ ask: mine, origin });
                });
                waiting.delete(mine);
                return real(...args).catch((again) => {
                    channel.postMessage({ note: `a request of the worker's failed again after a document asked its host: ${url.slice(0, 100)} (${again.message})` });
                    throw again;
                });
            }
        };
    };
    await context.route(/\/assets\/worker-[^/]*\.js$/, async (route) => {
        const response = await route.fetch();
        await route.fulfill({ response, body: `(${inWorker})();\n${await response.text()}` });
    });
    await context.addInitScript(() => {
        if (!location.host.startsWith("supervisor.")) return;
        const channel = new BroadcastChannel("walk-first-contact");
        channel.onmessage = async (e) => {
            if (e.data?.note) console.warn(`walk: ${e.data.note}`);
            if (!e.data?.ask) return;
            // (The events host is reached by a socket: a socket of the document's own is what lets the worker's through.)
            if (new URL(e.data.origin).host.startsWith("x-events."))
                await new Promise((done) => {
                    try {
                        const socket = new WebSocket(`${e.data.origin.replace("https:", "wss:")}/subscribe`);
                        socket.onopen = () => (socket.close(), done());
                        socket.onerror = done;
                        setTimeout(done, 4000);
                    } catch {
                        done();
                    }
                });
            // (A SYNCHRONOUS request: the worker reaches the host after this one, and not after a `fetch`. Seen, not explained.)
            let how;
            try {
                const ask = new XMLHttpRequest();
                ask.open("GET", `${e.data.origin}/common/chainid`, false);
                ask.send();
                how = `answered ${ask.status}`;
            } catch (x) {
                how = `could not be asked: ${x.message}`;
            }
            if (!how.startsWith("answered")) console.warn(`walk: ${e.data.origin} asked by a document for the worker: ${how}`);
            channel.postMessage({ done: e.data.ask });
        };
    });
};

export const partOne = async (options = {}) => {
    // (The reader of the chain's head, before a chain is made for it: where it is not there, nothing is made or started.)
    await headReader();
    const { chromium } = await import(process.env.PLAYWRIGHT_CORE ?? "playwright-core");
    const build = path.resolve(options.build);
    const set = options.packageSet ?? "prod";
    // (Read from the environment here too, so that a tool that calls `partOne` passes them on by doing nothing.)
    const signupGift = options.signupGift ?? (process.env.SIGNUP_GIFT || undefined);
    const signupFunds = options.signupFunds ?? (process.env.SIGNUP_FUNDS || undefined);
    const madeDir = !options.chainDir;
    const chainDir = options.chainDir ? path.resolve(options.chainDir) : fs.mkdtempSync(path.join(os.tmpdir(), "vault1213-chain-"));
    fs.mkdirSync(chainDir, { recursive: true });
    expect(fs.readdirSync(chainDir).length === 0, `${chainDir} is not empty: every walk gets a new directory`);
    const host = options.host ?? "vault1213.localhost";
    const ca = options.ca;
    expect(ca && fs.existsSync(path.join(ca, "ca.pem")), `PSIBASE_CA must name a CA's directory, and its certificate is not there (${ca ? path.join(ca, "ca.pem") : "PSIBASE_CA is not set"}): there is no default`);
    const password = options.password ?? "walk-one-time-password-1213";
    const node = options.node ?? path.join(build, "rust/rust-node-target/release/psinode-rs");
    const tls = hostCertificate(chainDir, host, ca);
    // (For a walk that reads everything the node writes: every logger of the node at this filter, set as an operator
    // sets one, in the node's config file before its first start. production-secret.mjs.)
    if (options.logFilter) fs.writeFileSync(path.join(chainDir, "config"), `# (the line a node writes for itself: where its packages are)\nmount    = $PSIBASE_DATADIR/packages\n\n[logger.stderr]\ntype   = console\nfilter = ${options.logFilter}\nformat = [{TimeStamp}] [{Severity}]{?: [{Service}]}{?: [{RemoteEndpoint}]}: {Message}{?: {TransactionId}}{?: {BlockId}}{?RequestMethod:: {RequestMethod} {RequestHost}{RequestTarget}{?: {ResponseStatus}{?: {ResponseBytes}}}}{?: {ResponseTime} µs}{Indent:4:{TraceConsole}}\n`);
    W = {
        build,
        set,
        host,
        port: Number(options.port),
        chainDir,
        madeDir,
        socket: path.join(chainDir, "socket"),
        caCert: path.join(ca, "ca.pem"),
        password,
        touched: { create: 0, get: 0 },
        tools: { psibase: path.join(build, "rust/release/psibase"), packages: path.join(build, "share/psibase/packages"), psicl: fs.existsSync(path.join(build, "rust/release/psicl")) ? path.join(build, "rust/release/psicl") : null },
        producer: options.producer ?? "prod",
        sentAway: 0,
    };
    // THE COMMAND LINE A PERSON STARTS A NODE WITH. No --insecure-test-mode,
    // no --key, no --producer (the admin page names the producer); the one-time
    // password is in the environment and nowhere else.
    W.commandLine = [node, chainDir, "--host", host, "--listen", `https://127.0.0.1:${W.port}`, "--listen", W.socket, "--tls-cert", tls.cert, "--tls-key", tls.key, ...(options.extraArgs ?? [])];
    // BEHIND_PROXY: THE COMMAND LINE OF A NODE THAT A PROXY SERVES TLS FOR. Its name and its UNIX socket, and nothing
    // else: no listener on a port, no certificate and no key of its own. The certificate is the proxy's to serve,
    // on the walk's https port (`startProxy`).
    if (options.behindProxy) {
        W.proxy = { cert: tls.cert, key: tls.key };
        W.commandLine = [node, chainDir, "--host", host, "--listen", W.socket, ...(options.extraArgs ?? [])];
    }
    W.env = { ...process.env, PSIBASE_ADMIN_ENROLL_PASSWORD: password, PSINODE_RS_PREFIX: build };
    delete W.env.PSINODE_DEV_VAULT_SECRET;
    if (W.proxy) await startProxy();
    await startNode();
    console.log(`node: pid ${W.pid}, ${W.commandLine.join(" ")}`);
    if (W.proxy) console.log(`proxy: pid ${W.proxy.pid}, ${W.proxy.commandLine.join(" ")}`);
    // (A fault of the walk's own that nothing catches ends the process: the node it started is not left running.)
    for (const kind of ["uncaughtException", "unhandledRejection"])
        process.once(kind, (e) => {
            console.log(`FAIL the walk itself stopped: ${e?.stack ?? e}`);
            try {
                if (W.pid) process.kill(W.pid, "SIGTERM");
            } catch {
                /* gone */
            }
            // (Nor the proxy in front of it.)
            try {
                if (W.proxy?.pid) process.kill(W.proxy.pid, "SIGTERM");
            } catch {
                /* gone */
            }
            process.exit(1);
        });

    // A PROGRAM ON THE NODE'S OWN MACHINE WITH NO SESSION IS NOBODY: over the
    // UNIX socket and from 127.0.0.1 every admin route is refused, and the
    // state says the visitor is not let in. (The fault: the socket's or
    // loopback's being an admin, which is a test node's rule, on a node
    // that is not one.)
    const noAdminWithoutSession = async (when) => {
        const admin = `x-admin.${host}`;
        for (const [name, way] of [["the socket", askSocket], ["127.0.0.1", ask]]) {
            const state = await way(admin, "/admin-login/state");
            same([state.status, JSON.parse(state.text).authorized], [200, false], `${when}, ${name}: /admin-login/state's authorized`);
            for (const target of ["/config", "/native/admin/keys", "/native/admin/status", "/native/admin/perf"]) same((await way(admin, target)).status, 401, `${when}, ${name}: GET ${target}`);
            same((await way(admin, "/config", { method: "PUT", headers: { "Content-Type": "application/json" }, body: "{}" })).status, 401, `${when}, ${name}: PUT /config`);
        }
    };
    const lockedAnswers = async (when) => {
        // (The fault: a node with no key serving a chain's hosts, or part of a page.)
        const front = await ask(host, "/", { headers: { Accept: "text/html", "Sec-Fetch-Dest": "document" } });
        same([front.status, front.headers.location], [302, `https://x-admin.${host}:${W.port}/`], `${when}: the front page`);
        const www = await ask(`www.${host}`, "/", { headers: { Accept: "text/html", "Sec-Fetch-Dest": "document" } });
        same(www.status, 302, `${when}: www's front page`);
        for (const [name, target] of [
            [`tokens.${host}`, "/"],
            [`x-signup.${host}`, "/status"],
            [`x-peers.${host}`, "/peers"],
            [host, "/common/tapos/head"],
            [`home.${host}`, "/"],
        ]) {
            const reply = await ask(name, target, { headers: { Accept: "application/json" } });
            same(reply.status, 503, `${when}: ${name}${target}`);
        }
        same((await ask(`x-admin.${host}`, "/admin-login/state")).status, 200, `${when}: x-admin's own host`);
        await noAdminWithoutSession(when);
        same((await askSocket(`tokens.${host}`, "/")).status, 503, `${when}: another host over the socket`);
    };

    await step("before anybody signs in the node answers x-admin's host and no other; its front page goes to x-admin", () => lockedAnswers("before the vault is made"));

    const exe = process.env.CHROME ?? path.join(os.homedir(), "Library/Caches/ms-playwright/chromium-1255/chrome-mac-arm64", "Google Chrome for Testing.app/Contents/MacOS/Google Chrome for Testing");
    // WALK_BROWSER=webkit: the same walk in WebKit, with a software passkey in place of a virtual device (which
    // WebKit has none of: packages/user/Vault/e2e/soft-passkey.mjs, where every walk takes it from). WebKit cannot be told
    // one CA's key: there the node's certificate is not checked by the browser (the walk's own requests still are).
    if (process.env.WALK_BROWSER === "webkit") {
        const { webkit } = await import(process.env.PLAYWRIGHT_CORE ?? "playwright-core");
        W.browser = await webkit.launch({ headless: true });
        W.context = await W.browser.newContext({ ignoreHTTPSErrors: true });
        W.soft = await (await import("../../../../user/Vault/e2e/soft-passkey.mjs")).softPasskeys(W.context, { prf: true });
        // (Playwright's WebKit only, and not the product: see `firstContact`.)
        await firstContact(W.context);
        // (What the pages asked of the passkey is the software device's own record there.)
        Object.defineProperty(W, "touched", {
            configurable: true,
            get: () => ({ create: W.soft.asked.filter((a) => a.op === "create").length, get: W.soft.asked.filter((a) => a.op === "get").length }),
        });
    } else {
        W.browser = await chromium.launch({ executablePath: exe, headless: true, args: trustOnly(ca) });
        W.context = await W.browser.newContext();
    }
    await W.context.exposeBinding("__walkTouched", (_source, kind) => {
        W.touched[kind] += 1;
    });
    await W.context.addInitScript(() => {
        const c = navigator.credentials;
        if (!c || c.__walk) return;
        const create = c.create.bind(c);
        const get = c.get.bind(c);
        c.create = (o) => (window.__walkTouched("create"), create(o));
        c.get = (o) => (window.__walkTouched("get"), get(o));
        c.__walk = true;
    });
    // (On a node with a chain the admin pages' menu sends a visitor who is not signed in as a chain account to the chain's sign-in page: kept, and counted.)
    W.signInPage = (url) => url.host === `supervisor.${host}:${W.port}` && url.pathname === "/sign-in.html";
    W.signInKept = (route) => {
        W.sentAway += 1;
        return route.fulfill({ status: 204, body: "" });
    };
    await W.context.route(W.signInPage, W.signInKept);
    // (A browser far from the node: DELAY_MS. The handler before it, above, still sees its requests.)
    const delay = Number(options.delayMs ?? 0);
    if (delay > 0) await W.context.route("**/*", async (route) => (await new Promise((sent) => setTimeout(sent, delay)), route.fallback().catch(() => undefined)));
    W.page = await W.context.newPage();
    W.page.setDefaultTimeout(T);
    // (Where the page went, for `keepWhatThePageShowed`: its addresses are in the fragment.)
    W.page.on("framenavigated", (frame) => frame === W.page.mainFrame() && W.seen?.console.push(`${new Date().toISOString().slice(11, 23)} [went to] ${frame.url()}`));
    // (For `keepWhatThePageShowed`.)
    W.seen = { console: [], requests: [] };
    const at = () => new Date().toISOString().slice(11, 23);
    W.page.on("console", (m) => W.seen.console.push(`${at()} [${m.type()}] ${m.text().slice(0, 500)}`));
    W.page.on("pageerror", (e) => W.seen.console.push(`${at()} [page error] ${String(e?.message ?? e).slice(0, 500)}`));
    W.page.on("requestfailed", (r) => W.seen.requests.push(`${at()} failed: ${r.method()} ${r.url().slice(0, 200)} (${r.failure()?.errorText ?? "no reason"})`));
    W.page.on("response", (r) => {
        if (r.status() >= 400) W.seen.requests.push(`${at()} ${r.status()}: ${r.request().method()} ${r.url().slice(0, 200)}`);
    });
    if (!W.soft) {
        W.cdp = await W.context.newCDPSession(W.page);
        await W.cdp.send("WebAuthn.enable");
        const { authenticatorId } = await W.cdp.send("WebAuthn.addVirtualAuthenticator", {
            options: { protocol: "ctap2", ctap2Version: "ctap2_1", transport: "internal", hasResidentKey: true, hasUserVerification: true, isUserVerified: true, automaticPresenceSimulation: true, hasPrf: true },
        });
        W.authenticatorId = authenticatorId;
    }

    await step("a visitor to the network's own address lands on the admin page's enrolment, and nothing else is drawn", async () => {
        await W.page.goto(`https://${host}:${W.port}/`);
        await W.page.waitForSelector('[data-testid="admin-login-enroll"]', { timeout: T });
        expect(new URL(W.page.url()).host === `x-admin.${host}:${W.port}`, `the page is at ${W.page.url()}`);
        // (The fault: the admin pages' shell drawn before the vault is unlocked.)
        same(await W.page.locator('[data-sidebar="sidebar"], [data-slot="sidebar"], [role="tablist"]').count(), 0, "elements of the admin pages");
    });

    // ON A PHONE'S WIDTH (390), each screen of the set-up as it is drawn: a picture where SHOTS names a directory,
    // and whether the page is wider than the window. `hold`: what must be so of the screen at that width.
    const narrowSaid = (W.narrow = []);
    const narrow = async (name, hold) => {
        const was = W.page.viewportSize() ?? { width: 1280, height: 720 };
        await W.page.setViewportSize({ width: 390, height: 844 });
        await W.page.waitForTimeout(400);
        try {
            if (process.env.SHOTS) await W.page.screenshot({ path: `${process.env.SHOTS}/narrow-${name}.png`, fullPage: true }).catch(() => undefined);
            const wide = await W.page.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth);
            if (wide > 1) narrowSaid.push(`${name}: the page is ${wide}px wider than a 390px window`);
            if (hold) await hold();
        } finally {
            await W.page.setViewportSize(was);
            await W.page.waitForTimeout(200);
        }
    };

    await step("the one-time password enrols the passkey and unlocks the node with ONE touch", async () => {
        await narrow("1-enrol");
        // THE ONE-TIME PASSWORD'S FIELD IS A ONE-TIME CODE'S TO A BROWSER, with no user name beside it.
        // (The fault: a password field, which a browser offers to save: a password that this form uses up.)
        const field = await W.page.locator("#admin-login-password").evaluate((input) => ({ type: input.type, autocomplete: input.autocomplete, others: [...input.form.querySelectorAll("input")].length - 1, masked: getComputedStyle(input).webkitTextSecurity }));
        same(field, { type: "text", autocomplete: "one-time-code", others: 0, masked: "disc" }, "the one-time password's field");
        await W.page.fill("#admin-login-password", password);
        await W.page.click('button:has-text("Enrol a passkey")');
        // ON A NODE WITH NO CHAIN THE ADMIN LANDS ON THE CHOICE, "Create network" or "Join network", and not on the
        // admin pages with a warning that there is no chain.
        // (The fault, met by hand in Safari on 2026-12-15: the dashboard and "No chain running", for an admin who
        // had just enrolled on a node with no chain.)
        const landed = async (how) => {
            await W.page.waitForSelector('[data-sidebar="sidebar"], [data-slot="sidebar"], :text("Create network")', { timeout: T });
            // (Where the page settles: a redirect that comes a moment after the first picture is the landing too.)
            await W.page.waitForTimeout(1500);
            const choice = await W.page.locator(':text("Create network")').first().isVisible().catch(() => false);
            const words = (await W.page.locator("body").innerText()).replace(/\s+/g, " ").trim().slice(0, 160);
            expect(choice && new URL(W.page.url()).hash === "#/setup", `${how}, the admin is at ${W.page.url()} and the page says: ${words}`);
        };
        await landed("after the enrolment, from the node's own address");
        // AND WHATEVER ADDRESS THE BROWSER CAME WITH: one it kept from a chain that ran at this address before (the
        // dashboard's, as a browser restores a tab or completes an address), loaded on the node that has no chain.
        await W.page.goto(adminUrl("#/dashboard"));
        await W.page.reload();
        await landed("with the dashboard's address, kept from an earlier chain at this address");
        // (The fault: the passkey asked twice, once to be made and once more to unlock.)
        same(touches(), { create: 1, get: 0 }, "touches of the passkey");
        const view = await vaultView();
        same([view.state, view.development], ["unlocked", false], "the vault");
        // Unlocked, a program on this machine with no session is still nobody
        await noAdminWithoutSession("after enrolment and unlock");
        expect(Array.isArray(view.admins) && view.admins.length === 1 && view.admins[0].sealed === true, `the vault's admins: ${JSON.stringify(view.admins)}`);
    });

    await step(`Create: a chain of the ${set === "dev" ? "Development" : "Production"} set is booted from the page, with no key chosen or typed for its blocks`, async () => {
        /** What is wrong on a screen of Create that does not stop the boot: said when the step ends, and fails it. */
        const createSaid = [];
        if (!W.page.url().includes("#/setup")) await W.page.goto(adminUrl("#/setup"));
        await W.page.waitForSelector(':text("Create network")', { timeout: T });
        await narrow("2-mode");
        await W.page.click(':text("Create network")');
        await W.page.waitForSelector('button:has(h2:text-is("Production"))', { timeout: T });
        // THE BOOT TEMPLATE'S CARDS ON A NARROW WINDOW, one under another: each is as tall as what it says, and
        // none lies over the next or over the Back/Continue row.
        // (The fault: cards that take no height of their own in a column, their text drawn over what follows.)
        await narrow("3-template", async () => {
            const drawn = await W.page.evaluate(() => {
                const box = (el) => (({ top, bottom, left, right }) => ({ top, bottom, left, right }))(el.getBoundingClientRect());
                const cards = [...document.querySelectorAll("button")].filter((b) => b.querySelector("h2"));
                return { cards: cards.map((c) => ({ title: c.querySelector("h2").textContent, ...box(c), needs: c.scrollHeight, has: c.clientHeight })), row: ((row) => (row ? box(row) : null))(document.querySelector('[data-testid="setup-buttons"]')) };
            });
            expect(drawn.cards.length >= 2, `the template's cards: ${JSON.stringify(drawn.cards)}`);
            const over = (a, b) => a.bottom > b.top + 1 && a.top < b.bottom - 1 && a.right > b.left + 1 && a.left < b.right - 1;
            for (const [i, card] of drawn.cards.entries()) {
                expect(card.has + 1 >= card.needs && card.bottom - card.top > 60, `at 390px the card "${card.title}" is ${Math.round(card.bottom - card.top)}px tall and its text needs ${card.needs}px`);
                for (const next of drawn.cards.slice(i + 1)) expect(!over(card, next), `at 390px the card "${card.title}" lies over "${next.title}"`);
                expect(drawn.row && !over(card, drawn.row), `at 390px the card "${card.title}" lies over the Back/Continue row`);
            }
        });
        await W.page.click(`button:has(h2:text-is("${set === "dev" ? "Development" : "Production"}"))`);
        await W.page.waitForSelector('[data-testid="create-producer"]', { timeout: T });
        await narrow("4-producer-name");
        // A NAME BEING MADE IS NOT A SIGN-IN: the field tells the browser to offer nothing it has saved.
        // (The fault, met by hand in Safari on 2026-12-15: the saved-passwords list offered over the producer's name.)
        const nameField = await W.page.locator('[data-testid="create-producer"]').evaluate((input) => input.getAttribute("autocomplete"));
        if (nameField !== "off") createSaid.push(`the producer-name field's autocomplete is ${JSON.stringify(nameField)}, expected "off"`);
        // (And nothing a password manager reads as a sign-in's: no `name`, no id, an example as the placeholder. gofractally/psibase#2553.)
        const nameSays = await W.page.locator('[data-testid="create-producer"]').evaluate((input) => [input.hasAttribute("name"), input.id, input.placeholder, input.getAttribute("data-form-type")]);
        if (JSON.stringify(nameSays) !== JSON.stringify([false, "", "prod", "other"])) createSaid.push(`the producer-name field says ${JSON.stringify(nameSays)} of itself (name?, id, placeholder, data-form-type), expected [false,"","prod","other"]`);
        // A PRODUCER NAME THE NETWORK RESERVES IS REFUSED BEFORE ANYTHING IS SENT.
        // (The fault: the boot sent with such a name, which stops in its last
        // step and leaves a chain that cannot be finished.)
        await W.page.fill('[data-testid="create-producer"]', "admin");
        await W.page.click('[data-testid="setup-buttons"] button:has-text("Continue")');
        await W.page.click('[data-testid="setup-buttons"] button:has-text("Boot")');
        const refusal = (await W.page.locator('[data-testid="producer-name-refused"]').innerText({ timeout: T })).trim();
        expect(/^admin is a name this network reserves/.test(refusal), `the page said: ${refusal}`);
        same(JSON.parse((await pageGet("/config")).text).producer, "", "the node's producer name after the refusal");
        same(JSON.parse((await pageGet("/native/admin/status")).text).includes("needgenesis"), true, "the node still has no chain after the refusal");
        await W.page.click('[data-testid="setup-buttons"] button:has-text("Back")');
        await W.page.fill('[data-testid="create-producer"]', W.producer);
        await W.page.click('[data-testid="setup-buttons"] button:has-text("Continue")');
        await W.page.waitForSelector('[data-testid="setup-buttons"] button:has-text("Boot")', { timeout: T });
        // THE REFUSAL WAS OF THE NAME THAT WAS REFUSED: with another name chosen, it is not said any more.
        // (The fault: "admin is a name this network reserves" shown over a summary that names another producer.)
        same(await W.page.locator('[data-testid="producer-name-refused"]').count(), 0, `the refusal of "admin", shown after the name was changed to ${W.producer}`);
        await narrow("5-confirm");
        // THE SIGN-UP CHOICES ARE ON THIS SCREEN, FILLED IN, and "Boot" is its one button: nothing has to be typed
        // and nothing more pressed. The line under them says how many new people the first payment is enough for.
        // (The faults, met by hand on 2026-12-15: the gift and the payments fixed by the boot, to be changed
        // afterwards at a settings page in an order a person had to be told; fields that push "Boot" off the screen.)
        const fields = async () => ({ gift: await W.page.locator('[data-testid="create-gift"]').inputValue(), fund: await W.page.locator('[data-testid="create-fund"]').inputValue(), pot: await W.page.locator('[data-testid="create-pot"]').inputValue() });
        const line = async () => (await W.page.locator('[data-testid="create-signup-covers"]').innerText({ timeout: T })).replace(/\s+/g, " ").trim();
        await W.page.waitForSelector('[data-testid="create-gift"]', { timeout: T });
        same(await fields(), { gift: "100", fund: "100000", pot: "1000000" }, "the sign-up choices as the summary starts");
        same(await line(), "Enough for about 909 new people.", "the line under the sign-up choices, as the summary starts");
        const typed = { gift: options.createGift, fund: options.createFund, pot: options.createPot };
        if (Object.values(typed).some((v) => v !== undefined)) {
            // WHAT CANNOT BE PAID IS REFUSED IN WORDS THAT NAME THE LIMIT, and nothing is sent.
            // (The fault: a boot sent that pays more than the producer's account holds: it stops in its last step
            // and leaves a chain that cannot be finished.)
            await W.page.fill('[data-testid="create-fund"]', "497500000");
            same((await W.page.locator('[data-testid="create-signup-refused"]').innerText({ timeout: T })).trim(), "The sign-up account and the miner's pot together can be paid 498,000,000 psi at most: your account starts with 500,000,000 psi and pays both.", "the refusal of payments the producer's account cannot make");
            await W.page.click('[data-testid="setup-buttons"] button:has-text("Boot")');
            await W.page.waitForTimeout(1500);
            expect(await W.page.locator('[data-testid="setup-buttons"] button:has-text("Boot")').isVisible(), "Boot went on with payments the page had refused");
            same(JSON.parse((await pageGet("/native/admin/status")).text).includes("needgenesis"), true, "the node still has no chain after the refusal of the payments");
            await W.page.fill('[data-testid="create-fund"]', "100000");
            await W.page.fill('[data-testid="create-gift"]', "ten");
            same((await W.page.locator('[data-testid="create-signup-refused"]').innerText({ timeout: T })).trim(), 'Gift to each new person: "ten" is not an amount. Use digits only, such as 100 or 2.5.', "the refusal of a gift that is not an amount");
            // A payment too small for anybody is allowed, and said plainly; one the account's fuel limits says so.
            await W.page.fill('[data-testid="create-gift"]', "10000");
            await W.page.fill('[data-testid="create-fund"]', "5000");
            same(await line(), "Enough for 0 new people.", "the line for a payment too small for one new person");
            await W.page.fill('[data-testid="create-gift"]', "0");
            await W.page.fill('[data-testid="create-fund"]', "100000");
            same(await line(), "Enough for about 1,846 new people. Limited by the sign-up account's fuel.", "the line where the account's fuel is the limit");
            await W.page.fill('[data-testid="create-gift"]', "100");
            for (const [field, value] of Object.entries(typed)) if (value !== undefined) await W.page.fill(`[data-testid="create-${field}"]`, value);
        }
        // (What the page says now, before there is a chain: held, further on, to what the node says after the boot.)
        W.created = {
            fields: await fields(),
            line: await line(),
            ...(await W.page.locator('[data-testid="create-signup-covers"]').evaluate((p) => ({ count: p.dataset.count, each: p.dataset.each }))),
        };
        console.log(`     the summary: gift ${W.created.fields.gift}, sign-up account ${W.created.fields.fund}, pot ${W.created.fields.pot}: "${W.created.line}"`);
        // ONE PRIMARY BUTTON, "Boot", and it and the three fields are in the window at 1280x720 and at 390x844.
        for (const [width, height] of [[1280, 720], [390, 844]]) {
            const was = W.page.viewportSize() ?? { width: 1280, height: 720 };
            await W.page.setViewportSize({ width, height });
            await W.page.waitForTimeout(400);
            try {
                if (process.env.SHOTS) await W.page.screenshot({ path: `${process.env.SHOTS}/create-fields-${width}.png` }).catch(() => undefined);
                const drawn = await W.page.evaluate(() => {
                    const box = (el) => (({ top, bottom, left, right }) => ({ top, bottom, left, right }))(el.getBoundingClientRect());
                    const primary = [...document.querySelectorAll("button, a")].filter((b) => /(^|\s)bg-primary(\s|$)/.test(b.className) && b.checkVisibility() && !b.disabled);
                    return { primary: primary.map((b) => ({ label: b.textContent.replace(/\s+/g, " ").trim(), ...box(b) })), fields: ["gift", "fund", "pot"].map((f) => box(document.querySelector(`[data-testid="create-${f}"]`))), covers: box(document.querySelector('[data-testid="create-signup-covers"]')), scrolled: document.scrollingElement.scrollTop };
                });
                same(drawn.primary.map((b) => b.label), ["Boot"], `at ${width}x${height}, the summary's primary buttons`);
                // (Said when the step ends, and fails it: the boot is still walked.)
                for (const [what, b] of [["Boot", drawn.primary[0]], ["the gift's field", drawn.fields[0]], ["the sign-up account's field", drawn.fields[1]], ["the pot's field", drawn.fields[2]], ["the line under them", drawn.covers]])
                    if (!(b.top >= 0 && b.left >= 0 && b.bottom <= height && b.right <= width)) createSaid.push(`at ${width}x${height} ${what} is not in the window without scrolling: ${JSON.stringify(b)}`);
            } finally {
                await W.page.setViewportSize(was);
                await W.page.waitForTimeout(200);
            }
        }
        // (The fault: a step that asks for a security device, or offers to make a block key.)
        const words = await W.page.locator("body").innerText();
        expect(!/security device|PKCS|hardware key/i.test(words), "the Create flow speaks of a security device");
        // THE ANSWER TO THE BOOT'S LAST TRANSACTION IS LOST (asked for with STALL_LAST_PUSH=1): the node takes the
        // transaction and the page is never given its answer, as on a connection that went quiet. The boot is whole
        // on the node, and the page has to come to its end all the same.
        // (The fault: the page waiting for ever on a boot the node finished, with no screen and nothing to press.)
        // ONE OF THE PAGE'S OWN QUESTIONS IS NOT ANSWERED WHILE THE BOOT RUNS (asked for with DROP_WATCH=1). The admin
        // pages ask the node every few seconds who the visitor is and whether the vault is open. From the boot's
        // second transaction on, one such question is cut off; from its fourth, one reading of the vault is
        // answered 503. The boot's transactions exist only in this page.
        // (The fault: the pages taken away for one unanswered question, and the boot's transactions with them:
        // a chain left part-way that has to be started over, or a boot whose end nobody is told.)
        const dropped = (W.dropped = { pushes: 0, state: 0, vault: 0, later: "" });
        if (options.dropWatch) {
            W.page.on("request", (r) => r.method() === "POST" && new URL(r.url()).pathname.endsWith("/push_transaction") && (dropped.pushes += 1));
            await W.context.route(
                (url) => url.pathname === "/admin-login/state",
                (route) => (dropped.pushes >= 2 && dropped.state === 0 ? ((dropped.state = 1), route.abort("connectionreset")) : route.fallback()),
            );
            await W.context.route(
                (url) => url.pathname === "/vault",
                (route) => {
                    if (route.request().method() !== "GET") return route.fallback();
                    if (dropped.pushes >= 4 && dropped.vault === 0) return (dropped.vault = 1), route.fulfill({ status: 503, body: "busy" });
                    // (And once more when a later step asks for it: on an ordinary page, after the boot.)
                    if (dropped.later === "armed") return (dropped.later = "dropped"), route.fulfill({ status: 503, body: "busy" });
                    return route.fallback();
                },
            );
        }
        if (options.stallLastPush)
            await W.page.evaluate(() => {
                const real = window.fetch;
                window.fetch = async (input, init) => {
                    const reply = await real(input, init);
                    const address = new URL(String(input?.url ?? input), window.location.href);
                    if (address.pathname !== "/push_transaction") return reply;
                    // (The last one is the one after which the node says the boot ran to its end.)
                    const boot = await real("/boot", { credentials: "same-origin", cache: "no-store" }).then((r) => r.json(), () => undefined);
                    if (boot?.finished === true) {
                        window.__stalled = Date.now();
                        return new Promise(() => undefined); // never answered
                    }
                    return reply;
                };
            });
        // THE BOOT'S OWN LAST STEP IS MADE TO FAIL (asked for with OPENING_FAILS=1; a plant, nothing of the tree is
        // changed): the page asks the node which account signs people up, and the answer is changed on its way to
        // name an account a package of the boot makes. The opening then makes an account that exists.
        // THE SIGN-UP ACCOUNT IS SET TO A NAME ONE OF THE BOOT'S PACKAGES MAKES (in the same mode, first: the node's
        // own setting, set as an operator sets it): Create is stopped when Boot is pressed, with the words, and
        // NOTHING IS SENT: the node has no chain and no producer name. The setting is then put back.
        // (The fault: the boot sent, and stopped in its own last step by "account already exists": a chain that
        // can never be finished, which is what the plant below then shows.)
        if (options.openingFails) {
            const asSet = JSON.parse((await pageAskNode("x-signup", "/config")).text);
            const { oauth_callback: _said, ...settings } = asSet;
            const set = async (inviter) => same((await pageAskNode("x-signup", "/config", { method: "PUT", body: JSON.stringify({ ...settings, inviter }) })).status, 200, `setting the sign-up account to ${inviter}`);
            await set("producers");
            const pushes = [];
            const sent = (r) => r.method() === "POST" && /\/push_(boot|transaction)$/.test(new URL(r.url()).pathname) && pushes.push(r.url());
            W.page.on("request", sent);
            await W.page.click('[data-testid="setup-buttons"] button:has-text("Boot")');
            const refused = (await W.page.locator('[data-testid="signup-account-refused"]').innerText({ timeout: T })).replace(/\s+/g, " ").trim();
            same(refused, "The sign-up account is set to producers, which is the account of the package Producers. Change the sign-up account's name under Setup, Sign-up, and create the network again. Nothing was sent to the chain.", "what Create says of the sign-up account");
            await W.page.waitForTimeout(3000);
            W.page.off("request", sent);
            same(pushes, [], "what was sent to the chain");
            same(JSON.parse((await pageGet("/config")).text).producer, "", "the node's producer name after the refusal");
            same(JSON.parse((await pageGet("/native/admin/status")).text).includes("needgenesis"), true, "the node still has no chain after the refusal");
            expect(await W.page.locator('[data-testid="setup-buttons"] button:has-text("Boot")').isVisible(), "the Boot button is gone after the refusal");
            W.signupRefused = refused;
            await set(asSet.inviter);
            same(JSON.parse((await pageAskNode("x-signup", "/config")).text).inviter, asSet.inviter, "the sign-up account's name, put back");
        }
        // (For the node's owner: every push of the boot as the page sent it and as it was answered.)
        const pushesSeen = [];
        if (options.openingFails) {
            W.page.on("request", (r) => {
                const at = new URL(r.url());
                if (r.method() !== "POST" || !/^\/push_(boot|transaction)$/.test(at.pathname)) return;
                const seen = { at: Date.now(), line: `POST ${at.pathname}${at.search} (host ${at.host})`, bytes: r.postDataBuffer()?.length ?? null, sha256: r.postDataBuffer() ? createHash("sha256").update(r.postDataBuffer()).digest("hex") : null, headers: r.headers(), answered: null };
                pushesSeen.push(seen);
                r.response().then(
                    (reply) => (seen.answered = reply ? { status: reply.status(), afterMs: Date.now() - seen.at } : { none: true, afterMs: Date.now() - seen.at, why: r.failure()?.errorText ?? null }),
                    (e) => (seen.answered = { none: true, afterMs: Date.now() - seen.at, why: String(e?.message ?? e).slice(0, 120) }),
                );
            });
        }
        if (options.openingFails)
            await W.page.evaluate(() => {
                const real = window.fetch;
                window.fetch = async (input, init) => {
                    const reply = await real(input, init);
                    const address = new URL(String(input?.url ?? input), window.location.href);
                    if (!address.host.startsWith("x-signup.") || address.pathname !== "/inviter" || !reply.ok) return reply;
                    const said = await reply.json();
                    window.__planted = (window.__planted ?? 0) + 1;
                    return new Response(JSON.stringify({ ...said, account: "producers" }), { status: 200, headers: { "Content-Type": "application/json" } });
                };
            });
        // (What the step "Preparing the transactions" says while it is the one going on, every time the page draws it:
        // that step is over in a second or two here, less than this walk's own readings would catch much of.)
        await W.page.evaluate(() => {
            const seen = (window.__setupPreparing = []);
            new MutationObserver(() => {
                const step = document.querySelector('[data-testid="setup-step-preparing"]');
                if (step?.dataset.status !== "now") return;
                const text = step.textContent.replace(/\s+/g, " ").trim();
                if (seen[seen.length - 1] !== text) seen.push(text);
            }).observe(document.body, { subtree: true, childList: true, characterData: true, attributes: true, attributeFilter: ["data-status"] });
        });
        await W.page.click('[data-testid="setup-buttons"] button:has-text("Boot")');
        // FROM THE PRESS TO THE END THE SCREEN SHOWS THAT THE NETWORK IS BEING SET UP, AND HOW FAR (gofractally/
        // psibase#2552): one progress element, in the window without scrolling, whose text or value changes as the
        // work goes on. It is read several times a second from the press until the end screen (or a failure) is there.
        // (The fault, met by hand in Safari while the public network was created: "preparing transactions can take
        // a while and there is no animation or progress indicator while setting up the chain": a still page.)
        const END = '[data-testid="boot-installed"], :text("Private Key"), :text("Secure your block producer account"), [data-testid="boot-failure"] [data-testid="boot-try-again"]';
        const readProgress = () =>
            W.page.evaluate(() => {
                const el = document.querySelector('[data-testid="setup-progress"]');
                if (!el || !el.checkVisibility()) return null;
                const { top, bottom, left, right } = el.getBoundingClientRect();
                return { text: el.innerText.replace(/\s+/g, " ").trim(), value: document.querySelector('[data-testid="setup-bar"]')?.getAttribute("aria-valuenow") ?? null, current: el.dataset.current ?? "", inWindow: top >= 0 && left >= 0 && bottom <= window.innerHeight && right <= window.innerWidth, scrolled: document.scrollingElement.scrollTop };
            });
        const progress = { samples: 0, outside: [], texts: [], values: [], currents: [], shot: { wide: false, narrow: false } };
        const pressedAt = Date.now();
        for (const until = pressedAt + (options.createWait ?? 15 * 60 * 1000); ; ) {
            if (await W.page.locator(END).first().isVisible().catch(() => false)) break;
            if (Date.now() > until) throw new Error(`the boot did not come to its end or to a failure: the page says: ${(await W.page.locator("body").innerText()).replace(/\s+/g, " ").slice(0, 400)}`);
            const now = await readProgress().catch(() => null);
            if (now) {
                progress.samples += 1;
                if (!now.inWindow || now.scrolled !== 0) progress.outside.push(now.text.slice(0, 80));
                // (The seconds since the press are part of the text: taken out, so that a change is a change of the work.)
                const work = now.text.replace(/\b\d+:\d\d\b/, "");
                if (progress.texts[progress.texts.length - 1] !== work) progress.texts.push(work);
                if (progress.values[progress.values.length - 1] !== now.value) progress.values.push(now.value);
                if (progress.currents[progress.currents.length - 1] !== now.current) progress.currents.push(now.current);
                // A picture of it part-way, wide; and on a narrow window, where it must be in the window too.
                if (!progress.shot.wide && now.current === "sending" && Number(now.value) >= 20) {
                    progress.shot.wide = true;
                    if (process.env.SHOTS) await W.page.screenshot({ path: `${process.env.SHOTS}/create-progress-wide.png` }).catch(() => undefined);
                } else if (progress.shot.wide && !progress.shot.narrow && !options.stallLastPush && !options.dropWatch && Number(now.value) >= 35) {
                    progress.shot.narrow = true;
                    await narrow("6-booting", async () => {
                        const narrowNow = await readProgress();
                        if (narrowNow && (!narrowNow.inWindow || narrowNow.scrolled !== 0)) createSaid.push("at 390x844 the set-up's progress is not in the window without scrolling");
                        if (process.env.SHOTS) await W.page.screenshot({ path: `${process.env.SHOTS}/create-progress-narrow.png` }).catch(() => undefined);
                    });
                }
            }
            await W.page.waitForTimeout(200);
        }
        if (progress.samples === 0) createSaid.push("between the press and the end no progress element was on the screen");
        else {
            if (progress.outside.length) createSaid.push(`the set-up's progress was not in the window without scrolling ${progress.outside.length} of ${progress.samples} times it was read (first: "${progress.outside[0]}")`);
            if (progress.texts.length < 3 && progress.values.length < 3) createSaid.push(`the set-up's progress did not change at least twice between the press and the end: its text was ${progress.texts.length} different things and its value ${JSON.stringify(progress.values)} in ${progress.samples} readings`);
        }
        // WHILE THE TRANSACTIONS ARE PREPARED, BEFORE ANYTHING IS SENT, THE COUNT OF THAT STEP MOVES: it is said by
        // the page's wasm from inside the one call that builds them, which runs off the page's own thread. (The
        // faults: a build that holds the page's thread, so that nothing is drawn until it is over; a count that
        // reaches the page only when the building has ended.)
        const preparing = await W.page.evaluate(() => window.__setupPreparing ?? []).catch(() => []);
        if (preparing.length < 3) createSaid.push(`while the transactions were prepared the step's line did not change at least twice: it said ${JSON.stringify(preparing)}`);
        console.log(`     while the transactions were prepared, that step's line was drawn as ${preparing.length} different things (first "${preparing[0] ?? ""}", last "${preparing[preparing.length - 1] ?? ""}")`);
        // (How long each part took, as the page marked it: for whoever sets the bar's shares, src/lib/boot-setup.ts.)
        const marks = await W.page.evaluate(() => Object.fromEntries(performance.getEntriesByType("mark").filter((m) => m.name.startsWith("create:")).map((m) => [m.name.slice(7), Math.round(m.startTime)]))).catch(() => ({}));
        const took = (from, to) => (marks[from] !== undefined && marks[to] !== undefined ? `${((marks[to] - marks[from]) / 1000).toFixed(1)} s` : "not marked");
        console.log(`     the set-up's progress: read ${progress.samples} times in ${Math.round((Date.now() - pressedAt) / 1000)} s; its text changed ${Math.max(0, progress.texts.length - 1)} times, its value went ${progress.values.join(" > ")}; the steps shown as going on: ${progress.currents.filter(Boolean).join(" > ")}`);
        console.log(`     as the page marked it: reading the packages ${took("press", "read")}, preparing the transactions ${took("read", "prepared")}, to the first push sent ${took("prepared", "first-push")}, sending and applying the rest ${took("first-push", "applied")}, finishing ${took("applied", "end")}; the whole ${took("press", "end")}`);
        // (The fault: a key for the account made in the page, shown to be saved, and typed back.)
        // (The boot's end, or a failure with "Try again". A step that is only late says so and goes on waiting: that is not an end.)
        await W.page.waitForSelector(END, { timeout: T });
        if (options.openingFails) {
            // WHAT A PERSON SEES WHEN THE BOOT'S LAST STEP IS REFUSED: which step, the chain's own words, that this
            // network cannot be finished, and what to do: start over. Not "Try again" as the thing to do.
            // (The fault: a page that says to try again, for ever, on a chain that can never take the step.)
            expect((await W.page.evaluate(() => window.__planted ?? 0)) > 0, "the walk did not change the node's answer about the sign-up account");
            const card = W.page.locator('[data-testid="boot-failure"]');
            const seen = {
                step: (await card.locator('[data-testid="boot-failure-step"]').innerText({ timeout: T })).trim(),
                words: (await card.locator('[data-testid="boot-failure-words"]').innerText()).trim(),
                note: (await card.locator('[data-testid="boot-failure-note"]').innerText()).replace(/\s+/g, " ").trim(),
                cannotFinish: await card.getAttribute("data-cannot-finish"),
                button: (await card.locator('[data-testid="boot-try-again"]').innerText()).trim(),
                steps: await card.locator('[data-testid="boot-steps"] li').evaluateAll((all) => all.map((li) => `${li.querySelector("span.flex-1")?.textContent}: ${li.dataset.status}`)),
            };
            W.openingFailed = seen;
            await W.page.screenshot({ path: `${process.env.SHOTS ?? "/tmp"}/boot-cannot-finish.png`, fullPage: true }).catch(() => {});
            // (The boot's last transaction carries the opening with the steps just before it: the page names them all.)
            expect(/(^|, )Opening the network failed$/.test(seen.step), `the step the page names: "${seen.step}"`);
            expect(seen.words !== "", "the page says none of the chain's words");
            same(seen.cannotFinish, "true", "whether the page says this boot cannot finish");
            expect(/^This network cannot be finished\./.test(seen.note) && seen.note.includes("Start over: stop this node, start it again with an empty data folder, and create the network again."), `the page's note: ${seen.note}`);
            expect(!/Try again/.test(seen.note) && seen.button !== "Try again", `the page still offers "Try again" as the thing to do: button "${seen.button}"`);
            // Every step is installed or failed, the failed ones last, and the opening among them.
            const firstFailed = seen.steps.findIndex((x) => x.endsWith(": failed"));
            expect(seen.steps.at(-1) === "Opening the network: failed" && firstFailed > 0 && seen.steps.slice(0, firstFailed).every((x) => x.endsWith(": done")) && seen.steps.slice(firstFailed).every((x) => x.endsWith(": failed")), `the steps: ${seen.steps.slice(-9).join("; ")}`);
            same(seen.words, "account already exists", "the chain's words");
            // THE NODE: a chain, whose boot is not finished and has one transaction left.
            const boot = JSON.parse((await pageGet("/boot")).text);
            same([boot.chain, boot.finished, boot.left], [true, false, 1], "where the node says the boot stands");
            // SENT AGAIN ALL THE SAME, AS IT IS: the node answers AT ONCE with the same refusal (from its record of
            // the failure: gofractally/psibase#2548; before that it held the request until the node stopped), and
            // the screen is the same one: this network cannot be finished, start over; the boot is where it was.
            // (The faults: a second sending that is held with no answer; the person who pressed it left on a
            // screen that says to keep waiting, or to try again.)
            // (The second sending is the one more push the page makes.)
            const sends = pushesSeen.length;
            const sentAgainAt = Date.now();
            // (Whether the node answers anything else meanwhile: asked every ten seconds until the next screen.)
            const meanwhile = [];
            let asking = true;
            const others = (async () => {
                while (asking) {
                    for (const target of ["/boot", "/native/admin/status"]) {
                        const from = Date.now();
                        const reply = await pageGet(target).catch((e) => ({ status: `no answer: ${String(e?.message ?? e).slice(0, 80)}`, text: "" }));
                        meanwhile.push(`+${Math.round((from - sentAgainAt) / 1000)} s GET x-admin${target}: ${reply.status} in ${Date.now() - from} ms${target === "/boot" ? ` ${reply.text.slice(0, 80)}` : ""}`);
                    }
                    await pause(10000);
                }
            })();
            await card.locator('[data-testid="boot-try-again"]').click();
            for (let i = 0; i < 100 && (pushesSeen.length === sends || !pushesSeen.at(-1).answered); i += 1) await pause(100);
            const second = pushesSeen.length > sends ? pushesSeen.at(-1) : undefined;
            expect(second?.answered && !second.answered.none && second.answered.afterMs < 5000, `the second sending of the refused transaction: ${second ? (second.answered ? `answered ${JSON.stringify(second.answered)}` : "not answered in 10 s") : "not sent"}`);
            const next = W.page.locator('[data-testid="boot-failure"][data-cannot-finish="true"]');
            await next.waitFor({ timeout: 10000 });
            const then = {
                screen: await next.getAttribute("data-testid"),
                said: (await next.locator('[data-testid="boot-failure-note"]').innerText()).replace(/\s+/g, " ").trim(),
                words: (await next.locator('[data-testid="boot-failure-words"]').innerText()).trim(),
                step: (await next.locator('[data-testid="boot-failure-step"]').innerText()).trim(),
            };
            W.sentAgain = then;
            expect(seen.note.includes("exactly as it was, and it would be refused again: nothing can be changed"), `the first screen's note: ${seen.note}`);
            same(then.said, seen.note.replace(", and it would be refused again", ". It was sent again and refused again"), "what the next screen says");
            same(then.step, seen.step, "the step the next screen names");
            same(then.words, seen.words, "the chain's words the second time");
            same(JSON.parse((await pageGet("/boot")).text).finished, false, "whether the boot finished after the step was sent again");
            asking = false;
            await others;
            const last = pushesSeen.slice(-2);
            W.resend = {
                tree: (() => {
                    try {
                        return execFileSync("git", ["-C", options.build, "rev-parse", "--short=10", "HEAD"], { encoding: "utf8" }).trim();
                    } catch {
                        return null;
                    }
                })(),
                node: { path: W.commandLine[0], built: fs.statSync(W.commandLine[0]).mtime.toISOString(), log: path.join(W.chainDir, "node.log") },
                pushes: pushesSeen.length,
                first: last.length === 2 ? last[0] : null,
                second: last.at(-1),
                sameBytes: last.length === 2 && last[0].sha256 === last[1].sha256,
                meanwhile,
            };
            console.log(`     THE TWO SENDS OF THE REFUSED TRANSACTION, for the node's owner:\n${JSON.stringify(W.resend, null, 2).split("\n").map((l) => `       ${l}`).join("\n")}`);
            console.log(`     with the sign-up account set to producers, Create said: "${W.signupRefused}"`);
            console.log(`     the page: "${seen.step}": "${seen.words}"; ${seen.note}; sent again: answered ${second.answered.status} in ${second.answered.afterMs} ms, and the page says "${then.words}": ${then.said.slice(0, 160)}…`);
            return;
        }
        if (options.dropWatch) {
            expect(dropped.state === 1 && dropped.vault === 1, `the walk did not cut off the page's questions: ${JSON.stringify(dropped)}`);
            console.log(`     one question of who the visitor is was cut off and one reading of the vault answered 503, during the boot's ${dropped.pushes} transactions`);
        }
        if (options.stallLastPush) {
            const stalled = await W.page.evaluate(() => window.__stalled);
            expect(stalled, "the walk did not hold back the answer to the boot's last transaction: the node never said the boot was finished after a push");
            console.log(`     the answer to the last transaction was held back; the page showed the boot's end ${Math.round((Date.now() - stalled) / 1000)} s after`);
        }
        if (await W.page.locator('[data-testid="boot-try-again"]').count()) throw new Error(`the boot stopped: ${(await W.page.locator("body").innerText()).replace(/\s+/g, " ").slice(0, 900)}`);
        same(await W.page.locator(':text("Private Key"), :text("Secure your block producer account")').count(), 0, "screens that show a key of the account's");
        // (The fault: a second touch asked for by the boot.)
        same(touches(), { create: 1, get: 0 }, "touches of the passkey after the boot");
        expect(createSaid.length === 0, `on Create's screens: ${createSaid.join("; ")}`);
    });
    // (The plant's walk ends here: its chain can never be finished.)
    if (options.openingFails) return { walk: { passed: results.passed, failed: [...results.failed], touches: touches() }, openingFailed: W.openingFailed ?? null, node: { pid: W.pid } };
    await step(`WHAT THE SUMMARY SAID BEFORE THE BOOT IS WHAT THE NODE SAYS AFTER IT: the gift is ${W.created?.fields.gift}, the sign-up account holds ${W.created?.fields.fund}, and it is enough for exactly the number of new people the summary gave, with no passkey touched for any of it`, async () => {
        // (The faults: the amounts typed on the summary not the ones the boot paid or the node gives; the page's
        // count made with other terms than this chain's (src/lib/signup-count.ts keeps the two amounts a page
        // cannot ask for before there is a chain: THIS is where they are held to the service's own).)
        let inviter;
        for (let i = 0; i < 60; i += 1) {
            inviter = JSON.parse((await pageAskNode("x-signup", "/inviter")).text);
            if (inviter.ready && inviter.covers != null) break;
            await pause(500);
        }
        expect(inviter.ready === true, `the sign-up account as the node sees it after the boot: ${JSON.stringify(inviter).slice(0, 400)}`);
        const units = (decimal) => String(BigInt(String(decimal).split(".")[0]) * 10000n + BigInt((String(decimal).split(".")[1] ?? "").padEnd(4, "0")));
        same(units(inviter.balance), units(W.created.fields.fund), "the sign-up account's balance, against what the summary said it would be paid");
        same(units(inviter.invite_cost), W.created.each, "what one invitation takes as the node says it, against what the summary counted with (the token's smallest units)");
        const status = JSON.parse((await ask(`x-signup.${host}`, "/status", { headers: { Accept: "application/json" } })).text);
        same(status.gift, W.created.fields.gift, "GET x-signup/status, the gift");
        same(JSON.parse((await pageAskNode("x-signup", "/config")).text).gift, W.created.fields.gift, "the node's own setting, the gift");
        same(String(inviter.covers), W.created.count, "how many new people the node says the account is enough for, against the summary's count");
        same(touches(), { create: 1, get: 0 }, "touches of the passkey, with the sign-up choices in place");
    });
    await step("the node says the boot ran to its end; the page loaded again shows the boot's end until the admin leaves it, and then the admin pages, not Create", async () => {
        // (The faults: a page that knows the boot's end only from its own memory, so that a reload cannot tell a whole
        // chain from one left part-way; a node that says a whole chain is part-way.)
        const boot = await pageGet("/boot");
        same([boot.status, boot.status === 200 ? JSON.parse(boot.text) : boot.text.slice(0, 80)], [200, { chain: true, finished: true, left: 0 }], "GET /boot");
        // THE ADMIN WHO PRESSED CREATE IS TOLD, even by a page that was loaded again before they left the end screen.
        // (The fault: the dashboard with nothing said, for somebody whose page was drawn again while the boot ended.)
        const told = (await W.page.locator('[data-testid="boot-installed"]').innerText()).replace(/\s+/g, " ");
        // THE BOOT'S END IN ONE LINE, the names behind "Details" (closed), ONE sentence about the producer's
        // account by its own name, and ONE BUTTON: "Take <producer> with your passkey"; "Later" is a small link.
        // (The count is held against the names the page itself lists, and those against packages every chain has:
        // the walk has no other reading of how many a set installs.)
        // (The faults: a line of every package's name; a list of things for the admin to do, with a warning; other
        // buttons beside the one; a chain left with its producer's account held by the node because nobody said it
        // could be taken.)
        await W.page.waitForSelector('[data-testid="boot-take-producer"] [data-testid="producer-take"]', { timeout: T });
        const end = await W.page.evaluate(() => {
            const text = (testid) => (document.querySelector(`[data-testid="${testid}"]`)?.textContent ?? "").replace(/\s+/g, " ").trim();
            const details = document.querySelector('[data-testid="boot-installed-details"]');
            const names = document.querySelector('[data-testid="boot-installed-names"]');
            const card = document.querySelector('[data-testid="boot-installed"]').closest('[class*="rounded"]') ?? document.body;
            return { open: details?.open, namesShown: !!names && (names.checkVisibility ? names.checkVisibility() : details?.open === true), names: text("boot-installed-names"), held: text("boot-held"), take: text("producer-take"), later: text("boot-later"), next: document.querySelectorAll('[data-testid="boot-next"], [data-testid="boot-go-signup"]').length, buttons: [...document.querySelectorAll('[data-testid="boot-take-producer"] button, [data-testid="boot-later"]')].map((b) => b.textContent.trim()), homeLinks: [...card.querySelectorAll("a")].filter((a) => a.textContent.trim() === "Home").length, dashboards: [...card.querySelectorAll("button")].filter((b) => b.textContent.trim() === "Admin Dashboard").length };
        });
        const names = end.names.replace(/\. More apps can be installed in Home, under Config\.$/, "").split(", ");
        same(told, `${names.length} packages installed. None failed, none skipped.`, "the boot's end, its one line");
        expect(names.length > 20 && ["Accounts", "Tokens", "Packages"].every((name) => names.includes(name)), `the names behind Details: ${end.names.slice(0, 300)}`);
        same([end.open, end.namesShown], [false, false], "Details: open, and its names drawn, before anybody pressed it");
        await W.page.click('[data-testid="boot-installed-details"] summary');
        expect(await W.page.locator('[data-testid="boot-installed-names"]').isVisible(), "Details, pressed, does not show the names");
        await W.page.click('[data-testid="boot-installed-details"] summary');
        same([end.held, end.take, end.later, end.buttons, end.next, end.homeLinks, end.dashboards], [`${W.producer} is held by this node. Take it with your passkey to use it.`, `Take ${W.producer} with your passkey`, "Later", [`Take ${W.producer} with your passkey`, "Later"], 0, 0, 0], "the boot's end: its sentence, its one button, Later, and nothing else to press");
        // THE ONE BUTTON IS ON THE SCREEN WITHOUT SCROLLING, on a desktop's window and on a phone's.
        // (The fault: the button that matters below the fold, found by nobody.)
        for (const [width, height] of [[1280, 720], [390, 844]]) {
            const was = W.page.viewportSize() ?? { width: 1280, height: 720 };
            await W.page.setViewportSize({ width, height });
            await W.page.waitForTimeout(300);
            const box = await W.page.locator('[data-testid="boot-take-producer"] [data-testid="producer-take"]').boundingBox();
            if (process.env.SHOTS) await W.page.screenshot({ path: `${process.env.SHOTS}/B-end-screen-${width}.png` }).catch(() => undefined);
            await W.page.setViewportSize(was);
            expect(box && box.x >= 0 && box.y >= 0 && box.x + box.width <= width && box.y + box.height <= height, `at ${width}x${height} the button "Take ${W.producer} with your passkey" is at ${JSON.stringify(box)}: not on the screen without scrolling`);
        }
        if (process.env.SHOTS) await W.page.screenshot({ path: `${process.env.SHOTS}/create-end-screen.png`, fullPage: true }).catch(() => undefined);
        await narrow("7-end-screen");
        if (narrowSaid.length) console.log(`     ON A 390px WINDOW: ${narrowSaid.join("; ")}`);
        // (`atBootEnd`: a walk that goes on FROM THIS SCREEN, by its one button, with nothing pressed since "Boot"
        // but Details: production-handover.mjs. The account is then taken, and what follows here is not walked.)
        if (options.atBootEnd) {
            await options.atBootEnd(W);
            W.tookAtBootEnd = true;
            // (The tab is wherever that walk ended: back at the admin pages, where the steps that follow are.)
            await W.page.goto(adminUrl("#/dashboard"));
            await adminPages();
            return;
        } else {
            await W.page.reload();
            await W.page.waitForSelector('[data-testid="boot-installed"]', { timeout: T });
            same((await W.page.locator('[data-testid="boot-installed"]').innerText()).replace(/\s+/g, " "), told, "the boot's end, on the page loaded again");
            // "Later" IS THE DASHBOARD, which says the same in ONE BANNER with the same button, until the account is taken.
            // (The fault: an admin who pressed Later and is never told again that the account is the node's.)
            await W.page.click('[data-testid="boot-later"]');
            await adminPages();
            expect(W.page.url().includes("#/dashboard"), `Later went to ${W.page.url()}`);
            const banner = W.page.locator('[data-testid="producer-take-banner"]');
            await banner.waitFor({ timeout: T });
            same([(await banner.locator('[data-testid="producer-take"]').innerText()).trim(), await banner.count()], [`Take ${W.producer} with your passkey`, 1], "the dashboard's banner and its button");
            expect((await banner.innerText()).replace(/\s+/g, " ").includes(`${W.producer} is held by this node. Take it with your passkey to use it.`), `the banner says: ${(await banner.innerText()).replace(/\s+/g, " ")}`);
            // (And the Setup address that names the Sign-up tab selects it: the settings stay where they were.)
            await W.page.goto(adminUrl("#/configuration?tab=sign-up"));
            await W.page.reload();
            await adminPages();
            await W.page.waitForSelector('[role="tab"][data-state="active"]', { timeout: T });
            same((await W.page.locator('[role="tab"][data-state="active"]').innerText()).trim(), "Sign-up", "the tab an address names");
            // ON SETUP THE SAME LINE AND ITS BUTTON ARE AT THE TOP, in the window as the page opens, at 1280x720 and at
            // 390x844: the account is not taken only by a button some 2,200 px down the Sign-up tab.
            // (The fault: an operator on Setup who is never shown, without scrolling, that the account is still the node's.)
            for (const [width, height] of [[1280, 720], [390, 844]]) {
                const was = W.page.viewportSize() ?? { width: 1280, height: 720 };
                await W.page.setViewportSize({ width, height });
                await W.page.waitForTimeout(400);
                try {
                    await W.page.evaluate(() => window.scrollTo(0, 0));
                    const top = await W.page.evaluate(() => {
                        const box = (el) => (el ? (({ top, bottom, left, right }) => ({ top, bottom, left, right }))(el.getBoundingClientRect()) : null);
                        const banner = document.querySelector('[data-testid="producer-take-banner"]');
                        return { banner: box(banner), button: box(banner?.querySelector('[data-testid="producer-take"]')), words: (banner?.textContent ?? "").replace(/\s+/g, " "), scrolled: document.scrollingElement.scrollTop };
                    });
                    expect(top.words.includes(`${W.producer} is held by this node. Take it with your passkey to use it.`), `at ${width}x${height} Setup's top says: ${top.words}`);
                    for (const [what, b] of [["the line", top.banner], ["its button", top.button]])
                        expect(b && top.scrolled === 0 && b.top >= 0 && b.left >= 0 && b.bottom <= height && b.right <= width, `at ${width}x${height}, on Setup, ${what} that ${W.producer} is held by this node is not in the window as the page opens: ${JSON.stringify(b)}`);
                    if (process.env.SHOTS) await W.page.screenshot({ path: `${process.env.SHOTS}/setup-take-${width}.png` }).catch(() => undefined);
                } finally {
                    await W.page.setViewportSize(was);
                    await W.page.waitForTimeout(200);
                }
            }
        }
        same(await W.page.locator('[data-testid="boot-unfinished"]').count(), 0, "the notice of an unfinished boot, on a chain that is whole");
        // Having left it, Create's address is the admin pages': the boot's end is not shown twice, and Create never.
        await W.page.goto(adminUrl("#/setup/create"));
        await W.page.reload();
        await adminPages();
        expect(!W.page.url().includes("#/setup"), `Create's address, loaded on a chain, is at ${W.page.url()}`);
        same(await W.page.locator('[data-testid="boot-installed"]').count(), 0, "the boot's end, shown again after the admin left it");
    });

    // NOT KNOWN IS NOT "LOCKED" (with DROP_WATCH=1): on an ordinary page, one of the page's readings of the vault is
    // answered 503. The admin is signed in and the vault is open; the node only did not answer once.
    if (options.dropWatch)
        await step("one reading of the vault gets no answer on an ordinary page: the page keeps what it showed, no sign-in screen comes, and it goes on when the node answers", async () => {
            await W.page.goto(adminUrl("#/dashboard"));
            await adminPages();
            await W.page.waitForSelector(':text("RAM usage")', { timeout: T });
            W.dropped.later = "armed";
            for (let i = 0; i < 80 && W.dropped.later !== "dropped"; i += 1) await pause(250);
            same(W.dropped.later, "dropped", "the reading of the vault the walk was to cut off (the page reads it every few seconds)");
            // (The fault: "This node is locked. Sign in with the passkey to unlock it.", and the page the admin was on gone.)
            for (let i = 0; i < 24; i += 1) {
                same(await W.page.locator('[data-testid="admin-login-sign-in"], [data-testid="admin-login-unreachable"]').count(), 0, "a screen in place of the admin pages");
                expect(await W.page.locator(':text("RAM usage")').isVisible(), "the dashboard's content went away");
                await pause(250);
            }
            // It goes on: the pages take presses again, and nothing says the node did not answer.
            await W.page.waitForFunction(() => document.querySelector('[data-testid="admin-pages"]')?.inert === false, undefined, { timeout: 15000 });
            same(await W.page.locator('[data-testid="gate-not-known"]').count(), 0, "the notice that the node did not answer, after it answered");
            same((await vaultView()).state, "unlocked", "the vault, which nobody locked");
            same(touches(), { create: 1, get: 0 }, "touches of the passkey: nobody signed in again");
        });

    await step("a chain booted from the page asks visitors to sign in: somebody signed in to nothing is refused at an app's address", async () => {
        // (The fault: a new network that anybody can read until the operator finds a switch.)
        await visitorRefused("after Create");
        same(await gateAsked(), true, "the gate, as x-http says it to the admin page");
    });
    // THE STORE OF A CHAIN NOBODY TOUCHED: each app's package carries its own listing and lists itself as the
    // boot ends (`appstore.listIfReady` in its scripts), so the store is not empty and nothing lists by hand,
    // which on this chain nobody could. Asked as a visitor asks the store's own host: the store is a public app
    // and answers somebody who is signed in to nothing, on a chain that refuses them everywhere else.
    await step("the store of the new chain lists the apps whose packages carry a listing, each by the name the dock gives it", async () => {
        // The accounts of this set's packages that carry a listing and have a site in Files. (Not `profiles`:
        // its pages are kept in `sites`, and the store lists only an app with a site in Files.)
        // (`auth-multi`: MultiAuth lists itself as "Shared accounts". `verify-384`: its listing is a package of its own.)
        // (The two sets list the same seven: what the Development set has more, AuthAny, Merkle and Relay, carries no listing.)
        // (An app kept in a repository of its own is in neither set, and so in neither list here.)
        // (STORE_WITHOUT=<accounts>: a chain made on purpose with a package of before, which did not list itself.)
        const WITHOUT = (process.env.STORE_WITHOUT ?? "").split(",").filter(Boolean);
        const carried = ["appstore", "auth-multi", "config", "ipfs", "tokens", "verify-384", "vserver"].filter((account) => !WITHOUT.includes(account)).sort();
        const listed = async () => {
            const reply = await ask(`appstore.${host}`, "/graphql", { method: "POST", headers: { "Content-Type": "application/graphql", Accept: "application/json" }, body: "query { apps(first: 48) { edges { node { account name } } } }" });
            expect(reply.status === 200, `the store's own host answered a visitor ${reply.status}: ${reply.text.slice(0, 200)}`);
            const said = JSON.parse(reply.text);
            expect(!said.errors, `the store's list: ${reply.text.slice(0, 300)}`);
            return said.data.apps.edges.map((edge) => edge.node);
        };
        // (The listing is the boot's last actions: asked again for a few seconds, for the node's view of the head.)
        let apps = await listed();
        for (let i = 0; i < 20 && apps.length < carried.length; i += 1) {
            await pause(500);
            apps = await listed();
        }
        // (The faults: a package whose scripts never list it, in which case the store has no edges; one that lists
        // at an install only and not at a boot; an app in the store that no package of the set carries.)
        same(apps.map((app) => app.account).sort(), carried, "the accounts the store lists");
        // THE NAME IS THE DOCK'S: the one list every client reads (rust/psibase_client_plugin/apps.txt). An app
        // that list does not name (the store itself) is called what its listing says.
        // (The fault: a listing under another name, e.g. `ipfs` as "ipfs app": the dock then shows that and not "Files".)
        const here = path.dirname(fileURLToPath(import.meta.url));
        const file = [path.join(here, "apps.txt"), path.join(here, "../../../../../rust/psibase_client_plugin/apps.txt")].find((f) => fs.existsSync(f));
        expect(file, `this step needs the dock's list of names, the tree's rust/psibase_client_plugin/apps.txt: it is neither beside this walk as apps.txt (${path.join(here, "apps.txt")}; a walk that is run from a copy has it copied beside it) nor at its place in the walk's tree`);
        const dock = new Map(fs.readFileSync(file, "utf8").split("\n").filter((line) => line.trim() && !line.startsWith("#")).map((line) => line.split("|").map((part) => part.trim())).map(([account, name]) => [account, name]));
        const named = apps.filter((app) => dock.has(app.account));
        // (Shared accounts, Config and the P-384 key type are not in the dock's list either: each is called what its own
        // listing says. The dock's list names `tokens`, `ipfs` and `vserver` of the seven.)
        same(apps.filter((app) => !dock.has(app.account)).map((app) => app.account).sort(), ["appstore", "auth-multi", "config", "verify-384"].filter((account) => !WITHOUT.includes(account)), "the listed apps the dock's list does not name");
        same(Object.fromEntries(named.map((app) => [app.account, app.name])), Object.fromEntries(named.map((app) => [app.account, dock.get(app.account)])), "the names the store lists the apps under, against the dock's");
        for (const app of apps) expect(app.name.trim() !== "", `${app.account} is listed with no name`);
        console.log(`     listed: ${apps.map((app) => `${app.account} "${app.name}"`).join(", ")}`);
    });
    let blockKeyHex = "";
    await step("the chain's producer signs blocks with the vault's key, and the node has no other", async () => {
        const view = await vaultView();
        const key = (view.keys ?? []).find((k) => k.label === "node.block-signing");
        expect(key, `the vault holds no node.block-signing: ${JSON.stringify((view.keys ?? []).map((k) => k.label))}`);
        blockKeyHex = key.public.toLowerCase();
        // What the chain says its producer's key is. (The Producers app answers a key as its bytes, a list of numbers:
        // the vault's is held against them as bytes. The question's text is held to its answer by that service's own
        // test: packages/system/Producers/query-service/src/tests.rs, Q18.)
        const vaultKey = Buffer.from(blockKeyHex, "hex");
        expect(vaultKey.length > 0 && vaultKey.toString("hex") === blockKeyHex, `the vault's node.block-signing is not a key in hex: ${blockKeyHex.slice(0, 80)}`);
        const seatIn = (text) => {
            try {
                return (JSON.parse(text).data?.network?.producers ?? []).find((seat) => seat.account === W.producer);
            } catch {
                return undefined;
            }
        };
        const holdsIt = (seat) => Boolean(seat) && Buffer.from(seat.key ?? []).includes(vaultKey);
        let said = "";
        let seat;
        for (let i = 0; i < 40 && !holdsIt(seat); i += 1) {
            const reply = await askChain(`producers.${host}`, "/graphql", { method: "POST", headers: { "Content-Type": "application/graphql" }, body: "{ network { producers { account keyVerifier key } } }" });
            said = `${reply.status} ${reply.text}`;
            seat = seatIn(reply.text);
            if (!holdsIt(seat)) await pause(500);
        }
        // (The faults: a chain booted with no block key, which on the Development set was the rule; a key made in the browser.)
        expect(seat, `the chain's producers: ${said.slice(0, 300)}`);
        expect(holdsIt(seat), `the producer's key on chain is not the vault's node.block-signing (${blockKeyHex.slice(0, 24)}…): ${said.slice(0, 400)}`);
        // THE PRODUCER'S ACCOUNT IS HELD BY THE NODE: the vault has a key for it that is not the block key
        const account = (view.keys ?? []).find((k) => k.label === "node.account.producer");
        expect(account, `the vault holds no node.account.producer: ${JSON.stringify((view.keys ?? []).map((k) => k.label))}`);
        // (The fault: the block-signing key made to sign for an account too.)
        expect(account.public.toLowerCase() !== blockKeyHex, "the account's key is the block-signing key");
        const graphql = async (service, query) => {
            const reply = await askChain(`${service}.${host}`, "/graphql", { method: "POST", headers: { "Content-Type": "application/graphql" }, body: query });
            expect(reply.status === 200, `${service}: ${reply.status} ${reply.text.slice(0, 200)}`);
            return JSON.parse(reply.text).data;
        };
        // the producer's account is on auth-delegate (the faults: left open on auth-any; put on auth-sig with a key directly, which could not be handed over without a wait)
        // (Taken at the boot's end by the walk that goes on from there: the account is then on keys of its own.)
        if (W.tookAtBootEnd) same((await graphql("accounts", `{ getAccount(accountName: "${W.producer}") { authService } }`)).getAccount?.authService, "auth-sig", "the producer account's auth service, after it was taken");
        else {
            same((await graphql("accounts", `{ getAccount(accountName: "${W.producer}") { authService } }`)).getAccount?.authService, "auth-delg", "the producer account's auth service");
            // owned by fndrkey (the fault: owned by root, that is by whoever signs blocks)
            same((await graphql("auth-delg", `{ owner(account: "${W.producer}") { owner } }`)).owner?.owner, "fndrkey", "the producer account's owner");
        }
        // (After the account is taken the account that held the node's key for it is on auth-none: production-handover.mjs.)
        if (!W.tookAtBootEnd) {
            // and fndrkey is on auth-sig with the vault's key (the faults: a key made in the page; another key of the vault's)
            same((await graphql("accounts", '{ getAccount(accountName: "fndrkey") { authService } }')).getAccount?.authService, "auth-sig", "fndrkey's auth service");
            const record = JSON.stringify((await graphql("auth-sig", '{ account(name: "fndrkey") { owner { key } active { key } } }')).account ?? {});
            const der = Buffer.from(account.public, "hex");
            const bare = (text) => text.replace(/\\n|[^A-Za-z0-9+/]/g, "").toLowerCase();
            expect(bare(record).split(bare(der.toString("base64"))).length === 3 || record.toLowerCase().split(account.public.toLowerCase()).length === 3, `fndrkey's owner and active keys are not the vault's node.account.producer: ${record.slice(0, 400)}`);
        }
        // The node's config file holds no key
        const config = fs.existsSync(path.join(chainDir, "config")) ? fs.readFileSync(path.join(chainDir, "config"), "utf8") : "";
        expect(!/^\s*key\s*=/m.test(config), "the node's config file has a key in it");
        // And blocks are produced
        // (The head's own number: the byte that names a block for a signer may stay on one final block while the head moves.)
        const head = async () => {
            const reply = await askChain(`producers.${host}`, "/common/tapos/head", { headers: { Accept: "application/octet-stream" } });
            expect(reply.status === 200, `the chain's head: ${reply.status} ${reply.text.slice(0, 120)}`);
            return (await signingHead(reply)).headNum;
        };
        const first = await head();
        await pause(2500);
        expect((await head()) !== first, "no block was produced in 2.5 s");
    });

    await step("a transaction as root with no signature is refused", async () => {
        // (The fault: producers with no key, whose authority anybody has.)
        const refused = cliRefused(["create", "walkacct"]);
        expect(refused !== undefined, "an unsigned `psibase create` (sent as root) was accepted");
        // The refusal is the chain's, about the authority: not the command's own complaint about how it was called
        expect(!/For more information|Usage:|error sending request|certificate/i.test(refused), `the command did not reach the chain: ${refused.slice(0, 300)}`);
        console.log(`     the chain said: ${refused.split("\n").filter(Boolean).slice(-2).join(" ").slice(0, 240)}`);
        // THE REASON, IN WORDS: whose authority was missing and for what. `psibase create` with no signer sends
        // accounts::preapproveacc as the account `accounts`.
        // (The faults: a refusal with no reason after "Caused by:"; one for another cause, e.g. fuel, taken for this one.)
        const why = /Authorization for (\S+) -> (\S+)::(\S+) failed/.exec(refused);
        expect(why, `the refusal does not say whose authority was missing: ${refused.slice(-300)}`);
        same([why[1], why[2], why[3]], ["accounts", "accounts", "preapproveacc"], "the account and the action the refusal names");
        // And the account was not made
        const made = await askChain(`accounts.${host}`, "/graphql", { method: "POST", headers: { "Content-Type": "application/graphql" }, body: '{ getAccount(accountName: "walkacct") { accountNum } }' });
        expect(made.status === 200 && /"getAccount":\s*null/.test(made.text), `the account after the refusal: ${made.status} ${made.text.slice(0, 200)}`);
    });

    // SIGNING IN WITH GITHUB is two things an operator types: the client id, at
    // the Sign-up settings, and the client secret, at Service secrets. A
    // provider is offered to visitors when it has both. (Dummies here: GitHub
    // itself is not asked anything by this walk.)
    const githubId = "Iv1.walkdummy0client0id";
    /** The sign-up service's configuration, as the admin page reads it; and the providers a visitor is offered. */
    const signupConfig = async () => JSON.parse((await pageAskNode("x-signup", "/config")).text);
    const offered = async () => JSON.parse((await ask(`x-signup.${host}`, "/status", { headers: { Accept: "application/json" } })).text).providers;
    const githubsIn = (config) => config.providers.filter((p) => p.name === "github").map((p) => ({ name: p.name, client_id: p.client_id }));
    if (set !== "dev")
        await step("Sign-up as the boot of a Production network leaves it: on and paid for, with ONE plain notice at its top that nobody new can sign up by themselves yet, and a link to the GitHub box", async () => {
            // (The fault: "sign-up is on" read as "people can sign up", on a node that offers a visitor nothing to
            // sign up with: no provider is set and the development sign-in is off.)
            await openTab("Sign-up");
            const notice = W.page.locator('[data-testid="signup-no-provider"]');
            await notice.waitFor({ timeout: T });
            same(await notice.count(), 1, "notices at the top of Sign-up");
            same(
                (await notice.locator("p").innerText()).replace(/\s+/g, " ").trim(),
                'Sign-up is on and paid for, but nobody new can sign up by themselves yet: this node has no way set up for a new person to show they are a person. Set up "Sign in with GitHub" below. Until then, people join by an invitation made in Home.',
                "the notice's words",
            );
            // At the top: above the key, the switches and the GitHub box.
            const above = await W.page.evaluate(() => {
                const top = (id) => document.querySelector(`[data-testid="${id}"]`)?.getBoundingClientRect().top;
                return { notice: top("signup-no-provider"), github: top("signup-github"), open: top("signup-open") };
            });
            expect(above.notice < above.open && above.notice < above.github, `the notice is not above the rest of Sign-up: ${JSON.stringify(above)}`);
            const config = await signupConfig();
            same([config.open, config.dev_provider], [true, false], "sign-up and the development sign-in, as the notice is shown");
            same(await offered(), [], "what a visitor is offered to sign up with");
            // The link goes to the GitHub box: its field is on the screen and has the cursor.
            await W.page.click('[data-testid="signup-no-provider-go"]');
            await W.page.waitForFunction(() => document.activeElement?.id === "signup-github-id", null, { timeout: T });
            const box = await W.page.locator("#signup-github-id").boundingBox();
            const { height } = W.page.viewportSize();
            expect(box && box.y >= 0 && box.y + box.height <= height, `after the link the GitHub box is at ${JSON.stringify(box)}: not on the screen`);
        });

    await step("the operator types a GitHub client ID at the Sign-up settings: it is kept, the page says what to register at GitHub and that the secret is not set, and no visitor is offered GitHub yet", async () => {
        await openTab("Sign-up");
        await W.page.fill('[data-testid="signup-github-id"]', githubId);
        await W.page.click('[data-testid="signup-save"]');
        await W.page.waitForSelector('[data-testid="signup-said"]:has-text("Saved.")', { timeout: T });
        // The page loaded again shows what the node kept
        await W.page.reload();
        await adminPages();
        await openTab("Sign-up");
        same(await W.page.locator('[data-testid="signup-github-id"]').inputValue({ timeout: T }), githubId, "the client ID after a reload");
        // (The faults: a Save that sends back the providers it read, so that an id typed is nowhere; one that adds a provider at each Save.)
        same(githubsIn(await signupConfig()), [{ name: "github", client_id: githubId }], "the github provider(s) in the node's configuration");
        // The address to register at GitHub is the one the service sends GitHub (the fault: a scheme, host or port of the page's own making)
        same(await W.page.locator('[data-testid="signup-github-callback"]').inputValue(), `https://x-signup.${host}:${W.port}/oauth/callback`, "the callback address shown");
        const secret = W.page.locator('[data-testid="signup-github-secret"]');
        same(await secret.getAttribute("data-set"), "no", "what the page says of the secret");
        expect((await secret.innerText()).includes("x-signup.github"), `the page does not name the secret to set: ${await secret.innerText()}`);
        // (The fault: a provider offered that cannot finish a sign-in.)
        same((await offered()).filter((p) => p.name === "github"), [], "GitHub among what a visitor is offered, with no secret set");
        // (An id with no secret is offered to nobody: the notice is still there.)
        if (set !== "dev") same(await W.page.locator('[data-testid="signup-no-provider"]').count(), 1, "the notice, with a client ID and no secret");
        // The link goes to where the secret is set
        await W.page.click('[data-testid="signup-github-to-secrets"]');
        await W.page.waitForSelector('[data-testid="secret-add"]', { timeout: T });
    });

    await step("a service secret is set with one touch, is listed by name, and its value is nowhere the page can read", async () => {
        const value = `walk-secret-${Date.now()}-not-shown-again`;
        await setSecret("x-signup.github", value);
        // (The faults: a secret set with no touch; a value said back.)
        const view = await pageGet("/vault");
        expect(!view.text.includes(value), "GET /vault says the secret's value");
        expect(!(await W.page.content()).includes(value), "the page still holds the secret's value");
        const stored = await W.page.evaluate(() => JSON.stringify({ ...localStorage }) + JSON.stringify({ ...sessionStorage }));
        expect(!stored.includes(value), "the secret's value is in the page's storage");
        // A change without a touch is refused by the node
        const bare = await W.page.evaluate(async () => (await fetch("/vault/remove-secret", { method: "POST", credentials: "same-origin", headers: { "Content-Type": "application/json" }, body: JSON.stringify({ label: "x-signup.github" }) })).status);
        expect(bare === 400 || bare === 403, `a removal with no touch was answered ${bare}`);
        expect((await vaultView()).secrets.includes("x-signup.github"), "the secret is gone after a removal with no touch");
    });

    await step("with its secret set, GitHub is offered to visitors by its name, and the page says the secret is set", async () => {
        same((await offered()).filter((p) => p.name === "github"), [{ name: "github", label: "GitHub" }], "GitHub among what a visitor is offered");
        await openTab("Sign-up");
        await W.page.waitForSelector('[data-testid="signup-github-secret"][data-set="yes"]', { timeout: T });
        // A PROVIDER IS SET: the notice is gone. (The fault: the notice left up over a node people can sign up at.)
        await W.page.waitForTimeout(1500);
        same(await W.page.locator('[data-testid="signup-no-provider"]').count(), 0, "the notice, with GitHub's client ID and secret set");
    });

    let signupKey = "";
    await step("THE BOOT OPENED SIGN-UP BY ITSELF: the sign-up account is on the chain with the key the node signs as it with, it holds what it gives, sign-up is switched on, the development sign-in is not, and nobody pressed anything or touched a passkey for it", async () => {
        // (The faults, met by hand on 2026-12-15: a chain whose admin had to find and press "Open sign-up" and "Pay
        // the account" among the settings, and did not; a development sign-in switched on for a production chain.)
        await openTab("Sign-up");
        signupKey = (await W.page.locator('[data-testid="signup-key"]').inputValue({ timeout: T })).trim();
        expect(signupKey.includes("BEGIN PUBLIC KEY"), `the key shown: ${signupKey.slice(0, 60)}`);
        const view = await vaultView();
        expect((view.keys ?? []).some((k) => k.label === "x-signup.inviter"), "the vault holds no x-signup.inviter");
        await W.page.waitForSelector('[data-testid="signup-key-standing"][data-ok="yes"]', { timeout: T }).catch(() => undefined);
        same(await W.page.locator('[data-testid="signup-key-standing"]').getAttribute("data-ok"), "yes", "the sign-up account's standing after the boot");
        let config;
        for (let i = 0; i < 40; i += 1) {
            config = await signupConfig();
            if (config.open) break;
            await pause(500);
        }
        same([config.open, config.dev_provider, config.inviter], [true, set === "dev", "signupsvc"], "sign-up switched on, the development sign-in, and the account's name, after the boot");
        const inviter = JSON.parse((await pageAskNode("x-signup", "/inviter")).text);
        expect(inviter.ready === true && inviter.token === 1 && Number(inviter.balance ?? 0) > 0, `the sign-up account as the node sees it: ${JSON.stringify(inviter).slice(0, 400)}`);
        // (No passkey was touched for it: the Create step holds that the boot's end was reached with the enrolment's
        // one touch and no other.)
        // THE SIGN-UP TAB SHOWS THE SERVICE'S OWN COUNT (the page computes none after the boot), and it is the
        // number the summary gave before there was a chain.
        const funds = (await W.page.locator('[data-testid="signup-funds"]').innerText({ timeout: T })).replace(/\s+/g, " ");
        expect(funds.includes(`enough for ${inviter.covers} more invitations`), `the Sign-up tab's line: ${funds}`);
        same(String(inviter.covers), W.created.count, "the count on the Sign-up tab, against the summary's before the boot");
        same(await W.page.locator('[data-testid="signup-gift"]').inputValue(), W.created.fields.gift, "the gift shown at the Sign-up settings");
        console.log(`     the sign-up account ${inviter.account} holds ${inviter.balance} ${inviter.unit ?? ""} and fuel ${inviter.fuel}; enough for ${inviter.covers} invitations`);
    });

    await step("the operator turns sign-up on with the development provider at the admin page", async () => {
        await openTab("Sign-up");
        if ((await W.page.locator('[data-testid="signup-open"]').getAttribute("aria-checked")) !== "true") await W.page.click('[data-testid="signup-open"]');
        if ((await W.page.locator('[data-testid="signup-dev-provider"]').getAttribute("aria-checked")) !== "true") await W.page.click('[data-testid="signup-dev-provider"]');
        // (A name of this node's own for the sign-up account: `signup` is an account every chain has.)
        await W.page.fill('[data-testid="signup-inviter"]', "signupsvc");
        if (signupGift) await W.page.fill('[data-testid="signup-gift"]', signupGift);
        await W.page.click('[data-testid="signup-save"]');
        await W.page.waitForSelector('[data-testid="signup-said"]:has-text("Saved.")', { timeout: T });
        // What a visitor is told: the account that will invite, and that nothing is open yet
        const status = JSON.parse((await ask(`x-signup.${host}`, "/status", { headers: { Accept: "application/json" } })).text);
        W.inviter = status.inviter;
        expect(status.providers.some((p) => p.name === "dev"), `the development provider is not offered: ${JSON.stringify(status.providers)}`);
        // (The fault: a Save of the other settings dropping the provider, or adding it again.)
        same(githubsIn(await signupConfig()), [{ name: "github", client_id: githubId }], "the github provider(s) after the other settings were saved");
        // Both ways in are on, on a node that is not a test node: the page says what that means
        const warned = (await W.page.locator('[data-testid="signup-dev-warning"]').innerText({ timeout: T })).trim();
        expect(/lets anyone in without an identity check/.test(warned), `the page says of the development sign-in beside GitHub: ${warned}`);
    });

    await step("the GitHub client ID cleared and saved takes GitHub away, and leaves the rest as it was", async () => {
        await openTab("Sign-up");
        const before = await signupConfig();
        await W.page.fill('[data-testid="signup-github-id"]', "");
        await W.page.click('[data-testid="signup-save"]');
        await W.page.waitForFunction(async () => document.querySelector('[data-testid="signup-said"]')?.textContent.includes("Saved."), null, { timeout: T });
        let after;
        for (let i = 0; i < 20; i += 1) {
            after = await signupConfig();
            if (githubsIn(after).length === 0) break;
            await pause(250);
        }
        // (The fault: a provider with an empty id left behind, or other settings lost with it.)
        same(githubsIn(after), [], "the github provider(s) after the field was cleared");
        same({ ...after, providers: undefined }, { ...before, providers: undefined }, "every other setting");
        same((await offered()).filter((p) => p.name === "github"), [], "GitHub among what a visitor is offered");
        same(await W.page.locator('[data-testid="signup-dev-warning"]').count(), 0, "the sentence about the development sign-in, with GitHub gone");
    });

    // SIGN-UP IS OPENED ON THE CHAIN FROM THE ADMIN PAGE: the sign-up account
    // made on the node's key and paid, by transactions sent as the
    // producer's account and signed by the vault's key for that account
    // (node.account.producer) after a touch each. No key file, no command
    // line, nothing sent as root.
    W.signup = { open: false, why: "Open sign-up was not asked for (OPEN_SIGNUP=1 asks): it needs the producer's account to be the vault key's, which the boot does not leave it yet" };
    if (options.openSignup) await step("with the development sign-in the operator switched on, sign-up is open to visitors: the account the boot made and paid invites", async () => {
        await openTab("Sign-up");
        await W.page.waitForSelector('[data-testid="signup-key-standing"][data-ok="yes"]', { timeout: T });
        let status;
        for (let i = 0; i < 40; i += 1) {
            status = JSON.parse((await ask(`x-signup.${host}`, "/status", { headers: { Accept: "application/json" } })).text);
            if (status.open) break;
            await pause(500);
        }
        expect(status.open, `sign-up did not open: ${JSON.stringify(status)}`);
        W.signup = { open: true, inviter: status.inviter, gift: status.gift, fuel: status.fuel };
        // The account on the chain has the key the page showed, and the producer's account as its recovery partner
        // The page asks the node again every few seconds, and the node's view of the chain is a block or two behind the payment:
        // waited for until the sentence shows a holding that is not zero. (The fault: the payment not arriving, or the page never showing it.)
        let funds = "";
        const paid = (words) => Number(/^It holds ([0-9.]+) /.exec(words)?.[1] ?? 0) > 0 && /enough for [1-9]\d* more invitations/.test(words);
        for (const until = Date.now() + 60000; Date.now() < until && !paid(funds); ) {
            funds = (await W.page.locator('[data-testid="signup-funds"]').innerText().catch(() => "")).trim();
            if (!paid(funds)) await pause(500);
        }
        expect(paid(funds), `60 s after the payment the page still says of the sign-up account: ${funds || "(nothing)"}`);
        // What the node says the account holds now (GET /inviter, which the page's sentence is drawn from)
        const inviter = JSON.parse((await pageAskNode("x-signup", "/inviter")).text);
        W.signup.holds = { balance: inviter.balance ?? null, unit: inviter.unit ?? null, fuel: inviter.fuel ?? null, covers: inviter.covers ?? null };
    });

    await step("the operator reads at Sign-up that visitors must sign in, turns that off and a visitor is served, turns it on and a visitor is refused again", async () => {
        const control = await gateSwitch();
        // (The fault: a switch that shows a state of its own and not the node's.)
        same(await control.getAttribute("aria-checked"), "true", "what the switch shows after Create");
        await turnGate(false);
        same(await gateAsked(), false, "the gate after it was turned off");
        await visitorServed("with the switch off");
        await turnGate(true);
        same(await gateAsked(), true, "the gate after it was turned on");
        await visitorRefused("with the switch on again");
    });

    await step("the gate is the admin's alone: nobody without the admin page's token reads or sets it, and a token is nothing from another site's page", async () => {
        const door = `x-http.${host}`;
        const off = JSON.stringify({ required: false });
        const put = { method: "PUT", headers: { "Content-Type": "application/json" }, body: off };
        // (The fault: the socket or loopback being an admin of this node.)
        for (const [name, way] of [["the socket", askSocket], ["127.0.0.1", ask]]) {
            same((await way(door, "/identity_gate")).status, 401, `${name}, with no token: GET`);
            same((await way(door, "/identity_gate", put)).status, 401, `${name}, with no token: PUT`);
        }
        // The admin's session cookie is x-admin's own: sent to this host by hand it is nothing
        const cookies = (await W.context.cookies(adminUrl())).map((c) => `${c.name}=${c.value}`).join("; ");
        expect(cookies.includes("__Host-ADMIN="), "the admin page has no session cookie to try");
        same((await ask(door, "/identity_gate", { ...put, headers: { ...put.headers, Cookie: cookies, Origin: `https://x-admin.${host}:${W.port}` } })).status, 401, "the admin's cookie sent to x-http: PUT");
        // A LIVE TOKEN OF THE ADMIN'S, FROM A PAGE OF ANOTHER HOST OF THE NETWORK.
        // (The fault: the token taken from whatever page presents it, so that
        // an app's page that got hold of one administers the node.)
        const token = await adminToken("node");
        for (const origin of [`https://tokens.${host}:${W.port}`, `https://x-http.${host}:${W.port}`, `https://${host}:${W.port}`])
            same((await ask(door, "/identity_gate", { ...put, headers: { ...put.headers, Authorization: `Bearer ${token}`, Origin: origin } })).status, 401, `the admin's token from ${origin}: PUT`);
        // ... and by a browser, from a page at another host of the network: its own rules stop the request, or the node refuses it
        const other = await W.context.newPage();
        try {
            await other.goto(`https://x-signup.${host}:${W.port}/status`);
            const got = await other.evaluate(
                async ({ address, token, body }) => {
                    try {
                        return (await fetch(address, { method: "PUT", headers: { "Content-Type": "application/json", Authorization: `Bearer ${token}` }, body })).status;
                    } catch {
                        return "stopped by the browser";
                    }
                },
                { address: `https://${door}:${W.port}/identity_gate`, token, body: off },
            );
            expect(got === 401 || got === "stopped by the browser", `a PUT with the admin's token from a page of x-signup's host was answered ${got}`);
        } finally {
            await other.close();
        }
        // None of that changed anything
        same(await gateAsked(), true, "the gate after the refused requests");
        await visitorRefused("after the refused requests");
    });

    await step("the node restarted is locked again: nothing but x-admin answers, and the passkey's sign-in unlocks it with one touch", async () => {
        await stopNode();
        await startNode();
        await lockedAnswers("after a restart");
        // (The faults: a key or the master secret kept on disk in the clear, which would let the node go on by itself.)
        await unlock();
        const view = await vaultView();
        const key = (view.keys ?? []).find((k) => k.label === "node.block-signing");
        same(key?.public.toLowerCase(), blockKeyHex, "the block-signing key after the restart");
        expect(view.secrets.includes("x-signup.github"), "the secret set before the restart is gone");
        same((await ask(`x-signup.${host}`, "/status", { headers: { Accept: "application/json" } })).status, 200, "another host after the unlock");
    });

    await step("after the unlock the sign-up service has the same key and signs with it again", async () => {
        await openTab("Sign-up");
        const again = (await W.page.locator('[data-testid="signup-key"]').inputValue({ timeout: T })).trim();
        same(again, signupKey, "the sign-up account's key after the restart");
        if (!W.signup.open) return void console.log("     (sign-up was not opened on the chain: a signature by this key is not shown)");
        // A transaction signed as the sign-up account by the vault's key, taken by the chain
        await W.page.waitForSelector('[data-testid="signup-key-standing"][data-ok="yes"]', { timeout: T });
        await W.page.click('[data-testid="signup-accept"]');
        await W.page.waitForSelector('[data-testid="signup-said"]:has-text("accepts the network\'s token")', { timeout: T });
        const status = JSON.parse((await ask(`x-signup.${host}`, "/status", { headers: { Accept: "application/json" } })).text);
        expect(status.open, `sign-up is not open after the unlock: ${JSON.stringify(status)}`);
    });

    /** Opens one of the admin pages and waits for its WebSocket (the one whose path ends `path`) to deliver something. */
    const socketDelivers = async (hash, path, then = async () => undefined) => {
        const seen = { opened: 0, closed: 0, errors: [] };
        let listener;
        const delivered = new Promise((resolve, reject) => {
            const timer = setTimeout(() => reject(new Error(`nothing arrived over ${path} in ${T / 1000} s: the page opened ${seen.opened} such socket(s), ${seen.closed} closed${seen.errors.length ? `, ${seen.errors.join("; ")}` : ""}`)), T);
            listener = (socket) => {
                if (!new URL(socket.url()).pathname.endsWith(path)) return;
                seen.opened += 1;
                socket.on("close", () => (seen.closed += 1));
                socket.on("socketerror", (e) => seen.errors.push(String(e)));
                socket.on("framereceived", (frame) => {
                    clearTimeout(timer);
                    resolve({ at: socket.url(), bytes: frame.payload.length });
                });
            };
            W.page.on("websocket", listener);
        });
        try {
            // (From another of the pages, so that this one is opened anew and opens its socket.)
            await W.page.goto(adminUrl("#/dashboard"));
            await adminPages();
            await W.page.goto(adminUrl(hash));
            await then();
            return await delivered;
        } finally {
            W.page.off("websocket", listener);
        }
    };
    // THE ADMIN PAGE'S OWN SOCKETS. A WebSocket's opening is a GET that
    // carries the admin's cookie, and the admin's cookie counts only on a
    // request of the admin page's own.
    // (The fault of both steps: that rule refusing the page's own socket, which is an empty Logs page and a Health page that never shows a sample.)
    await step("the Logs page is sent the node's log over its socket", async () => {
        // (At `info` a node that is doing nothing writes one summary a minute, and the socket is open and silent
        // until it does: the page's own choice of `debug` is pressed, at which the node writes of every request.)
        const got = await socketDelivers("#/logs", "/native/admin/log", () => W.page.click('[data-testid="log-level-debug"]', { timeout: T }));
        console.log(`     ${got.bytes} bytes over ${got.at}`);
    });
    await step("a Logs socket that is slow to open (a node far away) is still sent the level that was pressed before it opened", async () => {
        // THE PAGE SEES ITS SOCKET OPEN LATE: for this step the page's WebSocket to the log reports "connecting" for
        // two seconds after it has in fact opened, and only then tells the page. That is what a node at a distance
        // is to the page. The level is pressed at once, inside those two seconds.
        await W.page.evaluate(() => {
            const Real = window.WebSocket;
            window.__realWebSocket = Real;
            window.WebSocket = function (address, protocols) {
                const real = new Real(address, protocols);
                if (!new URL(real.url).pathname.endsWith("/native/admin/log")) return real;
                const late = new EventTarget();
                let open = false;
                real.addEventListener("open", () => setTimeout(() => ((open = true), late.dispatchEvent(new Event("open"))), 2000));
                real.addEventListener("message", (e) => late.dispatchEvent(new MessageEvent("message", { data: e.data })));
                real.addEventListener("close", (e) => late.dispatchEvent(new CloseEvent("close", { code: e.code, reason: e.reason })));
                real.addEventListener("error", () => late.dispatchEvent(new Event("error")));
                Object.defineProperty(late, "readyState", { get: () => (open ? real.readyState : real.readyState === 1 ? 0 : real.readyState) });
                Object.defineProperty(late, "url", { get: () => real.url });
                late.send = (data) => {
                    if (!open) throw new DOMException("Still in CONNECTING state.", "InvalidStateError");
                    real.send(data);
                };
                late.close = (...how) => real.close(...how);
                return late;
            };
            Object.assign(window.WebSocket, { CONNECTING: 0, OPEN: 1, CLOSING: 2, CLOSED: 3 });
        });
        const sent = [];
        const listener = (socket) => {
            if (new URL(socket.url()).pathname.endsWith("/native/admin/log")) socket.on("framesent", (frame) => sent.push(String(frame.payload)));
        };
        W.page.on("websocket", listener);
        try {
            // (The fault: a press made before the socket has opened is lost, and the socket is then sent the level the
            // page had when it was made: the Logs page of a far node shows `debug` pressed and nothing arriving.)
            const got = await socketDelivers("#/logs", "/native/admin/log", () => W.page.click('[data-testid="log-level-debug"]', { timeout: T }));
            console.log(`     ${got.bytes} bytes over ${got.at}; the page sent ${JSON.stringify(sent)}`);
            same(sent.at(-1), '{"filter":"Severity >= debug"}', "the last filter the page sent the node");
        } finally {
            W.page.off("websocket", listener);
            await W.page.evaluate(() => {
                window.WebSocket = window.__realWebSocket;
            });
        }
    });

    await step("the Health page is sent a sample over its socket", async () => {
        const got = await socketDelivers("#/health", "/native/admin/health/stream");
        console.log(`     ${got.bytes} bytes over ${got.at}`);
        await W.page.waitForSelector('[data-testid="health-page"]', { timeout: T });
    });

    await step("after the restart and the unlock visitors must still sign in: the switch shows it and a visitor is refused", async () => {
        // (The fault: the setting kept only while the node runs, so that a restart opens the network.)
        same(await (await gateSwitch()).getAttribute("aria-checked"), "true", "what the switch shows after the restart");
        same(await gateAsked(), true, "the gate after the restart");
        await visitorRefused("after the restart");
    });

    // THE HAND-OVER: the producer's account goes from the key in the node's vault to keys of the person's own.
    // The person's half (their passkey's keys for the account, which the sign-in page hands back with a proof
    // for each) is stood in for: the walk holds two keys and writes the return itself.
    W.producerStanding = "held";
    if (options.handOver) {
        const chainSays = async (service, query) => {
            const reply = await askChain(`${service}.${host}`, "/graphql", { method: "POST", headers: { "Content-Type": "application/graphql" }, body: query });
            expect(reply.status === 200, `${service}: ${reply.status} ${reply.text.slice(0, 200)}`);
            return JSON.parse(reply.text).data;
        };
        const person = { owner: heldKey(), active: heldKey() };
        const short = (hex) => createHash("sha256").update(Buffer.from(hex, "hex")).digest("hex").slice(0, 8).replace(/^(....)/, "$1 ");
        const block = () => W.page.locator('[data-testid="producer-account"]');
        const HANDOVER = '[data-testid="handover-page"]';
        /**
         * THE CLAIM OF A PAYMENT THE PAGE PUSHED AS THE PRODUCER'S ACCOUNT, held to the node's list of key checkers
         * as that list is NOW (`GET /common/checkers`): its 32 bytes are the hash of code the list holds, and
         * do not begin with the number of an account in it. (gofractally/psibase#3412: the page named the checker's
         * ACCOUNT. The chain counts such a claim for no key, so it refused the page's payments whoever held the
         * producer's account.)
         */
        const claimAsListed = async (body, what) => {
            const claim = claimOfPushed(body);
            const listed = checkersOf(await askChain(`transact.${host}`, "/common/checkers", { headers: { Accept: "application/octet-stream" } }));
            expect(!listed.some((checker) => claim.names.startsWith(checker.account)), `${what}: its claim's 32 bytes begin with a checker's ACCOUNT (${claim.names}), which the chain counts for no key`);
            expect(listed.some((checker) => checker.codeHash === claim.names), `${what}: its claim names ${claim.names}, the hash of no code in the node's list of key checkers: ${JSON.stringify(listed)}`);
            return claim;
        };
        /** The claim of the payment the chain TOOK before the hand-over: what the refusal after it is held against. */
        let taken;

        await step("before the hand-over the operator can still pay the miner's pot from this page (the boot paid it already): 1000 more, as the producer's account, with one touch; its claim is the node's vault's key, checked by the code the node lists", async () => {
            // (The faults: the page's own way of paying the pot lost while the node holds the account; a claim that
            // names the checker's account, which the chain takes from nobody.)
            const said = await payMinerPot("1000");
            expect(/^The pot holds 1,001,000 /.test(said.after), `after the payment the page said: ${said.after}`);
            same(said.pushed.length, 1, "transactions the page pushed for the payment");
            const claim = await claimAsListed(said.pushed[0], "the payment before the hand-over");
            // (The key: the vault's for the producer's account, asked as the page asks it. A public key: no touch.)
            const vaultKey = await W.page.evaluate(async () => (await (await fetch("/vault/account-key", { method: "POST", credentials: "same-origin", cache: "no-store", headers: { "Content-Type": "application/json" }, body: JSON.stringify({ label: "node.account.producer" }) })).json()).publicKey);
            same(claim.key, Buffer.from(String(vaultKey), "base64url").toString("hex"), "the key of the payment's claim, against the vault's key for the producer's account");
            taken = claim;
        });

        await step(`Producer account: the page says ${W.producer} is held by this node and offers ONE thing, "Take ${W.producer} with your passkey"; there is no field to paste keys into and no other way`, async () => {
            // (The fault: a second way to hand the account over, by keys typed or pasted, which nothing checks: no
            // proof that anybody holds them, and a transaction the page builds itself.)
            await openTab("Sign-up");
            await block().waitFor({ timeout: T });
            same(await block().getAttribute("data-standing"), "held", "the standing the page reads from the chain");
            expect((await W.page.locator('[data-testid="producer-standing"]').innerText()).startsWith(`${W.producer} is held by this node`), "the page does not say who holds the account");
            same(await block().locator("textarea, input, [data-testid='producer-keys'], [data-testid='producer-hand-over']").count(), 0, "fields and other controls in the Producer account block");
            same(await block().locator("button").evaluateAll((all) => all.map((b) => b.textContent.replace(/\s+/g, " ").trim())), [`Take ${W.producer} with your passkey`], "the buttons of the Producer account block");
            expect(!/paste|copy the block/i.test(await block().innerText()), `the block still speaks of pasting: ${(await block().innerText()).replace(/\s+/g, " ").slice(0, 300)}`);
        });

        await step(`"Take ${W.producer} with your passkey": ONE touch of the admin's passkey, given to the node; the keys come back with their proofs (the person's half is stood in for: keys this walk holds) and the account is handed over BY ITSELF; the page says "${W.producer} is yours.", and Setup reads from the chain that it is handed over`, async () => {
            // (The faults: a hand-over with no touch, or with two; a page that says "handed over" from its own memory;
            // an id computed another way than the sign-in page's.)
            let state;
            await changed("take", async () => {
                const begun = W.page.waitForResponse((r) => new URL(r.url()).pathname === "/handover/begin" && r.request().method() === "POST", { timeout: T });
                await block().locator('[data-testid="producer-take"]').click();
                const reply = await begun;
                same(reply.status(), 204, "the node's answer to the request");
                state = await W.page.waitForFunction(() => JSON.parse(window.sessionStorage.getItem("x-admin.handover-request") ?? "null")?.state, null, { timeout: T }).then((h) => h.jsonValue());
            });
            const before = touches();
            const link = adminUrl(`#keys=${encodeURIComponent(provenBlock(await chainId(), W.producer, state, person.owner, person.active))}&state=${state}`);
            await W.page.goto("about:blank");
            await W.page.goto(link);
            try {
                await W.page.waitForSelector(`${HANDOVER}[data-phase="done"]`, { timeout: 120000 });
            } catch (e) {
                throw new Error(`the hand-over's page: ${(await W.page.locator(HANDOVER).innerText().catch(() => "")).replace(/\s+/g, " ").slice(0, 300) || e.message}`);
            }
            same((await W.page.locator('[data-testid="handover-title"]').innerText()).trim(), `${W.producer} is yours.`, "what the hand-over's page says");
            same([(await W.page.locator('[data-testid="producer-key-owner"]').innerText()).trim(), (await W.page.locator('[data-testid="producer-key-active"]').innerText()).trim()], [`owner: ${short(person.owner.key)}`, `active: ${short(person.active.key)}`], "the keys as the page shows them");
            same(touches(), before, "touches of the passkey at the return");
            await W.page.goto(adminUrl("#/configuration"));
            await adminPages();
            await openTab("Sign-up");
            await W.page.waitForSelector('[data-testid="producer-account"][data-standing="handed-over"]', { timeout: 60000 });
            const said = (await W.page.locator('[data-testid="producer-standing"]').innerText()).trim();
            same(said, `${W.producer} is handed over to your passkey. To enter Home as ${W.producer}: open Home, press "Sign in", type ${W.producer}, press "Log in" and use that passkey.`, "what the page says after it");
            same(await block().locator("button, textarea, input").count(), 0, "controls of the hand-over still offered");
            W.producerStanding = "handed-over";
        });

        await step("THE CHAIN: the producer's account is on auth-sig with exactly those two keys, and the account that held the node's key for it can never act again", async () => {
            // (The faults: other keys than the ones that came back; one key in both places; the node's key left naming an account.)
            same((await chainSays("accounts", `{ getAccount(accountName: "${W.producer}") { authService } }`)).getAccount?.authService, "auth-sig", "the producer account's auth service");
            const record = (await chainSays("auth-sig", `{ account(name: "${W.producer}") { owner { key seq } active { key seq } } }`)).account;
            const derOf = (pem) => Buffer.from(String(pem).replace(/-----[^-]+-----|\\n|\s/g, ""), "base64").toString("hex");
            expect(record && derOf(record.owner.key) === person.owner.key && derOf(record.active.key) === person.active.key, `auth-sig's record of ${W.producer} does not hold the keys that came back: ${JSON.stringify(record).slice(0, 400)}`);
            same([String(record.owner.seq), String(record.active.seq)], ["0", "0"], "the keys' numbers on chain");
            same((await chainSays("accounts", '{ getAccount(accountName: "fndrkey") { authService } }')).getAccount?.authService, "auth-none", "the auth service of the account that held the node's key");
        });

        await step("after the hand-over the page offers none of what the chain would refuse: no Open sign-up or Pay the account, no Pay the miner's pot; each says to send from the Wallet", async () => {
            // (The fault: a button whose transaction the chain refuses, and an operator who does not know why.)
            await openTab("Sign-up");
            const sentence = `The producer account is yours now: send from your Wallet as ${W.producer}.`;
            same((await W.page.locator('[data-testid="miner-pot-instead"]').innerText({ timeout: T })).trim(), sentence, "what the Faucet block says");
            same((await W.page.locator('[data-testid="signup-instead"]').innerText({ timeout: T })).trim(), sentence, "what the sign-up account's block says");
            same(await W.page.locator('[data-testid="miner-pot-pay"], [data-testid="miner-pot-amount"], [data-testid="signup-open-chain"], [data-testid="signup-fund-balance"]').count(), 0, "bootstrap controls still offered");
        });

        await step("a transaction as the producer's account SIGNED BY THE PERSON'S KEY is taken by the chain", async () => {
            // (The fault: an account handed to keys that cannot act as it.)
            const file = path.join(chainDir, "walk-person-active.pem");
            fs.writeFileSync(file, person.active.pem(), { mode: 0o600 });
            // (And the owner key, for a walk that goes on from here as the person: production-upgrade.mjs.)
            fs.writeFileSync(path.join(chainDir, "walk-person-owner.pem"), person.owner.pem(), { mode: 0o600 });
            const before = touches();
            const out = execFileSync(
                W.tools.psibase,
                ["push", "-a", `https://${W.host}:${W.port}/`, "--ca", W.caCert, "--token", await adminToken("chain"), "--sign", file, "--sequenced", "-"],
                { input: JSON.stringify([{ sender: W.producer, service: "http", method: "setPublic", data: { isPublic: false } }]), encoding: "utf8", stdio: ["pipe", "pipe", "pipe"], timeout: 120000 },
            );
            same(touches(), before, "touches of the admin's passkey for the person's own transaction");
            console.log(`     the command line: ${out.split("\n").filter(Boolean).slice(-1)[0]?.slice(0, 160) ?? "(no words)"}`);
        });

        await step("a transaction as the producer's account SIGNED THROUGH THE NODE'S VAULT is refused by the chain, and for the hand-over alone: it is the payment the chain took before, claim for claim", async () => {
            // (The fault: the node's key still an authority of the account after it was handed over.)
            // The page no longer offers such a transaction. It is made to: its question to the chain about the
            // account's auth service is answered HERE, as it was before the hand-over, so that the Faucet block
            // shows its button again; the press then goes the whole way (a touch, the vault's signature, the push).
            //
            // WHY THE CHAIN REFUSES IT is held too (gofractally/psibase#3412). "Authorization for … failed" is what
            // the chain says of ANY transaction whose claims count for no key of the sender, and while the page
            // named the checker's account in its claim that was every transaction it sent: this step passed on a
            // chain that would have refused the same payment before the hand-over. So the refused payment is held
            // to its green twin, the payment the chain TOOK before the hand-over (the step above): the same key,
            // the same 32 bytes naming its checker, which are still the hash of code the node lists, and the vault's
            // signature. What differs between the two is the account's authority and nothing else.
            expect(taken, "the payment before the hand-over was not taken (the step above): there is no claim to hold this refusal against");
            const accounts = `https://accounts.${host}:${W.port}/graphql`;
            const allowed = { "Access-Control-Allow-Origin": `https://x-admin.${host}:${W.port}`, "Access-Control-Allow-Credentials": "true", "Access-Control-Allow-Headers": "authorization, content-type, accept", "Access-Control-Allow-Methods": "POST, GET, OPTIONS" };
            await W.context.route(accounts, (route) => route.fulfill({ status: 200, contentType: "application/json", headers: allowed, body: route.request().method() === "OPTIONS" ? "" : JSON.stringify({ data: { getAccount: { authService: "auth-delg" } } }) }));
            const pushed = [];
            const push = (r) => r.method() === "POST" && new URL(r.url()).pathname === "/push_transaction" && pushed.push(r.postDataBuffer());
            W.page.on("request", push);
            try {
                await W.page.waitForSelector('[data-testid="miner-pot-pay"]:not([disabled])', { timeout: 30000 });
                const before = touches();
                await W.page.fill('[data-testid="miner-pot-amount"]', "1");
                await W.page.click('[data-testid="miner-pot-pay"]');
                await W.page.waitForFunction(() => /authoriz|refused|failed|nothing was signed/i.test(document.querySelector('[data-testid="miner-pot-said"]')?.textContent ?? "") || document.querySelector('[data-testid="miner-pot-said"]')?.textContent?.trim() === "The pot is paid.", null, { timeout: 120000 });
                const said = (await W.page.locator('[data-testid="miner-pot-said"]').innerText()).trim();
                expect(said !== "The pot is paid.", "a payment signed by the node's vault was taken after the hand-over");
                same(touches().get - before.get, 1, "touches: the vault did sign");
                same(pushed.length, 1, `transactions the page pushed (it said: ${said.slice(0, 200)})`);
                const claim = await claimAsListed(pushed[0], "the payment after the hand-over");
                same(claim, taken, "the claim of the payment the chain refuses, against the claim of the payment it took before the hand-over");
                // (The authority's own words, for this account and this action: not a limit, a sequence or a proof.)
                expect(said.includes(`Authorization for ${W.producer} -> tokens::transfer failed`), `the chain's refusal, as the page says it: ${said}`);
                console.log(`     the chain said: ${said.slice(0, 200)}`);
            } finally {
                W.page.off("request", push);
                await W.context.unroute(accounts);
            }
            await W.page.locator('[data-testid="miner-pot-instead"]').waitFor({ timeout: 30000 });
        });
    }

    // What the hand-off says of the gate is x-http's answer to the admin page, or why there is none
    let gateOn = null;
    let gateWhy = "";
    try {
        gateOn = await gateAsked();
    } catch (e) {
        gateWhy = String(e?.message ?? e);
    }
    // The token the network bills in, as the sign-up service says it to the admin page (GET /inviter):
    // it is the chain's, whether or not sign-up was opened.
    let tokenId = null;
    let tokenIdWhy = "";
    try {
        const reply = await pageAskNode("x-signup", "/inviter");
        expect(reply.status === 200, `${reply.status} ${reply.text.slice(0, 120)}`);
        const said = JSON.parse(reply.text).token;
        if (Number.isInteger(said)) tokenId = said;
        else tokenIdWhy = "the sign-up service says that the network bills in no token yet";
    } catch (e) {
        tokenIdWhy = `the sign-up service did not say which token the network bills in: ${e?.message ?? e}`;
    }
    const view = await vaultView().catch(() => ({}));
    const packageSet = set === "dev" ? "DevDefault" : "ProdDefault";
    const handoff = {
        network: { host, httpsPort: W.port, socket: W.socket, caCert: W.caCert, chainDir },
        tools: { psibase: W.tools.psibase, packages: W.tools.packages, psicl: W.tools.psicl, ...(W.tools.psicl ? {} : { psiclWhy: "this build has no psicl binary at rust/release/psicl" }) },
        signup: W.signup.open
            ? { open: true, url: `https://x-signup.${host}:${W.port}/`, provider: "dev", inviter: W.signup.inviter, gift: W.signup.gift, fuel: W.signup.fuel, holds: W.signup.holds ?? null }
            : /* as it is today */ { open: false, openWhy: W.signup.why, url: null, urlWhy: "sign-up is not open", provider: "dev", inviter: W.inviter ?? null, ...(W.inviter ? {} : { inviterWhy: "the sign-up settings were not saved" }), gift: null, giftWhy: "sign-up is not open", fuel: null, fuelWhy: "sign-up is not open" },
        chain: { producer: W.producer, tokenId, ...(tokenId === null ? { tokenIdWhy } : {}), packageSet, producerStanding: W.producerStanding, producerHolds: null, producerHoldsWhy: "nothing on this node says another account's balance to its admin: the token service answers an address only to its trustee and its beneficiary, and the admin's chain token is not the producer's account" },
        admin: { unlocked: view.state === "unlocked", vault: view.state ?? null, development: view.development === true, url: adminUrl() },
        xfiles: { installed: null, installedWhy: "x-files is not part of this line", hostAccount: null, hostAccountWhy: "x-files is not part of this line", hostAccountKey: null, hostAccountKeyWhy: "x-files is not part of this line", relaySecretSet: null, relaySecretSetWhy: "x-files is not part of this line", relayUrl: null, relayUrlWhy: "x-files is not part of this line" },
        node: { pid: W.pid, commandLine: W.commandLine, environment: { PSIBASE_ADMIN_ENROLL_PASSWORD: "(spent: the passkey is enrolled)", PSINODE_RS_PREFIX: build } },
        // (BEHIND_PROXY alone: what serves `httpsPort` in front of the node's socket. Without it there is no such member.)
        ...(W.proxy ? { proxy: { pid: W.proxy.pid, commandLine: W.proxy.commandLine, file: path.join(chainDir, "Caddyfile"), log: path.join(chainDir, "caddy.log") } } : {}),
        gate: { on: gateOn, ...(gateOn === null ? { onWhy: gateWhy } : {}) },
        packages: {
            installed: packageSet,
            installMore: null,
            installMoreWhy:
                "not possible on this chain yet. A package's install is transactions sent as the accounts it installs to: what is the producer's account's is signed by the vault's key node.account.producer after an admin's touch (sign-as-accounts), which the admin page cannot send yet; what is root's needs the producers' authority, which today is the block-signing key, and nothing signs a transaction with that.",
        },
        walk: { passed: results.passed, failed: [...results.failed], touches: touches(), sentAway: W.sentAway },
    };
    return handoff;
};

const main = async () => {
    const [build, port, chainDir] = process.argv.slice(2);
    if (!build || !/^\d+$/.test(port ?? "")) {
        console.error("usage: node production-walk.mjs <build-dir> <https-port> [chain-dir]");
        process.exit(2);
    }
    const keep = process.env.KEEP_RUNNING === "1";
    let handoff;
    try {
        handoff = await partOne({ build, port, chainDir, host: process.env.PSIBASE_HOST, ca: process.env.PSIBASE_CA, packageSet: process.env.PACKAGE_SET ?? "prod", openSignup: process.env.OPEN_SIGNUP === "1", openingFails: process.env.OPENING_FAILS === "1", createGift: process.env.CREATE_GIFT || undefined, createFund: process.env.CREATE_FUND || undefined, createPot: process.env.CREATE_POT || undefined, handOver: process.env.HAND_OVER === "1", stallLastPush: process.env.STALL_LAST_PUSH === "1", delayMs: process.env.DELAY_MS, dropWatch: process.env.DROP_WATCH === "1", createWait: process.env.STALL_LAST_PUSH === "1" || process.env.DROP_WATCH === "1" ? 6 * 60 * 1000 : undefined, node: process.env.PSINODE_BIN || undefined, extraArgs: (process.env.PSINODE_ARGS ?? "").split(" ").filter(Boolean), behindProxy: process.env.BEHIND_PROXY === "1" });
        console.log(JSON.stringify(handoff, null, 2));
        if (keep) {
            const file = `${W.chainDir}.handoff.json`;
            fs.writeFileSync(file, `${JSON.stringify(handoff, null, 2)}\n`);
            console.log(`the node is left running (pid ${W.pid}); the hand-off is in ${file}; stop it with: kill ${W.pid}`);
            if (W.proxy?.pid) console.log(`the proxy is left running in front of it (pid ${W.proxy.pid}); stop it with: kill ${W.proxy.pid}`);
        }
    } catch (e) {
        results.failed.push(`the walk itself: ${e?.message ?? e}`);
        console.log(`FAIL the walk stopped: ${e?.stack ?? e}`);
    } finally {
        await close({ keep: keep && results.failed.length === 0 }).catch((e) => console.log(`cleaning up: ${e.message}`));
    }
    console.log(`${results.passed} passed, ${results.failed.length} failed${results.failed.length ? `: ${results.failed.join("; ")}` : ""}`);
    process.exit(results.failed.length ? 1 : 0);
};

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) await main();
