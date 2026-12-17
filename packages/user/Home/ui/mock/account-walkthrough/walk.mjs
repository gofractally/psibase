// THE WALK of the mock: opens the BUILT index.html from disk (file://, headless Chromium, no server), and at each of
// two sizes presses through the flows by the controls a person sees; each flow must reach its end state IN THE STORE
// (flows.js `goal`) and its last step. Then it writes a picture of every step.
//   node walk.mjs [built-dir] [shots-dir]      (defaults: ./dist, ./shots)
//   PLANT=setManager node walk.mjs             the planted fault: "appoint a manager" does nothing → the walk is red
//   PLANT=listApp node walk.mjs                the planted fault: the App Store's "List it" sends nothing → red
//   PLANT=approve node walk.mjs                the planted fault: a team member's approval does nothing → red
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
    if (process.env.PLANT === "approve") await page.evaluate(() => (window.Mock.hooks.approve = () => ({ ok: true, tx: { title: "Approve, and it runs" } })));
    // (The planted fault for the freshness rule: the LOOSEST is taken instead of the strictest.)
    if (process.env.PLANT === "strictest") await page.evaluate(() => (window.Mock.hooks.strictest = (rows) => Math.max(...rows.map((r) => r.T))));
    if (process.env.PLANT === "listApp") await page.evaluate(() => (window.Mock.hooks.listApp = () => ({ ok: true, tx: {} })));
    if (process.env.PLANT === "setManager") await page.evaluate(() => (window.Mock.hooks.setManager = () => ({ ok: true })));

    mkdirSync(path.join(shots, size.name), { recursive: true });
    /** A picture of a moment inside a step, which the prepared states do not show. */
    const snap = async (name, selector) => (await page.locator(selector).scrollIntoViewIfNeeded(), await page.evaluate(() => document.activeElement?.blur()), page.screenshot({ path: path.join(shots, size.name, `${name}-light.png`), animations: "disabled" }));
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

    // ---- 1b. the Accounts app: the path, the About block, Profile, Security, Authority; a person's own key type ----
    const inner = (selector) => page.locator(selector).innerText();
    const about = async () => {
        // (A phone: one line that opens. It stays as the person left it.)
        if (!(await page.evaluate(() => document.getElementById("ax-about").open))) await press("#ax-about summary");
        return inner("#ax-about");
    };
    await step("1b.1");
    await press('[data-open="accounts"]');
    check((await inner("#here b")) === "Accounts" && (await inner("#net b")) === "psinet", "the bar does not say psinet / Accounts");
    await press('[data-account-open="shop-2026"]');
    check((await page.locator("#top").innerText()).includes("shop-2026") === false, "the account's name is in the dock's bar: it belongs on the app's own page");
    check((await page.locator(".ax-tabs .tab").allInnerTexts()).join("|") === "Profile|Security|Authority", "the tabs are not Profile, Security, Authority");
    const made = await about();
    check(/Created by\s+@alice-2026/.test(made) && /Status\s+Active/.test(made) && /No app/.test(made) && /Storage/.test(made) && /signed/.test(made), `the About block of an account somebody made lacks a fact: ${made}`);
    await snap("01b-2a-about-an-account", "#ax-about");
    await type("#ax-profile-name", "Shop 2026");
    await type("#ax-profile-line", "Mugs, posters and tote bags.");
    await press("#ax-profile-save");
    await press("#ax-tab-security");
    check(/no sign-in of its own/.test(await inner("#ax-security-none")) && (await page.locator(".kt-card").count()) === 0, "an account with no key of its own is offered key types");
    await press("#ax-to-authority");
    check((await page.locator("#ax-handover").count()) === 1, "Authority does not hold the owner's line");
    await press("#ax-to-accounts");
    await press('[data-account-open="alice-2026"]');
    const mine = await about();
    check(/Invited by\s+@dana-2026/.test(mine) && /Joined\s+12 Mar 2026/.test(mine) && /Owns 1 · manages 0/.test(mine), `the About block of a person lacks a fact: ${mine}`);
    await snap("01b-7a-about-a-person", "#ax-about");
    await press("#ax-tab-security");
    check((await page.locator(".kt-card").count()) === 6 && (await page.locator("#kt-apply").isDisabled()), "a person's Security does not hold the key-type cards, or Apply is offered with nothing chosen");
    await press('[data-type="r1"] .kt-face');
    await press("#kt-apply");
    await press("#pk-go");
    check((await page.locator('[data-type="r1"]').getAttribute("data-state")) === "in-use", "the chosen key type is not marked in use");
    await reached("1b", "1b.9");
    await press("#mk-details-sum");
    check(/auth-sig::setKey\(r1:/.test(await inner("#mk-actions")) && /NOT RECORDED TODAY/.test(await inner("#mk-about")), "Details does not show the change of key, or where the About facts come from");
    await snap("01b-9a-details-about-sources", "#mk-about-head");
    await press("#mk-details-sum");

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
    // (The program app asks, on its own page, in a window of Home's. The passkey was used just now: Home asks nothing.)
    check((await page.locator("#ask-app").innerText()) === "Programs asks" && /through Files/.test(await page.locator("#ask-why").innerText()), "the window's title bar does not say who asks");
    check((await page.locator('#program-checks li[data-ok="true"]').count()) === 4 && /runs no program yet/.test(await page.locator("#program-changes").innerText()), "the program app's page lacks its checks, or what will change");
    check(!(await page.locator("#program-always").isChecked()), "Always allow is on before the person chose it");
    await press("#program-allow");
    await absent("#home-confirm", "Home asked for the passkey though it was used just now");
    check(await page.evaluate(() => { const t = window.Mock.hooks.last(); return /consent: setcode's client plugin, on its own page in a window of Home's, remembered: no/.test(t.notes.join(" | ")) && t.freshness.min === 60 && t.freshness.asked === false; }), "Details does not say which layer showed its page, or what freshness was enforced");
    await press("#fl-open-live");
    check((await page.locator("#site-address").innerText()) === "shop-2026.psinet.example", "the site is not at its address");
    await reached("3", "3.7");
    // (What a manager may not do: not offered, and said why; the store refuses it too.)
    await step("3.8");
    await absent("#ax-handover", "a manager is offered Hand over");
    await absent("#ax-change-recovery", "a manager is offered a change of the recovery contact");
    check(/Only the owner can change this/.test(await page.locator("#ax-why").innerText()), "the manager is not told why");
    await refuses(() => !window.Mock.hooks.offerOwnership("bob-2026", "shop-2026", "bob-2026").ok && !window.Mock.hooks.setRecovery("bob-2026", "shop-2026", "bob-2026").ok, "the store lets a manager do an owner's things");

    // ---- 3b. "List your app" in the App Store: account and folder, the preview and its requirements, one send ----
    await step("3b.1");
    await press('[data-open="appstore"]');
    await snap("03b-1a-the-app-store-front", "#as-cards");
    await snap("03b-1b-list-your-app-at-the-foot", "#as-list-your-app");
    await press("#as-list-your-app");
    check((await page.locator("#as-account-shop-2026").getAttribute("aria-checked")) === "true", "the one account bob manages is not chosen for him");
    check((await page.locator("#as-preview").isDisabled()) && (await page.locator("#as-folder-drafts").isDisabled()), "a preview is offered before a folder is chosen, or a folder with no app in it can be chosen");
    check(/Looks like an app/.test(await inner("#as-folder-shop-site")), "the folder that holds an app is not marked");
    await press("#as-folder-shop-site");
    await press("#as-preview");
    check((await page.locator('.as-reqs li[data-ok="false"]').count()) === 1 && /Choose a category/.test(await inner('.as-reqs li[data-req="category"]')), "the failing requirement is not said with how to put it right");
    check(await page.locator("#as-list-it").isDisabled(), "List it is offered while a requirement fails");
    await refuses(() => !window.Mock.hooks.listApp("bob-2026", "shop-2026", "shop-site", "").ok && !window.Mock.hooks.account("shop-2026").inStore, "the store lists an app that fails a requirement");
    await press("#as-cat-Shopping");
    check((await page.locator('.as-reqs li[data-ok="false"]').count()) === 0 && (await page.locator(".as-reqs li").count()) === 9, "not every requirement passes after the category is chosen");
    check(/Shopping/.test(await inner(".as-preview .as-card")), "the preview's card does not show the chosen category");
    const sentSoFar = () => page.evaluate(() => window.Mock.hooks.log().length);
    const before = await sentSoFar();
    // (THE PASSKEY WAS USED 2 MINUTES AGO. Nothing is asked of it while the send is put together: the program app's question comes first.)
    await page.locator("#mk-passkey-age").selectOption("120");
    await press("#as-list-it");
    await absent("#home-confirm", "Home asked for the passkey before the program app's question");
    check((await inner("#ask-app")) === "Programs asks" && /bob-2026 as shop-2026 · through App Store/.test(await inner("#ask-why")), "the window's title bar does not say who asks, for whom, through which app");
    check(/^Allow App Store to replace the program shop-2026 runs\?/.test(await inner("#program-ask")) && (await page.locator('#program-checks li[data-ok="true"]').count()) === 4, "the program app's question, or its four checks, is not on its page");
    // (DON'T ALLOW: nothing is sent, and the page says so.)
    await press("#program-deny");
    check((await sentSoFar()) === before && !(await page.evaluate(() => window.Mock.hooks.account("shop-2026").inStore)) && /nothing was sent/.test(await inner(".as-refused")), "Don't allow sent something, or did not say that nothing was sent");
    // (A PROGRAM THAT FAILS A CHECK: Allow cannot be pressed, and the words say what to do.)
    await page.locator("#mk-program-state").selectOption("bad");
    await press("#as-list-it");
    check((await page.locator("#program-allow").isDisabled()) && /does not allow/.test(await inner('#program-checks li[data-ok="false"]')) && /Build it without that/.test(await inner('#program-checks li[data-ok="false"]')), "a program that fails a check can be allowed, or is not told how to put it right");
    await snap("03b-4b-program-fails-a-check", "#ask-app");
    await refuses(() => !window.Mock.hooks.listApp("bob-2026", "shop-2026", "shop-site", "Shopping").ok, "the store lists a program that fails a check");
    await press("#program-deny");
    check((await sentSoFar()) === before, "a program that fails a check was sent");
    await page.locator("#mk-program-state").selectOption("ok");
    // (ALLOW, with "Always allow" chosen. JUST BEFORE SIGNING Home takes the strictest: 60 s wins over 3600, and 2 minutes is longer.)
    await press("#as-list-it");
    await page.locator("#program-always").check();
    await snap("03b-4c-programs-asks", "#ask-app");
    await press("#program-allow");
    check((await page.locator("#home-confirm").count()) === 1 && (await sentSoFar()) === before, "with the passkey used 2 minutes ago, Home's step did not come before signing (the strictest, 60 s, must win over 3600)");
    check((await inner("#home-confirm-why")) === "App Store asks, to list shop-2026 in the App Store.", `Home's step does not say who asks and why: ${await inner("#home-confirm-why")}`);
    await snap("03b-4d-home-confirm-its-you", "#home-confirm-go");
    await press("#home-confirm-go");
    await absent("#home-confirm", "Home asked for the passkey a second time");
    check((await sentSoFar()) === before + 1, "Allow did not send exactly one transaction");
    check(await page.evaluate(() => { const t = window.Mock.hooks.last(); return /remembered: no \(kept from now on/.test(t.notes.join(" | ")) && t.freshness.rows.length === 3 && t.freshness.min === 60 && t.freshness.asked === true; }), "Details lacks the consent line or the freshness enforced");
    check(await page.evaluate(() => window.Mock.hooks.allowedAlways("App Store", "shop-2026") && !window.Mock.hooks.allowedAlways("Files", "shop-2026")), "Always allow was not kept for this app and this account only");
    await press("#mk-details-sum");
    check((await page.locator("#mk-fresh tbody tr").count()) === 3 && /min = 60 s · passkey last used 2 min ago → asked/.test(await inner("#mk-enforced")), `Details does not show the freshness table and what was enforced: ${await inner("#mk-enforced")}`);
    await press("#mk-details-sum");
    await reached("3b", "3b.6");
    check((await page.locator("#as-open").isVisible()) && (await page.locator("#as-update").isVisible()), "the listed page lacks Open or Update listing");
    await press("#as-update");
    check((await page.locator("#as-list-it").isDisabled()) && /Nothing has changed/.test(await inner("#as-same")), "an update with nothing changed can be sent");
    // (AN UPDATE OF THE LISTING ONLY: no program is set, so the program app asks nothing, and the strictest freshness is
    //  Files' 3600 s: ten minutes after the passkey, nobody asks anything.)
    await page.locator("#mk-passkey-age").selectOption("600");
    await press("#as-cat-Tools");
    await press("#as-list-it");
    await absent("#program-ask", "the program app asked though no program is set");
    await absent("#home-confirm", "an update of pages only asked for the passkey");
    check(await page.evaluate(() => { const t = window.Mock.hooks.last(); return window.Mock.hooks.account("shop-2026").inStore.category === "Tools" && !/setcode::authCode/.test(t.actions.join(" ")) && t.freshness.min === 3600 && t.freshness.asked === false; }), "the update of the listing was not sent without a program line, or its freshness is not Files'");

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
    const text = (selector) => page.locator(selector).innerText();
    const times = async (selector, n) => { for (let i = 0; i < n; i++) await press(selector); };
    // (People: found or not is said as the name is typed; a name nobody has cannot be added.)
    await type("#ax-member", "nobody-99");
    check(/Nobody by that name/.test(await text("#ax-person-found")) && (await page.locator("#ax-add").isDisabled()), "somebody who is not here can be added to a team");
    await page.locator("#ax-member").fill("");
    await type("#ax-member", "bob-2026");
    check(/Found/.test(await text("#ax-person-found")), "a person who is here is not marked found");
    await press("#ax-add");
    await type("#ax-member", "ALICE--2026", "alice-2026");
    await press("#ax-add");
    // (A key, pasted as it comes, header lines and line breaks and all; then named.)
    check(await page.locator("#ax-add-key").isDisabled(), "a key can be added before one is pasted");
    await page.locator("#ax-key").fill("-----BEGIN PUBLIC KEY-----  MFkwEwYHKoZIzj0CAQYI KoZIzj0DAQcDQgAE9f3c -----END PUBLIC KEY-----");
    await press("#ax-add-key");
    check((await page.locator("#ax-members .ax-mem").count()) === 4 && (await page.locator('[data-member="key-3"] .ax-key-name').inputValue()) === "Key 1", "the pasted key did not become a member with a name");
    await page.locator('[data-member="key-3"] .ax-key-name').fill("Bob’s laptop key");
    await page.keyboard.press("Tab");
    await press('[data-member="key-3"] summary');
    check(/Fingerprint \w{4}…\w{4}/.test(await text('[data-member="key-3"] details')), "the key's fingerprint is not behind its Details");
    // (Simple: N of M; never 0, never more than M.)
    check((await text("#ax-approvals")) === "1" && (await page.locator("#ax-approvals-less").isDisabled()), "how many must approve can be set to 0");
    await times("#ax-approvals-more", 3);
    check((await text("#ax-approvals")) === "4" && (await page.locator("#ax-approvals-more").isDisabled()), "how many must approve can exceed the number of members");
    await times("#ax-approvals-less", 2);
    check(/^2 of 4\. Any two of the four must approve\./.test(await text("#ax-simple-words")), `the simple view does not say 2 of 4: ${await text("#ax-simple-words")}`);
    await snap("005-2a-team-people-and-a-key-2-of-4", "#ax-advanced");
    // (Advanced, closed until asked for: a weight each and a threshold, and what they mean in words.)
    check((await page.locator("#ax-threshold").count()) === 0, "Advanced is open before it is asked for");
    await press("#ax-advanced");
    await press("#ax-weight-0-more");
    check((await text("#ax-means")) === "carol alone is enough; or any two of bob, alice and Bob’s laptop key.", `the weights are not said in words: ${await text("#ax-means")}`);
    await snap("005-2b-team-advanced-weights", "#ax-means");
    await press("#ax-advanced");
    check(/Weights are in use/.test(await text("#ax-weights-in-use")) && (await page.locator("#ax-simple").count()) === 0, "the simple view does not say that weights are in use");
    await snap("005-2c-team-weights-are-in-use", "#ax-advanced");
    await press("#ax-advanced");
    check((await text("#ax-weight-0")) === "2", "closing Advanced did not keep the weights");
    await times("#ax-threshold-more", 4);
    check(/^Cannot be met/.test(await text("#ax-means")) && (await page.locator("#ax-save").isDisabled()), "a threshold nobody can reach can be saved");
    await snap("005-2d-team-cannot-be-met", "#ax-save");
    await refuses(() => !window.Mock.hooks.setControl("carol-2026", "shop-2026", { kind: "team", members: [{ account: "carol-2026", weight: 2 }, { account: "bob-2026", weight: 1 }], threshold: 6 }).ok, "the store saves a threshold that cannot be met");
    await times("#ax-threshold-less", 4);
    await press("#ax-weight-0-less");
    await press("#ax-advanced");
    check(/^2 of 4\./.test(await text("#ax-simple-words")), "back in the simple view it is not 2 of 4");
    await press("#ax-save");
    check(/members: \[ \{ carol-2026, 1 \}, \{ bob-2026, 1 \}, \{ alice-2026, 1 \}, \{ key \w{4}…\w{4}, 1 \} \], threshold: 2/.test(await page.evaluate(() => window.Mock.hooks.last().actions.join(" "))), "what was sent does not hold the members, their weights and the threshold");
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

    // ---- 5b. a team deploys: one member proposes, it waits, another approves, it goes through ----
    await step("5b.1");
    const codeBefore = await page.evaluate(() => window.Mock.hooks.state().setcode["shop-2026"].codeHash);
    await press("#fl-deploy");
    check(/waits for the team/.test(await page.locator("#program-waits").innerText()), "the one who proposes is not told that it waits for the team");
    await press("#program-allow");
    check(/^Waiting for 1 more approval$/.test(await page.locator("#fl-waiting b").innerText()), "the one who proposed is not told that it waits for 1 more approval");
    check((await page.evaluate(() => window.Mock.hooks.state().setcode["shop-2026"].codeHash)) === codeBefore, "a proposal that only waits changed what the account runs");
    check(await page.locator("#fl-deploy").isDisabled(), "a second deploy can be proposed while one waits");
    await refuses(() => !window.Mock.hooks.approve("bob-2026", 1).ok, "the one who proposed can approve a second time");
    await press("#mk-as-carol");
    await press("#proposal-approve");
    check((await page.evaluate(() => window.Mock.hooks.state().setcode["shop-2026"].codeHash)) !== codeBefore, "the approved deploy did not go through");
    await reached("5b", "5b.4");

    // ---- Details says what was sent and what changed, from the store ----
    await press("#mk-details-sum");
    check(/auth-multi::approve\(shop-2026, 1\)/.test(await page.locator("#mk-actions").innerText()), "Details does not show what was sent");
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
