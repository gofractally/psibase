// WHAT A REAL CHROMIUM ANSWERS FOR AN INSTALLED DOCK (Home's README, decision 44). A throwaway profile of the browser;
// the dock is installed in it by the DevTools protocol (`PWA.install`), asked about from a tab
// (`navigator.getInstalledRelatedApps()`), looked at on the page of ways (which needs no account), and uninstalled
// again. It prints what it saw; it holds nothing. NOT the install a person makes from the menu, and not a person's
// browser: what it shows is what the browser's own registry of installed apps answers a page.
//
// ON A MAC the browser makes its app for the install under ~/Applications/Chromium Apps (Chrome for Testing's
// folder; a person's Chrome has its own, "Chrome Apps", which this never touches) and removes it on uninstall.
//
//   node installed-probe.mjs <origin> [<origin> …]        e.g. http://home.psibase.localhost:8180
//
// Environment: PLAYWRIGHT_CORE (a directory whose node_modules has playwright-core), CHROME (the browser's program;
// a full Chrome for Testing, not the headless shell, which has no apps), SHOTS (a directory for pictures of the page
// of ways, installed and uninstalled), KEEP_INSTALLED (leave it installed in the profile, which is then deleted).
import { createRequire } from "node:module";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
const pwHome = process.env.PLAYWRIGHT_CORE ?? path.join(os.homedir(), "agents/psibase-page-load/tools/page-load");
const { chromium } = createRequire(path.join(pwHome, "package.json"))("playwright-core");
const CHROME = process.env.CHROME ?? path.join(os.homedir(), "Library/Caches/ms-playwright/chromium-1255/chrome-mac-arm64/Google Chrome for Testing.app/Contents/MacOS/Google Chrome for Testing");
if (process.argv.length < 3) {
    console.error("usage: node installed-probe.mjs <origin> [<origin> …]");
    process.exit(2);
}
if (process.env.SHOTS) fs.mkdirSync(process.env.SHOTS, { recursive: true });
const dir = fs.mkdtempSync(path.join(os.tmpdir(), "improve3-probe-"));
const context = await chromium.launchPersistentContext(dir, { executablePath: CHROME, headless: true, ignoreHTTPSErrors: true });
const ask = (page) => page.evaluate(async () => ({ secure: isSecureContext, has: typeof navigator.getInstalledRelatedApps, answer: typeof navigator.getInstalledRelatedApps === "function" ? await navigator.getInstalledRelatedApps() : null, controlled: !!navigator.serviceWorker?.controller, standalone: matchMedia("(display-mode: standalone)").matches, manifest: await (await fetch(document.querySelector('link[rel="manifest"]').href, { cache: "no-store" })).json().then((m) => ({ name: m.name, id: m.id, related: m.related_applications })) }));
try {
    for (const origin of process.argv.slice(2)) {
        const page = await context.newPage();
        let offered = false;
        await page.addInitScript(() => addEventListener("beforeinstallprompt", () => (window.__offered = true)));
        await page.goto(origin + "/", { waitUntil: "load" });
        await page.waitForTimeout(4000);
        await page.reload({ waitUntil: "load" });
        await page.waitForTimeout(3000);
        console.log(origin, "BEFORE", JSON.stringify(await ask(page)), "offered", await page.evaluate(() => !!window.__offered));
        const cdp = await context.newCDPSession(page);
        const id = origin + "/";
        try {
            await cdp.send("PWA.install", { manifestId: id });
            console.log("  installed by PWA.install");
        } catch (e) {
            console.log("  PWA.install failed:", String(e.message).split("\n")[0]);
            await page.close();
            continue;
        }
        await page.waitForTimeout(1500);
        console.log("  os state", JSON.stringify(await cdp.send("PWA.getOsAppState", { manifestId: id }).catch((e) => String(e.message))));
        console.log(origin, "AFTER (same tab)", JSON.stringify(await ask(page)));
        await page.reload({ waitUntil: "load" });
        await page.waitForTimeout(3000);
        console.log(origin, "AFTER (reloaded)", JSON.stringify(await ask(page)), "offered", await page.evaluate(() => !!window.__offered));
        // What the page of ways (no account needed) then shows of installing: the component's way and its words.
        const said = async (label) => {
            await page.goto(origin + "/ways.html", { waitUntil: "load" });
            await page.waitForTimeout(2500);
            console.log("  ways.html", label, JSON.stringify(await page.evaluate(() => { const x = document.querySelector(".x"); return x && { way: x.dataset.way, head: x.querySelector(".x-head")?.textContent, plain: x.querySelector(".x-plain")?.textContent ?? null, steps: x.querySelectorAll(".x-steps li").length, notes: [...x.querySelectorAll(".x-notes li")].map((li) => li.textContent.slice(0, 60)) }; })));
            if (process.env.SHOTS) await page.screenshot({ path: path.join(process.env.SHOTS, `real-install-${new URL(origin).port}-${label}.png`), fullPage: true });
        };
        await said("installed");
        if (process.env.KEEP_INSTALLED) console.log("  left installed in", dir);
        else {
            console.log("  uninstall", JSON.stringify(await cdp.send("PWA.uninstall", { manifestId: id }).catch((e) => String(e.message))));
            await page.waitForTimeout(1000);
            console.log(origin, "UNINSTALLED", JSON.stringify((await ask(page)).answer));
            await said("uninstalled");
        }
        await page.close();
    }
} finally {
    await context.close();
    fs.rmSync(dir, { recursive: true, force: true });
}
