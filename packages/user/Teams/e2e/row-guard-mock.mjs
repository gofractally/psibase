// ONE MESSAGE WHOSE TIME IS NO DATE AND ONE ROW THAT CANNOT BE DRAWN, ON THE PAGE AS IT IS, IN A BROWSER
// (gofractally/psibase#2838). No chain: the pages (site/) on made-up data (data/mock.js, and after it
// e2e/row-guard-data.js, which adds the two messages to # random).
//
// What is held, at 1280x900 and at 390x844 (each a page of its own): the conversation is drawn; the message whose
// time is 2^64-1 has its words, its writer's name and an empty place for a time, and no day line of its own; the
// row that cannot be drawn says so, and what the machinery said is under the notice's Details and on the console,
// once; the box to write in still sends; nothing on the page reads "Invalid Date" or "NaN".
//
// The run makes its own copy of the pages in a folder of its own, serves it (tools/serve.py: https only, this
// computer only), and stops the server and removes the folder however it ends. Presses are made where the thing is
// drawn (MultiAuth ui/e2e/press.mjs): one that is not in the window, or that something else is drawn over, is a RED.
//
//   CERT=<cert.pem> KEY=<key.pem> [WALK_BROWSER=webkit] [PORT=8654] [VIEW=1280x900] [SHOTS=<dir>]
//   [SITE=<a copy of site/ to walk>] [PLAYWRIGHT_CORE=<a directory that holds node_modules/playwright-core>]
//       node e2e/row-guard-mock.mjs
//
// (No VIEW: both sizes. SITE: the walk held against a copy of the pages with a fault planted in it.)
//
// WebKit here is Playwright's WebKit: it is not Safari.
import { spawn } from "node:child_process";
import { cpSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { createRequire } from "node:module";
import { tmpdir } from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { press, type, reds, words } from "../../../system/MultiAuth/ui/e2e/press.mjs";

const here = path.dirname(fileURLToPath(import.meta.url));
const pkg = path.join(here, "..");
const pw = createRequire(process.env.PLAYWRIGHT_CORE ? path.join(process.env.PLAYWRIGHT_CORE, "/") : path.join(process.cwd(), "/"))("playwright-core");
const ENGINE = process.env.WALK_BROWSER === "webkit" ? "webkit" : "chromium";
const PORT = process.env.PORT ?? "8654";
const { CERT, KEY, SHOTS } = process.env;
if (!CERT || !KEY) {
    console.error("usage: CERT=<cert.pem> KEY=<key.pem> [WALK_BROWSER=webkit] [PORT=8654] [SHOTS=<dir>] node e2e/row-guard-mock.mjs");
    process.exit(2);
}
const T = 15000;
const NO_DATE = "My clock is far ahead.";
const UNDRAWN = "This row cannot be drawn.";
const UNSHOWN = "This message cannot be shown.";
const TYPED = "Still here.";

// ---- the run's own copy of the pages, and its own server ----
const run = mkdtempSync(path.join(tmpdir(), "teams-row-guard-"));
let server = null;
const clean = () => {
    if (server) server.kill();
    rmSync(run, { recursive: true, force: true });
};
for (const signal of ["SIGINT", "SIGTERM", "SIGHUP"]) process.on(signal, () => (clean(), process.exit(130)));
cpSync(process.env.SITE ?? path.join(pkg, "site"), run, { recursive: true });
writeFileSync(path.join(run, "js", "data.js"), `${readFileSync(path.join(pkg, "data", "mock.js"), "utf8")}\n${readFileSync(path.join(here, "row-guard-data.js"), "utf8")}`);
mkdirSync(path.join(run, "common"));
for (const part of ["preferences.js", "preview.css", "common-lib.js"]) cpSync(path.join(pkg, "preview-parts", part), path.join(run, "common", part));
if (SHOTS) mkdirSync(SHOTS, { recursive: true });

/** The server, once it says it listens. */
const serving = () =>
    new Promise((up, down) => {
        server = spawn("python3", [path.join(pkg, "tools", "serve.py"), "--dir", run, "--cert", CERT, "--key", KEY, "--port", PORT], { stdio: ["ignore", "pipe", "pipe"] });
        let said = "";
        server.stdout.on("data", (chunk) => (said += chunk).includes("https://") && up());
        server.stderr.on("data", (chunk) => (said += chunk));
        server.on("close", (status) => down(new Error(`the server stopped (${status}): ${words(said).slice(-300)}`)));
    });

let failed = 0;
const walk = async (browser, width, height) => {
    const tag = `[${ENGINE} ${width}x${height}]`;
    const p = { tag, presses: 0 };
    let ok = 0,
        bad = 0;
    const check = (what, good, seen) => {
        console.log(`${good ? "ok  " : "FAIL"} ${tag} ${what}${good ? "" : `  (saw: ${JSON.stringify(seen)})`}`);
        good ? ok++ : bad++;
    };
    const before = reds.length;
    // (A screen as narrow as a phone's is a touch screen.)
    const context = await browser.newContext({ ignoreHTTPSErrors: true, viewport: { width, height }, ...(width <= 700 ? { hasTouch: true, isMobile: true } : {}) });
    const page = await context.newPage();
    const thrown = [];
    const told = [];
    const unloaded = [];
    page.on("pageerror", (error) => thrown.push(String(error)));
    page.on("console", (message) => message.type() === "error" && told.push(message.text().split("\n")[0]));
    page.on("requestfailed", (request) => unloaded.push(`${request.url()} ${request.failure()?.errorText ?? ""}`));
    /** The lines of the conversation as they are drawn: a message as [its writer's name, each of its times, its words, what is above it]; another row as its class and words. */
    const drawn = () =>
        page.evaluate(() =>
            [...document.querySelectorAll(".main .lines > *")].map((row) =>
                row.matches("article")
                    ? { name: row.querySelector("header b")?.textContent ?? "", times: [...row.querySelectorAll("time")].map((time) => time.textContent), text: row.querySelector("p")?.textContent ?? "", under: row.previousElementSibling?.className ?? "" }
                    : { row: row.className, text: row.textContent },
            ),
        );
    /** Everything the page says: what is drawn, and what is said of it to a pointer or a reader of the screen. */
    const said = () => page.evaluate(() => [document.body.innerText, ...[...document.querySelectorAll("*")].flatMap((el) => ["title", "aria-label", "placeholder", "alt", "datetime"].map((name) => el.getAttribute(name) ?? ""))].join("\n"));
    const held = async (when) => {
        const rows = await drawn();
        const noDate = rows.filter((row) => row.text === NO_DATE);
        check(`${when}: the message whose time is no date is drawn: its words, its writer's name, and a place for a time with nothing in it`, noDate.length === 1 && noDate[0].name === "Vadim Soto" && noDate[0].times.length === 1 && noDate[0].times[0] === "", noDate);
        check(`${when}: it has no day line of its own`, noDate.length === 1 && !/\bday\b/.test(noDate[0].under), noDate);
        const plain = rows.filter((row) => row.row !== undefined && /\bunshown\b/.test(row.row));
        check(`${when}: the row that cannot be drawn says so, and nothing else`, plain.length === 1 && plain[0].text === UNSHOWN && !rows.some((row) => row.text === UNDRAWN), plain);
        const all = await said();
        check(`${when}: nothing on the page reads "Invalid Date" or "NaN"`, !/Invalid Date|NaN/.test(all), all.match(/.{0,40}(Invalid Date|NaN).{0,40}/)?.[0]);
        // (Told once, however often the row is drawn; and nothing of the page's own failed.)
        check(`${when}: the console was told once, of the row that cannot be drawn; the page threw nothing, and every file of it was loaded`, told.length === 1 && thrown.length === 0 && unloaded.length === 0, { told, thrown, unloaded });
    };
    try {
        await page.goto(`https://127.0.0.1:${PORT}/?appearance=light&open=random`);
        await page.waitForSelector("#app:not([aria-busy])", { timeout: T });
        await page.waitForSelector(".main .lines > *", { timeout: T });
        const title = words(await page.locator(".main > header h2").innerText());
        const texts = (await drawn()).map((row) => row.text);
        check("the conversation is drawn: its title, and the message the team already had", title === "# random" && texts.includes("Coffee machine on the third floor is fixed."), { title, texts });
        await held("as it opens");
        // What the machinery said is under the notice's Details: in the notice, and not in the row.
        const notice = await page.evaluate(() => {
            const el = document.getElementById("notice");
            return el ? { sentence: el.firstChild.textContent, detail: el.querySelector("details p")?.textContent ?? "", summary: el.querySelector("details summary")?.textContent ?? "" } : null;
        });
        check("the notice says the message cannot be shown, and what the machinery said is under its Details", !!notice && notice.sentence === UNSHOWN && notice.summary === "Details" && notice.detail.length > 0 && !(await page.locator(".main .lines").innerText()).includes(notice.detail), notice);
        if (SHOTS) await page.screenshot({ path: path.join(SHOTS, `row-guard-${ENGINE}-${width}x${height}-opened.png`) });
        // The box to write in. (The notice is drawn at the foot of the window for as long as its Details can be
        // opened: where it lies over the box, a person waits for it to go, and so does the walk.)
        const field = page.locator(".main form.composer textarea");
        const over = await field.evaluate((el) => {
            const box = el.getBoundingClientRect();
            return !!document.elementFromPoint(box.x + box.width / 2, box.y + box.height / 2)?.closest("#notice");
        });
        if (over) {
            console.log(`     note ${tag} the notice lies over the box to write in: waited for it to go`);
            await page.waitForSelector("#notice", { state: "detached", timeout: 30000 });
        }
        await type(p, page, page, field, TYPED, "the box to write in");
        await press(p, page, page, ".main form.composer button.send", "Send");
        await page.waitForFunction((text) => [...document.querySelectorAll(".main .lines > article p")].some((p) => p.textContent === text), TYPED, { timeout: T }).catch(() => {});
        const mine = (await drawn()).filter((row) => row.text === TYPED);
        check("the box still sends: what was typed is drawn as the person's own message, and the box is empty again", mine.length === 1 && mine[0].name === "Dan Larimer" && (await field.inputValue()) === "", mine);
        await held("after sending");
        if (SHOTS) await page.screenshot({ path: path.join(SHOTS, `row-guard-${ENGINE}-${width}x${height}-sent.png`) });
    } catch (error) {
        check("the walk went to its end", false, String(error.message ?? error).split("\n")[0]);
        if (SHOTS) await page.screenshot({ path: path.join(SHOTS, `row-guard-${ENGINE}-${width}x${height}-stopped.png`) }).catch(() => {});
    }
    await context.close();
    const red = reds.length - before;
    console.log(`${tag} ${ok} ok, ${bad} FAIL, ${red} RED; presses: ${p.presses}`);
    failed += bad + red;
};

let browser = null;
try {
    await serving();
    browser = ENGINE === "webkit" ? await pw.webkit.launch({ headless: true }) : await pw.chromium.launch({ headless: true });
    for (const view of process.env.VIEW ? [process.env.VIEW] : ["1280x900", "390x844"]) await walk(browser, ...view.split("x").map(Number));
} catch (error) {
    console.log(`FAIL [${ENGINE}] the run: ${String(error.message ?? error).split("\n")[0]}`);
    failed++;
} finally {
    if (browser) await browser.close().catch(() => {});
    clean();
}
console.log(`[${ENGINE}] row-guard-mock: ${failed ? `${failed} FAIL or RED` : "all ok"}`);
process.exit(failed ? 1 : 0);
