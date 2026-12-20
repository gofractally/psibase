// Walks Chat's page ON MADE-UP DATA (mock-dist/index.html, built by `yarn mock`), headless, as a person would.
//
//   node e2e/chat-mock.mjs <chromium|webkit> [the page's file] [a folder for pictures | none]
//
// ONE ENGINE A RUN: four persons, each in a browser of their own: at 1280x900 and at 390x844, and at each size one
// whose account name is readable and one whose name is hashed (the page knows who "you" are by the account's NUMBER).
// The page is loaded from file:// (no server, no port); anything else it asks for, of anywhere, is a fault.
//
// WHAT IT SHOWS: the list; a conversation opened; a line that arrives in the open thread and one in another
// conversation while the person does nothing; older lines as the person scrolls up; a request accepted; the
// "Not live" mark.
// WHAT OTHERS DO (a line arrives, the node stops sending events) is said to the made-up plugin from here
// (`window.chatMock`, src/mock.tsx): the person presses nothing for it, and the walk checks that the page asked
// nothing again for it.
//
// THE RULES OF A PRESS are the walks' library's (packages/system/MultiAuth/ui/e2e/press.mjs): a thing is pressed
// where it is drawn, in the window, at rest, with nothing over it; a press that is not is a RED, and a RED fails the
// walk. Every press is counted, and the count is checked: nothing is pressed that the walk does not say.
// A check that fails is counted and the walk GOES ON to the next person.
// PLAYWRIGHT_CORE: a folder that holds node_modules/playwright-core (nothing is installed or downloaded).
//
// WHAT THIS CANNOT SHOW: the plugin itself (this is the plugin of the unit tests, in memory), a node, the dock, a
// key; a real finger; real Safari (Playwright's WebKit is not Safari); the person's Dark / Auto / Light (the node's
// own script, which a page on disk has not).
import { existsSync, mkdirSync } from "node:fs";
import { createRequire } from "node:module";
import path from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

import { atRest, inView, press, reds, words } from "../../../../system/MultiAuth/ui/e2e/press.mjs";
import { hashedName, kindOf, readableName } from "../../../Tokens/ui/e2e/names.mjs";

const here = path.dirname(fileURLToPath(import.meta.url));
const [engine, file = path.join(here, "..", "mock-dist", "index.html"), shotsArg = "none"] = process.argv.slice(2);
if (engine !== "chromium" && engine !== "webkit") {
    console.error("usage: node e2e/chat-mock.mjs <chromium|webkit> [the page's file] [a folder for pictures | none]");
    process.exit(2);
}
if (!existsSync(file)) {
    console.error(`no ${file}: run  yarn mock  first`);
    process.exit(2);
}
const shots = shotsArg === "none" ? null : path.resolve(shotsArg);
if (shots) mkdirSync(shots, { recursive: true });
const pw = createRequire(process.env.PLAYWRIGHT_CORE ? path.join(process.env.PLAYWRIGHT_CORE, "/") : path.join(process.cwd(), "/"))("playwright-core");
const address = pathToFileURL(path.resolve(file)).href;
/** How long a thing the page is to draw is waited for. */
const T = 8000;

let bad = 0;
let where = "";
const check = (ok, what) => {
    if (!ok) bad++;
    console.log(`${ok ? "ok  " : "FAIL"} ${where}: ${what}`);
    return ok;
};

/** The sample, as the walk expects it: written here on its own (src/mock.tsx makes it). */
const conv = (n) => n.toString(16).padStart(32, "0");
const BOB = conv(1), CAROL = conv(2), GROUP = conv(3), ERIN = conv(4); // prettier-ignore
const row = (id) => `[data-testid="conv-row"][data-conv="${id}"]`;

