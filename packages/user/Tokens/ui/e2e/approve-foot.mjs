// approve-foot.mjs: THE ANSWERS OF THE WALLET'S QUESTION STAY IN SIGHT (approve.html, `#decide .foot`). No chain, no
// node: this is a check of the page's STYLE SHEET in a browser, which the unit tests cannot make (they lay nothing
// out). It loads approve.html as it is in the tree, without its program, and puts the words of a question in by
// hand, as the program would (`drawDecide` in src/approve/main.ts): THE WORDS HERE ARE THIS FILE'S, not the page's,
// so it says nothing of what the page writes; it says where the page puts it.
//
//   1. A PHONE, IN THE DOCK'S SHEET (390 wide; 700 tall, what a window of 844 leaves under Home's bar and the
//      sheet's title), the several transfers of one action: the question is taller than its window, and with
//      nothing scrolled Approve AND Decline are whole inside it, and so is the line a press answers in;
//   2. the same for four transfers, and for one payment with its second button (the standing permission);
//   3. a low window (390 x 480): the same;
//   4. the buttons are what a press at their middle reaches (no word lies over them), and the foot is not seen
//      through;
//   5. scrolled to the end, every line of the question is above the foot: nothing stays under it;
//   6. a desk (1280 x 1000), where everything fits: nothing scrolls and the foot is at the end, under the last line.
//
//   node approve-foot.mjs [approve.html]                      (Chromium)
//   WALK_BROWSER=webkit node approve-foot.mjs [approve.html]  (Playwright's WebKit; that is not Safari)
//   SHOTS=<directory>                                         pictures of each case are written there
//
// PLAYWRIGHT_CORE=<a directory that holds node_modules/playwright-core> (else: where this is run). The page is
// ../approve.html beside this file, or the path given. CHROME names another Chromium than Playwright's own.
import fs from "node:fs";
import { createRequire } from "node:module";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";

const require = createRequire(process.env.PLAYWRIGHT_CORE ? path.join(process.env.PLAYWRIGHT_CORE, "/") : path.join(process.cwd(), "/"));
const { chromium, webkit } = require("playwright-core");

const here = path.dirname(fileURLToPath(import.meta.url));
const ENGINE = process.env.WALK_BROWSER === "webkit" ? "webkit" : "chromium";
const shots = process.env.SHOTS;
if (shots) fs.mkdirSync(shots, { recursive: true });
// The page as it is in the tree, without its program: nothing is fetched, and nothing but this file writes in it.
const html = fs.readFileSync(process.argv[2] ?? path.join(here, "..", "approve.html"), "utf8").replace(/<script[^>]*src="\/src\/approve\/main\.ts"[^>]*><\/script>/, "");
if (html.includes("/src/approve/main.ts")) throw new Error("approve.html names its program in a way this check does not know: it would be fetched");

const move = (amount, to) =>
    `Move ${amount} from your balance to your account at @${to}. It stays yours: @${to} holds it for you and gives it back under its own rules. It says: “deposit”`;
const SET = (n) => ({
    asks: `${n} transfers, together: all of them or none.`,
    parts: ["1.0000 prod.aurum", "2.00000000 prod.argent", "3.000 prod.cuprum", "4.00 prod.ferrum"].slice(0, n).map((a) => move(a, "ex")),
    left: "You have 1000.0000 prod.aurum. After this: 999.0000 prod.aurum. You have 5000.00000000 prod.argent. After this: 4998.00000000 prod.argent.",
    approve: "Approve 1.0000 prod.aurum and 2.00000000 prod.argent for @ex",
});
const ONE = {
    asks: "Move 12.5000 prod.aurum from your balance to your account at @ex.",
    parts: [],
    meaning: "It stays yours: @ex holds it for you and gives it back under its own rules.",
    left: "You have 1000.0000 prod.aurum. After this: 987.5000 prod.aurum.",
    approve: "Approve 12.5000 prod.aurum for @ex",
    also: "Approve, and let @ex move up to 100.0000 prod.aurum a day without asking, until 1 March",
    caution: "Read the name before you approve: @ex. Anyone can make an account with a name close to one you know.",
};
/** The question's words put into the page, as its program does. (In the page: this function is sent there whole.) */
const fill = (q) => {
    const $ = (id) => document.getElementById(id);
    $("wait").hidden = true;
    $("decide").hidden = false;
    $("who").textContent = "@twolctp43";
    $("asker").textContent = "@ex";
    $("asks").textContent = q.asks;
    const parts = $("parts");
    parts.hidden = !q.parts.length;
    parts.replaceChildren(...q.parts.map((text) => Object.assign(document.createElement("li"), { textContent: text })));
    $("meaning").textContent = q.meaning ?? "";
    $("meaning").hidden = !q.meaning;
    $("left").textContent = q.left;
    $("left").hidden = false;
    $("history").textContent = "You have not approved anything for @ex on this device before.";
    $("caution").textContent = q.caution ?? "";
    $("caution").hidden = !q.caution;
    $("approve").textContent = q.approve;
    $("approve-also").textContent = q.also ?? "";
    $("approve-also").hidden = !q.also;
    $("time").textContent = "This request can be decided for 14 more minutes.";
    $("status").textContent = "Approving";
};
/** What the window shows of the question, measured in the page. */
const seen = () => {
    const $ = (id) => document.getElementById(id);
    const box = (el) => {
        const r = el.getBoundingClientRect();
        return { top: r.top, bottom: r.bottom, mid: [r.left + r.width / 2, r.top + r.height / 2] };
    };
    const foot = document.querySelector("#decide .foot");
    const at = (el) => {
        const [x, y] = box(el).mid;
        const hit = document.elementFromPoint(x, y);
        return hit === el;
    };
    const texts = ["asks", "parts", "meaning", "left", "history", "caution"].map($).filter((el) => !el.hidden);
    const lowest = Math.max(...texts.map((el) => el.getBoundingClientRect().bottom));
    return {
        window: innerHeight,
        tall: document.documentElement.scrollHeight,
        approve: box($("approve")),
        also: $("approve-also").hidden ? null : box($("approve-also")),
        decline: box($("decline")),
        status: box($("status")),
        foot: foot && box(foot),
        footColour: foot && getComputedStyle(foot).backgroundColor,
        pressApprove: at($("approve")),
        pressDecline: at($("decline")),
        lowestText: lowest,
        wide: document.documentElement.scrollWidth <= innerWidth,
    };
};

