// THE WALK of the key-type mock: opens the BUILT index.html from disk (file://, headless Chromium, no server) at two
// sizes, chooses and applies by the controls a person sees, checks THE STORE after each, and writes the pictures.
//   node walk.mjs [built-dir] [shots-dir]      (defaults: ./dist, ./shots)
//   PLANT=apply node walk.mjs                  the planted fault: Apply sends nothing but answers "ok" → the walk is red
//   PLAYWRIGHT_CORE=<a directory that holds node_modules/playwright-core>   CHROME=<Chromium's executable>
import { existsSync, mkdirSync } from "node:fs";
import { createRequire } from "node:module";
import os from "node:os";
import path from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

const here = path.dirname(fileURLToPath(import.meta.url));
const built = path.resolve(process.argv[2] ?? path.join(here, "dist"));
const shots = path.resolve(process.argv[3] ?? path.join(here, "shots"));
const pwHome = process.env.PLAYWRIGHT_CORE ?? path.join(os.homedir(), "agents/psibase-page-load/tools/page-load");
const { chromium } = createRequire(path.join(pwHome, "package.json"))("playwright-core");
const chrome = process.env.CHROME ?? path.join(os.homedir(), "Library/Caches/ms-playwright/chromium-1255/chrome-mac-arm64", "Google Chrome for Testing.app/Contents/MacOS/Google Chrome for Testing");
const url = pathToFileURL(path.join(built, "index.html")).href;
const SIZES = [{ name: "wide", width: 1280, height: 800 }, { name: "narrow", width: 390, height: 844 }];
/** Words that are never on a card's face (they are behind the card's Details, or in the mock's own panel). */
const FACE = /\b(verify|verifier|pubkey|public key|curve|bytes?|secp\w*|P-?\d{3}|ML-DSA\S*|FN-DSA\S*|falcon|ECDSA|auth-sig|setKey|transaction)\b/i;
const check = (ok, why) => { if (!ok) throw new Error(why); };