const walk = async (browser, size, name, kind) => {
    const narrow = size.width <= 700;
    const p = { tag: `${engine} ${size.width}x${size.height} ${kind}`, presses: 0 };
    where = p.tag;
    const redsBefore = reds.length;
    const context = await browser.newContext({ viewport: size, colorScheme: "light", deviceScaleFactor: 2 });
    const page = await context.newPage();
    page.setDefaultTimeout(T);
    const own = `${address}?as=${name}`;
    const errors = [];
    let prompts = 0;
    page.on("pageerror", (error) => errors.push(String(error)));
    page.on("console", (message) => message.type() === "error" && errors.push(message.text()));
    // (The page is one file: anything else asked for, of anywhere, is a fault.)
    page.on("request", (request) => {
        if (request.url().split("#")[0] !== own && !request.url().startsWith("data:")) errors.push(`a request went out: ${request.url()}`);
    });
    page.on("dialog", (dialog) => (prompts++, void dialog.dismiss().catch(() => {})));

    /** Waited for by what the page shows; said as a check. */
    const until = async (what, fn, arg) => {
        try {
            await page.waitForFunction(fn, arg, { timeout: T });
            return check(true, what);
        } catch {
            return check(false, what);
        }
    };
    /** A thing that is only looked at: drawn, with a size, in the window (the library's `inView`). */
    const seen = async (loc, what) => {
        try {
            await inView(page, loc, what);
            return check(true, `${what}: in the window`);
        } catch (error) {
            return check(false, String(error?.message ?? error));
        }
    };
    /** A press by the library's rules, on a thing that is drawn (one that is not within `T` is said so, and the walk of this person ends). */
    const pressOn = async (selector, what) => {
        await page
            .locator(selector)
            .first()
            .waitFor({ state: "visible", timeout: T })
            .catch(() => {
                throw new Error(`${what} is not drawn: it cannot be pressed`);
            });
        return press(p, page, page, selector, what);
    };
    const picture = async (shot) => {
        if (shots) await page.screenshot({ path: path.join(shots, `${engine}-${size.width}-${kind}-${shot}.png`) });
    };
    /** What others do, and what the page said to the plugin: the made-up plugin's own (src/mock.tsx). */
    const mock = (what, ...args) => page.evaluate(([what, args]) => window.chatMock[what](...args), [what, args]);
    const rows = () =>
        page.evaluate(() =>
            [...document.querySelectorAll('[data-testid="conv-row"]')].map((row) => ({
                conv: row.dataset.conv,
                title: row.querySelector(".row-title")?.textContent ?? "",
                last: row.querySelector(".row-last")?.textContent ?? "",
                unread: row.querySelector('[data-testid="unread"]')?.textContent ?? "",
            })),
        );
    /** The lines drawn, in their order: the words, and on which side of the thread the bubble is. */
    const lines = () =>
        page.evaluate(() => {
            const log = document.querySelector('[data-testid="log"]').getBoundingClientRect();
            return [...document.querySelectorAll('[data-testid="message"]')].map((line) => {
                const at = line.querySelector(".bubble").getBoundingClientRect();
                return { text: line.querySelector(".text")?.textContent ?? "", right: log.right - at.right < at.left - log.left };
            });
        });
    const drawn = (selector) => page.evaluate((selector) => !!document.querySelector(selector)?.getClientRects().length, selector);
    /** How many buttons that say "this is what to do here" are drawn. */
    const primaries = () => page.evaluate(() => [...document.querySelectorAll(".btn.primary")].filter((b) => b.getClientRects().length).length);
    const same = (a, b) => JSON.stringify(a) === JSON.stringify(b);
    const back = async () => {
        await pressOn('[data-testid="back"]', "the way back to the list");
        await until("the list is drawn again, and nothing else", () => !!document.querySelector('[data-testid="pane-list"]') && !document.querySelector('[data-testid="pane-main"]'));
    };

    try {
        await page.goto(own);

        // ---- THE LIST
        await until("the list is drawn: three conversations", () => document.querySelectorAll('[data-testid="conv-row"]').length === 3);
        let list = await rows();
        check(same(list.map((r) => r.conv), [BOB, GROUP, CAROL]) && same(list.map((r) => r.title), ["Bob Marsh", "Garden club", "Carol"]), `the conversations, the latest first: ${list.map((r) => r.title).join(", ")}`);
        check(list[0]?.last === "And bring gloves." && list[0]?.unread === "2", `the first row says its last line and what is not read: "${list[0]?.last}" (${list[0]?.unread})`);
        check(list[1]?.last.endsWith("Who has the key to the shed?") && list[1]?.unread === "", `a group's row says its last line: "${list[1]?.last}"`);
        check(list[2]?.last === "You: Line 120", `the person's own last line is said as theirs: "${list[2]?.last}"`);
        const requests = await page.evaluate(() => [...document.querySelectorAll('[data-testid="request-row"]')].map((r) => ({ conv: r.dataset.conv, title: r.querySelector(".row-title")?.textContent ?? "", last: r.querySelector(".row-last")?.textContent ?? "" })));
        check(requests.length === 1 && requests[0].conv === ERIN && requests[0].title.startsWith("Erin Vale") && requests[0].last.startsWith("Hello! Bob gave me your name."), `one request, with who wrote and what: ${requests.map((r) => `${r.title}: ${r.last}`).join(" | ")}`);
        await seen(page.locator(row(BOB)), "the first row");
        check(!(await drawn('[data-testid="not-live"]')), `no "Not live" mark while the plugin is sent the node's events`);
        if (narrow) check(words(await page.locator('[data-testid="tabs"] a[aria-current="page"]').innerText()) === "Chats (3)" && !(await drawn('[data-testid="pane-main"]')), "a phone: the list alone, and the bar at the bottom counts what waits (2 lines, 1 request)");
        else check(await drawn('[data-testid="nothing"]'), "a wide frame: the list at the side, and beside it nothing open yet");
        check((await primaries()) <= 1, "no more than one thing here says it is what to do");
        check((await mock("refreshed")) === 1, "the plugin was told once that the person opened Chat");
        await picture("1-list");

        // ---- A LINE IN ANOTHER CONVERSATION, WHILE THE PERSON DOES NOTHING
        let asked = (await mock("queries")).opened;
        let pressed = p.presses;
        await mock("arrives", 3, "carol", "I have it. I bring it on Saturday.");
        await until(
            "a line arrives in a conversation: its row is the first now, with the line and 1 not read",
            (id) => {
                const first = document.querySelector('[data-testid="conv-row"]');
                return first?.dataset.conv === id && first.querySelector(".row-last").textContent.endsWith("I have it. I bring it on Saturday.") && first.querySelector('[data-testid="unread"]')?.textContent === "1";
            },
            GROUP,
        );
        check((await mock("queries")).opened === asked && p.presses === pressed, "the person pressed nothing for it, and the page asked the plugin nothing again");

        // ---- A CONVERSATION OPENED
        await pressOn(row(BOB), "Bob's row");
        await until("the conversation is drawn: its four lines", (id) => !!document.querySelector(`[data-testid="conversation"][data-conv="${id}"]`) && document.querySelectorAll('[data-testid="message"]').length === 4, BOB);
        let thread = await lines();
        check(same(thread.map((l) => l.text), ["Are you coming on Saturday?", "Yes. I bring the ladder.", "Good. Nine o'clock at the gate.", "And bring gloves."]), "its lines in their order");
        check(same(thread.map((l) => l.right), [false, true, false, false]), `the person's own line is drawn on the right, the other's on the left: ${thread.map((l) => (l.right ? "right" : "left")).join(", ")}`);
        check(words(await page.locator('[data-testid="conv-title"]').innerText()) === "Bob Marsh", "its head says who it is with");
        check((await page.locator('[data-testid="day"]').count()) >= 2, "lines of two days: each day has its line");
        await seen(page.locator('[data-testid="message"]').last(), "the last line (the thread stands at its end)");
        await seen(page.locator('[data-testid="composer-text"]'), "the field to write in");
        check((await mock("said", "opened")) === 1, "the plugin was told once that the conversation was opened");
        if (narrow) {
            check(!(await drawn('[data-testid="pane-list"]')) && !(await drawn('[data-testid="tabs"]')), "a phone: the conversation alone, without the list and the bar");
            await seen(page.locator('[data-testid="back"]'), "the way back to the list");
        } else await until("what was not read of it is read: its row counts nothing", (sel) => !!document.querySelector(sel) && !document.querySelector(`${sel} [data-testid="unread"]`), row(BOB));
        check((await primaries()) <= 1, "no more than one thing here says it is what to do");
        await picture("2-conversation");

        // ---- A LINE IN THE OPEN THREAD, AND ONE IN ANOTHER CONVERSATION, WHILE THE PERSON DOES NOTHING
        asked = (await mock("queries")).opened;
        pressed = p.presses;
        await mock("arrives", 1, "bob", "See you there.");
        await until("a line arrives in the open conversation: it is drawn as its last", () => [...document.querySelectorAll('[data-testid="message"] .text')].at(-1)?.textContent === "See you there." && document.querySelectorAll('[data-testid="message"]').length === 5);
        await seen(page.locator('[data-testid="message"]').last(), "the line that arrived (the thread stays at its end)");
        await mock("arrives", 2, "carol", "Line 121");
        if (!narrow) {
            await until(
                "a line arrives in another conversation: its row is the first now, with the line and 1 not read",
                (id) => {
                    const first = document.querySelector('[data-testid="conv-row"]');
                    return first?.dataset.conv === id && first.querySelector(".row-last").textContent === "Line 121" && first.querySelector('[data-testid="unread"]')?.textContent === "1";
                },
                CAROL,
            );
            await until("the open conversation's row counts nothing: what arrives in it is read", (sel) => !!document.querySelector(sel) && !document.querySelector(`${sel} [data-testid="unread"]`), row(BOB));
        }
        check((await mock("queries")).opened === asked && p.presses === pressed, "the person pressed nothing for either, and the page asked the plugin nothing again");
        await picture("3-arrived");

        // ---- OLDER LINES AS THE PERSON SCROLLS UP
        if (narrow) {
            await back();
            list = await rows();
            check(list[0]?.conv === CAROL && list[0]?.last === "Line 121" && list[0]?.unread === "1", `back at the list, what arrived meanwhile is there: "${list[0]?.last}" (${list[0]?.unread})`);
            check(list.find((r) => r.conv === BOB)?.unread === "", "and the conversation that was open counts nothing");
            check((await mock("refreshed")) === 2, "the plugin was told that the person came back to the list");
        }
        await pressOn(row(CAROL), "Carol's row");
        const drawnFrom = ([id, n, first, last]) => {
            const all = document.querySelectorAll('[data-testid="message"] .text');
            return !!document.querySelector(`[data-testid="conversation"][data-conv="${id}"]`) && all.length === n && all[0].textContent === first && all[n - 1].textContent === last;
        };
        await until("a long conversation is drawn by its last forty lines", drawnFrom, [CAROL, 40, "Line 82", "Line 121"]);
        await seen(page.locator('[data-testid="message"]').last(), "its last line (the thread stands at its end)");
        check((await mock("said", "opened")) === 2, "the plugin was told once that this one was opened");
        const log = await atRest(page, page.locator('[data-testid="log"]'));
        await page.mouse.move(log.x + log.width / 2, log.y + log.height / 2);
        for (const [n, first] of [[80, "Line 42"], [120, "Line 2"], [121, "Line 1"]]) {
            const top = (await lines())[0].text;
            // (The person scrolls up, a bit at a time, until the lines before are there.)
            for (let i = 0; i < 60 && (await page.locator('[data-testid="message"]').count()) < n; i++) {
                await page.mouse.wheel(0, -400);
                await page.evaluate(() => new Promise((frame) => requestAnimationFrame(() => requestAnimationFrame(frame))));
            }
            await until(`scrolled up to the first line drawn, the lines before it are drawn: ${n} from "${first}"`, drawnFrom, [CAROL, n, first, "Line 121"]);
            // (What was being read stays where it was when the lines before it are put above it.)
            await seen(page.getByText(top, { exact: true }), `the line that was the first drawn ("${top}")`);
        }
        check(!(await drawn('[data-testid="earlier"]')), "at the conversation's first line nothing earlier is offered");
        await picture("4-older");

        // ---- A REQUEST ACCEPTED
        if (narrow) {
            // (A phone: the request is opened, read, and accepted where it is open.)
            await back();
            await pressOn(`[data-testid="request-row"][data-conv="${ERIN}"] .request-text`, "the request");
            await until("the request is open: its line, what to do with it, and no field to write in", (id) => !!document.querySelector(`[data-testid="conversation"][data-conv="${id}"] [data-testid="request-bar"]`) && document.querySelectorAll('[data-testid="message"]').length === 1 && !document.querySelector('[data-testid="composer"]'), ERIN);
            check((await primaries()) === 1, `one thing here says it is what to do: "Accept"`);
            await picture("5-request");
            await pressOn('[data-testid="request-bar"] .btn.primary', `"Accept"`);
        } else {
            // (A wide frame: accepted in its row of the list.)
            check((await primaries()) === 1, `one thing here says it is what to do: the request's "Accept"`);
            await pressOn(`[data-testid="request-row"][data-conv="${ERIN}"] .btn.primary`, `"Accept" in the request's row`);
        }
        await until("accepted: it is a conversation, with its line and the field to write in, and nothing asks any more", (id) => !!document.querySelector(`[data-testid="conversation"][data-conv="${id}"] [data-testid="composer"]`) && !document.querySelector('[data-testid="request-bar"]') && document.querySelectorAll('[data-testid="message"]').length === 1, ERIN);
        await seen(page.locator('[data-testid="composer-text"]'), "the field to write in");
        check((await mock("said", "accept_request")) === 1, "the plugin was told once that the request was accepted");
        if (narrow) await back();
        await until("it is among the conversations now, and no request is left", (sel) => !document.querySelector('[data-testid="requests"]') && !!document.querySelector(sel), row(ERIN));
        await picture("6-accepted");

        // ---- THE "NOT LIVE" MARK
        pressed = p.presses;
        const shown = (await rows()).length;
        await mock("followed", false);
        await until("the node sends the plugin no events: the mark is drawn", () => document.querySelector('[data-testid="not-live"]')?.getBoundingClientRect().height > 0);
        const mark = page.locator('[data-testid="not-live"]');
        await seen(mark, "the mark");
        check(words(await mark.innerText()) === "Not live" && !!(await mark.getAttribute("title")), `it says "Not live" and nothing else: why is its title, no sentence is drawn`);
        check((await rows()).length === shown && p.presses === pressed, "what was shown is still shown, and nothing was pressed");
        await picture("7-not-live");
        await mock("followed", true);
        await until("the node sends them again: the mark is gone", () => !document.querySelector('[data-testid="not-live"]'));

        // ---- THE WHOLE OF IT
        const presses = narrow ? 7 : 3;
        check(p.presses === presses, `${p.presses} presses in all (${presses}: ${narrow ? "two rows, the request, Accept, and three times the way back" : "two rows and Accept"})`);
        check(prompts === 0, `no prompt (${prompts})`);
        check(reds.length === redsBefore, "every press was on a thing in the window, with nothing over it");
        check(errors.length === 0, `no error in the page, and nothing asked of anywhere ${errors.join(" | ")}`);
    } finally {
        await context.close();
    }
};

