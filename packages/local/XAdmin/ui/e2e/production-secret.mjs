// A SIGN-IN PROVIDER'S CLIENT SECRET IS NOWHERE BUT THE NODE'S VAULT AND
// THE REQUEST THAT PRESENTS IT TO THE PROVIDER. Walked on a node started as
// a person starts one (no --insecure-test-mode, https, a passkey), with
// every logger of the node at `Severity >= debug`.
//
//   node production-secret.mjs <build-dir> <node-port> <provider-port>
//
//   PSIBASE_CA     a CA's directory, ca.pem and ca.key (REQUIRED: see
//                  production-walk.mjs). The node's certificate and the
//                  stand-in provider's are made from it, and the node is
//                  told to trust it for what it asks of the provider
//                  (--tls-trustfile)
//   PSIBASE_HOST   the node's host name (default secret1214.localhost)
//
// THE PROVIDER IS A STAND-IN on this machine, over https: GitHub itself is
// asked nothing. The node's sign-up service is set up for the provider
// named `github` with a client id, its three addresses pointed at the
// stand-in, and its client secret set AT THE ADMIN PAGE with one touch: a
// value made for this run, which is what is searched for afterwards.
//
// A visitor then goes through the provider five ways:
//   - a sign-in that the provider grants (the secret in the form, as for
//     GitHub);
//   - one the provider answers 400;
//   - one where the provider's token address cannot be reached;
//   - one where the provider's answer is not what a provider answers;
//   - one that is granted with the secret presented in an Authorization
//     header (`token_auth: basic`).
//
// AFTERWARDS THE SECRET IS SEARCHED FOR, as it is, in base64 (both
// alphabets), percent-encoded, and as base64 of "<client id>:<secret>" (what
// a Basic header carries), in:
//   - everything the node wrote (its standard output and error, which the
//     walk keeps in <chain-dir>/node.log);
//   - everything the admin page's Logs socket was sent during the run, at
//     `debug`;
//   - what the node's own addresses answer its admin: /native/admin/status,
//     perf, metrics, health/info, keys, keys/devices; x-admin /config and
//     /vault; x-signup /config, /secrets and /status;
//   - every reply every visitor's browser was given, the failures' included;
//   - every file of the chain directory, the vault's among them (where it
//     is kept, encrypted): no file holds it in the clear.
// It IS found in what the stand-in provider was sent, which shows that the
// search finds it where it is.
//
// WHAT IS NOT SHOWN: GitHub itself (its addresses, its answers, its errors'
// own texts); a real passkey device; the node's memory; a core file; what a
// proxy in front of the node logs.
//
// Each step says the fault it is there to catch.
import fs from "node:fs";
import https from "node:https";
import os from "node:os";
import path from "node:path";
import { pathToFileURL } from "node:url";

import { ask, close, expect, makeCertificate, pageAskNode, partOne, pause, results, same, setSecret, step, walk } from "./production-walk.mjs";

const T = 30000;

