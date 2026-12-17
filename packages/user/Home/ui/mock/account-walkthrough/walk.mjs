// THE WALK of the mock: opens the BUILT index.html from disk (file://, headless Chromium, no server), and at each of
// two sizes presses through the flows by the controls a person sees; each flow must reach its end state IN THE STORE
// (flows.js `goal`) and its last step. Then it writes a picture of every step.
//   node walk.mjs [built-dir] [shots-dir]      (defaults: ./dist, ./shots)
//   PLANT=setManager node walk.mjs             the planted fault: "appoint a manager" does nothing → the walk is red
//   PLAYWRIGHT_CORE=<a directory that holds node_modules/playwright-core>   CHROME=<Chromium's executable>
import { existsSync, mkdirSync } from "node:fs";
import { createRequire } from "node:module";
import os from "node:os";
import path from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

const here = path.dirname(fileURLToPath(import.meta.url));
const built = path.resolve(process.argv[2] ?? path.join(here, "dist"));
const shots = path.resolve(process.argv[3] ?? path.join(here, "shots"));
// (As Home's own walks find it: e2e/front.mjs.)
const pwHome = process.env.PLAYWRIGHT_CORE ?? path.join(os.homedir(), "agents/psibase-page-load/tools/page-load");
const { chromium } = createRequire(path.join(pwHome, "package.json"))("playwright-core");
const chrome = process.env.CHROME ?? path.join(os.homedir(), "Library/Caches/ms-playwright/chromium-1255/chrome-mac-arm64", "Google Chrome for Testing.app/Contents/MacOS/Google Chrome for Testing");
const url = pathToFileURL(path.join(built, "index.html")).href;
const SIZES = [{ name: "wide", width: 1280, height: 800 }, { name: "narrow", width: 390, height: 844 }];
/** Words that belong behind Details, never on a screen of the product; and three that are never said at all. */
const PLUMBING = /\b(nft|auth service|auth-delg|auth-multi|plugin|transaction|action|actions|row|rows|claim|token|hash|sha256|bafy\w*)\b/i;
const NEVER = /\b(debt|debts|owe|owes|owed|iou)\b/i;

const fail = (why) => { throw new Error(why); };
const check = (ok, why) => ok || fail(why);

