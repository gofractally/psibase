// welcome-shots.mjs: PICTURES OF THE MOCK OF THE APP'S FIRST PAGE (mock-dist/welcome-mock.html, built by
// `yarn mock:welcome`), opened from disk in a headless browser: no node, no network. Each state at a desk's width,
// dark, and at a phone's, light:
//   none, none with an "i" open, some, waiting, waiting with the strip's "i" open, unread, loading, the write-up
// and for each it says the smallest control it found (a RED under 44 px), whether anything is wider than the
// window, and how many primary actions there are (a RED over one). It also presses what a person would: Refresh
// (the list is read), a row (the account's page is asked for, at what waits), Accept (the account is among the
// person's), the action (the making form), the write-up's link and its way back.
//
//   PLAYWRIGHT_CORE=<a directory that holds node_modules/playwright-core> SHOTS=<folder for the pictures>
//       [ENGINE=chromium|webkit] node e2e/welcome-shots.mjs
// It ends "all held" or "<n> failed".
import fs from "node:fs";
import path from "node:path";
import { createRequire } from "node:module";
import { fileURLToPath, pathToFileURL } from "node:url";

const here = path.dirname(fileURLToPath(import.meta.url));
const mock = path.join(here, "../mock-dist/welcome-mock.html");
const shots = process.env.SHOTS;
if (!shots || !fs.existsSync(mock)) {
    console.error(`not started: ${shots ? "the mock is not built (yarn mock:welcome)" : "SHOTS is not set"} (see the top of this file)`);
    process.exit(2);
}
const pw = createRequire(process.env.PLAYWRIGHT_CORE ? path.join(process.env.PLAYWRIGHT_CORE, "/") : path.join(process.cwd(), "/"))("playwright-core");
const engine = process.env.ENGINE === "webkit" ? "webkit" : "chromium";
fs.mkdirSync(shots, { recursive: true });

