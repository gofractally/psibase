// Production Vault worker, Home modal, Supervisor bridge, synthetic isolated account.
// Build ui/dist first. Run with node e2e/git-signing.mjs [webkit].
// All HTTPS requests are intercepted. No node, provider, passkey or API
// key is used. The temporary browser context is discarded after the run.
import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { createRequire } from "node:module";
import { tmpdir } from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";

const dir = fileURLToPath(new URL("../", import.meta.url));
const require = createRequire(
    process.env.PLAYWRIGHT_CORE
        ? path.resolve(process.env.PLAYWRIGHT_CORE, "package.json")
        : import.meta.url,
);
const engine = process.argv[2] === "webkit" ? "webkit" : "chromium";
const executablePath =
    engine === "webkit" ? process.env.WEBKIT : process.env.CHROME;
const root = "vault-fixture.example.org";
const vault = "https://vault." + root;
const supervisor = "https://supervisor." + root;
const home = "https://home." + root;
const csp = JSON.parse(
    readFileSync(path.join(dir, "site-settings/_csp-paths"), "utf8").replaceAll(
        "{{root}}",
        root,
    ),
);
const html = (route, body) =>
    route.fulfill({ contentType: "text/html", body: "<!doctype html>" + body });

// Build a test-only script in memory with Vault's own Vite and grant
// encoding. It never appears in dist. The partition under Home receives
// the same kind of dock grant that a real passkey login would place there.
const fixture = `
    import { keepGrant } from "./enter/kept";
    import { presentEpoch, epochs } from "./enter/epoch";
    import { publicPem } from "./keystore-codec";
    globalThis.start = () => presentEpoch("alice");
    globalThis.place = async () => {
        const bytes = n => new Uint8Array(32).fill(n);
        const signingKey = {curve:"k1", secret: bytes(5)};
        await keepGrant({
            chainId: bytes(0xab), account: "alice", app: "home", epoch: epochs().alice, time: Math.floor(Date.now()/1000),
            partitionSecret: bytes(1), signingKey, serviceSecret: bytes(2), settingsKey: bytes(3), portable: bytes(6),
            imported: {}, erasable: {}
        });
        return publicPem(signingKey);
    };
`;
const bundle = (app, fixture) =>
    execFileSync("yarn", ["node", "-"], {
        cwd: path.join(dir, "..", app, "ui"),
        input: `
        const entry = require("node:path").resolve("src/fixture.ts");
        import("vite").then(async ({build}) => {
            const [result] = await build({
                configFile: false, logLevel:"error",
                plugins: [{name:"fixture", resolveId: id => id === entry ? id : null, load: id => id === entry ? ${JSON.stringify(fixture)} : null}],
                build: {write:false, lib: {entry, formats:["iife"], name:"fixture", fileName:"fixture"}}
            });
            process.stdout.write(result.output[0].code);
        });
    `,
    });