const walkAt = async (browser, size) => {
    const context = await browser.newContext({ viewport: { width: size.width, height: size.height }, colorScheme: "light" });
    const page = await context.newPage();
    const errors = [];
    page.on("pageerror", (e) => errors.push(String(e)));
    page.on("console", (m) => m.type() === "error" && errors.push(m.text()));
    await page.goto(url);
    await page.waitForFunction(() => !!window.Mock);
    if (process.env.PLANT === "setManager") await page.evaluate(() => (window.Mock.hooks.setManager = () => ({ ok: true })));

    const words = async () => {
        const product = await page.locator("#device").innerText();
        const hit = PLUMBING.exec(product);
        check(!hit, `[${size.name}] a plumbing word on a screen of the product: "${hit?.[0]}" at step ${await at()}`);
        const all = await page.locator("body").innerText();
        check(!NEVER.test(all), `[${size.name}] a word that is never said: ${NEVER.exec(all)?.[0]}`);
    };
    const at = () => page.evaluate(() => window.Mock.steps[window.Mock.ui.step].id);
    /** A press, as a person makes it: the control is on the screen, in view, large enough for a finger, and takes the press. */
    const press = async (selector) => {
        const it = page.locator(selector);
        check((await it.count()) === 1, `[${size.name}] step ${await at()}: expected one ${selector}, found ${await it.count()}`);
        await it.scrollIntoViewIfNeeded();
        const box = await it.boundingBox();
        check(box && box.width > 0, `[${size.name}] ${selector} is not drawn`);
        if (size.name === "narrow") check(box.height >= 43.5, `[${size.name}] ${selector} is ${box.height}px high: under 44`);
        await it.click({ timeout: 3000 });
        await words();
    };
    const type = async (selector, text, becomes) => {
        await page.locator(selector).click({ timeout: 3000 });
        await page.keyboard.type(text);
        if (becomes !== undefined) check((await page.locator(selector).inputValue()) === becomes, `[${size.name}] ${selector}: typed "${text}", holds "${await page.locator(selector).inputValue()}", not "${becomes}"`);
    };
    const step = async (id) => {
        if (size.name === "narrow") await press("#mk-steps-open");
        await press(`[data-step="${id}"]`);
    };
    const absent = async (selector, why) => check((await page.locator(selector).count()) === 0, `[${size.name}] ${why}`);
    const reached = async (flow, last) => {
        check(await page.evaluate((id) => window.Mock.goal(id), flow), `[${size.name}] flow ${flow} did not reach its end state in the store`);
        check((await at()) === last, `[${size.name}] flow ${flow} ended at step ${await at()}, not ${last}`);
        console.log(`ok  ${size.name}  flow ${flow}`);
    };
    const refuses = async (call, why) => check(await page.evaluate(call), `[${size.name}] ${why}`);

    // ---- 1. create ----
    await step("1.1");
    await press("#me-new-account");
    await check(await page.locator("#na-go").isDisabled(), "Create is offered before a name is typed");
    await type("#na-name", "Shop  2026", "shop-2026");
    await press("#na-go");
    await press("#na-see");
    await reached("1", "1.4");

    // ---- 2. appoint a manager ----
    await step("2.1");
    await press('[data-own-page="shop-2026"]');
    await press("#ax-change-manager");
    await type("#ax-manager", "Bob 2026", "bob-2026");
    await press("#ax-save");
    await reached("2", "2.4");

    // ---- 3. the manager deploys ----
    await step("3.1");
    await press('[data-role-enter="shop-2026"]');
    check((await page.locator("#me").getAttribute("aria-label")) === "bob-2026 as shop-2026", "the bar does not say bob-2026 as shop-2026");
    await press('[data-open="files"]');
    await press("#fl-upload");
    await press("#fl-deploy");
    check((await page.locator("#ask-approve-list li").count()) === 3, "Home's sheet does not list what will change");
    await press("#ask-role-approve");
    await absent("#ax-passkey", "a deploy asked for the passkey after Approve");
    await press("#fl-open-live");
    check((await page.locator("#site-address").innerText()) === "shop-2026.psinet.example", "the site is not at its address");
    await reached("3", "3.7");
    // (What a manager may not do: not offered, and said why; the store refuses it too.)
    await step("3.8");
    await absent("#ax-handover", "a manager is offered Hand over");
    await absent("#ax-change-recovery", "a manager is offered a change of the recovery contact");
    check(/Only the owner can change this/.test(await page.locator("#ax-why").innerText()), "the manager is not told why");
    await refuses(() => !window.Mock.hooks.offerOwnership("bob-2026", "shop-2026", "bob-2026").ok && !window.Mock.hooks.setRecovery("bob-2026", "shop-2026", "bob-2026").ok, "the store lets a manager do an owner's things");

    // ---- 4. hand over ----
    await step("4.1");
    await press("#ax-handover");
    check(await page.locator("#ax-drop").isChecked(), "removing the former owner as recovery contact is not on by default");
    await type("#ax-to", "Carol_2026", "carol-2026");
    await press("#ax-continue");
    await press("#ax-confirm");
    await press("#pk-go");
    await press("#mk-as-carol");
    // (Before she accepts: no role, nothing she may do.)
    await page.locator("#me").click();
    await absent('[data-role-enter="shop-2026"]', "carol may act as the account before she accepted it");
    await refuses(() => !window.Mock.hooks.setRecovery("carol-2026", "shop-2026", "carol-2026").ok && !window.Mock.hooks.deploy("carol-2026", "shop-2026", "shop-site", "service.wasm", "site").ok, "the store lets carol act before she accepted");
    await page.locator("#scrim").click({ position: { x: 5, y: size.height / 2 } });
    await press("#offer-accept");
    await reached("4", "4.6");
    await step("4.7");
    await press("#ax-takeback");
    await refuses(() => { const a = window.Mock.hooks.account("shop-2026"); return a.owner === "alice-2026" && !a.offeredTo && a.recovery === "alice-2026"; }, "taking the offer back did not leave the account as it was");

    // ---- 4b. the market: list, take off, list again, bought ----
    await step("4b.1");
    await press("#ax-market");
    await press("#ax-list");
    await press("#pk-go");
    await absent("#ax-handover", "the one who listed it is offered an owner's powers while the market holds it");
    check(/The market · listed by alice-2026/.test(await page.locator("#ax-owner-who").innerText()), "the page does not say the market holds it");
    await refuses(() => !window.Mock.hooks.setRecovery("alice-2026", "shop-2026", "bob-2026").ok && window.Mock.hooks.standing("bob-2026", "shop-2026").manager && !window.Mock.hooks.cancelListing("carol-2026", "shop-2026").ok, "while listed: the lister keeps an owner's powers, or the manager lost theirs, or another may cancel");
    await press("#ax-unlist");
    await refuses(() => window.Mock.hooks.account("shop-2026").owner === "alice-2026", "taking it off the market did not return it");
    await press("#ax-handover");
    await press("#ax-market");
    await press("#ax-list");
    await press("#pk-go");
    await press("#mk-as-carol");
    await absent("#ax-unlist", "somebody who did not list it may take it off the market");
    await press("#ax-buy");
    await press("#pk-go");
    check(await page.locator("#ax-bought-manager").isVisible() && await page.locator("#ax-bought-recovery").isVisible(), "the buyer's first screen does not offer to change the manager and the recovery contact");
    await reached("4b", "4b.7");

    // ---- 5. how it is controlled; the recovery contact; a reset started and cancelled ----
    await step("5.1");
    await press("#ax-change-manager");
    await press("#ax-kind-team");
    await type("#ax-member", "bob-2026");
    await press("#ax-add");
    await type("#ax-member", "ALICE--2026", "alice-2026");
    await press("#ax-add");
    await press("#ax-save");
    await press("#ax-change-recovery");
    await type("#ax-contact", "alice-2026");
    await press("#ax-save");
    await press("#mk-as-alice");
    await press("#ax-reset-start");
    await press("#ax-reset-go");
    await press("#pk-go");
    await refuses(() => window.Mock.hooks.account("shop-2026").owner === "carol-2026", "a reset that only started changed the owner");
    await press("#mk-as-carol");
    await press("#reset-cancel");
    await reached("5", "5.10");

    // ---- Details says what was sent and what changed, from the store ----
    await press("#mk-details-sum");
    check(/accounts::cancelRecovery\(shop-2026\)/.test(await page.locator("#mk-actions").innerText()), "Details does not show what was sent");
    check((await page.locator("#mk td.mk-ch").count()) > 0, "Details marks no changed cell");
    await press("#mk-details-sum");
    check(!errors.length, `[${size.name}] the page reported errors: ${errors.join(" | ")}`);

    // ---- pictures: every step as it is prepared; the first screen of each flow in both schemes; Details where a step sent ----
    const dir = path.join(shots, size.name);
    mkdirSync(dir, { recursive: true });
    const steps = await page.evaluate(() => window.Mock.steps.map((s, i) => ({ i, id: s.id, flow: s.flow, title: s.title, first: i === 0 || window.Mock.steps[i - 1].flow !== s.flow })));
    let count = 0;
    const shot = async (name) => (await page.screenshot({ path: path.join(dir, `${name}.png`), animations: "disabled" }), count++);
    for (const s of steps) {
        const name = `${s.id.replace(".", "-").padStart(5, "0")}-${s.title.toLowerCase().replace(/[^a-z0-9]+/g, "-").replace(/^-|-$/g, "")}`;
        await page.evaluate((i) => window.Mock.jump(i), s.i);
        await words();
        await shot(`${name}-light`);
        if (s.first) {
            await page.emulateMedia({ colorScheme: "dark" });
            await shot(`${name}-dark`);
            await page.emulateMedia({ colorScheme: "light" });
        }
        if (await page.evaluate(() => !!window.Mock.hooks.last() && window.Mock.ui.step > 0)) {
            const sent = await page.evaluate(() => window.Mock.hooks.last().no);
            if (sent !== walkAt.sent) {
                await page.locator("#mk-details-sum").click();
                await shot(`${name}-details`);
                await page.locator("#mk-details-sum").click();
            }
            walkAt.sent = sent;
        }
    }
    // (The mock's own switch holds a scheme the device does not.)
    await page.evaluate(() => window.Mock.jump(0));
    await press("#mk-scheme-dark");
    check((await page.evaluate(() => getComputedStyle(document.documentElement).getPropertyValue("--bg").trim())) === "#0b0d12", "the mock's Dark does not hold on a light device");
    check(!errors.length, `[${size.name}] the page reported errors: ${errors.join(" | ")}`);
    await context.close();
    console.log(`ok  ${size.name}  ${count} pictures in ${dir}`);
};

check(existsSync(path.join(built, "index.html")), `not built: ${built} (run: node build.mjs)`);
const browser = await chromium.launch({ headless: true, ...(existsSync(chrome) ? { executablePath: chrome } : {}) });
try {
    for (const size of SIZES) await walkAt(browser, size);
    console.log("WALK GREEN");
} catch (thrown) {
    console.error(`WALK RED: ${thrown.message}`);
    process.exitCode = 1;
} finally {
    await browser.close();
}