let passed = 0;
let failed = 0;
const check = (ok, what) => {
    ok ? passed++ : failed++;
    console.log(`  ${ok ? "ok  " : "FAIL"} ${what}`);
};
const inside = (b, s) => b.top >= 0 && b.bottom <= s.window + 0.5;

const exe =
    process.env.CHROME ??
    path.join(os.homedir(), "Library/Caches/ms-playwright/chromium-1255/chrome-mac-arm64", "Google Chrome for Testing.app/Contents/MacOS/Google Chrome for Testing");
const browser = ENGINE === "webkit" ? await webkit.launch({ headless: true }) : await chromium.launch({ executablePath: exe, headless: true });
console.log(`approve-foot.mjs in ${ENGINE}: the page's style sheet alone, no chain`);

const CASES = [
    ["a phone in the dock's sheet, two transfers", { width: 390, height: 700 }, SET(2), true],
    ["a phone in the dock's sheet, four transfers", { width: 390, height: 700 }, SET(4), true],
    ["a phone in the dock's sheet, one payment with its second button", { width: 390, height: 700 }, ONE, true],
    ["a low window, two transfers", { width: 390, height: 480 }, SET(2), true],
    ["a desk, two transfers", { width: 1280, height: 1000 }, SET(2), false],
];
for (const [name, viewport, question, scrolls] of CASES) {
    for (const scheme of ["light", "dark"]) {
        const page = await browser.newPage({ viewport, colorScheme: scheme });
        await page.setContent(html, { waitUntil: "load" });
        await page.evaluate(fill, question);
        const s = await page.evaluate(seen);
        console.log(`${name} (${viewport.width} x ${viewport.height}, ${scheme}): the question is ${Math.round(s.tall)} tall`);
        if (shots) await page.screenshot({ path: path.join(shots, `foot-${ENGINE}-${name.replace(/[^a-z]+/g, "-")}-${scheme}.png`) });
        check(s.wide, "nothing is wider than the window");
        check(!!s.foot, "the answers are in a foot of their own");
        if (!s.foot) {
            await page.close();
            continue;
        }
        if (scrolls) {
            check(s.tall > s.window, "the question is taller than its window (or this case says nothing)");
            check(inside(s.approve, s), "with nothing scrolled, Approve is whole in the window");
            if (s.also) check(inside(s.also, s), "and so is the second way to approve");
            check(inside(s.decline, s), "and so is Decline");
            check(inside(s.status, s), "and the line a press answers in");
            check(s.pressApprove && s.pressDecline, "a press at the middle of either button reaches that button");
            check(/^rgb\(/.test(s.footColour ?? "") || /^rgba\([^)]*,\s*1\)$/.test(s.footColour ?? ""), `the foot is not seen through (${s.footColour})`);
            check(s.lowestText > s.foot.top, "the words go on under the foot (it stands over them)");
            await page.evaluate(() => scrollTo(0, document.documentElement.scrollHeight));
            const end = await page.evaluate(seen);
            check(end.lowestText <= end.foot.top + 0.5, "scrolled to the end, every line of the question is above the foot");
            check(inside(end.approve, end) && inside(end.decline, end), "and both buttons are still whole in the window");
        } else {
            check(s.tall <= s.window, "everything fits: nothing scrolls");
            check(s.lowestText <= s.foot.top + 0.5, "the foot is under the last line");
            check(inside(s.approve, s) && inside(s.decline, s), "both buttons are in the window");
        }
        await page.close();
    }
}
await browser.close();
console.log(`${passed} passed, ${failed} failed`);
process.exit(failed ? 1 : 0);
