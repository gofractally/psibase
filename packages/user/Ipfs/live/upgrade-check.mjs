// Before and after upgrade-site-serving.sh, in one Chromium session against
// a running chain whose identity gate is on: a new account signs up (a
// virtual passkey) and stays signed in on the Files app across the upgrade.
//
//   PSIBASE_HOST=<network> NODE_EXTRA_CA_CERTS=<CA>/ca.pem PLAYWRIGHT_CORE=<dir> \
//   node upgrade-check.mjs <port> <account whose site is looked at> -- <command that upgrades>...
//
// Before: what the Files app lists in /@<account>/site/, and the hash of
// each file there as the Files app serves it. Then the command is run.
// After: the same list and the same hashes; the Files page still opens; and
// https://<account>.<network>/ in a browser with NO session shows the page
// with its picture loaded (the account's site must be public for that:
// setPublic(true) on `http`), or, if it is not public, is sent to sign in.
// Prints "ok <what>" / "FAIL <what>"; exit status 1 if any failed.
import { execFileSync } from "node:child_process";
import crypto from "node:crypto";
import { createRequire } from "node:module";
import os from "node:os";
import path from "node:path";

const { chromium } = createRequire(path.join(process.env.PLAYWRIGHT_CORE, "package.json"))("playwright-core");
const args = process.argv.slice(2);
const cut = args.indexOf("--");
const [port, account] = args;
const command = cut < 0 ? [] : args.slice(cut + 1);
const root = `${process.env.PSIBASE_HOST}:${port}`;
const FILES = `https://ipfs.${root}`;
const T = 60000;
const exe =
    process.env.CHROME ??
    path.join(os.homedir(), "Library/Caches/ms-playwright/chromium-1255/chrome-mac-arm64", "Google Chrome for Testing.app/Contents/MacOS/Google Chrome for Testing");