const main = async () => {
    const [build, port, providerPort] = process.argv.slice(2);
    const ca = process.env.PSIBASE_CA;
    if (!build || !/^\d+$/.test(port ?? "") || !/^\d+$/.test(providerPort ?? "") || port === providerPort || !ca) {
        console.error("usage: PSIBASE_CA=<a CA's directory> node production-secret.mjs <build-dir> <node-port> <provider-port>");
        process.exit(2);
    }
    const host = process.env.PSIBASE_HOST ?? "secret1214.localhost";
    const caCert = path.join(ca, "ca.pem");
    const providerHost = "provider-standin.localhost";
    const providerDir = fs.mkdtempSync(path.join(os.tmpdir(), "secret-provider-"));
    // The value that is searched for: made for this run, and like nothing else the node holds
    const SECRET = `walk-client-secret-${Date.now().toString(36)}-Zq7Jx2Vb9Lm4Tn6Rw8`;
    const CLIENT = "Iv1.secretwalkclient";
    const b64 = (text) => Buffer.from(text).toString("base64");
    const needles = [
        ["as it is", SECRET],
        ["in base64", b64(SECRET)],
        ["in base64 without padding", b64(SECRET).replace(/=+$/, "")],
        ["in base64url", Buffer.from(SECRET).toString("base64url")],
        ["percent-encoded", encodeURIComponent(SECRET)],
        ['as base64 of "<client id>:<secret>"', b64(`${CLIENT}:${SECRET}`)],
        ['as base64 of "<client id>:<secret>" without padding', b64(`${CLIENT}:${SECRET}`).replace(/=+$/, "")],
    ];
    /** How many times, and in which forms, the secret is in `bytes`. */
    const found = (bytes) => {
        const buffer = Buffer.isBuffer(bytes) ? bytes : Buffer.from(String(bytes));
        const forms = needles.filter(([, needle]) => buffer.includes(needle)).map(([form]) => form);
        return [...new Set(forms)];
    };

    // THE STAND-IN PROVIDER. What it is asked is kept, for the walk to read.
    const provider = { asked: [], how: "grant", server: undefined, visitor: 0 };
    const startProvider = () => {
        const tls = makeCertificate(providerDir, providerHost, ca);
        provider.server = https.createServer({ key: fs.readFileSync(tls.key), cert: fs.readFileSync(tls.cert) }, (req, res) => {
            const chunks = [];
            req.on("data", (c) => chunks.push(c));
            req.on("end", () => {
                const body = Buffer.concat(chunks).toString();
                const url = new URL(req.url, `https://${providerHost}`);
                provider.asked.push({ method: req.method, path: url.pathname, url: req.url, headers: { ...req.headers }, body });
                const answer = (status, type, text, headers = {}) => {
                    res.writeHead(status, { "Content-Type": type, "Content-Length": Buffer.byteLength(text), ...headers });
                    res.end(text);
                };
                if (req.method === "GET" && url.pathname === "/authorize") {
                    // The visitor signs in at the provider, which sends them back with a code
                    const back = new URL(url.searchParams.get("redirect_uri"));
                    back.searchParams.set("code", `code-${provider.how}-${provider.visitor}`);
                    back.searchParams.set("state", url.searchParams.get("state") ?? "");
                    return answer(302, "text/plain", "", { Location: back.toString() });
                }
                if (req.method === "POST" && url.pathname === "/token") {
                    if (provider.how === "refuse") return answer(400, "application/json", JSON.stringify({ error: "invalid_client", error_description: "The client_secret passed is incorrect." }));
                    if (provider.how === "garbage") return answer(200, "text/html", "<html><body>Service unavailable</body></html>");
                    return answer(200, "application/json", JSON.stringify({ access_token: `token-${provider.visitor}`, token_type: "bearer" }));
                }
                if (req.method === "GET" && url.pathname === "/user") return answer(200, "application/json", JSON.stringify({ id: 9000 + provider.visitor, login: `octo-${provider.visitor}` }));
                return answer(404, "text/plain", "no such address");
            });
        });
        return new Promise((resolve, reject) => provider.server.once("error", reject).listen(Number(providerPort), "127.0.0.1", resolve));
    };
    const at = (target, p = providerPort) => `https://${providerHost}:${p}${target}`;

    const replies = [];
    const socketFrames = [];
    let logPage;

    try {
        // THE NODE: part one of the production walk, with every logger at debug and the walk's CA trusted for what the node asks of others.
        await partOne({ build, port, host, ca, packageSet: process.env.PACKAGE_SET ?? "prod", openSignup: true, extraArgs: ["--tls-trustfile", caCert], logFilter: "Severity >= debug" });
        const W = walk();
        expect(results.failed.length === 0, "the node's own walk failed: the secret is not walked");
        const nodeLog = () => fs.readFileSync(path.join(W.chainDir, "node.log"));

        await step("the node writes its log at debug, and the admin page's Logs socket is listened to from here on", async () => {
            // (The fault of the walk itself: a search of a log that was written at `info`, which shows nothing.)
            expect(nodeLog().includes("[debug]"), `the node's log has no line at debug: ${W.chainDir}/node.log`);
            logPage = await W.context.newPage();
            logPage.on("websocket", (socket) => {
                if (!new URL(socket.url()).pathname.endsWith("/native/admin/log")) return;
                socket.on("framereceived", (frame) => socketFrames.push(String(frame.payload)));
            });
            await logPage.goto(`https://x-admin.${host}:${port}/#/logs`);
            await logPage.click('[data-testid="log-level-debug"]', { timeout: T });
            for (let i = 0; i < 60 && socketFrames.length === 0; i += 1) await pause(500);
            expect(socketFrames.length > 0, "the Logs socket was sent nothing in 30 s at debug");
        });

        await step("the operator sets the provider's client secret at the admin page with one touch, and the sign-up service is pointed at the stand-in provider", async () => {
            await startProvider();
            await setSecret("x-signup.github", SECRET);
            const config = JSON.parse((await pageAskNode("x-signup", "/config")).text);
            delete config.oauth_callback;
            config.providers = [{ name: "github", client_id: CLIENT, authorize_url: at("/authorize"), token_url: at("/token"), user_url: at("/user"), id_field: "id", handle_field: "login" }];
            const put = await pageAskNode("x-signup", "/config", { method: "PUT", body: JSON.stringify(config) });
            same(put.status, 200, `the configuration with the stand-in provider: ${put.text.slice(0, 200)}`);
            const status = JSON.parse((await ask(`x-signup.${host}`, "/status", { headers: { Accept: "application/json" } })).text);
            expect(status.open && status.providers.some((p) => p.name === "github"), `GitHub is not offered: ${JSON.stringify(status)}`);
        });

        /** One visitor goes through the provider. Returns where their browser ended, and what it showed. */
        const visits = async (how, { tokenUrl = at("/token"), tokenAuth } = {}) => {
            provider.how = how;
            provider.visitor += 1;
            const config = JSON.parse((await pageAskNode("x-signup", "/config")).text);
            delete config.oauth_callback;
            config.providers = config.providers.map((p) => (p.name === "github" ? { ...p, token_url: tokenUrl, token_auth: tokenAuth ?? "post" } : p));
            same((await pageAskNode("x-signup", "/config", { method: "PUT", body: JSON.stringify(config) })).status, 200, "the provider's settings for this visit");
            const context = await W.browser.newContext();
            try {
                context.on("response", async (response) => {
                    const entry = { visit: `${provider.visitor} (${how})`, url: response.url(), status: response.status(), headers: JSON.stringify(response.headers()), text: "" };
                    replies.push(entry);
                    entry.text = await response.text().catch(() => "");
                });
                const page = await context.newPage();
                await page.goto(`https://x-signup.${host}:${port}/?${new URLSearchParams({ app: "home", path: "/" })}`);
                await page.click('#providers button[data-provider="github"]', { timeout: T });
                // To the provider and back. The browser ends on the way to its invitation (this host's /ready, then the
                // invite's own page), or back at this host's first page, which says why not (and takes the reason out of its address).
                const mine = () => replies.filter((r) => r.visit === `${provider.visitor} (${how})`);
                const back = () => mine().find((r) => new URL(r.url).pathname === "/oauth/callback");
                let ended;
                for (const until = Date.now() + 90000; Date.now() < until && !ended; ) {
                    const url = new URL(page.url());
                    const notice = url.host === `x-signup.${host}:${port}` && url.pathname === "/" ? (await page.locator("#notice:not([hidden])").innerText().catch(() => "")).trim() : "";
                    if (url.host === `invite.${host}:${port}` || (url.host === `x-signup.${host}:${port}` && url.pathname === "/ready")) ended = { invited: true };
                    else if (notice && back()) ended = { invited: false, notice };
                    else await pause(300);
                }
                const callback = back();
                const sent = callback ? (JSON.parse(callback.headers).location ?? "") : "";
                const why = sent.includes("provider_error=") ? new URL(sent, `https://x-signup.${host}:${port}`).searchParams.get("provider_error") : null;
                return { ...(ended ?? { invited: false, notice: "" }), ended: Boolean(ended), why, callback: callback ? `${callback.status} ${sent}` : "the browser was never sent back to this host", address: page.url() };
            } finally {
                await pause(500);
                await context.close();
            }
        };
        const tokenRequests = () => provider.asked.filter((a) => a.path === "/token");

        await step("a sign-in the provider grants: the provider is presented the secret from the vault, in the request's body and nowhere else of it", async () => {
            const before = tokenRequests().length;
            const ended = await visits("grant");
            expect(ended.invited, `the visitor was not sent on to an invitation: ${JSON.stringify(ended)}`);
            const asked = tokenRequests().slice(before);
            same(asked.length, 1, "requests for a token");
            const form = new URLSearchParams(asked[0].body);
            // (The faults: a secret that is not the vault's; one that is not sent at all on a node that is not a test node.)
            same([form.get("client_id"), form.get("client_secret")], [CLIENT, SECRET], "the client id and secret the provider was presented");
            // (The fault: the secret in an address, which servers and proxies write down.)
            same(found(asked[0].url), [], "the secret in the address of the request");
            same(found(JSON.stringify(asked[0].headers)), [], "the secret in the headers of the request");
            // ... and the search finds it where it is
            expect(found(asked[0].body).includes("as it is") || found(asked[0].body).includes("percent-encoded"), "the search does not find the secret in the request that carries it");
        });

        await step("a sign-in the provider refuses (400): the visitor is told so, and not in the provider's words", async () => {
            const ended = await visits("refuse");
            console.log(`     the visitor was sent back with "${ended.why}" and told: ${ended.notice}`);
            // (The fault: a visitor left waiting, or sent back with nothing said.)
            expect(ended.ended && !ended.invited && ended.notice, `the visitor was not told: ${JSON.stringify(ended)}`);
            // (The fault: the provider's answer, or the request that got it, passed on to the visitor.)
            expect(!/client_secret|invalid_client/.test(ended.notice + ended.address + ended.callback), `the visitor was shown the provider's own answer: ${JSON.stringify(ended)}`);
        });

        await step("a sign-in whose provider cannot be reached: the visitor is told so", async () => {
            const closed = Number(providerPort) + 1;
            const ended = await visits("grant", { tokenUrl: at("/token", closed) });
            console.log(`     the visitor was sent back with "${ended.why}" and told: ${ended.notice}`);
            expect(ended.ended && !ended.invited && ended.notice, `the visitor was not told: ${JSON.stringify(ended)}`);
        });

        await step("a sign-in whose provider answers what is no answer: the visitor is told so", async () => {
            const ended = await visits("garbage");
            console.log(`     the visitor was sent back with "${ended.why}" and told: ${ended.notice}`);
            expect(ended.ended && !ended.invited && ended.notice, `the visitor was not told: ${JSON.stringify(ended)}`);
        });

        await step("a provider that takes the secret in an Authorization header is presented it there, and not in the body or the address", async () => {
            const before = tokenRequests().length;
            const ended = await visits("grant", { tokenAuth: "basic" });
            expect(ended.invited, `the visitor was not sent on to an invitation: ${JSON.stringify(ended)}`);
            const asked = tokenRequests().slice(before);
            same(asked.length, 1, "requests for a token");
            same(asked[0].headers.authorization, `Basic ${b64(`${CLIENT}:${SECRET}`)}`, "the Authorization header the provider was presented");
            // (The fault: the secret sent a second time where a provider that reads a header does not look, or in the address.)
            same(found(asked[0].body), [], "the secret in the body of the request");
            same(found(asked[0].url), [], "the secret in the address of the request");
        });

        await step("THE SECRET IS IN NOTHING THE NODE WROTE, SAID OR KEPT IN THE CLEAR: its log, the Logs socket, what its addresses answer, every reply to a visitor, and every file of the chain directory", async () => {
            // (The faults: a secret echoed in an error's text, written to the log at debug, said in an answer, or stored outside the vault.)
            await pause(3000);
            const places = [];
            const look = (place, bytes) => places.push({ place, bytes: Buffer.byteLength(Buffer.isBuffer(bytes) ? bytes : String(bytes)), found: found(bytes) });

            const log = nodeLog();
            look("the node's log (standard output and error), at debug", log);
            look(`the admin page's Logs socket, ${socketFrames.length} messages at debug`, socketFrames.join("\n"));

            for (const target of ["/native/admin/status", "/native/admin/perf", "/native/admin/metrics", "/native/admin/health/info", "/native/admin/keys", "/native/admin/keys/devices", "/config", "/vault"]) {
                const reply = await W.page.evaluate(async (t) => {
                    const r = await fetch(t, { credentials: "same-origin", cache: "no-store" });
                    return { status: r.status, text: await r.text() };
                }, target);
                look(`GET x-admin${target} (${reply.status})`, reply.text);
            }
            for (const target of ["/config", "/secrets", "/inviter"]) {
                const reply = await pageAskNode("x-signup", target);
                look(`GET x-signup${target} (${reply.status})`, reply.text);
            }
            const status = await ask(`x-signup.${host}`, "/status", { headers: { Accept: "application/json" } });
            look(`GET x-signup/status (${status.status})`, status.text);

            look(`the replies the visitors' browsers were given, ${replies.length} of them (addresses, headers and bodies)`, replies.map((r) => `${r.status} ${r.url}\n${r.headers}\n${r.text}`).join("\n"));

            // Every file of the chain directory, as it is on disk now
            const files = [];
            const walkDir = (dir) => {
                for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
                    const file = path.join(dir, entry.name);
                    if (entry.isDirectory()) walkDir(file);
                    else if (entry.isFile()) files.push(file);
                }
            };
            walkDir(W.chainDir);
            const vaultFiles = files.filter((f) => path.basename(f) === "vault");
            expect(vaultFiles.length === 1, `the chain directory has ${vaultFiles.length} files named vault: ${vaultFiles.join(", ")}`);
            let others = 0;
            const holding = [];
            for (const file of files) {
                if (file === path.join(W.chainDir, "node.log") || vaultFiles.includes(file)) continue;
                const forms = found(fs.readFileSync(file));
                others += fs.statSync(file).size;
                if (forms.length) holding.push(`${path.relative(W.chainDir, file)} (${forms.join(", ")})`);
            }
            places.push({ place: `the chain directory's other files, ${files.length - 1 - vaultFiles.length} of them`, bytes: others, found: holding });
            look("the vault's own file (where the secret is kept, encrypted)", fs.readFileSync(vaultFiles[0]));

            for (const p of places) console.log(`     ${p.found.length ? "FOUND" : "not in"} ${p.place} [${p.bytes} bytes searched]${p.found.length ? `: ${p.found.join("; ")}` : ""}`);
            const hits = places.filter((p) => p.found.length);
            expect(hits.length === 0, `the secret was found in ${hits.length} place(s): ${hits.map((p) => `${p.place}: ${p.found.join("; ")}`).join(" | ")}`);
            // What was searched was not empty
            expect(log.length > 10000 && socketFrames.length > 10 && replies.length > 10, `little was searched: ${log.length} bytes of log, ${socketFrames.length} socket messages, ${replies.length} replies`);
            // ... and the secret is still in the vault, by name
            const vault = JSON.parse(await W.page.evaluate(async () => (await fetch("/vault", { credentials: "same-origin", cache: "no-store" })).text()));
            expect(vault.secrets.includes("x-signup.github"), "the secret is not in the vault any more");
        });
    } catch (e) {
        results.failed.push(`the walk itself: ${e?.message ?? e}`);
        console.log(`FAIL the walk stopped: ${e?.stack ?? e}`);
    } finally {
        await logPage?.close().catch(() => undefined);
        provider.server?.closeAllConnections?.();
        await new Promise((done) => (provider.server?.listening ? provider.server.close(done) : done()));
        fs.rmSync(providerDir, { recursive: true, force: true });
        // (The node's directory is the one its walk made, which `close` removes with the node stopped.)
        await close().catch((e) => console.log(`cleaning up: ${e.message}`));
    }
    console.log(`${results.passed} passed, ${results.failed.length} failed${results.failed.length ? `: ${results.failed.join("; ")}` : ""}`);
    process.exit(results.failed.length ? 1 : 0);
};

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) await main();
