// TWO ACCOUNTS MADE IN ONE BROWSER, one after the other, by the host's sign-up: the first from Home's "Sign in"
// (then "New here?" on the sign-in page), the second by the sign-up service's own address in the same tab. AFTER THE SECOND
// SIGN-UP the person is
// in Home as the second account WITHOUT ONE QUESTION ("Continue as …" in Home or on the sign-in page), and the
// passkey was asked for exactly twice in the whole run: once to make each account's.
//
// Run for one engine; BOTH SIZES (1280x800, then 390x844) are walked, each in a browser of its own. Presses are made
// where the thing is drawn, and one that is not in the window without scrolling is a RED.
// WebKit is Playwright's WebKit with a software passkey (Vault e2e/soft-passkey.mjs): it is not Safari.
// Chromium takes the same software passkey, so that both engines are asked the same way and counted the same way.
// Two invitations of the host's sign-up service per size.
//
//   PSIBASE_HOST=<host> PSIBASE_CA=<the CA's directory> [WALK_BROWSER=webkit] [VIEW=1280x800] [SHOTS=<dir>]
//   [PLAYWRIGHT_CORE=<a directory that holds node_modules/playwright-core>] [CHROME=<Chromium's executable>]
//       node two-accounts.mjs <https-port>
import { execFileSync, spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import fs from "node:fs";
import path from "node:path";
import { createRequire } from "node:module";
import { fileURLToPath } from "node:url";
import { softPasskeys } from "../../../Vault/e2e/soft-passkey.mjs";
import { firstContact } from "./first-contact.mjs";
import { kindOf, readableName } from "../../../Tokens/ui/e2e/names.mjs";

const port = process.argv[2];
// (No size named: each size is walked by a run of its own, one after the other.)
if (!process.env.VIEW) {
    let bad = 0;
    for (const VIEW of ["1280x800", "390x844"]) bad += spawnSync(process.execPath, [fileURLToPath(import.meta.url), port], { stdio: "inherit", env: { ...process.env, VIEW } }).status === 0 ? 0 : 1;
    process.exit(bad ? 1 : 0);
}
const pw = createRequire(process.env.PLAYWRIGHT_CORE ? path.join(process.env.PLAYWRIGHT_CORE, "/") : path.join(process.cwd(), "/"))("playwright-core");
const ENGINE = process.env.WALK_BROWSER === "webkit" ? "webkit" : "chromium";
const [W, Hh] = process.env.VIEW.split("x").map(Number);
const VIEW = `${W}x${Hh}`;
const host = process.env.PSIBASE_HOST;
const ca = process.env.PSIBASE_CA;
const root = `${host}:${port}`;
const T = 60000;
const shots = process.env.SHOTS;
if (shots) fs.mkdirSync(shots, { recursive: true });
const origin = (app) => `https://${app}.${root}`;
const words = (text) => (text ?? "").replace(/\s+/g, " ").trim();
const NAME = readableName("x1");
const tag = `[${ENGINE} ${VIEW}]`;

let failed = 0, passed = 0;
const reds = [];
const check = (ok, what) => {
    if (!ok) throw new Error(what);
};
const red = (what) => {
    reds.push(what);
    console.log(`     RED  ${what}`);
};
let page, context, browser;
const step = async (label, fn) => {
    try {
        const said = await fn();
        passed += 1;
        console.log(`ok   ${tag} ${label}${said ? ` — ${said}` : ""}`);
    } catch (e) {
        failed += 1;
        console.log(`FAIL ${tag} ${label} — ${String(e?.message ?? e).slice(0, 3000)}`);
        let n = 0;
        if (shots) for (const p of context?.pages() ?? []) await p.screenshot({ path: `${shots}/fail-${ENGINE}-${VIEW}-${failed}-${n++}.png` }).catch(() => {});
        for (const p of context?.pages() ?? []) console.log(`     at ${p.url().replace(/#.*/, "#<fragment>").slice(0, 200)}: "${words(await p.locator("body").innerText().catch(() => "")).slice(0, 400)}"`);
        await finish();
    }
};
const finish = async () => {
    console.log(`${tag} ${passed} ok, ${failed} FAIL, ${reds.length} RED; prompts of the passkey: ${soft?.asked.map((a) => `${a.op}@${a.rpId.split(".")[0]}${a.ok ? "" : "(refused)"}`).join(", ")}; invitations of the sign-up service used: ${invitations}`);
    await browser?.close().catch(() => {});
    process.exit(failed ? 1 : 0);
};

// ------------------------------------------------------------------ the browser
if (ENGINE === "webkit") {
    browser = await pw.webkit.launch({ headless: true });
    context = await browser.newContext({ ignoreHTTPSErrors: true, viewport: { width: W, height: Hh } });
    await firstContact(context, "webkit");
} else {
    const exe = process.env.CHROME ?? path.join(process.env.HOME, "Library/Caches/ms-playwright/chromium-1255/chrome-mac-arm64", "Google Chrome for Testing.app/Contents/MacOS/Google Chrome for Testing");
    // (The node's own certificate is pinned: the leaf the scratch CA signed.)
    const key = execFileSync("openssl", ["x509", "-in", path.join(ca, `${host}.pem`), "-pubkey", "-noout"]);
    const der = execFileSync("openssl", ["pkey", "-pubin", "-outform", "der"], { input: key });
    browser = await pw.chromium.launch({ executablePath: exe, headless: true, args: [`--ignore-certificate-errors-spki-list=${createHash("sha256").update(der).digest("base64")}`, "--disable-features=LocalNetworkAccessChecks"] });
    context = await browser.newContext({ viewport: { width: W, height: Hh } });
}
const soft = await softPasskeys(context, { prf: true });
const consoleSaid = [];
let opened;
const listen = (p) => {
    p.on("console", (m) => consoleSaid.push({ type: m.type(), host: (() => { try { return new URL(p.url()).host.split(".")[0]; } catch { return "?"; } })(), text: m.text() }));
};
const navs = [];
const track = (p) => p.on("framenavigated", (f) => { if (f === p.mainFrame()) { try { const u = new URL(f.url()); navs.push(`${u.host.split(".")[0]}${u.pathname}${u.search ? `?${[...u.searchParams.entries()].filter(([k]) => ["step","asked","as","via","welcome","next","do"].includes(k)).map(([k,v]) => `${k}=${v.slice(0,12)}`).join("&")}` : ""}`); } catch {} } });
context.on("page", (p) => {
    listen(p);
    track(p);
    if (page && p !== page) opened = p;
});
page = await context.newPage();
track(page);
let invitations = 0;


// ------------------------------------------------------------------ looking, then pressing where it is drawn
const press = async (p, selector, what) => {
    const loc = typeof selector === "string" ? p.locator(selector).first() : selector;
    await loc.waitFor({ state: "visible", timeout: T });
    const label = words(await loc.innerText().catch(() => "")) || "(no words)";
    let box = await loc.boundingBox();
    const vp = p.viewportSize();
    if (!box || box.y < 0 || box.y + box.height > vp.height || box.x < 0 || box.x + box.width > vp.width) {
        red(`NOT IN THE VIEWPORT without scrolling: ${what}: "${label}" — ${VIEW}: at y ${Math.round(box?.y ?? -1)} to ${Math.round((box?.y ?? 0) + (box?.height ?? 0))} of ${vp.height}`);
        await loc.scrollIntoViewIfNeeded().catch(() => {});
        await p.waitForTimeout(200);
        box = await loc.boundingBox();
    }
    check(box, `${what}: "${label}" is not drawn`);
    const x = box.x + box.width / 2, y = box.y + box.height / 2;
    const covered = !(await loc.evaluate((el, [x, y]) => {
        const at = document.elementFromPoint(x, y);
        return !!at && (el === at || el.contains(at) || at.contains(el));
    }, [x, y]).catch(() => true));
    if (covered) red(`SOMETHING ELSE IS DRAWN OVER IT: ${what}: "${label}"`);
    await p.mouse.click(x, y);
    return label;
};
const hostOf = (p) => {
    try {
        return new URL(p.url()).host;
    } catch {
        return "";
    }
};

/** The vault's window, from the press of "Create passkey" to its end; `until`: what ends this stretch. */
const throughVault = async (untilDone, what, ms = 150000) => {
    const end = Date.now() + ms;
    let acted = "";
    for (;;) {
        if (await untilDone()) return;
        check(Date.now() < end, `${what}: not in ${ms / 1000} s`);
        const v = opened && !opened.isClosed() ? opened : undefined;
        if (v && hostOf(v) === `vault.${root}`) {
            const title = words(await v.locator("#title").innerText().catch(() => ""));
            if (title !== "The account was not created" && (await v.locator("#act:not([hidden])").isVisible().catch(() => false))) {
                const label = words(await v.locator("#act").innerText().catch(() => ""));
                if (`${title}/${label}` !== acted) {
                    acted = `${title}/${label}`;
                    await press(v, "#act", `the vault's window, "${title}"`);
                }
            } else if (await v.locator("#fb-keep:not([hidden]) #fb-kept").isVisible().catch(() => false)) await press(v, "#fb-kept", "the vault's window: the passkey is kept");
        }
        await page.waitForTimeout(300);
    }
};


const Y = readableName("y1");
console.log(`names: NAME = ${kindOf(NAME)}; Y = ${kindOf(Y)}`);
const homeState = (p) => p.evaluate(() => ({ account: window.__home?.account ?? null, device: window.__home?.device ?? null, apart: window.__home?.apart ?? null, active: window.__home?.active ?? null })).catch(() => ({}));
const signUp = async (name, start) => {
    await start();
    await page.waitForURL((u) => u.host === `x-signup.${root}`, { timeout: T });
    await press(page, "#providers button >> nth=0", "the sign-up service's page");
    invitations += 1;
    await page.waitForURL((u) => u.host === `invite.${root}` && u.pathname.startsWith("/i/"), { timeout: T });
    await page.locator("form #handle:not([disabled])").waitFor({ state: "visible", timeout: T });
    const fb = await page.locator("form #handle").first().boundingBox();
    await page.mouse.click(fb.x + fb.width / 2, fb.y + fb.height / 2);
    await page.keyboard.type(name, { delay: 15 });
    await page.waitForFunction((want) => document.getElementById("handle-says")?.textContent?.includes(`${want} is free`), name, { timeout: T });
    await press(page, 'form button[type="submit"]', "the invite's page");
};
await step(`${NAME} signs up by the host's sign-up, from Home: in Home as ${NAME}`, async () => {
    await page.goto(`${origin("home")}/`);
    await signUp(NAME, async () => {
        await press(page, page.getByText("Sign in", { exact: true }).first(), "Home, signed out");
        await page.waitForURL((u) => u.host === `supervisor.${root}`, { timeout: T });
        await press(page, "#view-welcome:not([hidden]) #start-providers button >> nth=0", "the sign-in page, New here?");
    });
    let home;
    await throughVault(async () => {
        for (const p of context.pages()) if (!p.isClosed() && hostOf(p) === `home.${root}` && (await homeState(p)).account === NAME) return (home = p), true;
        return false;
    }, `did not end in Home as ${NAME}`);
    const invite = page;
    page = home;
    if (invite !== home) await invite.close().catch(() => {});
    opened = undefined;
    await page.waitForTimeout(3000);
    return `Home: ${JSON.stringify(await homeState(page))}`;
});
await step(`IN THE SAME BROWSER a second account, ${Y}, by the host's sign-up (its address opened in the tab): in Home as ${Y} with NO question on the way, and the passkey asked for only to make each account's`, async () => {
    const from = navs.length;
    await signUp(Y, () => page.goto(`${origin("x-signup")}/?app=home&path=%2F&next=home%2F`));
    const asks = [];
    let home, last = "", mark = navs.length;
    await throughVault(async () => {
        for (const p of context.pages()) {
            if (p.isClosed()) continue;
            const h = hostOf(p);
            if (h === `home.${root}`) {
                const st = await homeState(p);
                const q = p.locator(`[data-continue="${Y}"]`).first();
                if (await q.isVisible().catch(() => false)) {
                    await p.waitForTimeout(1500);
                    if (!(await q.isVisible().catch(() => false))) continue;
                    const key = `home:${navs.length}`;
                    if (key === last) continue;
                    last = key;
                    asks.push({ where: "Home", state: await homeState(p), said: words(await p.locator("#note").innerText().catch(() => "")).slice(0, 160), wayHere: navs.slice(mark).join(" > "), consoleSaid: consoleSaid.filter((c) => /differ|entered as|apart/.test(c.text)).slice(-3).map((c) => `${c.host}: ${c.text.slice(0, 140)}`) });
                    mark = navs.length;
                    await press(p, q, "Home's question");
                    await p.waitForTimeout(2500);
                } else if (st.account === Y && st.apart === null && st.device === Y) return (home = p), true;
            } else if (h === `supervisor.${root}`) {
                const b = p.getByText(`Continue as ${Y}`, { exact: true }).first();
                if (await b.isVisible().catch(() => false)) {
                    const key = `sup:${navs.length}`;
                    if (key === last) continue;
                    last = key;
                    const u = new URL(p.url());
                    asks.push({ where: `the sign-in page (${[...u.searchParams.entries()].filter(([k]) => k !== "enter").map(([k, v]) => `${k}=${v}`).join("&")})`, said: words(await p.locator("main, body").first().innerText().catch(() => "")).slice(0, 200), wayHere: navs.slice(mark).join(" > ") });
                    mark = navs.length;
                    await press(p, b, "the sign-in page's accounts");
                    await p.waitForTimeout(2500);
                }
            }
        }
        return false;
    }, `did not end in Home as ${Y}: asks so far ${JSON.stringify(asks)}; pages: ${context.pages().map((p) => p.url().slice(0, 90)).join(" | ")}`, 150000);
    const prompts = soft.asked.map((a) => `${a.op}@${a.rpId.split(".")[0]}`).join(", ");
    check(asks.length === 0, `${asks.length} QUESTION(S) after the second sign-up: ${JSON.stringify(asks)}`);
    check(prompts === "create@vault, create@vault", `the passkey was asked: ${prompts}`);
    return `QUESTIONS: ${asks.length}: ${JSON.stringify(asks)}; after the last press: ${navs.slice(mark).join(" > ") || "nowhere"}; Home now ${JSON.stringify(await homeState(home))}; the whole way: ${navs.slice(from).join(" > ")}`;
});
await finish();
