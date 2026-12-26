// Chromium against a disposable tools/apps-demo chain with Tickets installed.
// Passkeys and the camera are simulated. No service answers, Wallet approvals,
// event records, QR payloads or receipts are supplied by the test.
import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { createHash, randomBytes } from "node:crypto";
import { mkdtempSync, rmSync } from "node:fs";
import { createRequire } from "node:module";
import { tmpdir } from "node:os";
import path from "node:path";

import { softPasskeys } from "../../../Vault/e2e/soft-passkey.mjs";

const host = process.env.PSIBASE_HOST,
    port = process.argv[2];
assert(
    host?.endsWith(".localhost") && /^\d+$/.test(port),
    "Use PSIBASE_HOST=<test>.localhost and pass the HTTPS port",
);
const root = host + ":" + port,
    base = "https://home." + root;
const key = execFileSync("openssl", [
    "x509",
    "-in",
    path.join(process.env.PSIBASE_CA, host + ".pem"),
    "-pubkey",
    "-noout",
]);
const der = execFileSync("openssl", ["pkey", "-pubin", "-outform", "der"], {
    input: key,
});
const { chromium } = createRequire(
    path.resolve(process.env.PLAYWRIGHT_CORE || process.cwd(), "package.json"),
)("playwright-core");
const tmp = mkdtempSync(path.join(tmpdir(), "tickets-walk-"));
const contexts = new Set();
async function launch(device) {
    const context = await chromium.launchPersistentContext(
        path.join(tmp, device),
        {
            executablePath: process.env.CHROME,
            headless: true,
            viewport: { width: 412, height: 890 },
            args: [
                "--ignore-certificate-errors-spki-list=" +
                    createHash("sha256").update(der).digest("base64"),
                "--disable-features=LocalNetworkAccessChecks",
                "--host-resolver-rules=MAP " +
                    host +
                    " 127.0.0.1, MAP *." +
                    host +
                    " 127.0.0.1, MAP * ~NOTFOUND, EXCLUDE 127.0.0.1",
            ],
        },
    );
    contexts.add(context);
    context.on("close", () => contexts.delete(context));
    context.setDefaultTimeout(30000);
    return context;
}
const text = (scope, s) => scope.getByText(s, { exact: true }).first();
const wait = (ms) => new Promise((done) => setTimeout(done, ms));
const frame = (page, account) =>
    page.frameLocator('iframe[data-app="' + account + '"]');
async function join(device) {
    const name = "t" + randomBytes(5).toString("hex");
    const context = await launch(device);
    await softPasskeys(context, { prf: true });
    const page = await context.newPage();
    await page.setViewportSize({ width: 1280, height: 900 });
    await page.goto(base + "/");
    await text(page, "Sign up / Sign in").click();
    await page.click(
        "#view-welcome:not([hidden]) #start-providers button >> nth=0",
    );
    await page.click("#providers button >> nth=0");
    await page.fill("form #handle", name);
    await page.waitForFunction(
        (n) =>
            document
                .getElementById("handle-says")
                ?.textContent?.includes(n + " is free"),
        name,
    );
    await page.click('form button[type="submit"]');
    for (const end = Date.now() + 90000; Date.now() < end; ) {
        const home = context
            .pages()
            .find((p) => p.url().startsWith(base + "/"));
        if (
            home &&
            (await home
                .evaluate(() => window.__home?.account)
                .catch(() => null)) === name
        ) {
            await home.bringToFront();
            await home.goto(base + "/@tickets/");
            const store = frame(home, "appstore");
            await text(store, "Add app").click({ trial: true });
            await store
                .locator('img[src*="/listing/tickets/shot/"]')
                .first()
                .waitFor({ state: "attached" });
            await store
                .locator('img[src*="/listing/tickets/icon"]')
                .first()
                .waitFor({ state: "attached" });
            await text(store, "Works with").waitFor();
            await text(store, "Terms of service").waitFor();
            await text(store, "Add app").click();
            const app = frame(home, "tickets");
            await text(app, "Explore events").waitFor();
            assert.equal(await app.locator("header .brand").isVisible(), false);
            assert.equal(await app.locator("header .user").isVisible(), false);
            assert.equal(await app.locator('nav a[href="#mine"]').isVisible(), true);
            console.log(device, "added Tickets from the App Store");
            return { name, context, home, app };
        }
        for (const p of context
            .pages()
            .filter((p) => p.url().startsWith("https://vault." + root + "/"))) {
            const key = p
                .locator("#act:visible, #fb-keep:visible #fb-kept:visible")
                .first();
            if (await key.isVisible().catch(() => false))
                await key.click().catch(() => {});
        }
        await wait(150);
    }
    throw Error("Sign-up did not reach Home");
}
const local = (ms) =>
    new Date(ms - new Date(ms).getTimezoneOffset() * 60000)
        .toISOString()
        .slice(0, 16);
