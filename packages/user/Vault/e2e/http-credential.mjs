// Built Vault pages and workers, synthetic Home, Supervisor and account.
// Build ui/dist first. Run with node e2e/http-credential.mjs [webkit].
// All HTTPS requests are intercepted. No node, provider, passkey or API
// key is used. The temporary browser context is discarded after the run.
import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { readFileSync } from "node:fs";
import { createRequire } from "node:module";
import path from "node:path";
import { fileURLToPath } from "node:url";

const dir = fileURLToPath(new URL("../", import.meta.url));
const require = createRequire(process.env.PLAYWRIGHT_CORE ? path.resolve(process.env.PLAYWRIGHT_CORE, "package.json") : import.meta.url);
const engine = process.argv[2] === "webkit" ? "webkit" : "chromium";
const executablePath = engine === "webkit" ? process.env.WEBKIT : process.env.CHROME;
const root = "vault-fixture.example.org";
const vault = "https://vault." + root;
const supervisor = "https://supervisor." + root;
const home = "https://home." + root;
const csp = JSON.parse(readFileSync(path.join(dir, "site-settings/_csp-paths"), "utf8").replaceAll("{{root}}", root));
const html = (route, body) => route.fulfill({ contentType: "text/html", body: "<!doctype html>" + body });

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
const script = execFileSync("yarn", ["node", "-"], {
    cwd: path.join(dir, "ui"),
    input: `
        const entry = require("node:path").resolve("src/fixture.ts");
        import("vite").then(async ({build}) => {
            const [result] = await build({
                configFile: false, logLevel:"error",
                plugins: [{name:"fixture", resolveId: id => id === entry ? id : null, load: id => id === entry ? ${JSON.stringify(fixture)} : null}],
                build: {write:false, lib: {entry, formats:["es"], fileName:"fixture"}}
            });
            process.stdout.write(result.output[0].code);
        });
    `,
});

