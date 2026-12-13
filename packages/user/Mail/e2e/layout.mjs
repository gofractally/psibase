// layout.mjs: the page's layout in Chromium AND WebKit, over the played plugin (../ui/harness, built into a scratch
// directory and served from this machine only). WebKit cannot sign in under automation (no virtual passkey), so what
// it is shown is the page with sample mail: sizes and overflow are measured, and pictures are kept.
//
//   HARNESS=http://127.0.0.1:<port>/ SHOTS=<dir> node layout.mjs
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { createRequire } from "node:module";

const require = createRequire(import.meta.url);
const { chromium, webkit } = require(process.env.PLAYWRIGHT ?? "/Users/dlarimer/agents/social/demo/e2e/node_modules/playwright-core");
const HARNESS = process.env.HARNESS ?? "http://127.0.0.1:8591/";
const SHOTS = process.env.SHOTS ?? "/Users/dlarimer/agents/app/forum-build/mail/shots";
const CACHE = path.join(os.homedir(), "Library/Caches/ms-playwright");
const newest = (prefix) => fs.readdirSync(CACHE).filter((d) => d.startsWith(prefix)).sort().pop();
const browsers = {
    chromium: () => chromium.launch({ headless: true, executablePath: path.join(CACHE, "chromium-1255/chrome-mac-arm64/Google Chrome for Testing.app/Contents/MacOS/Google Chrome for Testing") }),
    webkit: () => webkit.launch({ headless: true, executablePath: path.join(CACHE, process.env.WEBKIT ?? newest("webkit-"), "pw_run.sh") }),
};
const SIZES = { wide: { width: 1280, height: 800 }, narrow: { width: 393, height: 852 } };
const THREAD = "0".repeat(31) + "1";
const PLACES = { inbox: "#/", thread: `#/t/${THREAD}`, compose: "#/compose", settings: "#/settings", drafts: "#/f/drafts" };

let failed = 0;
let passed = 0;
const say = (ok, what, detail = "") => {
    ok ? passed++ : failed++;
    console.log(`${ok ? "PASS" : "FAIL"} ${what}${detail ? `  [${detail}]` : ""}`);
};