let failed = 0;
const browser = await pw[engine].launch({ headless: true });
for (const [width, height, scheme] of [[1280, 800, "dark"], [390, 844, "light"]]) {
    const context = await browser.newContext({ viewport: { width, height }, colorScheme: scheme, deviceScaleFactor: 2 });
    // (From disk and nowhere else: anything the page asked of a network would be a fault of the mock.)
    const asked = [];
    await context.route(/^https?:/, (route) => (asked.push(route.request().url()), route.abort()));
    const page = await context.newPage();
    const errors = [];
    page.on("pageerror", (e) => errors.push(String(e)));
    const held = (ok, what) => {
        if (!ok) failed++;
        console.log(ok ? "ok  " : "FAIL", `${width} ${scheme}: ${what}`);
    };
    const shot = async (name) => {
        const file = path.join(shots, `welcome-${name}-${width}-${scheme}${engine === "webkit" ? "-webkit" : ""}.png`);
        await page.screenshot({ path: file, fullPage: true });
        // Every control of the page in sight is 44 by 44 at the least, and nothing is wider than the window.
        const small = await page.evaluate(() =>
            [...document.querySelectorAll("#page button, #page a, #page input, #page summary")]
                .map((c) => ({ id: c.id || c.className || c.tagName, box: (c.closest(".name-field") ?? c).getBoundingClientRect() }))
                .filter((c) => c.box.width && (c.box.width < 43.5 || c.box.height < 43.5 || c.box.right > window.innerWidth + 0.5))
                .map((c) => `${c.id} ${Math.round(c.box.width)}x${Math.round(c.box.height)}`),
        );
        const wide = await page.evaluate(() => document.documentElement.scrollWidth > window.innerWidth);
        const primary = await page.locator("#page .primary").count();
        const ok = !small.length && !wide && primary <= 1;
        if (!ok) failed++;
        console.log(ok ? "ok  " : "FAIL", path.basename(file), small.length ? `too small or out of the window: ${small.join(", ")}` : "", wide ? "wider than the window" : "", primary > 1 ? `${primary} primary actions` : "");
    };
    const open = async (show, fragment = "") => {
        // (A fragment alone does not load the page anew: a blank page first.)
        await page.goto("about:blank");
        await page.goto(`${pathToFileURL(mock).href}?show=${show}${fragment}`);
    };
    const accounts = () => page.locator("#accounts [data-account]").evaluateAll((rows) => rows.map((row) => row.dataset.account));

    // In none: the welcome is the page. An "i" opens its two sentences, and closes them.
    await open("none");
    await page.waitForSelector('#page[data-at="none"] #welcome.welcome');
    held((await page.locator("#list, #invites").count()) === 0, "in none, no list is drawn");
    await shot("none");
    await page.locator("#info-proposal").click();
    await page.waitForSelector("#more-proposal");
    held((await page.locator(".more").count()) === 1, 'one "i" opens its own sentences and no other');
    await shot("none-info");
    await page.locator("#info-proposal").click();
    held((await page.locator(".more").count()) === 0, 'the "i" closes them again');

    // In some, nothing waiting: the rows in the order handed over, each to the account's people.
    await open("some");
    await page.waitForSelector('#page[data-at="some"] #accounts');
    held((await accounts()).join() === "team7,garden2,book-club9", `the accounts are in the order handed over: ${await accounts()}`);
    held((await page.locator(".wait").count()) === 0, "nothing waits");
    held((await page.locator('[data-account="team7"]').getAttribute("href")) === "#/team7/people", "a row with nothing waiting leads to the account's people");
    await shot("some");

    // In some, with things waiting: an invitation, counts, and the strip's "i".
    await open("waiting");
    await page.waitForSelector('[data-invite="bakery5"]');
    const waits = await page.locator("#accounts [data-account]").evaluateAll((rows) => rows.map((row) => `${row.dataset.account}: ${[...row.querySelectorAll(".wait")].map((one) => one.textContent).join(", ")}`));
    held(waits.join("; ") === "team7: 2 to approve; garden2: 1 to send; book-club9: ", `what waits for the person, by account: ${waits.join("; ")}`);
    await shot("waiting");
    await page.locator("#info-points").click();
    await page.waitForSelector("#welcome.strip .points");
    await shot("waiting-info");
    await page.locator('[data-account="team7"]').click();
    await page.waitForSelector("#mock-note");
    held((await page.evaluate(() => window.location.hash)) === "#/team7/waiting", "a row with something waiting leads to the account's page, at what waits");
    await page.locator("#back").click();
    await page.waitForSelector('[data-invite="bakery5"]');
    await page.locator('[data-invite="bakery5"] button.accept').click();
    await page.waitForSelector('#accounts [data-account="bakery5"]');
    held((await page.locator("#invites").count()) === 0, "accepted, the invitation is gone and the account is among the person's");

    // It could not be read: "Not available", never "in none"; Refresh reads it.
    await open("unread");
    await page.waitForSelector("#unread");
    held((await page.locator("#welcome.welcome, #accounts").count()) === 0 && (await page.locator("#welcome.strip").count()) === 1, "unread is not drawn as in none, nor as a list");
    await shot("unread");
    await page.locator("#unread button").click();
    await page.waitForSelector("#accounts");
    held((await accounts()).length === 3, "Refresh reads the list");

    // Not answered yet.
    await open("loading");
    await page.waitForSelector("#loading");
    held((await page.locator("#welcome.welcome, #accounts, #unread").count()) === 0, "loading is not drawn as in none, as a list, or as unread");
    await shot("loading");

    // The action leads to the making form; the link to the write-up, which has the way back.
    await open("none");
    await page.locator("#new").click();
    await page.waitForSelector("#new-shared #name");
    await page.locator("#back").click();
    await page.waitForSelector("#welcome.welcome");
    await page.locator("#guide-link").click();
    await page.waitForSelector("#guide");
    await shot("how");
    await page.locator("#back").click();
    await page.waitForSelector("#welcome.welcome");
    held(true, "the action opens the making form, the link the write-up, and each has its way back");

    if (errors.length || asked.length) {
        failed++;
        console.log("FAIL", `${width} ${scheme}: page errors ${JSON.stringify(errors)}; asked of a network ${JSON.stringify(asked)}`);
    }
    await context.close();
}
await browser.close();
console.log(failed ? `${failed} failed` : "all held");
process.exit(failed ? 1 : 0);
