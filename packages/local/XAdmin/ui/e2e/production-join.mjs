// A SECOND NODE JOINS THE FIRST, both started as a person starts one (no
// --insecure-test-mode, https, a passkey that makes and unlocks each
// node's vault), walked in a browser.
//
//   node production-join.mjs <build-dir> <portA> <portB>
//
//   PSIBASE_CA     a CA's directory, ca.pem and ca.key (REQUIRED: see
//                  production-walk.mjs). Both nodes' certificates are made
//                  from it, the walk's browser trusts exactly it, and node B
//                  is told to trust it for its connection to node A
//                  (--tls-trustfile)
//   PSIBASE_HOST   node A's host name (default joina.localhost);
//   PSIBASE_HOST_B node B's (default joinb.localhost): each node has a name
//                  of its own, as two operators' nodes do
//
// NODE A is production-walk.mjs's part one (its chain booted from the admin
// page), with its browser kept. NODE B is started here with a chain
// directory, a host name, a port and a certificate of its own; its admin
// enrols a passkey in a second browser context, with a passkey device of its
// own, and joins A from the admin page's "Join network".
//
// SIGN-UP IS EACH NODE'S OWN (its settings, the key it signs as the sign-up
// account with, and that account's funds): node A's admin opens it at A,
// node B's does not. The walk shows what a visitor is offered at each, and
// records, as a data point and not as a rule, what node B's admin page says
// when its admin presses "Open sign-up" there.
//
// Both nodes are stopped by their PIDs at the end and both chain directories
// (made under the system's temporary directory) are removed, by their paths.
//
// WHAT IS NOT SHOWN: what production-walk.mjs does not show (a real passkey
// device, Safari, a public name); two machines (both nodes are on this one,
// and B reaches A at 127.0.0.1); a third node; B producing blocks.
//
// Each step says the fault it is there to catch.
import { spawn } from "node:child_process";
import fs from "node:fs";
import https from "node:https";
import os from "node:os";
import path from "node:path";
import { pathToFileURL } from "node:url";

import { ask as askA, askChain, close, expect, makeCertificate, pageAskNode, partOne, pause, results, same, signingHead, step, walk } from "./production-walk.mjs";

const T = 30000;

