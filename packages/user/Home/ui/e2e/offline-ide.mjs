// PSIDE_SITE=... yarn node e2e/offline-ide.mjs
// Two disposable HTTPS origins with an assembled PsiDE, actual Home production
// build, and fixture account and installed-app responses. Stop the HTTPS server
// and browser process entirely before the offline startup.
import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { mkdtempSync, readFileSync, rmSync, existsSync } from "node:fs";
import { createServer } from "node:https";
import { X509Certificate, createHash } from "node:crypto";
import { createRequire } from "node:module";
import { tmpdir } from "node:os";
import path from "node:path";
import { build } from "vite";
import { fileURLToPath } from "node:url";

const site = process.env.PSIDE_SITE;
const full = process.env.PSIDE_FULL === "1";
assert(site && existsSync(path.join(site, "offline.js")), "Supply an assembled PSIDE_SITE.");
const pw = createRequire(process.env.PLAYWRIGHT_CORE ? path.join(process.env.PLAYWRIGHT_CORE, "package.json") : import.meta.url)("playwright-core");
const engine = process.env.WALK_BROWSER === "webkit" ? "webkit" : "chromium";
const bin = engine === "webkit" ? process.env.WEBKIT : process.env.CHROME;
const root = fileURLToPath(new URL("../public/", import.meta.url));
const result = await build({
    logLevel: "error",
    build: { write: false },
    plugins: [
        {
            name: "installed-pside",
            enforce: "pre",
            transform(code, file) {
                if (!file.endsWith("/hooks-live.ts")) return;
                const result = code.replace(
                    /myApps: fetched\(.*$/m,
                    'myApps: (say) => { queueMicrotask(() => say({ data: [{ account: "pside", name: "PsiDE", line: "Code", category: "tools", icon: "", preAdded: false }] })); return () => {}; },',
                );
                assert.notEqual(result, code);
                return result;
            },
        },
    ],
});
const built = new Map(result.output.map((file) => ["/" + file.fileName, file.type === "chunk" ? file.code : file.source]));
const tmp = mkdtempSync(path.join(tmpdir(), "home-ide-"));
const files = {
    ".html": "text/html",
    ".js": "application/javascript",
    ".mjs": "text/javascript",
    ".css": "text/css",
    ".webmanifest": "application/manifest+json",
    ".png": "image/png",
    ".svg": "image/svg+xml",
    ".wasm": "application/wasm",
    ".json": "application/json",
};
const pem = path.join(tmp, "cert.pem"),
    key = path.join(tmp, "key.pem");
execFileSync(
    "openssl",
    ["req", "-new", "-newkey", "rsa:2048", "-x509", "-nodes", "-subj", "/CN=*.ide.localhost", "-keyout", key, "-out", pem, "-days", "1"],
    { stdio: "ignore" },
);
const cert = readFileSync(pem);
const digest = createHash("sha256")
    .update(new X509Certificate(cert).publicKey.export({ type: "spki", format: "der" }))
    .digest("base64");
const server = createServer({ cert, key: readFileSync(key) }, (request, response) => {
    const app = request.headers.host.startsWith("pside.");
    let pathname = new URL(request.url, "https://localhost").pathname;
    if (pathname === "/common/whoami")
        return response.writeHead(200, { "Content-Type": "application/json", "Cache-Control": "no-store" }).end(JSON.stringify({ account: "alice" }));
    if (pathname === "/" || pathname.startsWith("/@")) pathname = "/index.html";
    try {
        const file = path.join(app ? site : root, pathname);
        const bytes = app ? readFileSync(file) : (built.get(pathname) ?? readFileSync(file));
        const headers = { "Content-Type": files[path.extname(file)] || "application/octet-stream", "Cache-Control": "no-cache" };
        if (process.env.IDE_DEBUG && (pathname.endsWith("index.html") || pathname.endsWith("offline.js") || pathname.endsWith("offline-panel.mjs")))
            console.log("request", request.headers.host, pathname);
        if (app)
            headers["Content-Security-Policy"] = readFileSync(path.join(site, "_csp"), "utf8").replaceAll(
                "{{root}}",
                "ide.localhost:" + server.address().port,
            );
        response.writeHead(200, headers).end(bytes);
    } catch {
        response.writeHead(404).end();
    }
});
const listen = (port) => new Promise((resolve) => server.listen(port, "127.0.0.1", resolve));
const stop = () =>
    new Promise((resolve) => {
        server.close(resolve);
        server.closeAllConnections();
    });
await listen(0);
const port = server.address().port;
const home = "https://home.ide.localhost:" + port;
const app = "https://pside.ide.localhost:" + port;
let context, page;
async function launch(cold) {
    context = await pw[engine].launchPersistentContext(path.join(tmp, "profile"), {
        executablePath: bin,
        headless: true,
        ignoreHTTPSErrors: true,
        viewport: { width: 1440, height: 900 },
        ...(engine === "chromium"
            ? {
                  args: [
                      "--ignore-certificate-errors-spki-list=" + digest,
                      "--host-resolver-rules=MAP *.ide.localhost 127.0.0.1, MAP * ~NOTFOUND, EXCLUDE 127.0.0.1",
                  ],
              }
            : {}),
    });
    context.setDefaultTimeout(18000);
    if (cold) await context.setOffline(true);
    page = await context.newPage();
    page.on("pageerror", (e) => console.error("page error", e.message.slice(0, 160)));
    page.on("console", (m) => {
        if (m.type() === "error" && !m.text().includes("Failed to load resource")) console.error("browser", m.text().slice(0, 150));
    });
    if (!cold)
        await page.addInitScript(() => {
            if (top === window) localStorage.setItem("home.dock.v1", JSON.stringify({ alice: [{ app: "pside", name: "PsiDE" }] }));
        });
    await page.goto(home + "/@pside/");
    if (!cold) {
        await page.waitForFunction(() => navigator.serviceWorker?.controller);
        if (!(await page.locator('iframe[data-app="pside"]').count())) await page.getByText("PsiDE", { exact: true }).first().click();
    }
    if (process.env.IDE_DEBUG) {
        await page.waitForTimeout(3500);
        console.log(
            "boot",
            await page.evaluate(() => [
                window.__home?.account,
                window.__home?.active,
                localStorage.getItem("home.offline.logins.v1"),
                document.body.innerText.slice(0, 380),
            ]),
        );
        for (const frame of page.frames())
            console.log(
                "url",
                frame.url().slice(0, 90),
                await frame
                    .evaluate(() => [document.getElementById("log")?.textContent.slice(-330), document.getElementById("offline-status")?.textContent])
                    .catch(() => null),
            );
    }
}
const checkReady = async (f) => {
    await f.locator("#offline-tools[data-ready=true]").waitFor({ timeout: 60000 });
    await f.locator("#source").waitFor();
    if (await f.locator('meta[name="pside-offline"]').count()) await f.locator("#build").click();
    await f.locator("#state.ok").waitFor({ timeout: 40000 });
};
const edit = async (f, body) => {
    const editor = f.locator("#source");
    await editor.fill((await editor.inputValue()) + "\n// " + body + "\n");
    await f.locator("#git").click();
    await f.locator("#message").fill(body);
    await f.locator("#commit-btn").click();
    await f.locator("#git-status").filter({ hasText: "Committed" }).waitFor();
    await f.locator("#repository .dismiss").click();
};
try {
    await launch(false);
    await page.waitForFunction(() => navigator.serviceWorker?.controller);
    const online = page.frameLocator('iframe[data-app="pside"]');
    await checkReady(online);
    await page.waitForFunction(() => JSON.parse(localStorage.getItem("home.offline.logins.v1") || "{}").apps?.some((a) => a.app === "pside"));
    await edit(online, "First change online");
    await online.locator("#offline-tools").click();
    const save = online.locator(full ? "#offline-save-cargo" : "#offline-save-cpp");
    await save.click();
    await save.waitFor({ state: "detached", timeout: full ? 240000 : 100000 });
    await online.getByRole("button", { name: "Done", exact: true }).click();
    console.log(engine, "Home and PsiDE installed, " + (full ? "full SDK" : "C++ tools") + " saved, initial commit written");
    await context.close();
    await stop();
    await launch(true);
    const offline = page.frameLocator("#offline-ide iframe");
    await checkReady(offline);
    const appFrame = page.frames().find((f) => f.url().startsWith(app + "/__pside_offline__/"));
    assert.ok(appFrame);
    assert.equal(await appFrame.evaluate(() => document.querySelector('meta[name="pside-host"]')), null);
    assert.equal(await appFrame.evaluate(() => navigator.onLine), false);
    assert.equal(
        await appFrame.evaluate(async () =>
            fetch("/common/whoami").then(
                () => false,
                () => true,
            ),
        ),
        true,
    );
    assert.equal(
        await appFrame.evaluate(async () =>
            fetch("/publish", { method: "POST" }).then(
                () => false,
                () => true,
            ),
        ),
        true,
    );
    assert.match(await offline.locator("#source").inputValue(), /First change online/);
    await edit(offline, "Second change offline");
    console.log(engine, "offline editor restored source and made a second commit");
    await offline.locator("#new-project").click();
    await offline.locator("#starter-type").selectOption("cpp");
    await offline.locator("#app-name").fill("airplane");
    await offline.locator("#create button").click();
    await offline.locator("#starter").waitFor({ state: "hidden" });
    await offline.locator("#state.ok").waitFor({ timeout: 60000 });
    assert.match(await offline.locator("#log").innerText(), /verified/i);
    console.log(engine, "C++ starter built offline with verified SDK");
    if (full) {
        await offline.locator("#project").selectOption("tickets");
        await offline
            .locator("#log")
            .filter({ hasText: /Build  Tickets|Cargo  |rustc  / })
            .waitFor();
        console.log(engine, "offline Tickets compiling");
        await offline.locator("#state.ok, #state.error").waitFor({ timeout: 900000 });
        assert.equal(await offline.locator("#state.error").count(), 0);
        const build = await offline.locator("#log").innerText();
        for (const needle of ["rustc  tickets-client-plugin", "rustc  tickets-cli-view", "Link  verify-tkt", "Link  r-tickets", "wasm-opt  tickets"])
            assert.ok(build.includes(needle), needle);
        console.log(engine, "Ticket services, client and CLI built");
        await offline.frameLocator("iframe.test-frame").getByText("Winter market", { exact: true }).first().waitFor({ timeout: 60000 });
        await offline.locator("#ui-test").click();
        await offline.locator(".sim-modal .primary").click();
        await offline
            .locator("#lab-status-line")
            .filter({ hasText: /passed|Timed out|Stopped/ })
            .waitFor({ timeout: 60000 });
        assert.match(await offline.locator("#lab-status-line").innerText(), /passed/);
        console.log(engine, await offline.locator("#lab-status-line").innerText());
    }
    await context.close();
    await launch(true);
    await page.goto(home + "/");
    await page.locator("#offline-pside").click();
    await checkReady(offlineFrame());
    const reopened = offlineFrame();
    await reopened.locator("#project").selectOption("headcount");
    await reopened.locator("#source").filter({ visible: true }).waitFor();
    await reopened.locator("#branch").filter({ hasText: "main" }).waitFor();
    await reopened.locator("#git").click();
    await reopened.locator(".commit-row").filter({ hasText: "Second change offline" }).waitFor();
    await reopened.locator(".commit-row").filter({ hasText: "First change online" }).waitFor();
    await reopened.locator("#repository .dismiss").click();
    await listen(port);
    await context.setOffline(false);
    await page.locator("#offline-ide [role=status]").filter({ hasText: "Connected" }).waitFor();
    assert.match(await reopened.locator("#source").inputValue(), /Second change offline/);
    await page.getByRole("button", { name: "Back to Home" }).click();
    await page.locator("#offline-ide").waitFor({ state: "detached" });
    console.log(engine, "second cold start, persistent Git history, launcher and reconnect passed");
} catch (e) {
    for (const f of page?.frames() || []) {
        console.log(
            "frame",
            f.url().slice(0, 110),
            await f
                .evaluate(() => [
                    document.body?.innerText.slice(0, 280),
                    ...["log", "offline-status", "git-status"].map((id) => document.getElementById(id)?.textContent.slice(-420)),
                ])
                .catch(() => null),
        );
    }
    throw e;
} finally {
    await context?.close().catch(() => {});
    if (server.listening) await stop();
    rmSync(tmp, { recursive: true, force: true });
}
function offlineFrame() {
    return page.frameLocator("#offline-ide iframe");
}