const script = bundle("Vault", fixture);
const show = bundle(
    "Home",
    'import {listenForCredentials} from "./http-credential"; listenForCredentials(' +
        JSON.stringify(supervisor) +
        "," +
        JSON.stringify(vault) +
        ', (app,user) => app === "pside" && user === "alice");',
);
const host = bundle(
    "Supervisor",
    'import {requestGitReview} from "./host/git-review"; globalThis.askGit = requestGitReview;',
);
const browser = await require("playwright-core")[engine].launch({
    executablePath,
    headless: true,
});
try {
    let key;
    const context = await browser.newContext({ serviceWorkers: "block" });
    await context.route("**/*", (route) => {
        const { origin, pathname } = new URL(route.request().url());
        if (origin === vault) {
            if (pathname === "/proxy/auth-sig/graphql") {
                const active = { key, seq: "0" };
                return route.fulfill({
                    json: {
                        data: {
                            account: { state: "Normal", owner: active, active },
                        },
                    },
                });
            }
            if (pathname === "/common/chainid")
                return route.fulfill({ json: "ab".repeat(32) });
            if (pathname === "/fixture.html")
                return html(route, '<script src="/fixture.js"></script>');
            if (pathname === "/fixture.js")
                return route.fulfill({
                    body: script,
                    contentType: "text/javascript",
                });
            if (
                pathname in csp ||
                pathname.startsWith("/assets/") ||
                pathname.startsWith("/worker-")
            ) {
                const headers = csp[pathname]
                    ? { "content-security-policy": csp[pathname] }
                    : {};
                return route.fulfill({
                    path: path.join(dir, "ui/dist", pathname),
                    headers,
                });
            }
        }
        if (origin === supervisor)
            return pathname === "/host.js"
                ? route.fulfill({ body: host, contentType: "text/javascript" })
                : html(
                      route,
                      '<iframe src="' +
                          vault +
                          '/frame.html"></iframe><script src="/host.js"></script>',
                  );
        if (origin === home)
            return pathname === "/show.js"
                ? route.fulfill({ body: show, contentType: "text/javascript" })
                : html(
                      route,
                      '<iframe id="iframe-client-host" hidden src="' +
                          supervisor +
                          '/"></iframe><script src="/show.js"></script>',
                  );
        return route.abort();
    });
    const page = await context.newPage();
    page.setDefaultTimeout(7000);
    await page.goto(vault + "/fixture.html");
    assert.equal(await page.evaluate(() => start()), 1);
    await page.goto(home);
    const addFrame = (id, src) =>
        page.evaluate(
            ({ id, src }) =>
                new Promise((resolve) => {
                    document.getElementById(id)?.remove();
                    const el = document.createElement("iframe");
                    el.id = id;
                    el.src = src;
                    el.width = "450";
                    el.height = "720";
                    el.onload = () => resolve();
                    document.body.appendChild(el);
                }),
            { id, src },
        );
    await addFrame("fixture", vault + "/fixture.html");
    key = await page
        .frame({ url: vault + "/fixture.html" })
        .evaluate(() => place());

    const client = page.frame({ url: supervisor + "/" });
    const chain = "ab".repeat(32);
    const expected = await client.evaluate(
        ({ chain, vault }) =>
            new Promise((resolve) => {
                const id = crypto.randomUUID();
                addEventListener("message", (e) => {
                    if (e.origin === vault && e.data.id === id)
                        resolve(e.data.value);
                });
                document.querySelector("iframe").contentWindow.postMessage(
                    {
                        type: "vault-request",
                        id,
                        service: "host",
                        account: "host",
                        request: {
                            op: "ks/git-public-key",
                            chain,
                            account: "alice",
                        },
                    },
                    vault,
                );
            }),
        { chain, vault },
    );
    assert.match(expected, /^ecdsa-sha2-nistp256 /);
    const review = (kind, text, overrides = {}) =>
        client.evaluate(
            (request) => {
                window.abort = new AbortController();
                window.result = askGit("alice", request, abort.signal);
            },
            {
                op: "git-review",
                kind,
                app: "pside",
                chain,
                expected,
                repository: "example/demo",
                payload: Buffer.from(text).toString("hex"),
                ...overrides,
            },
        );
    const result = () => client.evaluate(() => window.result);
    const sheet = page.frameLocator("dialog iframe");
    const who = "Fixture <fixture@example.org> 123456 +0000";
    const id = "a".repeat(40);
    const commit = [
        "tree " + id,
        "author " + who,
        "committer " + who,
        "",
        "Vault test",
        "",
    ].join("\n");
    const tag = [
        "object " + id,
        "type commit",
        "tag v1",
        "tagger " + who,
        "",
        "Release",
        "",
    ].join("\n");
    await review("commit", commit, { app: "other" });
    assert.equal((await result()).ok, false);
    await review("tag", commit);
    assert.equal((await result()).ok, false);
    await page.locator("dialog").waitFor({ state: "detached" });
    await review("commit", commit);
    await sheet.locator("#decline").click();
    assert.equal((await result()).ok, false);
    await page.locator("dialog").waitFor({ state: "detached" });
    await review("commit", commit);
    await sheet.locator("#object").waitFor();
    await client.evaluate(() => abort.abort());
    assert.equal((await result()).ok, false);
    await page.locator("dialog").waitFor({ state: "detached" });
    const temp = mkdtempSync(path.join(tmpdir(), "git-ssh-"));
    try {
        const file = path.join(temp, "signature");
        const allowed = path.join(temp, "allowed_signers");
        writeFileSync(allowed, 'alice namespaces="git" ' + expected + "\n");
        for (const [kind, text] of [
            ["commit", commit],
            ["tag", tag],
        ]) {
            await review(kind, text);
            await sheet.locator("#object").waitFor();
            assert.equal(await sheet.locator("#object").textContent(), text);
            assert.equal(await sheet.locator("#user").textContent(), "@alice");
            assert.equal(await sheet.locator("#key").textContent(), expected);
            await sheet
                .locator("#approve")
                .evaluate((button) => button.click());
            await sheet.locator("#approve").click();
            const answer = await result();
            assert.equal(answer.ok, true);
            writeFileSync(file, answer.value);
            execFileSync(
                "ssh-keygen",
                [
                    "-Y",
                    "verify",
                    "-f",
                    allowed,
                    "-I",
                    "alice",
                    "-n",
                    "git",
                    "-s",
                    file,
                ],
                { input: text },
            );
            await page.locator("dialog").waitFor({ state: "detached" });
        }
    } finally {
        rmSync(temp, { recursive: true, force: true });
    }
    console.log("Git Vault modal passed for", engine);
} finally {
    await browser.close();
}