const main = async () => {
    const [build, portA, portB] = process.argv.slice(2);
    const ca = process.env.PSIBASE_CA;
    if (!build || !/^\d+$/.test(portA ?? "") || !/^\d+$/.test(portB ?? "") || portA === portB || !ca) {
        console.error("usage: PSIBASE_CA=<a CA's directory> node production-join.mjs <build-dir> <portA> <portB>");
        process.exit(2);
    }
    const hostA = process.env.PSIBASE_HOST ?? "joina.localhost";
    const hostB = process.env.PSIBASE_HOST_B ?? "joinb.localhost";
    const dirB = fs.mkdtempSync(path.join(os.tmpdir(), "join-b-"));
    const password = "join-walk-one-time-password-b";
    const B = { host: hostB, port: Number(portB), dir: dirB, socket: path.join(dirB, "socket"), pid: undefined };
    const caCert = path.join(ca, "ca.pem");

    /** A request to node B's https port as a program on this machine makes it. */
    const askB = (name, target, { method = "GET", headers = {}, body } = {}) =>
        new Promise((resolve, reject) => {
            const request = https.request(
                { host: "127.0.0.1", port: B.port, servername: name, path: target, method, ca: fs.readFileSync(caCert), headers: { Host: `${name}:${B.port}`, ...headers } },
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
    const stopB = async () => {
        if (!B.pid) return;
        try {
            process.kill(B.pid, "SIGTERM");
        } catch {
            /* gone */
        }
        for (let i = 0; i < 60; i += 1) {
            try {
                process.kill(B.pid, 0);
            } catch {
                break;
            }
            await pause(500);
        }
        B.pid = undefined;
    };
    /** What a browser that opens an address at node B is answered. */
    const opens = (name, target = "/") => askB(name, target, { headers: { Accept: "text/html", "Accept-Encoding": "br, gzip", "Sec-Fetch-Mode": "navigate", "Sec-Fetch-Dest": "document" } });
    /** B's admin page asks B itself (its own host, its session). */
    const pageB = (target) => B.page.evaluate(async (t) => {
        const r = await fetch(t, { credentials: "same-origin", cache: "no-store" });
        return { status: r.status, text: await r.text() };
    }, target);

    try {
        // NODE A: a chain booted from its admin page (production-walk.mjs, every step of it).
        // (Sign-up is opened at node A by its admin: what node B's admin has not done is told apart from it below.)
        await partOne({ build, port: portA, host: hostA, ca, packageSet: process.env.PACKAGE_SET ?? "prod", openSignup: true });
        const A = walk();
        expect(results.failed.length === 0, "node A's own walk failed: the join is not walked");

        await step("node A's admin lets other nodes connect to it: Peers, Settings, \"Accept all incoming P2P connections\"", async () => {
            await A.page.goto(`https://x-admin.${hostA}:${portA}/#/peers`);
            await A.page.getByRole("tab", { name: "Settings", exact: true }).click();
            await A.page.click("#p2p-all");
            // (The fault: the choice shown and not kept by the node, so that B's connection is refused.)
            let said;
            for (let i = 0; i < 40 && said !== true; i += 1) {
                said = JSON.parse(await A.page.evaluate(async () => (await fetch("/config", { credentials: "same-origin", cache: "no-store" })).text())).p2p;
                if (said !== true) await pause(250);
            }
            same(said, true, "node A's p2p setting");
        });

        await step("node B, started as a person starts one with a name and a certificate of its own, is unlocked by its own admin's passkey and has no chain", async () => {
            const tls = makeCertificate(dirB, hostB, ca);
            const node = process.env.PSINODE_BIN || path.join(path.resolve(build), "rust/rust-node-target/release/psinode-rs");
            const commandLine = [node, dirB, "--host", hostB, "--listen", `https://127.0.0.1:${B.port}`, "--listen", B.socket, "--tls-cert", tls.cert, "--tls-key", tls.key, "--tls-trustfile", caCert];
            const env = { ...process.env, PSIBASE_ADMIN_ENROLL_PASSWORD: password, PSINODE_RS_PREFIX: path.resolve(build) };
            delete env.PSINODE_DEV_VAULT_SECRET;
            const log = fs.openSync(path.join(dirB, "node.log"), "a");
            const child = spawn(commandLine[0], commandLine.slice(1), { env, stdio: ["ignore", log, log], detached: true });
            child.unref();
            B.pid = child.pid;
            console.log(`node B: pid ${B.pid}, ${commandLine.join(" ")}`);
            let up = false;
            for (let i = 0; i < 120 && !up; i += 1) {
                if (child.exitCode !== null) throw new Error(`node B stopped at its start (status ${child.exitCode}): see ${dirB}/node.log`);
                up = await askB(`x-admin.${hostB}`, "/admin-login/state").then((r) => r.status === 200, () => false);
                if (!up) await pause(500);
            }
            expect(up, `node B's https port did not answer in 60 s: see ${dirB}/node.log`);
            // B's admin: another person, another browser profile, another passkey device
            B.context = await A.browser.newContext();
            B.page = await B.context.newPage();
            B.page.setDefaultTimeout(T);
            const cdp = await B.context.newCDPSession(B.page);
            await cdp.send("WebAuthn.enable");
            await cdp.send("WebAuthn.addVirtualAuthenticator", {
                options: { protocol: "ctap2", ctap2Version: "ctap2_1", transport: "internal", hasResidentKey: true, hasUserVerification: true, isUserVerified: true, automaticPresenceSimulation: true, hasPrf: true },
            });
            await B.page.goto(`https://x-admin.${hostB}:${B.port}/`);
            await B.page.waitForSelector('[data-testid="admin-login-enroll"]', { timeout: T });
            await B.page.fill("#admin-login-password", password);
            await B.page.click('button:has-text("Enrol a passkey")');
            await B.page.waitForSelector(':text("Join network")', { timeout: T });
            const vault = JSON.parse((await pageB("/vault")).text);
            same([vault.state, vault.development], ["unlocked", false], "node B's vault");
            // (The fault: a node that makes a chain of its own at its start.)
            same(JSON.parse((await pageB("/native/admin/status")).text).includes("needgenesis"), true, "node B has no chain yet");
        });

        await step("unlocked and with no chain, node B sends a visitor to its admin page from every address, the sign-up service's among them", async () => {
            const other = await opens(`tokens.${hostB}`);
            same([other.status, other.headers.location], [302, `https://x-admin.${hostB}:${B.port}/`], "an app's address at a node with no chain");
            // (The fault: the sign-up page shown at a node that has no network to sign up to.)
            for (const target of ["/", "/status"]) {
                const signup = await opens(`x-signup.${hostB}`, target);
                same([signup.status, signup.headers.location ?? null], [other.status, other.headers.location], `x-signup${target} at a node with no chain`);
            }
        });

        await step("on the node's TLS listener a client's forwarding headers steer nothing: the address a visitor is sent to is https whatever they say", async () => {
            // (The fault: X-Forwarded-Proto believed from anybody who connects, so that a client chooses the scheme of the addresses the node writes.)
            for (const name of [`tokens.${hostB}`, `x-signup.${hostB}`])
                for (const said of [{ "X-Forwarded-Proto": "http" }, { Forwarded: "proto=http" }, { "X-Forwarded-Proto": "http", "X-Forwarded-For": "203.0.113.9" }]) {
                    const reply = await askB(name, "/", { headers: { Accept: "text/html", "Sec-Fetch-Mode": "navigate", "Sec-Fetch-Dest": "document", ...said } });
                    same([reply.status, reply.headers.location], [302, `https://x-admin.${hostB}:${B.port}/`], `${name} with ${JSON.stringify(said)}`);
                }
        });

        let toast = "";
        await step("Join network with node A's address: the page says it connected to node A", async () => {
            await B.page.goto(`https://x-admin.${hostB}:${B.port}/#/setup/join`);
            // What the page shows from here on is watched as it is drawn, not asked now and then: see the next step.
            await B.page.evaluate(() => {
                window.__noChainShown = [];
                const look = () => {
                    if (document.body.innerText.includes("No chain running")) window.__noChainShown.push(Date.now());
                };
                new MutationObserver(look).observe(document.body, { childList: true, subtree: true, characterData: true });
                look();
            });
            await B.page.fill('input[placeholder="URL"]', `https://${hostA}:${portA}/`);
            await B.page.click('button[type="submit"]');
            const said = B.page.locator('[role="status"], [data-state="open"]').filter({ hasText: "Connected to" }).first();
            await said.waitFor({ timeout: 60000 });
            // (Until the node has answered the join it has no peer and no chain, and saying so is right.)
            B.joined = await B.page.evaluate(() => Date.now());
            toast = (await said.innerText()).replace(/\s+/g, " ").trim();
            // (The fault: the node's own connect address named as what it connected to.)
            expect(!toast.includes(`x-peers.${hostB}`) && !toast.includes("/connect"), `the page said: ${toast}`);
            expect(toast.includes(`https://${hostA}:${portA}`), `the page does not name node A (https://${hostA}:${portA}): ${toast}`);
        });

        await step("from the join until node B has node A's chain, its admin page never says that no chain is running", async () => {
            let status = [];
            for (const until = Date.now() + 90000; Date.now() < until; ) {
                status = JSON.parse((await pageB("/native/admin/status")).text);
                if (!status.includes("needgenesis")) break;
                await pause(250);
            }
            expect(!status.includes("needgenesis"), `node B has no chain 90 s after the join: its status is ${JSON.stringify(status)}`);
            // One more read of the page's own (it asks the node every ten seconds; this is past the first one)
            await pause(1500);
            const shown = (await B.page.evaluate(() => window.__noChainShown)).filter((at) => at >= B.joined);
            // (The fault: a node that has a peer and is taking its blocks told "No chain running. Create a new chain or connect to an existing chain".)
            expect(shown.length === 0, `the page showed "No chain running" after it said it had connected: drawn ${shown.length} time(s), from ${shown[0] - B.joined} ms to ${shown[shown.length - 1] - B.joined} ms after`);
        });

        await step("node B follows node A: its head is node A's, and moves with it", async () => {
            const token = await B.page.evaluate(async () => (await (await fetch("/admin_login", { method: "POST", credentials: "same-origin", cache: "no-store", headers: { Accept: "application/json" } })).json()).access_token);
            expect(token, "node B gave its admin page no chain token");
            // (Node B takes node A's blocks from the first: until it has the block that installed a service, that service is not there to answer.)
            // (The head is answered as one packed record, its time in whole seconds, a bigint: production-walk.mjs `signingHead`. `time` here is in milliseconds.)
            const timed = async (reply) => ({ time: Number((await signingHead(reply)).headTime) * 1000 });
            const said = (ms) => new Date(ms).toISOString();
            const headB = async () => {
                const reply = await askB(`transact.${hostB}`, "/common/tapos/head", { headers: { Accept: "application/octet-stream", Authorization: `Bearer ${token}` } });
                return reply.status === 200 ? timed(reply) : { time: 0, said: `${reply.status} ${reply.text.slice(0, 120)}` };
            };
            const headA = async () => {
                const reply = await askChain(`transact.${hostA}`, "/common/tapos/head", { headers: { Accept: "application/octet-stream" } });
                expect(reply.status === 200, `node A's head: ${reply.status} ${reply.text.slice(0, 120)}`);
                return timed(reply);
            };
            // (The faults: a connection that carries no blocks; a node that stops at the block it joined at.)
            let a, b;
            for (let i = 0; i < 120; i += 1) {
                [a, b] = [await headA(), await headB()];
                if (Math.abs(a.time - b.time) <= 3000) break;
                await pause(500);
            }
            expect(Math.abs(a.time - b.time) <= 3000, `node A's head is of ${said(a.time)} and node B's of ${b.said ?? said(b.time)}`);
            await pause(3000);
            const later = await headB();
            expect(later.time > b.time, `node B's head did not move in 3 s: ${said(b.time)}, then ${later.said ?? said(later.time)}`);
        });

        await step("at node B, which no admin has set anything on, a visitor must sign in, and its admin page reads that", async () => {
            // (The fault: a node that joins a network handing its apps' pages and answers to anybody.)
            const asked = await askB(`tokens.${hostB}`, "/", { headers: { Accept: "application/json", "Accept-Encoding": "br, gzip" } });
            const page = await opens(`tokens.${hostB}`);
            expect(asked.status === 401 && page.status === 302 && page.headers.location && !page.headers.location.startsWith(`https://x-admin.${hostB}`), `a visitor at node B: ${JSON.stringify({ asked: asked.status, page: page.status, to: page.headers.location ?? null })}`);
            const gate = await B.page.evaluate(async (address) => {
                const t = await fetch("/admin-login/token", { method: "POST", credentials: "same-origin", cache: "no-store", headers: { "Content-Type": "application/json" }, body: "{}" });
                const r = await fetch(address, { cache: "no-store", headers: { Accept: "application/json", Authorization: `Bearer padm.${(await t.json()).token}` } });
                return { status: r.status, text: await r.text() };
            }, `https://x-http.${hostB}:${B.port}/identity_gate`);
            same([gate.status, gate.status === 200 ? JSON.parse(gate.text).required : gate.text.slice(0, 80)], [200, true], "the gate as node B's x-http says it to its admin page");
            // and node A's is as its own walk left it
            same(JSON.parse((await pageAskNode("x-http", "/identity_gate")).text).required, true, "node A's gate");
        });

        /** What a visitor who is signed in to nothing is shown at a node's sign-up page (a browser profile of its own). */
        const signupPage = async (host, port) => {
            const context = await A.browser.newContext();
            try {
                const page = await context.newPage();
                await page.goto(`https://x-signup.${host}:${port}/?${new URLSearchParams({ app: "home", path: "/" })}`);
                // The page has said what this host does once its heading is written
                await page.waitForFunction(() => document.getElementById("title")?.textContent.trim() && document.getElementById("lede")?.textContent.trim(), null, { timeout: T });
                return {
                    title: await page.title(),
                    heading: (await page.locator("#title").innerText()).trim(),
                    words: (await page.locator("main").innerText()).replace(/\s+/g, " ").trim(),
                    ways: await page.locator("#providers button:visible").count(),
                    steps: await page.locator("ol.steps:visible").count(),
                    logIn: (await page.locator("#login:visible").count()) ? await page.locator("#login").getAttribute("href") : null,
                };
            } finally {
                await context.close();
            }
        };
        const statusOf = async (way, host) => {
            const reply = await way(`x-signup.${host}`, "/status", { headers: { Accept: "application/json" } });
            expect(reply.status === 200, `x-signup.${host}/status: ${reply.status} ${reply.text.slice(0, 120)}`);
            return JSON.parse(reply.text);
        };

        await step("node B, where no admin has opened sign-up, says so, and its sign-up page offers no account: it says that this host does not create accounts", async () => {
            const status = await statusOf(askB, hostB);
            same([status.open, status.providers], [false, []], "node B's /status: open, providers");
            const shown = await signupPage(hostB, B.port);
            // (The fault: "Create an account" offered, in the heading, the title, the steps or a button, by a host that cannot make one.)
            expect(shown.heading === "This host does not create accounts" && shown.title === shown.heading, `the page's heading and title: ${JSON.stringify([shown.heading, shown.title])}`);
            expect(!/create an account/i.test(`${shown.title} ${shown.words}`), `the page speaks of creating an account: ${shown.words}`);
            same([shown.ways, shown.steps], [0, 0], "ways to sign up offered, and the steps of a sign-up shown");
            expect(shown.words.includes(`To get an account on ${hostB}, ask its administrator.`), `the page does not say whom to ask for an account on ${hostB}: ${shown.words}`);
            // (The fault: the service's own address on the node, "x-signup.<host>", said to a visitor.)
            expect(!shown.words.includes("x-signup."), `the page names the sign-up service's own address: ${shown.words}`);
            // What is true there is offered: the way to log in
            same(shown.logIn, `https://supervisor.${hostB}:${B.port}/sign-in.html?app=home&path=%2F`, "where \"Log in\" goes");
            console.log(`     node B's page: ${shown.words}`);
        });

        await step("node A, where the admin opened sign-up, still offers an account at its sign-up page", async () => {
            const status = await statusOf(askA, hostA);
            expect(status.open === true && status.providers.length > 0, `node A's /status: ${JSON.stringify(status)}`);
            const shown = await signupPage(hostA, portA);
            // (The fault: the offer taken away everywhere.)
            same([shown.heading, shown.title, shown.steps, shown.logIn], ["Create an account", "Create an account", 1, null], "node A's page: heading, title, steps, Log in");
            expect(shown.ways >= 1, `node A's page offers no way to sign up: ${shown.words}`);
        });

        // A DATA POINT, NOT A RULE: nobody has decided what "Open sign-up" at a node that
        // joined is to do. What is asserted is only that nothing is left half-made
        // that makes node B offer accounts it cannot make.
        await step("DATA POINT: node B's admin sets sign-up up at B with an account of its own and presses \"Open sign-up\"; whatever comes of it, B offers no account it cannot make", async () => {
            const note = {};
            await B.page.goto(`https://x-admin.${hostB}:${B.port}/#/configuration`);
            await B.page.getByRole("tab", { name: "Sign-up", exact: true }).click();
            await B.page.waitForSelector('[data-testid="signup-save"]', { timeout: T });
            if ((await B.page.locator('[data-testid="signup-open"]').getAttribute("aria-checked")) !== "true") await B.page.click('[data-testid="signup-open"]');
            if ((await B.page.locator('[data-testid="signup-dev-provider"]').getAttribute("aria-checked")) !== "true") await B.page.click('[data-testid="signup-dev-provider"]');
            await B.page.fill('[data-testid="signup-inviter"]', "signupb");
            await B.page.click('[data-testid="signup-save"]');
            await B.page.waitForSelector('[data-testid="signup-said"]', { timeout: T });
            note.saved = (await B.page.locator('[data-testid="signup-said"]').innerText()).trim();
            const words = async (id) => (await B.page.locator(`[data-testid="${id}"]`).count()) ? (await B.page.locator(`[data-testid="${id}"]`).first().innerText()).replace(/\s+/g, " ").trim() : null;
            // (The page asks the node again every five seconds: what it says of the account now named)
            await pause(6000);
            note.standing = await words("signup-key-standing");
            note.panel = await words("signup-open-on-chain");
            const press = B.page.locator('[data-testid="signup-open-chain"]');
            note.button = (await press.count()) ? ((await press.isDisabled()) ? "shown, and cannot be pressed" : "shown") : "not shown";
            note.producerNameAtB = JSON.parse((await pageB("/config")).text).producer;
            if (note.button === "shown") {
                await press.click();
                // What the page says when it has stopped saying it is working (two minutes at most)
                let said = "";
                for (const until = Date.now() + 120000; Date.now() < until; ) {
                    await pause(1000);
                    const now = (await words("signup-said")) ?? "";
                    if (now && now === said && !(await press.isDisabled())) break;
                    said = now;
                }
                note.afterThePress = said;
            }
            note.standingAfter = await words("signup-key-standing");
            const status = await statusOf(askB, hostB);
            note.status = status;
            console.log(`     DATA POINT, node B's admin page and node: ${JSON.stringify(note, null, 1).split("\n").join("\n     ")}`);
            const shown = await signupPage(hostB, B.port);
            console.log(`     node B's sign-up page after it: ${shown.heading} (${shown.ways} way(s) offered)`);
            // (The fault: settings saved, or an account half-made, that turn the offer on at a node that cannot make an invitation.
            // A node that says it is open has to be shown to make an account, which this walk does not do: so "open" fails here.)
            expect(status.open === false, `node B now says that sign-up is open, and no sign-up at B has been shown to work: ${JSON.stringify(status)}`);
            same([shown.heading, shown.ways], ["This host does not create accounts", 0], "node B's sign-up page after its admin's try");
        });
    } catch (e) {
        results.failed.push(`the walk itself: ${e?.message ?? e}`);
        console.log(`FAIL the walk stopped: ${e?.stack ?? e}`);
    } finally {
        await B.context?.close().catch(() => undefined);
        await stopB().catch((e) => console.log(`stopping node B: ${e.message}`));
        fs.rmSync(dirB, { recursive: true, force: true });
        // (node A's directory is the one its walk made, which `close` removes with the node stopped)
        await close().catch((e) => console.log(`cleaning up: ${e.message}`));
    }
    console.log(`${results.passed} passed, ${results.failed.length} failed${results.failed.length ? `: ${results.failed.join("; ")}` : ""}`);
    process.exit(results.failed.length ? 1 : 0);
};

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) await main();