const persons = [];
for (const size of [{ width: 1280, height: 900 }, { width: 390, height: 844 }]) persons.push([size, readableName("w"), "readable"], [size, hashedName("w"), "hashed"]); // prettier-ignore

let browser;
const tooLong = setTimeout(async () => {
    console.log("\nFAIL the walk took more than five minutes: stopped");
    await browser?.close().catch(() => {});
    process.exit(1);
}, 300_000);
for (const signal of ["SIGINT", "SIGTERM", "SIGHUP"]) process.on(signal, async () => (await browser?.close().catch(() => {}), process.exit(130)));

const from = Date.now();
try {
    browser = await pw[engine].launch();
    console.log(`== ${engine} ${browser.version()}  ${address}`);
    for (const [n, [size, name, kind]] of persons.entries()) {
        console.log(`== person ${n + 1}: ${size.width}x${size.height}, ${kindOf(name)}`);
        try {
            await walk(browser, size, name, kind);
        } catch (error) {
            check(false, `the walk could not go on: ${String(error?.stack ?? error).split("\n").slice(0, 3).join(" | ")}`);
        }
    }
} finally {
    clearTimeout(tooLong);
    await browser?.close().catch(() => {});
}
console.log(`\n${bad ? `${bad} FAILED` : "all ok"} (${((Date.now() - from) / 1000).toFixed(1)} s)`);
process.exit(bad ? 1 : 0);