const browser = await require("playwright-core")[engine].launch({ executablePath, headless: true });
try {
    let key;
    const context = await browser.newContext({ serviceWorkers: "block" });
    await context.route("**/*", (route) => {
        const { origin, pathname } = new URL(route.request().url());
        if (origin === vault) {
            if (pathname === "/proxy/auth-sig/graphql") {
                const active = { key, seq: "0" };
                return route.fulfill({ json: { data: { account: { state: "Normal", owner: active, active } } } });
            }
            if (pathname === "/common/chainid") return route.fulfill({ json: "ab".repeat(32) });
            if (pathname === "/fixture.html") return html(route, '<script src="/fixture.js"></script>');
            if (pathname === "/fixture.js") return route.fulfill({ body: script, contentType: "text/javascript" });
            if (pathname in csp || pathname.startsWith("/assets/") || pathname.startsWith("/worker-")) {
                const headers = csp[pathname] ? { "content-security-policy": csp[pathname] } : {};
                return route.fulfill({ path: path.join(dir, "ui/dist", pathname), headers });
            }
        }
        if (origin === supervisor) return html(route, `<iframe src="${vault}/frame.html"></iframe>`);
        if (origin === home) return html(route, `<iframe hidden src="${supervisor}/"></iframe><iframe hidden src="${supervisor}/?2"></iframe>`);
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
    key = await page.frame({ url: vault + "/fixture.html" }).evaluate(() => place());

    // Two independent Supervisor frames exercise cross-worker locking.
    async function send(request, index = 0) {
        const client = page.frames().filter((frame) => frame.url().startsWith(supervisor + "/"))[index];
        const reply = await client.evaluate(
            ({ request, vault }) =>
                new Promise((resolve) => {
                    const id = crypto.randomUUID();
                    function receive(event) {
                        if (event.origin !== vault || event.data.id !== id) return;
                        removeEventListener("message", receive);
                        resolve(event.data);
                    }
                    addEventListener("message", receive);
                    document.querySelector("iframe").contentWindow.postMessage(
                        {
                            type: "vault-request",
                            id,
                            service: "host",
                            account: "host",
                            request: { op: "ks/http-credential", app: "ai", account: "alice", caller: request.caller ?? "ai", request },
                        },
                        vault,
                    );
                    setTimeout(() => resolve({ ok: false, message: "Vault did not reply" }), 5000);
                }),
            { request, vault },
        );
        assert.ok(reply.ok, reply.message);
        return reply.value;
    }
    await page.evaluate(
        (vault) =>
            addEventListener("message", (event) => {
                if (event.origin === vault && event.source === document.getElementById("sheet")?.contentWindow) window.received = event.data;
            }),
        vault,
    );
    async function prompt(ticket) {
        await page.evaluate(() => {
            window.received = null;
        });
        await addFrame("sheet", vault + "/http-credential.html#" + ticket);
        const sheet = page.frameLocator("#sheet");
        await sheet.locator("#review").waitFor({ state: "visible" });
        return sheet;
    }
    async function done() {
        await page.waitForFunction(() => window.received?.type === "vault-http-done");
        assert.deepEqual(await page.evaluate(() => window.received), { type: "vault-http-done" });
    }
    const ticket = "a".repeat(32);
    const name = "provider";
    const policy = {
        label: "Example",
        origin: "https://provider.example.org",
        auth: "bearer",
        delegated: true,
        routes: [{ method: "POST", path: "/v1/messages" }],
    };
    const setup = { action: "setup", ticket, name, policy };
    // Use the production stylesheet and worker. The shared multi-page
    // bundle once clipped the duration control underneath the footer.
    const named = "limited";
    const token = { prefix: "test_", label: "Example access token" };
    const limited = { ...policy, token, label: "Review the records that this token can access." };
    const first = "d".repeat(32);
    await send({ ...setup, name: named, ticket: first, policy: limited });
    const form = await prompt(first);
    for (const [width, height, scheme] of [[510, 700, "light"], [510, 700, "dark"], [375, 667, "light"]]) {
        await page.emulateMedia({ colorScheme: scheme });
        await page.locator("#sheet").evaluate((el, [w, h]) => { el.width = w; el.height = h; }, [width, height]);
        await form.locator("main").evaluate(() => new Promise((resolve) => requestAnimationFrame(() => resolve())));
        const layout = await form.locator("main").evaluate((el) => {
            const rect = (id) => el.querySelector(id).getBoundingClientRect();
            const field = getComputedStyle(el.querySelector("#credential"));
            return {
                scheme: getComputedStyle(document.documentElement).colorScheme,
                width: el.scrollWidth,
                contrast: field.color !== field.backgroundColor,
                aligned: rect("#duration").height >= 44 && rect("#duration").bottom <= rect("footer").top,
                visible: rect("#save").bottom <= innerHeight,
            };
        });
        assert.deepEqual(layout, { scheme, width, contrast: true, aligned: true, visible: true });
    }
    await form.locator("#credential").fill("test_SyntheticOnly");
    await form.locator("#save").click();
    await done();
    const original = await send({ action: "status", name: named, ticket: first });
    const expandedRead = { ...limited, routes: [...limited.routes, { method: "GET", path: "/profile" }] };
    const add = "e".repeat(32);
    await send({ ...setup, name: named, ticket: add, policy: expandedRead, reuse: true });
    const permission = await prompt(add);
    assert.equal(await permission.locator("#credential").isVisible(), false);
    assert.equal(await permission.locator("#origin").innerText(), limited.origin);
    assert.match(await permission.locator("#reason").innerText(), /GET \/profile/);
    await permission.locator("#save").click();
    await done();
    const after = await send({ action: "status", name: named, ticket: add });
    assert.equal(after.version, original.version);
    assert.deepEqual(after.policy.routes, expandedRead.routes);
    assert.equal("secret" in after, false);
    await send({ action: "forget", name: named });
    console.log("OK light, dark and narrow connection sheet and explicit read-only extension");

    assert.equal((await send(setup)).state, "pending");
    const sheet = await prompt(ticket);
    assert.equal(await sheet.locator("#origin").innerText(), policy.origin);
    await sheet.locator("#limit").fill("1");
    await sheet.locator("#duration").selectOption("3600000");
    await sheet.locator("#credential").fill("synthetic-test-only");
    await sheet.locator("#save").click();
    await done();
    const status = await send({ action: "status", name, ticket });
    assert.equal(status.state, "ready");
    assert.equal(status.remaining, 1);
    assert.equal("secret" in status, false);
    console.log("OK Vault approval, private worker and completion message");

    // Cancelling a replacement keeps the existing connection active.
    const second = "b".repeat(32);
    assert.equal(
        (await send({ ...setup, ticket: second, policy: { ...policy, origin: "http://localhost:7777", auth: "none" } })).state,
        "pending",
    );
    const other = await prompt(second);
    assert.equal(await other.locator("#credential").isVisible(), false);
    await page.evaluate((vault) => document.getElementById("sheet").contentWindow.postMessage({ type: "vault-http-cancel" }, vault), vault);
    await done();
    assert.equal((await send({ action: "status", name, ticket: second })).state, "declined");
    console.log("OK keyless prompt and cancellation from Home");

    // Review an exact model-list GET. The Vault worker reuses the sealed
    // key while retaining the original expiry and final remaining request.
    const third = "c".repeat(32);
    const expanded = { ...policy, routes: [...policy.routes, { method: "GET", path: "/v1/models" }] };
    assert.equal((await send({ ...setup, ticket: third, policy: expanded, reuse: true })).state, "pending");
    const review = await prompt(third);
    assert.equal(await review.locator("#credential").isVisible(), false);
    assert.equal(await review.locator("#credential").inputValue(), "");
    assert.equal(await review.locator("#save").innerText(), "Allow model list");
    assert.match(await review.locator("#reason").innerText(), /GET \/v1\/models/);
    assert.match(await review.locator("#saved-limits").innerText(), /1 request left/);
    assert.equal((await send({ action: "status", name })).version, status.version);
    await review.locator("#save").click();
    await done();
    const updated = await send({ action: "status", name, ticket: third });
    assert.equal(updated.state, "ready");
    assert.notEqual(updated.version, status.version);
    assert.equal(updated.remaining, 1);
    assert.equal(updated.policy.expires, status.policy.expires);
    assert.deepEqual(updated.policy.routes, expanded.routes);
    assert.equal("secret" in updated, false);
    console.log("OK model listing needs approval, keeps limits and requires no key reentry");

    await page.reload();
    const uses = await Promise.all(
        ["pside", "cryptopoly"].map((caller, i) => send({ action: "use", name, caller, version: updated.version }, i)),
    );
    assert.deepEqual(uses.map((u) => u.state).sort(), ["exhausted", "ready"]);
    assert.equal(uses.find((u) => u.state === "ready").secret, "synthetic-test-only");
    assert.equal("secret" in uses.find((u) => u.state === "exhausted"), false);
    assert.equal((await send({ action: "forget", name })).state, "missing");
    console.log("OK reload, two concurrent Supervisor frames, one shared use and removal");
} finally {
    await browser.close();
}
