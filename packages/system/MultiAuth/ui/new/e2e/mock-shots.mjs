// mock-shots.mjs: PICTURES OF THE MOCK (mock-dist/new.html, built by `yarn mock`), opened from disk in a headless
// browser: no node, no network. Each screen at a phone's width and a desk's, light and dark:
//   empty, filled, name taken, made, waiting, invited, accepted, where none can be made, signed out
// and for each it says the smallest control it found (a RED under 44 px, narrow or wide).
//
//   PLAYWRIGHT_CORE=<a directory that holds node_modules/playwright-core> SHOTS=<folder for the pictures>
//       node e2e/mock-shots.mjs
// It ends "all held" or "<n> failed".
import fs from "node:fs";
import path from "node:path";
import { createRequire } from "node:module";
import { fileURLToPath, pathToFileURL } from "node:url";

const here = path.dirname(fileURLToPath(import.meta.url));
const mock = path.join(here, "../mock-dist/new.html");
const shots = process.env.SHOTS;
if (!shots || !fs.existsSync(mock)) {
    console.error(`not started: ${shots ? "the mock is not built (yarn mock)" : "SHOTS is not set"} (see the top of this file)`);
    process.exit(2);
}
const pw = createRequire(process.env.PLAYWRIGHT_CORE ? path.join(process.env.PLAYWRIGHT_CORE, "/") : path.join(process.cwd(), "/"))("playwright-core");
fs.mkdirSync(shots, { recursive: true });

let failed = 0;
const browser = await pw.chromium.launch({ headless: true });
for (const [width, height] of [[390, 844], [1280, 800]]) {
    for (const scheme of ["light", "dark"]) {
        const context = await browser.newContext({ viewport: { width, height }, colorScheme: scheme, deviceScaleFactor: 2 });
        // (From disk and nowhere else: anything the page asked of a network would be a fault of the mock.)
        const asked = [];
        await context.route(/^https?:/, (route) => (asked.push(route.request().url()), route.abort()));
        const page = await context.newPage();
        const errors = [];
        page.on("pageerror", (e) => errors.push(String(e)));
        const shot = async (name) => {
            const file = path.join(shots, `new-shared-account-${name}-${width}x${height}-${scheme}.png`);
            await page.screenshot({ path: file, fullPage: true });
            // Every control in sight is 44 by 44 at the least, and inside the window's width.
            const small = await page.evaluate(() =>
                [...document.querySelectorAll("#page button, #page input, #page summary")]
                    .map((c) => ({ id: c.id || c.tagName, box: (c.closest(".name-field") ?? c).getBoundingClientRect() }))
                    .filter((c) => c.box.width && (c.box.width < 43.5 || c.box.height < 43.5 || c.box.right > window.innerWidth + 0.5))
                    .map((c) => `${c.id} ${Math.round(c.box.width)}x${Math.round(c.box.height)}`),
            );
            const primary = await page.locator("#page button.primary").count();
            const ok = !small.length && primary <= 1;
            if (!ok) failed++;
            console.log(ok ? "ok  " : "FAIL", path.basename(file), small.length ? `too small or out of the window: ${small.join(", ")}` : "", primary > 1 ? `${primary} primary actions` : "");
        };
        await page.goto(pathToFileURL(mock).href);
        await page.waitForSelector("#name");
        await shot("empty");
        await page.locator("#name").pressSequentially("Our Team 1");
        for (const person of ["Bob", "carol"]) {
            await page.locator("#add-person").pressSequentially(person);
            await page.locator("#add-person").press("Enter");
        }
        await page.waitForSelector('[data-person="carol"]');
        await shot("filled");
        await page.locator("#name").fill("teamspace");
        await page.locator("#create").click();
        await page.waitForSelector("#problem");
        await shot("taken");
        await page.locator("#name").fill("our-team-1");
        await page.locator("#create").click();
        await page.waitForSelector("#created-row");
        await shot("made");
        // (What waits is a notice with Review: the mock's hooks note the press and open nothing.)
        await page.waitForSelector('[data-waiting="7"] button.small');
        await shot("waiting");
        // (Invited to one: Accept is the row's press; accepted, the account is among the person's.)
        await page.goto(`${pathToFileURL(mock).href}?show=invited`);
        await page.waitForSelector('[data-invite="bookclub"]');
        await shot("invited");
        await page.locator('[data-invite="bookclub"] button.accept').click();
        await page.waitForSelector('[data-group="bookclub"]');
        await shot("accepted");
        // (As the network answers today: none can be made; the person's are listed, with Review.)
        await page.goto(`${pathToFileURL(mock).href}?show=today`);
        await page.waitForSelector("#none");
        await page.waitForSelector('[data-group="treasury"]');
        await shot("today");
        await page.goto(`${pathToFileURL(mock).href}?show=out`);
        await page.waitForSelector("#sign-in");
        await shot("signed-out");
        if (errors.length || asked.length) {
            failed++;
            console.log("FAIL", `${width}x${height} ${scheme}: page errors ${JSON.stringify(errors)}; asked of a network ${JSON.stringify(asked)}`);
        }
        await context.close();
    }
}
await browser.close();
console.log(failed ? `${failed} failed` : "all held");
process.exit(failed ? 1 : 0);
