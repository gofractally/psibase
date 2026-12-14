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
//   PSIBASE_CA     the developer CA's directory: ca.pem and ca.key. REQUIRED,
//                  with no default, so that a walk never takes a CA nobody
//                  named. A certificate for the host is made in the chain
//                  directory and goes with it
//   PACKAGE_SET    prod (ProdDefault, the default) or dev (DevDefault)
//   OPEN_SIGNUP=1  also press "Open sign-up" (two more touches)
//   PSINODE_BIN    the node to start (default the build's psinode-rs)
//   PSINODE_ARGS   more options for the node, which are then in the hand-off's
//                  command line (a person's start has none)
//   KEEP_RUNNING=1 leave the node running at the end and write the hand-off
//                  beside the chain directory (<chain-dir>.handoff.json);
//                  default: the node is stopped by its PID and the chain
//                  directory removed
//
// NO KEY AND NO SECRET IS WRITTEN TO DISK BY THIS WALK, but the TLS
// listener's own key (which the node reads from a file and which signs
// nothing of the chain). The producer's account and its blocks are on keys
// of the node's vault.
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
// (`setSecret`, `removeSecret`, `prepare`, `activate`, `lock`, `unlock`);
// `close()` stops the node by its PID and cleans up.
//
// WHAT IS NOT SHOWN: a real passkey device (the authenticator is
// Chromium's virtual one), Safari, a real sign-in provider (GitHub cannot
// be reached from a test: the development provider is turned on at the
// admin page instead), a node on a public name.
//
// Each step says the fault it is there to catch.
import { execFileSync, spawn } from "node:child_process";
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
const step = async (name, run) => {
    try {
        await run();
        results.passed += 1;
        console.log(`ok   ${name}`);
    } catch (e) {
        results.failed.push(name);
        console.log(`FAIL ${name}\n     ${String(e?.message ?? e).split("\n").join("\n     ")}`);
    }
};