const walkAt = async (browser, size) => {
    const context = await browser.newContext({ viewport: { width: size.width, height: size.height }, colorScheme: "light" });
    const page = await context.newPage();
    const errors = [];
    page.on("pageerror", (e) => errors.push(String(e)));
    await page.goto(url);
    await page.waitForFunction(() => !!window.Mock);
    if (process.env.PLANT === "apply") await page.evaluate(() => (window.Mock.hooks.apply = () => ({ ok: true, tx: {} })));
    const tag = `[${size.name}]`;
    const dir = path.join(shots, size.name);
    mkdirSync(dir, { recursive: true });
    let n = 0;
    const shot = async (name) => {
        for (const scheme of ["light", "dark"]) {
            await page.emulateMedia({ colorScheme: scheme });
            await page.screenshot({ path: path.join(dir, `${String(n + 1).padStart(2, "0")}-${name}-${scheme}.png`), animations: "disabled" });
        }
        await page.emulateMedia({ colorScheme: "light" });
        n++;
    };
    const press = async (selector) => {
        const it = page.locator(selector);
        check((await it.count()) === 1, `${tag} expected one ${selector}, found ${await it.count()}`);
        await it.scrollIntoViewIfNeeded();
        const box = await it.boundingBox();
        check(box && box.width > 0, `${tag} ${selector} is not drawn`);
        if (size.name === "narrow") check(box.height >= 43.5, `${tag} ${selector} is ${box.height}px high: under 44`);
        await it.click({ timeout: 3000 });
    };
    const face = (id) => `[data-type="${id}"] .kt-face`;
    const state = (id) => page.locator(`[data-type="${id}"]`).getAttribute("data-state");
    const inUse = () => page.evaluate(() => window.Mock.hooks.inUse("alice-2026"));
    const sent = () => page.evaluate(() => window.Mock.hooks.log().length);
    const uses = () => page.evaluate(() => window.Mock.ui.passkeyUses);

    // ---- as it opens: six cards, the first in use, three to choose from, Apply not offered yet ----
    if (size.name === "narrow") {
        // (A phone: the section is reached from the list, and the way back to the list is there.)
        await press("#st-back");
        await shot("settings-list");
        await press('[data-settings-go="account"]');
    }
    check((await page.locator(".kt-card").count()) === 6, `${tag} not six cards`);
    check((await state("k1")) === "in-use" && (await inUse()) === "k1", `${tag} the first card is not the one in use`);
    for (const id of ["mldsa44", "mldsa65", "fndsa512"]) {
        check((await state(id)) === "unavailable", `${tag} ${id} is offered though it is not built`);
        check(await page.locator(`[data-type="${id}"] input`).isDisabled(), `${tag} ${id} can be chosen`);
    }
    check(await page.locator("#kt-apply").isDisabled(), `${tag} Apply is offered with nothing chosen`);
    for (const words of await page.locator(".kt-face").allInnerTexts()) check(!FACE.test(words), `${tag} a technical word on a card's face: "${FACE.exec(words)?.[0]}"`);
    await shot("as-it-opens");

    // ---- a card's Details: the honest cost ----
    await press('[data-type="p384"] summary');
    check(/96 bytes/.test(await page.locator('[data-type="p384"] details').innerText()) && /switch back at any time/.test(await page.locator('[data-type="p384"] details').innerText()), `${tag} a card's Details does not say its cost`);
    await shot("a-cards-details");
    await press('[data-type="p384"] summary');

    // ---- choose another, Apply: ONE passkey use, ONE transaction, Saved, the new card in use ----
    await press(face("r1"));
    check(await page.locator("#kt-apply").isEnabled(), `${tag} Apply is not offered after another card is chosen`);
    await press(face("k1"));
    check(await page.locator("#kt-apply").isDisabled(), `${tag} Apply is offered for the card already in use`);
    await press(face("r1"));
    await shot("another-chosen");
    await press("#kt-apply");
    await shot("passkey");
    await press("#pk-go");
    check((await inUse()) === "r1", `${tag} Apply did not change the key in the store`);
    check((await sent()) === 1 && (await uses()) === 1, `${tag} not ONE transaction and ONE passkey use: ${await sent()} sent, ${await uses()} uses`);
    check((await state("r1")) === "in-use" && (await state("k1")) === "can", `${tag} the new card is not marked in use`);
    check(/^Saved\./.test(await page.locator("#kt-saved").innerText()), `${tag} "Saved" is not said`);
    check(await page.locator("#kt-apply").isDisabled(), `${tag} Apply is still offered after it was applied`);
    await shot("saved");
    await press("#mk-details-sum");
    check(/alice-2026 → auth-sig::setKey\(r1:/.test(await page.locator("#mk-actions").innerText()) && (await page.locator("#mk td.mk-ch").count()) >= 2, `${tag} Details does not show what was sent and what changed`);
    await shot("saved-details");
    await press("#mk-details-sum");

    // ---- too little fuel: said in words BEFORE the passkey is asked for, and nothing changes ----
    await press("#mk-fuel-low");
    await press(face("p384"));
    await press("#kt-apply");
    check((await page.locator("#ax-passkey").count()) === 0, `${tag} the passkey is asked for though the fuel is too low`);
    check(/enough fuel/.test(await page.locator("#kt-refused").innerText()), `${tag} the refusal is not said in words`);
    check((await inUse()) === "r1" && (await sent()) === 1, `${tag} a refused Apply changed something`);
    await shot("fuel-too-low");
    await press("#mk-fuel-ok");

    // ---- "pretend all are built": the quantum-safe ones can be chosen, and say what they cost ----
    await press("#mk-built-on");
    check((await state("mldsa44")) === "can" && (await state("fndsa512")) === "can", `${tag} the pretended ones cannot be chosen`);
    check(/38×/.test(await page.locator(face("mldsa44")).innerText()) && /experimental/i.test(await page.locator(face("fndsa512")).innerText()), `${tag} the cost, or "experimental", is not on the card`);
    await press(face("mldsa44"));
    await shot("all-built-chosen");
    await press("#kt-apply");
    await press("#pk-go");
    check((await inUse()) === "mldsa44" && (await sent()) === 2 && (await uses()) === 2, `${tag} the quantum-safe key was not applied by one use and one send`);
    await shot("all-built-saved");
    // (Back to the first: the same key as at the start, from the same secret.)
    await press(face("k1"));
    await press("#kt-apply");
    await press("#pk-go");
    check(await page.evaluate(() => { const log = window.Mock.hooks.log(); return log[2].changes[0].after.keyFingerprint === log[0].changes[0].before.keyFingerprint; }), `${tag} switching back did not give the first key again`);
    // (Not pretended any more: what is not built cannot be applied, in the store either.)
    await press("#mk-built-off");
    check(await page.evaluate(() => !window.Mock.hooks.apply("alice-2026", "mldsa65").ok), `${tag} the store applies a key type that is not built`);

    // ---- the other set of names ----
    await press("#mk-names-B");
    check(/Everyday/.test(await page.locator(face("k1")).innerText()), `${tag} the second set of names is not shown`);
    await shot("names-b");
    await press("#mk-names-A");

    // ---- in a role: no cards; the way back to the person ----
    await press("#mk-as-role");
    check((await page.locator(".kt-card").count()) === 0 && (await page.locator("#kt-apply").count()) === 0, `${tag} a role is offered a key of its own`);
    check(/no key of its own/.test(await page.locator("#kt-role").innerText()), `${tag} the role is not told whose the keys are`);
    await shot("in-a-role");
    await press("#kt-return");
    check((await page.locator(".kt-card").count()) === 6, `${tag} Return did not bring the cards back`);
    check(!errors.length, `${tag} the page reported errors: ${errors.join(" | ")}`);
    await context.close();
    console.log(`ok  ${size.name}  ${n * 2} pictures in ${dir}`);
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