async function publish({ home, app, name }, title) {
    await home.goto(base + "/@tokens/token/1");
    const wallet = frame(home, "tokens");
    await wallet.getByLabel("Details and settings").first().click();
    const toggle = wallet.locator("#token-auto-accept");
    if ((await toggle.getAttribute("aria-checked")) === "false")
        await toggle.click();
    await wallet.locator('#token-auto-accept[aria-checked="true"]').waitFor();
    await home.goto(base + "/@tickets/");
    await text(app, "Organize").click();
    await text(app, "Create").click();
    const times = Date.now();
    const values = {
        title,
        venue: "Riverside",
        capacity: "12",
        sale: local(times - 720000),
        starts: local(times - 600000),
        ends: local(times + 3600000),
    };
    for (const [name, value] of Object.entries(values))
        await app.locator('[name="' + name + '"]').fill(value);
    await app
        .getByLabel("Event brochure")
        .fill("## Welcome\nMeet at the **bridge**.");
    await app.getByPlaceholder("0.00").fill("2");
    await text(app, "Add").click();
    await text(app, "Publish event").click();
    await text(app, title).click();
    await app.getByPlaceholder("@account").fill(name);
    await text(app, "Add Usher").click();
    await app.getByRole("button", { name: "Remove " + name }).waitFor();
    await text(app, "Check in").first().click();
    await text(app, title).click();
    await text(app, "Start camera").waitFor();
    console.log("Event published and Usher appointed");
}
const pin = "932641";
async function purchase({ home, app, context }, title) {
    await text(app, title).click();
    await text(app, "bridge").waitFor();
    await app.getByRole("button", { name: /Buy for 2 / }).click();
    await home.getByLabel("Ticket passcode", { exact: true }).fill(pin);
    await home.getByLabel("Confirm passcode").fill(pin);
    await text(home, "Save passcode").click();
    const confirm = async (account, button) => {
        const approval = home.frameLocator(
            '#ask:not(.hold) iframe[src^="https://' +
                account +
                "." +
                root +
                '/approve.html"]',
        );
        await approval.getByRole("button", { name: button }).click();
        console.log(account, "approval submitted");
    };
    await confirm("nft", "Allow once");
    await confirm("tokens", /^Approve 2\.0000/);
    await text(app, "Ready offline").waitFor();
    await context.close();
    console.log("Wallet and NFT actions confirmed, holder browser closed");
}
async function offline(title) {
    const context = await launch("holder");
    await context.setOffline(true);
    const page = await context.newPage();
    await page.goto(base + "/");
    assert(
        await page.evaluate(
            () => !navigator.onLine && !!navigator.serviceWorker.controller,
        ),
    );
    await page.locator("#offline-tickets").click();
    await page.getByLabel("Ticket passcode", { exact: true }).fill(pin);
    await text(page, "Unlock").click();
    await text(page, title).waitFor();
    await text(page, "Show entry code").click();
    const path = page.locator(".pass-picture svg path").first();
    const before = await path.getAttribute("d");
    await page.waitForFunction(() =>
        document.querySelector("[role=timer]")?.textContent.includes("0:"),
    );
    await text(page, "Refresh code").click();
    await page.waitForFunction(
        (d) =>
            document
                .querySelector(".pass-picture svg path")
                ?.getAttribute("d") !== d,
        before,
    );
    const svg = await page
        .locator(".pass-picture svg")
        .evaluate((el) => new XMLSerializer().serializeToString(el));
    await context.close();
    console.log("Cold launch offline, saved ticket, countdown and fresh code");
    return svg;
}
async function scan({ home, app, context }, svg) {
    // Substitute a camera that sees the exact SVG displayed on the other device.
    const camera = () => {
        if (!location.host.startsWith("tickets.")) return;
        navigator.mediaDevices.getUserMedia = async (config) => {
            if (config.audio) throw Error("unexpected audio request");
            const image = new Image();
            image.src =
                "data:image/svg+xml," + encodeURIComponent(window.testTicket);
            await image.decode();
            const c = document.createElement("canvas");
            c.width = c.height = 720;
            const ctx = c.getContext("2d");
            const video = c.captureStream(10);
            const timer = setInterval(() => {
                if (!video.active) {
                    clearInterval(timer);
                    return;
                }
                ctx.fillStyle = "white";
                ctx.fillRect(0, 0, 720, 720);
                ctx.drawImage(image, 90, 90, 540, 540);
            }, 90);
            return video;
        };
    };
    await context.addInitScript((value) => {
        if (location.host.startsWith("tickets.")) window.testTicket = value;
    }, svg);
    await context.addInitScript(camera);
    await text(app, "Start camera").click();
    await home.getByRole("button", { name: "Allow camera" }).click();
    const allowed = home.frameLocator(
        'iframe[data-app="tickets"][allow*="camera"]',
    );
    await text(allowed, "Start camera").click();
    await text(allowed, "Admit one").waitFor();
    await text(allowed, "Scan next ticket").click();
    await text(allowed, "Already used").waitFor();
    assert.equal(await text(allowed, "Admit one").count(), 0);
    console.log("Admitted once on chain and refused the replay");
}
try {
    const organizer = await join("organizer");
    const holder = await join("holder");
    const title = "Lantern Walk " + randomBytes(3).toString("hex");
    await publish(organizer, title);
    // This event arrived in the live view that was already open.
    await purchase(holder, title);
    await scan(organizer, await offline(title));
} catch (e) {
    for (const context of contexts)
        for (const page of context.pages())
            for (const frame of page.frames()) {
                const host = new URL(frame.url()).hostname.split(".")[0];
                if (["tickets", "nft", "tokens", "home"].includes(host))
                    console.error(
                        host,
                        (
                            await frame
                                .locator("body")
                                .innerText({ timeout: 1000 })
                                .catch(() => "")
                        ).slice(-510),
                    );
            }
    throw e;
} finally {
    await Promise.all([...contexts].map((c) => c.close()));
    rmSync(tmp, { recursive: true, force: true });
}