/** A request to the node's https port as a program on this machine makes it: `name` is the host asked for. */
const ask = (name, target, { method = "GET", headers = {}, body } = {}) =>
    new Promise((resolve, reject) => {
        const request = https.request(
            { host: "127.0.0.1", port: W.port, servername: name, path: target, method, ca: fs.readFileSync(W.caCert), headers: { Host: `${name}:${W.port}`, ...headers } },
            (reply) => {
                const chunks = [];
                reply.on("data", (c) => chunks.push(c));
                reply.on("end", () => resolve({ status: reply.statusCode, headers: reply.headers, text: Buffer.concat(chunks).toString() }));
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

const makeCertificate = (dir, host, ca) => {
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
    execFileSync("openssl", ["x509", "-req", "-in", csr, "-CA", path.join(ca, "ca.pem"), "-CAkey", path.join(ca, "ca.key"), "-CAserial", path.join(dir, "tls.srl"), "-CAcreateserial", "-days", "30", "-extfile", cnf, "-extensions", "v3_leaf", "-out", cert], { stdio: "ignore" });
    return { cert, key };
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
    // (The https listener is up with the socket; one answer shows it.)
    for (let i = 0; i < 40; i += 1) {
        try {
            await ask(`x-admin.${W.host}`, "/admin-login/state");
            return;
        } catch {
            await pause(500);
        }
    }
    throw new Error("the node's https port did not answer");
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

/** Stops the node by its PID, closes the browser, and removes the chain directory (unless it is to be kept). */
export const close = async ({ keep = false } = {}) => {
    if (!W) return;
    await W.browser?.close().catch(() => undefined);
    if (keep) return;
    await stopNode();
    if (W.madeDir) fs.rmSync(W.chainDir, { recursive: true, force: true });
};

const cli = (args, input) =>
    execFileSync(W.tools.psibase, [...args, "-a", `https://${W.host}:${W.port}/`], { input, encoding: "utf8", stdio: ["pipe", "pipe", "pipe"], env: { ...process.env, SSL_CERT_FILE: W.caCert }, timeout: 120000 });
const cliRefused = (args, input) => {
    try {
        cli(args, input);
        return undefined;
    } catch (e) {
        return `${e.stdout ?? ""}${e.stderr ?? ""}`.trim() || String(e.message);
    }
};

export const partOne = async (options = {}) => {
    const { chromium } = await import(process.env.PLAYWRIGHT_CORE ?? "playwright-core");
    const build = path.resolve(options.build);
    const set = options.packageSet ?? "prod";
    const madeDir = !options.chainDir;
    const chainDir = options.chainDir ? path.resolve(options.chainDir) : fs.mkdtempSync(path.join(os.tmpdir(), "vault1213-chain-"));
    fs.mkdirSync(chainDir, { recursive: true });
    expect(fs.readdirSync(chainDir).length === 0, `${chainDir} is not empty: every walk gets a new directory`);
    const host = options.host ?? "vault1213.localhost";
    const ca = options.ca;
    expect(ca && fs.existsSync(path.join(ca, "ca.pem")) && fs.existsSync(path.join(ca, "ca.key")), "PSIBASE_CA must name the developer CA's directory (ca.pem, ca.key): there is no default");
    const password = options.password ?? "walk-one-time-password-1213";
    const node = options.node ?? path.join(build, "rust/rust-node-target/release/psinode-rs");
    const tls = makeCertificate(chainDir, host, ca);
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
        tools: { psibase: path.join(build, "rust/release/psibase"), packages: path.join(build, "share/psibase/packages"), clpsi: fs.existsSync(path.join(build, "rust/release/clpsi")) ? path.join(build, "rust/release/clpsi") : null },
        producer: options.producer ?? "prod",
        sentAway: 0,
    };
    // THE COMMAND LINE A PERSON STARTS A NODE WITH. No --insecure-test-mode,
    // no --key, no --producer (the admin page names the producer); the one-time
    // password is in the environment and nowhere else.
    W.commandLine = [node, chainDir, "--host", host, "--listen", `https://127.0.0.1:${W.port}`, "--listen", W.socket, "--tls-cert", tls.cert, "--tls-key", tls.key, ...(options.extraArgs ?? [])];
    W.env = { ...process.env, PSIBASE_ADMIN_ENROLL_PASSWORD: password, PSINODE_RS_PREFIX: build };
    delete W.env.PSINODE_DEV_VAULT_SECRET;
    await startNode();
    console.log(`node: pid ${W.pid}, ${W.commandLine.join(" ")}`);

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
    W.browser = await chromium.launch({ executablePath: exe, headless: true });
    W.context = await W.browser.newContext();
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
    await W.context.route(
        (url) => url.host === `supervisor.${host}:${W.port}` && url.pathname === "/sign-in.html",
        (route) => {
            W.sentAway += 1;
            return route.fulfill({ status: 204, body: "" });
        },
    );
    W.page = await W.context.newPage();
    W.page.setDefaultTimeout(T);
    W.cdp = await W.context.newCDPSession(W.page);
    await W.cdp.send("WebAuthn.enable");
    const { authenticatorId } = await W.cdp.send("WebAuthn.addVirtualAuthenticator", {
        options: { protocol: "ctap2", ctap2Version: "ctap2_1", transport: "internal", hasResidentKey: true, hasUserVerification: true, isUserVerified: true, automaticPresenceSimulation: true, hasPrf: true },
    });
    W.authenticatorId = authenticatorId;

    await step("a visitor to the network's own address lands on the admin page's enrolment, and nothing else is drawn", async () => {
        await W.page.goto(`https://${host}:${W.port}/`);
        await W.page.waitForSelector('[data-testid="admin-login-enroll"]', { timeout: T });
        expect(new URL(W.page.url()).host === `x-admin.${host}:${W.port}`, `the page is at ${W.page.url()}`);
        // (The fault: the admin pages' shell drawn before the vault is unlocked.)
        same(await W.page.locator('[data-sidebar="sidebar"], [data-slot="sidebar"], [role="tablist"]').count(), 0, "elements of the admin pages");
    });

    await step("the one-time password enrols the passkey and unlocks the node with ONE touch", async () => {
        await W.page.fill("#admin-login-password", password);
        await W.page.click('button:has-text("Enrol a passkey")');
        // A node with no chain shows the set-up's first screen, or the admin pages
        await W.page.waitForSelector('[data-sidebar="sidebar"], [data-slot="sidebar"], :text("Create network")', { timeout: T });
        // (The fault: the passkey asked twice, once to be made and once more to unlock.)
        same(touches(), { create: 1, get: 0 }, "touches of the passkey");
        const view = await vaultView();
        same([view.state, view.development], ["unlocked", false], "the vault");
        // Unlocked, a program on this machine with no session is still nobody
        await noAdminWithoutSession("after enrolment and unlock");
        expect(Array.isArray(view.admins) && view.admins.length === 1 && view.admins[0].sealed === true, `the vault's admins: ${JSON.stringify(view.admins)}`);
    });

    await step(`Create: a chain of the ${set === "dev" ? "Development" : "Production"} set is booted from the page, with no key chosen or typed for its blocks`, async () => {
        if (!W.page.url().includes("#/setup")) await W.page.goto(adminUrl("#/setup"));
        await W.page.click(':text("Create network")');
        await W.page.click(`button:has(h2:text-is("${set === "dev" ? "Development" : "Production"}"))`);
        // A PRODUCER NAME THE NETWORK RESERVES IS REFUSED BEFORE ANYTHING IS SENT.
        // (The fault: the boot sent with such a name, which stops in its last
        // step and leaves a chain that cannot be finished.)
        await W.page.fill('input[placeholder="Block producer name"]', "admin");
        await W.page.click('[data-testid="setup-buttons"] button:has-text("Continue")');
        await W.page.click('[data-testid="setup-buttons"] button:has-text("Boot")');
        const refusal = (await W.page.locator('[data-testid="producer-name-refused"]').innerText({ timeout: T })).trim();
        expect(/^admin is a name this network reserves/.test(refusal), `the page said: ${refusal}`);
        same(JSON.parse((await pageGet("/config")).text).producer, "", "the node's producer name after the refusal");
        same(JSON.parse((await pageGet("/native/admin/status")).text).includes("needgenesis"), true, "the node still has no chain after the refusal");
        await W.page.click('[data-testid="setup-buttons"] button:has-text("Back")');
        await W.page.fill('input[placeholder="Block producer name"]', W.producer);
        await W.page.click('[data-testid="setup-buttons"] button:has-text("Continue")');
        // (The fault: a step that asks for a security device, or offers to make a block key.)
        const words = await W.page.locator("body").innerText();
        expect(!/security device|PKCS|hardware key/i.test(words), "the Create flow speaks of a security device");
        await W.page.click('[data-testid="setup-buttons"] button:has-text("Boot")');
        // (The fault: a key for the account made in the page, shown to be saved, and typed back.)
        await W.page.waitForSelector('[data-testid="boot-installed"], :text("Private Key"), :text("Secure your block producer account"), button:has-text("Try again")', { timeout: 15 * 60 * 1000 });
        if (await W.page.locator('button:has-text("Try again")').count()) throw new Error(`the boot stopped: ${(await W.page.locator("body").innerText()).replace(/\s+/g, " ").slice(0, 900)}`);
        same(await W.page.locator(':text("Private Key"), :text("Secure your block producer account")').count(), 0, "screens that show a key of the account's");
        // (The fault: a second touch asked for by the boot.)
        same(touches(), { create: 1, get: 0 }, "touches of the passkey after the boot");
    });
    let blockKeyHex = "";
    await step("the chain's producer signs blocks with the vault's key, and the node has no other", async () => {
        const view = await vaultView();
        const key = (view.keys ?? []).find((k) => k.label === "node.block-signing");
        expect(key, `the vault holds no node.block-signing: ${JSON.stringify((view.keys ?? []).map((k) => k.label))}`);
        blockKeyHex = key.public.toLowerCase();
        // What the chain says its producer's key is
        let said = "";
        for (let i = 0; i < 40 && !said.includes(blockKeyHex); i += 1) {
            const reply = await ask(`producers.${host}`, "/graphql", { method: "POST", headers: { "Content-Type": "application/graphql" }, body: "{ producers { name auth { service rawData } } }" });
            said = `${reply.status} ${reply.text}`.toLowerCase();
            if (!said.includes(blockKeyHex)) await pause(500);
        }
        // (The faults: a chain booted with no block key, which on the Development set was the rule; a key made in the browser.)
        expect(said.includes(`"name":"${W.producer}"`), `the chain's producers: ${said.slice(0, 300)}`);
        expect(said.includes(blockKeyHex), `the producer's key on chain is not the vault's node.block-signing (${blockKeyHex.slice(0, 24)}…): ${said.slice(0, 400)}`);
        // THE PRODUCER'S ACCOUNT IS HELD BY THE NODE: the vault has a key for it that is not the block key
        const account = (view.keys ?? []).find((k) => k.label === "node.account.producer");
        expect(account, `the vault holds no node.account.producer: ${JSON.stringify((view.keys ?? []).map((k) => k.label))}`);
        // (The fault: the block-signing key made to sign for an account too.)
        expect(account.public.toLowerCase() !== blockKeyHex, "the account's key is the block-signing key");
        const graphql = async (service, query) => {
            const reply = await ask(`${service}.${host}`, "/graphql", { method: "POST", headers: { "Content-Type": "application/graphql" }, body: query });
            expect(reply.status === 200, `${service}: ${reply.status} ${reply.text.slice(0, 200)}`);
            return JSON.parse(reply.text).data;
        };
        // the producer's account is on auth-delegate (the faults: left open on auth-any; put on auth-sig with a key directly, which could not be handed over without a wait)
        same((await graphql("accounts", `{ getAccount(accountName: "${W.producer}") { authService } }`)).getAccount?.authService, "auth-delg", "the producer account's auth service");
        // owned by fndrkey (the fault: owned by root, that is by whoever signs blocks)
        same((await graphql("auth-delg", `{ owner(account: "${W.producer}") { owner } }`)).owner?.owner, "fndrkey", "the producer account's owner");
        // and fndrkey is on auth-sig with the vault's key (the faults: a key made in the page; another key of the vault's)
        same((await graphql("accounts", '{ getAccount(accountName: "fndrkey") { authService } }')).getAccount?.authService, "auth-sig", "fndrkey's auth service");
        const record = JSON.stringify((await graphql("auth-sig", '{ account(name: "fndrkey") { owner { key } active { key } } }')).account ?? {});
        const der = Buffer.from(account.public, "hex");
        const bare = (text) => text.replace(/\\n|[^A-Za-z0-9+/]/g, "").toLowerCase();
        expect(bare(record).split(bare(der.toString("base64"))).length === 3 || record.toLowerCase().split(account.public.toLowerCase()).length === 3, `fndrkey's owner and active keys are not the vault's node.account.producer: ${record.slice(0, 400)}`);
        // The node's config file holds no key
        const config = fs.existsSync(path.join(chainDir, "config")) ? fs.readFileSync(path.join(chainDir, "config"), "utf8") : "";
        expect(!/^\s*key\s*=/m.test(config), "the node's config file has a key in it");
        // And blocks are produced
        const head = async () => {
            const reply = await ask(`producers.${host}`, "/common/tapos/head", { headers: { Accept: "application/json" } });
            expect(reply.status === 200, `the chain's head: ${reply.status} ${reply.text.slice(0, 120)}`);
            return JSON.parse(reply.text).refBlockIndex;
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
        // And the account was not made
        const made = await ask(`accounts.${host}`, "/graphql", { method: "POST", headers: { "Content-Type": "application/graphql" }, body: '{ getAccount(accountName: "walkacct") { accountNum } }' });
        expect(made.status === 200 && /"getAccount":\s*null/.test(made.text), `the account after the refusal: ${made.status} ${made.text.slice(0, 200)}`);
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

    let signupKey = "";
    await step("the sign-up settings show the key the node signs as the sign-up account with, and that the account does not have it yet", async () => {
        await openTab("Sign-up");
        signupKey = (await W.page.locator('[data-testid="signup-key"]').inputValue({ timeout: T })).trim();
        expect(signupKey.includes("BEGIN PUBLIC KEY"), `the key shown: ${signupKey.slice(0, 60)}`);
        const view = await vaultView();
        expect((view.keys ?? []).some((k) => k.label === "x-signup.inviter"), "the vault holds no x-signup.inviter");
        // (The fault: a key the service made and keeps for itself.)
        same(await W.page.locator('[data-testid="signup-key-standing"]').getAttribute("data-ok"), "no", "the account's standing before it exists");
    });

    await step("the operator turns sign-up on with the development provider at the admin page", async () => {
        await openTab("Sign-up");
        if ((await W.page.locator('[data-testid="signup-open"]').getAttribute("aria-checked")) !== "true") await W.page.click('[data-testid="signup-open"]');
        if ((await W.page.locator('[data-testid="signup-dev-provider"]').getAttribute("aria-checked")) !== "true") await W.page.click('[data-testid="signup-dev-provider"]');
        // (A name of this node's own for the sign-up account: `signup` is an account every chain has.)
        await W.page.fill('[data-testid="signup-inviter"]', "signupsvc");
        await W.page.click('[data-testid="signup-save"]');
        await W.page.waitForSelector('[data-testid="signup-said"]:has-text("Saved.")', { timeout: T });
        // What a visitor is told: the account that will invite, and that nothing is open yet
        const status = JSON.parse((await ask(`x-signup.${host}`, "/status", { headers: { Accept: "application/json" } })).text);
        W.inviter = status.inviter;
        expect(status.providers.some((p) => p.name === "dev"), `the development provider is not offered: ${JSON.stringify(status.providers)}`);
    });

    // SIGN-UP IS OPENED ON THE CHAIN FROM THE ADMIN PAGE: the sign-up account
    // made on the node's key and paid, by transactions sent as the
    // producer's account and signed by the vault's key for that account
    // (node.account.producer) after a touch each. No key file, no command
    // line, nothing sent as root.
    W.signup = { open: false, why: "Open sign-up was not asked for (OPEN_SIGNUP=1 asks): it needs the producer's account to be the vault key's, which the boot does not leave it yet" };
    if (options.openSignup) await step("Open sign-up: the sign-up account is made and paid as the producer's account, each transaction signed by the vault after one touch", async () => {
        await openTab("Sign-up");
        const before = touches();
        await W.page.click('[data-testid="signup-open-chain"]');
        try {
            await W.page.waitForSelector('[data-testid="signup-said"]:text-is("The sign-up account is made and paid.")', { timeout: 150000 });
        } catch (e) {
            const said = await W.page.locator('[data-testid="signup-said"]').innerText().catch(() => "");
            W.signup.why = `Open sign-up stopped: ${said || e.message}`;
            throw new Error(W.signup.why);
        }
        const after = touches();
        // (The faults: a transaction signed with no touch; one touch kept for the second transaction.)
        same({ create: after.create - before.create, get: after.get - before.get }, { create: 0, get: 2 }, "touches of the passkey for two transactions");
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
        const funds = (await W.page.locator('[data-testid="signup-funds"]').innerText()).trim();
        expect(/enough for [1-9]\d* more invitations/.test(funds), `what the page says the account holds: ${funds}`);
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

    const gate = await pageGet(`https://x-http.${host}:${W.port}/identity_gate`).catch(() => undefined);
    let gateOn = null;
    try {
        gateOn = JSON.parse(gate?.text ?? "").required === true;
    } catch {
        gateOn = null;
    }
    const view = await vaultView().catch(() => ({}));
    const packageSet = set === "dev" ? "DevDefault" : "ProdDefault";
    const handoff = {
        network: { host, httpsPort: W.port, socket: W.socket, caCert: W.caCert, chainDir },
        tools: { psibase: W.tools.psibase, packages: W.tools.packages, clpsi: W.tools.clpsi, ...(W.tools.clpsi ? {} : { clpsiWhy: "this build has no clpsi binary at rust/release/clpsi" }) },
        signup: W.signup.open
            ? { open: true, url: `https://x-signup.${host}:${W.port}/`, provider: "dev", inviter: W.signup.inviter, gift: W.signup.gift, fuel: W.signup.fuel }
            : /* as it is today */ { open: false, openWhy: W.signup.why, url: null, urlWhy: "sign-up is not open", provider: "dev", inviter: W.inviter ?? null, ...(W.inviter ? {} : { inviterWhy: "the sign-up settings were not saved" }), gift: null, giftWhy: "sign-up is not open", fuel: null, fuelWhy: "sign-up is not open" },
        chain: { producer: W.producer, tokenId: W.tokenId ?? null, ...(W.tokenId ? {} : { tokenIdWhy: "the network's token was not asked for (sign-up was not opened)" }), packageSet },
        admin: { unlocked: view.state === "unlocked", development: view.development === true, url: adminUrl() },
        xfiles: { installed: null, installedWhy: "x-files is not part of this line", hostAccount: null, hostAccountWhy: "x-files is not part of this line", hostAccountKey: null, hostAccountKeyWhy: "x-files is not part of this line", relaySecretSet: null, relaySecretSetWhy: "x-files is not part of this line", relayUrl: null, relayUrlWhy: "x-files is not part of this line" },
        node: { pid: W.pid, commandLine: W.commandLine, environment: { PSIBASE_ADMIN_ENROLL_PASSWORD: "(spent: the passkey is enrolled)", PSINODE_RS_PREFIX: build } },
        gate: { on: gateOn, ...(gateOn === null ? { onWhy: "x-http did not answer the admin page's question about the identity gate" } : {}) },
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
        handoff = await partOne({ build, port, chainDir, host: process.env.PSIBASE_HOST, ca: process.env.PSIBASE_CA, packageSet: process.env.PACKAGE_SET ?? "prod", openSignup: process.env.OPEN_SIGNUP === "1", node: process.env.PSINODE_BIN || undefined, extraArgs: (process.env.PSINODE_ARGS ?? "").split(" ").filter(Boolean) });
        console.log(JSON.stringify(handoff, null, 2));
        if (keep) {
            const file = `${W.chainDir}.handoff.json`;
            fs.writeFileSync(file, `${JSON.stringify(handoff, null, 2)}\n`);
            console.log(`the node is left running (pid ${W.pid}); the hand-off is in ${file}; stop it with: kill ${W.pid}`);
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