for (const [engine, launch] of Object.entries(browsers)) {
    let browser;
    try {
        browser = await launch();
    } catch (e) {
        say(false, `${engine} starts`, e.message.split("\n")[0]);
        continue;
    }
    for (const [size, viewport] of Object.entries(SIZES)) {
        for (const scheme of ["light", "dark"]) {
            const context = await browser.newContext({ viewport, deviceScaleFactor: 2, hasTouch: size === "narrow" });
            const page = await context.newPage();
            const errors = [];
            page.on("pageerror", (e) => errors.push(e.message));
            for (const [place, hash] of Object.entries(PLACES)) {
                await page.goto(`${HARNESS}?${scheme === "dark" ? "dark&" : ""}x=${place}${hash}`);
                await page.waitForSelector(".mail");
                await page.waitForTimeout(350);
                if (scheme === "light" || place === "inbox" || place === "thread") await page.screenshot({ path: path.join(SHOTS, `layout-${engine}-${size}-${scheme}-${place}.png`) });
                if (scheme === "dark") continue;
                const m = await page.evaluate(() => {
                    const shown = (e) => {
                        const r = e.getBoundingClientRect();
                        return r.width > 0 && r.height > 0 && getComputedStyle(e).visibility !== "hidden" && r.right > 0 && r.left < innerWidth;
                    };
                    const pressable = [...document.querySelectorAll("button, select, input:not([type=checkbox]):not([type=file]), textarea")].filter(shown);
                    const small = pressable.map((e) => ({ e, r: e.getBoundingClientRect() })).filter(({ r }) => r.height < 43.5).map(({ e, r }) => `${e.tagName.toLowerCase()}.${e.className || e.getAttribute("aria-label") || e.textContent?.trim().slice(0, 20)} ${Math.round(r.width)}x${Math.round(r.height)}`);
                    const text = [...document.querySelectorAll(".line .who, .body p, textarea, .side li button, .people-box input")].filter(shown).map((e) => parseFloat(getComputedStyle(e).fontSize));
                    return { overflow: document.documentElement.scrollWidth - innerWidth, small, least: text.length ? Math.min(...text) : null, side: shown(document.querySelector(".side")), fab: !!document.querySelector(".fab") && shown(document.querySelector(".fab")) };
                });
                say(m.overflow <= 0, `${engine} ${size} ${place}: nothing is wider than the frame`, `${m.overflow}px`);
                if (size === "narrow") {
                    say(m.small.length === 0, `${engine} narrow ${place}: nothing to press is under 44px high`, m.small.slice(0, 5).join(" | "));
                    if (m.least !== null) say(m.least >= 14.5, `${engine} narrow ${place}: text is at least 15px (most is 17px)`, `${m.least}px`);
                    if (place === "inbox") say(!m.side && m.fab, `${engine} narrow inbox: the folders are in a drawer and writing is the round button`);
                } else if (place === "inbox") say(m.side && !m.fab, `${engine} wide inbox: the folders are beside the list`);
            }
            if (size === "narrow" && scheme === "light") {
                await page.goto(`${HARNESS}?x=drawer#/`);
                await page.waitForSelector(".mail");
                await page.locator(".bar .menu").click();
                await page.waitForTimeout(400);
                await page.screenshot({ path: path.join(SHOTS, `layout-${engine}-narrow-light-folders.png`) });
                say(await page.locator('.side.open [data-folder="sent"]').isVisible(), `${engine} narrow: the menu button opens the folders`);
            }
            if (scheme === "light") {
                // A file that does not fit the room the person gave ChainMail in Files: said in plain words with the
                // way to Files, the message stays, and the same file goes through with one press after.
                await page.goto(`${HARNESS}?x=room#/compose`);
                await page.waitForSelector(".compose");
                await page.locator('.compose input[type="file"]').setInputFiles({ name: "holiday.png", mimeType: "image/png", buffer: Buffer.alloc(3000, 7) });
                const note = page.locator(".note.room");
                await note.waitFor({ timeout: 5000 }).catch(() => undefined);
                const words = (await note.innerText().catch(() => "")).replace(/\s+/g, " ");
                await page.screenshot({ path: path.join(SHOTS, `layout-${engine}-${size}-light-room.png`) });
                say(/ChainMail needs 2\.1 MB more of your Files to keep “holiday\.png”/.test(words) && /kept as a draft/.test(words) && !/abort|quota|Transaction error|service/.test(words), `${engine} ${size}: a file with no room for it is said in plain words, never as the chain said it`, words.slice(0, 120));
                const high = await note.locator("button").evaluateAll((all) => all.map((b) => b.getBoundingClientRect().height));
                say(high.length === 3 && high.every((h) => h >= 43.5), `${engine} ${size}: Give more space, Try again, Leave the file out: each 44px high`, high.join(","));
                await note.getByRole("button", { name: "Give more space" }).click();
                say((await page.evaluate(() => document.body.dataset.files)) === "opened", `${engine} ${size}: Give more space goes to Files`);
                await note.getByRole("button", { name: "Try again" }).click();
                await page.locator(".files li").waitFor({ timeout: 5000 }).catch(() => undefined);
                say((await page.locator(".files li").count()) === 1 && (await note.count()) === 0, `${engine} ${size}: after more room, Try again attaches the same file and the line goes`);
                await page.goto(`${HARNESS}?x=space#/settings`);
                await page.waitForSelector(".settings .space progress");
                say(/5\.0 MB used of the 16\.0 MB/.test(await page.locator(".settings .space").innerText()), `${engine} ${size}: settings say what is used of the room given`);
            }
            say(errors.length === 0, `${engine} ${size} ${scheme}: no uncaught error`, errors.slice(0, 3).join(" | "));
            await context.close();
        }
    }
    await browser.close();
}
console.log(`${passed} passed, ${failed} failed; pictures: ${SHOTS}/layout-*.png`);
process.exit(failed ? 1 : 0);
