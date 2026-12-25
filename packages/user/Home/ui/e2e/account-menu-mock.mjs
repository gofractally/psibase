// HOME'S ACCOUNT MENU IN A WINDOW TOO SHORT FOR IT, AS A PERSON MEETS IT, on the dummy-hooks page
// (src/account-menu-mock.ts: the menu's rows on sample data, with Home's own style sheets). Issue 2873: the menu is
// never taller than the room under the bar, it scrolls inside itself, and its last row, "Sign out", can be reached.
//
// THE MENU IS SCROLLED AS A PERSON SCROLLS IT: the wheel, with the pointer over the menu; and, in Chromium, a
// finger's drag up it (injected through Chromium's own touch path; Playwright's WebKit has no finger to drag).
// "Sign out" IS PRESSED ONLY ONCE THE WALK'S OWN CHECK SAYS IT IS IN SIGHT (launcher-steps.mjs `seen`: shown, at
// rest, whole inside the window, and what a pointer at its middle hits). The browser is never asked to bring a row
// into view, and no press is forced.
//
//   node e2e/account-menu-mock.mjs <chromium|webkit> [the page: mock-dist/index.html] [a folder for pictures | none]
//
// A phone's window as a browser with its own bars up leaves it (402x714, dark, touch): one account's ordinary menu,
// which is taller than that room, and a long one; and a wide window (1280x800): the long one. WebKit here is
// Playwright's WebKit: NOT Safari. PLAYWRIGHT_CORE: a folder that holds node_modules/playwright-core. The checks
// are held against planted faults by account-menu-faults.mjs (a check goes on after one that failed; WALK_STOP=1: a
// part ends at its first red).
import { createRequire } from "node:module";
import { mkdirSync } from "node:fs";
import path from "node:path";
import { pathToFileURL } from "node:url";

import { seen, until } from "./launcher-steps.mjs";

const [engine, file = "mock-dist/index.html", shotsArg = "none"] = process.argv.slice(2);
if (engine !== "chromium" && engine !== "webkit") {
    console.error("usage: node e2e/account-menu-mock.mjs <chromium|webkit> [page] [a folder for pictures | none]");
    process.exit(2);
}
const shots = shotsArg === "none" ? undefined : path.resolve(shotsArg);
if (shots) mkdirSync(shots, { recursive: true });
const pw = createRequire(process.env.PLAYWRIGHT_CORE ? path.join(process.env.PLAYWRIGHT_CORE, "/") : path.join(process.cwd(), "/"))("playwright-core");
const address = pathToFileURL(path.resolve(file)).href;
const STOP = process.env.WALK_STOP === "1";
class Stopped extends Error {}
let bad = 0;
let parts = 0;

const SIGN_OUT = '#panel-me [data-do="sign-out"]';
/**
 * Where the bar's foot, the menu and its last row stand, how far the menu is scrolled, and the middle of what is
 * drawn of the menu (where a pointer or a finger is put on it). `whole`: the row is all inside the menu's own box
 * and the window. Null: no menu is drawn.
 */
const place = (page) =>
    page.evaluate((selector) => {
        const menu = document.getElementById("panel-me");
        const row = document.querySelector(selector);
        if (!menu || !row) return null;
        const [m, r, bar] = [menu, row, document.getElementById("top")].map((node) => node.getBoundingClientRect());
        const foot = Math.min(m.bottom, innerHeight);
        return { bar: bar.bottom, top: m.top, bottom: m.bottom, tall: innerHeight, x: m.left + m.width / 2, y: (m.top + foot) / 2, foot, at: menu.scrollTop, holds: menu.scrollHeight, shows: menu.clientHeight, row: [r.top, r.bottom], whole: r.top >= m.top - 0.5 && r.bottom <= foot + 0.5 };
    }, SIGN_OUT);
/** Did the menu's rows leave where they were scrolled to? Answered once they have come to rest again (nothing is counted in time but the wait for a move that never comes). */
const movedFrom = async (page, from) => {
    const moved = await page.waitForFunction((from) => document.getElementById("panel-me")?.scrollTop !== from, from, { timeout: 1500 }).then(
        () => true,
        () => false,
    );
    if (moved)
        await page.evaluate(
            () =>
                new Promise((done) => {
                    const menu = document.getElementById("panel-me");
                    let last = menu?.scrollTop;
                    let still = 0;
                    let frames = 0;
                    const look = () => {
                        still = menu?.scrollTop === last ? still + 1 : 0;
                        last = menu?.scrollTop;
                        if (still >= 3 || ++frames > 240) done();
                        else requestAnimationFrame(look);
                    };
                    requestAnimationFrame(look);
                }),
        );
    return moved;
};
/** The wheel, with the pointer over the middle of the menu. */
const WHEEL = {
    says: "the wheel, with the pointer over the menu,",
    press: "the press",
    scroll: async (page, now) => {
        await page.mouse.move(now.x, now.y);
        await page.mouse.wheel(0, 400);
        return movedFrom(page, now.at);
    },
    hit: (page, at) => page.mouse.click(at.x, at.y),
};
/** A finger: put down near the menu's foot, dragged up to near its top, and lifted; then a tap. */
const FINGER = {
    says: "a finger's drag up the menu",
    press: "a tap",
    scroll: async (page, now) => {
        const cdp = await page.context().newCDPSession(page);
        const finger = (type, y) => cdp.send("Input.dispatchTouchEvent", { type, touchPoints: type === "touchEnd" ? [] : [{ x: now.x, y, id: 1 }] });
        const [from, to] = [now.foot - 60, now.top + 60];
        await finger("touchStart", from);
        for (let n = 1; n <= 10; n++) await finger("touchMove", from + ((to - from) * n) / 10);
        await finger("touchEnd");
        await cdp.detach();
        return movedFrom(page, now.at);
    },
    hit: (page, at) => page.touchscreen.tap(at.x, at.y),
};

