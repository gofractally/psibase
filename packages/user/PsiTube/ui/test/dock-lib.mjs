// FOR THE WALK UNDER THE DOCK (dock.mjs): a headless browser that reaches the scratch node by name with no DNS and
// trusts its certificate by flag (no keychain), a person with a virtual passkey, and the steps of a sign-up. The
// sign-up steps are those of Home's own walks (packages/user/Home/ui/e2e/lib.mjs, `carryOn`), which cannot be
// imported as they are: they launch a browser with no word about a scratch CA.
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { pathToFileURL } from "node:url";

export const open = async ({ root, spkiFile }) => {
    const { chromium } = await import(pathToFileURL(path.join(process.env.PLAYWRIGHT_CORE, "index.mjs")).href);
    const exe = process.env.CHROME ?? path.join(os.homedir(), "Library/Caches/ms-playwright/chromium-1255/chrome-mac-arm64", "Google Chrome for Testing.app/Contents/MacOS/Google Chrome for Testing");
    const [name, port] = root.split(":");
    const browser = await chromium.launch({
        executablePath: exe,
        headless: true,
        args: [
            // A host is reached at its own name on the default port (the supervisor's rule): here that is this node.
            `--host-resolver-rules=MAP x-files.${name}:443 127.0.0.1:${port}, MAP ${name} 127.0.0.1, MAP *.${name} 127.0.0.1, MAP * ~NOTFOUND`,
            `--ignore-certificate-errors-spki-list=${fs.readFileSync(spkiFile, "utf8").trim()}`,
            "--autoplay-policy=no-user-gesture-required",
            "--disable-features=WebRtcHideLocalIpsWithMdns,LocalNetworkAccessChecks",
        ],
    });
    const originOf = (app) => `https://${app}.${root}`;
    const hostOf = (page) => new URL(page.url()).host;
    const refused = [];

    const equip = async (p, page, from) => {
        page.on("console", (m) => p.log.push(`[console.${m.type()}] ${m.text().slice(0, 300)}`));
        page.on("pageerror", (e) => p.log.push(`[pageerror] ${e.message.slice(0, 300)}`));
        page.on("response", (r) => r.status() >= 400 && p.log.push(`[http ${r.status()}] ${r.request().method()} ${r.url().slice(0, 160)}`));
        const cdp = await page.context().newCDPSession(page);
        await cdp.send("WebAuthn.enable");
        const { authenticatorId } = await cdp.send("WebAuthn.addVirtualAuthenticator", {
            options: { protocol: "ctap2", ctap2Version: "ctap2_1", transport: "internal", hasResidentKey: true, hasUserVerification: true, isUserVerified: true, hasPrf: true, hasLargeBlob: true, automaticPresenceSimulation: true },
        });
        if (from) for (const credential of (await from.cdp.send("WebAuthn.getCredentials", { authenticatorId: from.authenticatorId })).credentials) await cdp.send("WebAuthn.addCredential", { authenticatorId, credential });
        return { cdp, authenticatorId };
    };

    /** One person: a browser profile of their own, one window, one device's passkeys. */
    const person = async ({ viewport = { width: 1280, height: 900 }, colorScheme = "light" } = {}) => {
        const context = await browser.newContext({ viewport, colorScheme });
        await context.route("**/*", (route) => {
            const url = new URL(route.request().url());
            if (url.protocol === "blob:" || url.protocol === "data:" || url.hostname === name || url.hostname.endsWith(`.${name}`)) return route.continue();
            refused.push(url.href);
            return route.abort();
        });
        const page = await context.newPage();
        const p = { context, page, log: [] };
        Object.assign(p, await equip(p, page));
        return p;
    };

    /** Signs `account` up from Home's welcome (the development provider) and ends in Home as that account. */
    const signUp = async (p, account, ms = 150000) => {
        await p.page.goto(`${originOf("home")}/`);
        const end = Date.now() + ms;
        const did = [];
        let asked = false, started = false, how = false, named = false, kept = false, continued = 0, invite;
        for (;;) {
            const page = p.page;
            const host = hostOf(page);
            const visible = (selector) => page.locator(selector).first().isVisible().catch(() => false);
            if (named && host === `home.${root}` && (await page.evaluate((who) => window.__home?.account === who, account).catch(() => false))) break;
            if (Date.now() > end) throw new Error(`the sign-up did not end at ${page.url()} (did: ${did.join(", ") || "nothing"})`);
            const go = page.locator("button.si-btn", { hasText: `Continue as ${account}` });
            if (host === `supervisor.${root}` && continued < 3 && (await go.isVisible().catch(() => false))) {
                await go.click().catch(() => {});
                continued++;
                did.push("continued");
                await page.waitForTimeout(600);
            } else if (!asked && host === `home.${root}` && (await visible('button[data-do="sign-in"]'))) {
                await page.locator('button[data-do="sign-in"]').first().click();
                asked = true;
                did.push("asked to sign in");
            } else if (!started && host === `supervisor.${root}` && (await visible("#view-welcome:not([hidden]) #start-providers button"))) {
                await page.click("#start-providers button >> nth=0");
                started = true;
                did.push("chose the development sign-in");
            } else if (!how && host.startsWith("x-signup.") && (await visible("#providers button"))) {
                await page.click("#providers button >> nth=0");
                how = true;
            } else if (!named && host.startsWith("invite.") && (await visible("form #name:not([disabled])"))) {
                await page.fill("#name", account);
                // (Asked by reading, not by `waitForFunction`: the page's policy allows no evaluated text.)
                for (const until = Date.now() + 60000; !((await page.locator("#name-says").textContent().catch(() => "")) ?? "").includes(`${account} is free`); await page.waitForTimeout(200))
                    if (Date.now() > until) throw new Error(`the invite's page did not say ${account} is free`);
                const [vault] = await Promise.all([p.context.waitForEvent("page", { timeout: 60000 }), page.click('form button[type="submit"]')]);
                invite = page;
                Object.assign(p, await equip(p, vault, { cdp: p.cdp, authenticatorId: p.authenticatorId }));
                p.page = vault;
                named = true;
                did.push("named the account");
            } else if (named && host.startsWith("vault.") && (await visible("#act:not([hidden])"))) {
                await page.click("#act").catch(() => {});
            } else if (!kept && (await visible("#fb-keep:not([hidden]) #fb-kept"))) {
                await page.click("#fb-kept");
                kept = true;
            }
            await p.page.waitForTimeout(250);
        }
        await invite?.close().catch(() => {});
        p.account = account;
        return did;
    };

    /** The frame of `app` in the dock, or undefined. */
    const frameOf = (p, app) => p.page.frames().find((f) => f.parentFrame() === p.page.mainFrame() && new URL(f.url() || "about:blank").host === `${app}.${root}` && !f.url().includes("/approve.html"));
    return { browser, originOf, person, signUp, frameOf, refused };
};