const browser = await chromium.launch({ executablePath: exe, headless: true });
let failed = 0;
const check = (what, ok, detail = "") => {
    console.log(`${ok ? "ok  " : "FAIL"} ${what}${detail ? `   [${detail}]` : ""}`);
    if (!ok) failed++;
};
const name = `up${Array.from({ length: 6 }, () => String.fromCharCode(97 + Math.floor(Math.random() * 26))).join("")}`;
try {
    const context = await browser.newContext({ viewport: { width: 1280, height: 900 } });
    const page = await context.newPage();
    const cdp = await context.newCDPSession(page);
    await cdp.send("WebAuthn.enable");
    await cdp.send("WebAuthn.addVirtualAuthenticator", {
        options: { protocol: "ctap2", ctap2Version: "ctap2_1", transport: "internal", hasResidentKey: true, hasUserVerification: true, isUserVerified: true, hasPrf: true, hasLargeBlob: true, automaticPresenceSimulation: true },
    });
    // Signing up, as ../ui/e2e/files.mjs does it.
    await page.goto(`${FILES}/`);
    await page.waitForSelector("#view-welcome:not([hidden])", { timeout: T });
    await page.waitForSelector("#start-providers button", { timeout: T });
    await page.click("#start-providers button >> nth=0");
    const visible = (sel) => page.locator(sel).isVisible().catch(() => false);
    const end = Date.now() + 90000;
    let approved = false, created = false, how = false, named = false, kept = false;
    while (new URL(page.url()).host !== `ipfs.${root}`) {
        if (Date.now() > end) throw new Error("sign-up did not reach the Files page");
        const signup = new URL(page.url()).host.startsWith("x-signup.");
        if (!approved && (await visible("#login"))) { await page.fill("#login", name); await page.click("#approve"); approved = true; }
        else if (!created && (await visible("#acct-create:not([disabled])"))) { await page.click("#acct-create"); created = true; }
        else if (!how && signup && (await visible("#providers button"))) { await page.click("#providers button >> nth=0"); how = true; }
        else if (!named && signup && (await visible("#form:not([hidden]) #create"))) {
            if ((await page.inputValue("#handle")) !== name) await page.fill("#handle", name);
            await page.waitForSelector("#create:not([disabled])", { timeout: T });
            await page.click("#create");
            named = true;
        } else if (!kept && (await visible("#fb-keep:not([hidden]) #fb-kept"))) { await page.click("#fb-kept"); kept = true; }
        await page.waitForTimeout(250);
    }
    await page.waitForFunction((who) => document.querySelector('[data-testid="whoami"]')?.textContent === who, name, { timeout: T });
    console.log(`     signed up as ${name}`);

    // What the Files app lists in the site folder, and each file's bytes as it serves them.
    const look = async () => {
        await page.goto(`${FILES}/@${account}/site/`);
        await page.waitForSelector('[data-testid="file-row"]', { timeout: T });
        const names = await page.locator('[data-testid="file-row"]').evaluateAll((list) => list.map((el) => el.dataset.name));
        const banner = ((await page.locator('[data-testid="site-banner"]').first().innerText().catch(() => "")) ?? "").replace(/\s+/g, " ").trim();
        const files = {};
        for (const file of names) {
            const got = await page.evaluate(async (target) => {
                const reply = await fetch(target);
                const bytes = new Uint8Array(await reply.arrayBuffer());
                return { status: reply.status, type: reply.headers.get("content-type"), policy: reply.headers.get("content-security-policy"), hex: Array.from(bytes, (b) => b.toString(16).padStart(2, "0")).join("") };
            }, `/@${account}/site/${file}`);
            files[file] = `${got.status} ${got.type} ${got.policy} ${crypto.createHash("sha256").update(Buffer.from(got.hex, "hex")).digest("hex")}`;
        }
        return { names, files, banner };
    };
    const before = await look();
    check(`before: the Files app lists ${account}'s site folder`, before.names.length > 0, before.names.join(", "));
    for (const [file, said] of Object.entries(before.files)) console.log(`     ${file}: ${said}`);
    console.log(`     banner: ${before.banner}`);

    if (command.length) {
        console.log(`     running: ${command.join(" ")}`);
        try {
            const out = execFileSync(command[0], command.slice(1), { encoding: "utf8", stdio: ["ignore", "pipe", "pipe"] });
            for (const line of out.trim().split("\n")) console.log(`     | ${line}`);
            check("the upgrade command ended well", true);
        } catch (e) {
            for (const line of `${e.stdout ?? ""}${e.stderr ?? ""}`.trim().split("\n").slice(-30)) console.log(`     | ${line}`);
            check("the upgrade command ended well", false, `exit ${e.status}`);
            throw new Error("the upgrade failed: nothing more is looked at");
        }
        await page.waitForTimeout(3000);
    }

    const after = await look();
    check("after: the same session still opens the Files app and it lists the same files", JSON.stringify(after.names) === JSON.stringify(before.names), after.names.join(", "));
    check("after: each file is served by the Files app as before (same bytes, type and sandbox)", JSON.stringify(after.files) === JSON.stringify(before.files), JSON.stringify(after.files));
    console.log(`     banner: ${after.banner}`);
    await page.goto(`${FILES}/`);
    await page.waitForFunction((who) => document.querySelector('[data-testid="whoami"]')?.textContent === who, name, { timeout: T });
    check(`after: ${name}'s own Files page opens, still signed in`, true);

    // The website, as a visitor with no session.
    const visitor = await browser.newContext();
    await visitor.addInitScript(() => {
        window.__refused = [];
        document.addEventListener("securitypolicyviolation", (e) => window.__refused.push(`${e.violatedDirective} ${e.blockedURI}`));
    });
    const site = await visitor.newPage();
    const replies = [];
    site.on("response", (r) => replies.push(`${r.status()} ${r.url().replace(`https://${account}.${root}`, "")}`));
    const first = await site.goto(`https://${account}.${root}/`, { waitUntil: "load" });
    const at = new URL(site.url());
    if (at.host !== `${account}.${root}` || at.pathname !== "/") {
        check(`https://${account}.${root}/ with no session`, false, `sent to ${site.url().slice(0, 120)}: the account has not made its site public (setPublic(true) on http)`);
    } else {
        const seen = await site.evaluate(() => ({
            images: Array.from(document.images, (img) => `${img.getAttribute("src")} ${img.naturalWidth}x${img.naturalHeight}`),
            loaded: document.images.length > 0 && Array.from(document.images).every((img) => img.complete && img.naturalWidth > 0),
            title: document.title,
            sheets: document.styleSheets.length,
            refused: window.__refused,
        }));
        check(`https://${account}.${root}/ is the page (200), with no session`, first.status() === 200, `${first.status()} "${seen.title}"`);
        check("its picture is loaded (natural width > 0)", seen.loaded, seen.images.join(", "));
        check("its stylesheet is loaded and the policy refused nothing", seen.sheets > 0 && seen.refused.length === 0, `${seen.sheets} sheet(s); ${seen.refused.join("; ")}`);
        console.log(`     replies: ${replies.join(", ")}`);
        console.log(`     version: ${first.headers()["psibase-site-version"]}`);
    }
} catch (e) {
    check("the run reached its end", false, e.message.split("\n")[0]);
} finally {
    await browser.close();
}
process.exit(failed ? 1 : 0);