const part = async (browser, name, { width, height, dark = false, touch = false, state }, steps) => {
    console.log(`== part ${++parts}`);
    const label = `${engine} ${name}`;
    const context = await browser.newContext({ viewport: { width, height }, colorScheme: dark ? "dark" : "light", deviceScaleFactor: 2, hasTouch: touch });
    const page = await context.newPage();
    const errors = [];
    page.on("pageerror", (error) => errors.push(String(error.message ?? error)));
    const check = (ok, what, found = "") => {
        if (ok) return void console.log(`ok   ${label}: ${what}`);
        bad++;
        console.log(`FAIL ${label}: ${what}${found === "" ? "" : ` (${typeof found === "string" ? found : JSON.stringify(found)})`}`);
        if (STOP) throw new Stopped();
    };
    const picture = async (of) => {
        if (shots) await page.screenshot({ path: path.join(shots, `account-menu-${engine}-${name.replace(/[^a-z0-9]+/gi, "-")}-${of}.png`) });
    };
    try {
        await page.goto(`${address}${state}`);
        await page.waitForFunction(() => document.documentElement.dataset.ready === "1", null, { timeout: 5000 });
        // (The menu is measured, and pictured, where it stays: not while it still comes down.)
        await page.waitForFunction(() => (document.getElementById("panel-me")?.getAnimations().length ?? 0) === 0, null, { timeout: 5000 });
        await picture("at-first");
        await steps({ page, check, picture });
        check(errors.length === 0, "no error in the page", errors.join(" | "));
    } catch (error) {
        if (!(error instanceof Stopped)) {
            bad++;
            console.log(`FAIL ${label}: the walk could not go on (${String(error?.message ?? error).split("\n")[0]})`);
        }
    } finally {
        await context.close();
    }
};

/** The menu is up in a window too short for all of it: it stays in its room, it is scrolled to its last row, and that row is pressed. */
const reach =
    (how) =>
    async ({ page, check, picture }) => {
        const first = await place(page);
        if (!first) throw new Error("no account menu is drawn");
        check(first.top >= first.bar - 0.5 && first.bottom <= first.tall + 0.5, "the menu hangs under the bar and ends inside the window: it is no taller than the room under the bar", { bar: first.bar, menu: [first.top, first.bottom], window: first.tall });
        // (Scrolled until its last row is whole in the menu's box, or until it moves no further.)
        let now = first;
        for (let n = 0; n < 12 && !now.whole; n++) {
            if (!(await how.scroll(page, now))) break;
            now = (await place(page)) ?? now;
        }
        check(now.at > 0, `${how.says} moves the menu's rows inside it`, { scrolled: now.at, holds: now.holds, shows: now.shows });
        await picture("scrolled");
        // (The walk's own look at it: nothing is pressed that is not in sight.)
        const at = await seen({ page, check }, SIGN_OUT, `"Sign out", after the menu was scrolled as far as it goes,`);
        if (!at) return;
        await how.hit(page, at);
        const taken = await until(page, () => document.documentElement.dataset.menuPressed === "sign-out" && !document.getElementById("panel-me"));
        check(taken, `"Sign out", whole in sight, takes ${how.press}: the page notes it, and the menu goes`, await page.evaluate(() => ({ noted: document.documentElement.dataset.menuPressed ?? null, menu: Boolean(document.getElementById("panel-me")) })));
    };

let browser;
for (const signal of ["SIGINT", "SIGTERM", "SIGHUP"]) process.on(signal, async () => (await browser?.close().catch(() => {}), process.exit(130)));
try {
    browser = await pw[engine].launch();
    const phone = { width: 402, height: 714, dark: true, touch: true };
    const desk = { width: 1280, height: 800 };
    await part(browser, "402x714 dark, one account's ordinary menu", { ...phone, state: "#account-menu" }, reach(WHEEL));
    await part(browser, "402x714 dark, a long menu", { ...phone, state: "#account-menu-long" }, reach(WHEEL));
    await part(browser, "1280x800, a long menu", { ...desk, state: "#account-menu-long" }, reach(WHEEL));
    if (engine === "chromium") await part(browser, "402x714 dark, a long menu, by a finger", { ...phone, state: "#account-menu-long" }, reach(FINGER));
} catch (error) {
    bad++;
    console.log(`FAIL ${engine}: the walk could not be run (${String(error?.message ?? error).split("\n")[0]})`);
} finally {
    await browser?.close().catch(() => {});
}
console.log(bad ? `\n${bad} RED` : `\nall ok (${parts} parts)`);
process.exit(bad ? 1 : 0);
