// WHAT THE DOCK ITSELF ASKS A PERSON TO APPROVE, AS A PERSON SEES IT, on the dummy-hooks page (src/approvals-mock.ts:
// pictures drawn by the builders Home's page uses, src/approvals.ts, with Home's own style sheets). Issue 2701: the
// dock's own fixed words say what is approved, IN SIGHT, and what an app, a service or a page supplied is SET APART
// as its own. What is checked is what is drawn: where a thing is, that nothing lies over it, that it is inside the
// window, how it is marked. Nothing is pressed (the pictures answer no press); the words themselves are held by the
// unit tests (src/approvals.test.ts).
//
//   node e2e/approvals-mock.mjs <chromium|webkit> [the page: mock-dist/index.html] [a folder for pictures | none]
//
// Each state at 1280 wide (light) and at 390 wide (dark, touch), with short and with long words. THE QUESTION ABOUT A
// HOST, in each of the sentences the Hosts registry's answer can make of it (the person's own host; registered by
// others; nobody registered it; a host with a port whose name is registered), also at 1280 dark and at 390 light: the
// page follows the system's colour scheme, as Home does where a person chose none. WebKit here is Playwright's
// WebKit: NOT Safari. PLAYWRIGHT_CORE: a folder that holds node_modules/playwright-core. The checks are held against
// planted faults by approvals-faults.mjs (a check goes on after one that failed; WALK_STOP=1: a part ends at its
// first red).
import { createRequire } from "node:module";
import { mkdirSync } from "node:fs";
import path from "node:path";
import { pathToFileURL } from "node:url";

const [engine, file = "mock-dist/index.html", shotsArg = "none"] = process.argv.slice(2);
if (engine !== "chromium" && engine !== "webkit") {
    console.error("usage: node e2e/approvals-mock.mjs <chromium|webkit> [page] [a folder for pictures | none]");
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

/** What is drawn of `selector`: its box, whether all of it is inside the window, whether it is itself what is drawn at its middle, and how it is marked. */
const drawn = (page, selector) =>
    page.evaluate((sel) => {
        const node = document.querySelector(sel);
        if (!node) return null;
        const box = node.getBoundingClientRect();
        const at = document.elementFromPoint(box.left + box.width / 2, box.top + Math.min(box.height / 2, 12));
        const style = getComputedStyle(node);
        // (The ground it is drawn on: its own, or the nearest one under it that has any.)
        let ground = "";
        for (let up = node.parentElement; up && !ground; up = up.parentElement) if (getComputedStyle(up).backgroundColor !== "rgba(0, 0, 0, 0)") ground = getComputedStyle(up).backgroundColor;
        return {
            text: (node.textContent ?? "").replace(/\s+/g, " ").trim(),
            top: box.top,
            bottom: box.bottom,
            left: box.left,
            right: box.right,
            height: box.height,
            shown: box.width > 0 && box.height > 0 && style.visibility !== "hidden" && Number(style.opacity) > 0.5,
            inside: box.left >= -0.5 && box.top >= -0.5 && box.right <= innerWidth + 0.5 && box.bottom <= innerHeight + 0.5,
            onTop: !!at && (at === node || node.contains(at) || at.contains(node)),
            edge: parseFloat(style.borderLeftWidth),
            own: style.backgroundColor,
            ground,
            ink: style.color,
            size: parseFloat(style.fontSize),
        };
    }, selector);
/** How much lighter the lighter of two colours is than the darker (1 to 21: the contrast of text on its ground). A colour that cannot be read as red, green and blue is no contrast at all. */
const contrast = (one, other) => {
    const light = (colour) => {
        const parts = /^rgba?\((\d+(?:\.\d+)?),\s*(\d+(?:\.\d+)?),\s*(\d+(?:\.\d+)?)(?:,\s*(\d*\.?\d+))?\)$/.exec(colour ?? "");
        if (!parts || (parts[4] !== undefined && Number(parts[4]) < 1)) return undefined;
        const [r, g, b] = parts.slice(1, 4).map((part) => Number(part) / 255).map((c) => (c <= 0.03928 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4));
        return 0.2126 * r + 0.7152 * g + 0.0722 * b;
    };
    const [a, b] = [light(one), light(other)];
    return a === undefined || b === undefined ? 0 : (Math.max(a, b) + 0.05) / (Math.min(a, b) + 0.05);
};
/** In sight: drawn, all of it inside the window, and nothing over it. */
const inSight = (of) => !!of && of.shown && of.inside && of.onTop;
/** Set apart: a rule down its left edge and a ground of its own, other than the one it stands on. */
const setApart = (of) => !!of && of.edge >= 2 && of.own !== "rgba(0, 0, 0, 0)" && of.own !== of.ground;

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
    try {
        await page.goto(`${address}${state}`);
        await page.waitForFunction(() => document.documentElement.dataset.ready === "1", null, { timeout: 5000 });
        // (What comes down from under the dock's bar is measured, and pictured, where it stays: not while it still moves.)
        await page.waitForFunction(() => ["#bar", "#ask > header"].every((part) => (document.querySelector(part)?.getAnimations().length ?? 0) === 0), null, { timeout: 5000 });
        if (shots) await page.screenshot({ path: path.join(shots, `approvals-${engine}-${name.replace(/[^a-z0-9]+/gi, "-")}.png`) });
        await steps({ page, check });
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

// THE QUESTION ABOUT A HOST, AS THE DUMMY-HOOKS PAGE'S SAMPLES MAKE IT (src/approvals-mock.ts `HOSTS`: what the Hosts
// registry answers there, put through the rule Home's page asks by). For each state: the host the app asks about, with
// short words and with long, who the sentence names, and the sentence a person reads.
const LONG_HOST = "files.a-rather-long-name-of-a-host.anameofonelabelthatnobrowserbreaksbyitselfhoweverlongitis.andonemorelabel.example.org";
const [ONE, MANY] = ["hosting-co1", "hosting-co1, files4all, store-it-99, big-disks-7 and 2 more"];
const HOSTS = {
    "#host-ask": { what: "the person's own host", host: ["files.example.org", LONG_HOST], named: [ONE, MANY], says: (app, host, named) => `Let ${app} keep and read your files at ${host}? It is outside Psibase. Registered as a host by ${named}.` },
    "#host-ask-others": { what: "a host others registered", host: ["files.example.org", LONG_HOST], named: [ONE, MANY], says: (app, host, named) => `Let ${app} contact ${host}? It is outside Psibase. Registered as a host by ${named}.` },
    "#host-ask-nobody": { what: "a server nobody registered", host: ["node.example.org:8332", `bitcoin.${LONG_HOST}:18332`], named: ["", ""], says: (app, host) => `Let ${app} contact ${host}? It is a server outside Psibase. Nobody here vouches for it.` },
    "#host-ask-port": { what: "a host with a port whose name is registered", host: ["files.example.org:8443", `${LONG_HOST}:18443`], named: [ONE, MANY], says: (app, host, named) => `Let ${app} contact ${host}? It is outside Psibase. ${host.split(":")[0]} is registered as a host by ${named}.` },
};

/** A host an app wants to reach: the dock's question, in its bar. `state`: which of `HOSTS`; `long`: with the long words. */
const host = (state, long) => async ({ page, check }) => {
    const sample = HOSTS[state];
    const [asked, named] = [sample.host[long ? 1 : 0], sample.named[long ? 1 : 0]];
    const [who, means, yes, no] = [await drawn(page, "#host-ask b"), await drawn(page, "#host-means"), await drawn(page, '#bar [data-do="host-yes"]'), await drawn(page, '#bar [data-do="host-no"]')];
    check(inSight(who) && who.text.startsWith("@"), "the question names the app by its account first, in sight", who);
    // THE SENTENCE SAYS WHAT THE REGISTRY KNOWS OF THE HOST AND NO MORE: read as a person reads it, without the line under it.
    const sentence = await page.evaluate(() => {
        const ask = document.querySelector("#host-ask")?.cloneNode(true);
        ask?.querySelector("#host-means")?.remove();
        return (ask?.textContent ?? "").replace(/\s+/g, " ").trim();
    });
    check(!!who && sentence === sample.says(who.text, asked, named), `the sentence is the one for ${sample.what}, and says of the host only what the registry knows`, sentence);
    const shown = await drawn(page, "#host-ask b:nth-of-type(2)");
    check(inSight(shown) && shown.text === asked, "the host is set in bold as the app asked about it, whole, its port with it where it has one, in sight", shown);
    check(inSight(means) && means.size >= 12 && means.text.startsWith("The app can send that host anything it knows about you here."), "what allowing means is said in the question itself, in sight, in letters of 12 at the least", means);
    check(inSight(yes) && inSight(no), "both answers are in sight", { yes, no });
    check((await page.locator("#bar .press:not(.quiet)").count()) === 1 && (await page.locator("#bar .press.quiet").count()) === 1, "one of the two answers is the primary one");
    check((await page.locator("#bar .info").count()) === 0, "nothing of the question is behind a press");
    // THE QUESTION FITS THE BAR, AND THE BAR THE WINDOW: no word of it runs out of the bar's side, however long the host.
    const fit = await page.evaluate(() => {
        const bar = document.querySelector("#bar");
        if (!bar) return null;
        const box = bar.getBoundingClientRect();
        // (Every run of words where it is drawn, line by line, and each answer: a name that does not break, or a line
        // that does not wrap, is wider than the bar that holds it, whatever the box around it says.)
        const drawn = [...bar.querySelectorAll("button")].map((answer) => ({ at: answer.getBoundingClientRect(), of: answer.textContent }));
        for (const words = document.createTreeWalker(bar, NodeFilter.SHOW_TEXT); words.nextNode(); ) {
            const run = document.createRange();
            run.selectNodeContents(words.currentNode);
            for (const at of run.getClientRects()) drawn.push({ at, of: words.currentNode.textContent.slice(0, 24) });
        }
        const out = [...new Set(drawn.filter(({ at }) => at.width > 0 && (at.left < box.left - 0.5 || at.right > box.right + 0.5)).map(({ of }) => of))];
        return { out, inside: box.left >= -0.5 && box.right <= innerWidth + 0.5 && box.top >= -0.5 && box.bottom <= innerHeight + 0.5 };
    });
    check(!!fit && fit.inside && fit.out.length === 0, "the whole question is inside the bar and the bar inside the window: no word of it runs out of the bar's side", fit);
    // IN THE COLOUR SCHEME THE SYSTEM ASKS FOR: the sentence, and the line under it, stand out from the bar's ground.
    const ask = await drawn(page, "#host-ask");
    const [bold, soft] = [contrast(ask?.ink, ask?.ground), contrast(means?.ink, means?.ground)];
    check(bold >= 7 && soft >= 4.5, "the sentence stands out from the bar's ground by seven to one at the least, and the line under it by four and a half to one", { sentence: [ask?.ink, ask?.ground, bold], under: [means?.ink, means?.ground, soft] });
    // (A phone has no room for the question beside its answers.)
    if (page.viewportSize().width <= 700) check(!!ask && !!yes && !!no && yes.top >= ask.bottom - 0.5 && no.top >= ask.bottom - 0.5 && Math.abs(yes.top - no.top) < 1, "on a phone the question has the bar's width to itself, and its two answers stand under it, side by side", { ask: ask?.bottom, yes: yes?.top, no: no?.top });
};
/** A send in a role: the dock's own sheet. */
const sheet = async ({ page, check }) => {
    const [says, named, line, approve, cancel] = [await drawn(page, "#ask-approve-says"), await drawn(page, "#ask-approve-named"), await drawn(page, "#ask-approve-list li:last-child .what"), await drawn(page, "#ask-role-approve"), await drawn(page, "#ask-role-close")];
    check(inSight(says) && says.text.startsWith("Approve signs the actions below on this device and sends them as "), "the dock's own sentence says what Approve does, in sight", says);
    check(inSight(named) && !!says && !!line && says.bottom <= named.top + 0.5 && named.bottom <= line.top + 0.5, "the sentence stands over the line that says whose naming follows, and that over the list", { says: says?.bottom, named, line: line?.top });
    check(inSight(line) && setApart(line), "an action's line is set apart as the app's own: a rule down its left edge and a ground of its own", line);
    check(!!line && !!says && !says.text.includes(line.text.split(" · ")[1] ?? "?"), "what the app named is not in the dock's sentence", { says: says?.text, line: line?.text });
    check(inSight(approve) && inSight(cancel), "Approve and Cancel are in sight", { approve, cancel });
    check((await page.locator("#ask-approve-list details[open]").count()) === 0, "every argument is behind a closed Details");
};
/** A send in a role: a layer's own page. */
const layer = async ({ page, check }) => {
    const [app, why, head, frame, foot, cancel] = [await drawn(page, "#ask-app"), await drawn(page, "#ask-why"), await drawn(page, "#ask > header"), await drawn(page, "#ask-layer"), await drawn(page, "#ask-role-foot"), await drawn(page, "#ask-role-close")];
    check(inSight(app) && app.text.startsWith("@"), "the title bar names the service by its account first, in sight", app);
    check(inSight(why) && why.text.startsWith("What follows is @auth-sig's own page. It asks for "), "the dock's own sentence says whose page follows and for whom it asks, in sight", why);
    check(!!frame && !!head && frame.shown && frame.top >= head.bottom - 0.5, "the service's own page is under the dock's title bar, not in it", { frame: frame?.top, head: head?.bottom });
    // (However many lines the dock's sentence runs to: the page gives way, and what it gives way to does not lie over its end.)
    check(!!frame && !!foot && frame.height >= 100 && frame.bottom <= foot.top + 0.5, "the service's page ends where the dock's foot begins: none of it is under the foot, and it is 100 high at the least", { frame: frame && [frame.top, frame.bottom], foot: foot?.top });
    check(inSight(cancel), "Cancel is in sight", cancel);
};
/** A send in a role that was refused. */
const refused = async ({ page, check }) => {
    const [title, by, text, close] = [await drawn(page, "#ask-app"), await drawn(page, "#ask-said-by"), await drawn(page, "#ask-said-text"), await drawn(page, "#ask-role-close")];
    check(inSight(title) && /^Nothing was sent: .* said no$/.test(title.text), "the title is the dock's own line, in sight", title);
    // (A long reason is shown cut: it is known by how it begins.)
    check(!!title && !!text && text.text.length > 0 && !title.text.includes(text.text.slice(0, 15)), "the reason that was given is not in the title", { title: title?.text, text: text?.text });
    check(inSight(by) && by.text.endsWith("gave this reason:") && !!text && by.bottom <= text.top + 0.5, "the dock's line of who gave the reason stands over it, in sight", { by, text: text?.top });
    check(inSight(text) && setApart(text), "the reason is set apart as somebody else's: a rule down its left edge and a ground of its own", text);
    check(inSight(close), "Close is in sight", close);
};

let browser;
for (const signal of ["SIGINT", "SIGTERM", "SIGHUP"]) process.on(signal, async () => (await browser?.close().catch(() => {}), process.exit(130)));
try {
    browser = await pw[engine].launch();
    const desk = { width: 1280, height: 900 };
    const phone = { width: 390, height: 844, dark: true, touch: true };
    // THE QUESTION ABOUT A HOST: each sentence, at both widths in both colour schemes, with short words and with long.
    for (const [name, state] of [
        ["a host for files", "#host-ask"],
        ["a host others registered", "#host-ask-others"],
        ["a server nobody registered", "#host-ask-nobody"],
        ["a host with a port", "#host-ask-port"],
    ]) {
        for (const long of [false, true]) {
            const words = long ? ", long words" : "";
            await part(browser, `1280, ${name}${words}`, { ...desk, state: `${state}${long ? "-long" : ""}` }, host(state, long));
            await part(browser, `1280 dark, ${name}${words}`, { ...desk, dark: true, state: `${state}${long ? "-long" : ""}` }, host(state, long));
            await part(browser, `390 dark, ${name}${words}`, { ...phone, state: `${state}${long ? "-long" : ""}` }, host(state, long));
            await part(browser, `390 light, ${name}${words}`, { ...phone, dark: false, state: `${state}${long ? "-long" : ""}` }, host(state, long));
        }
    }
    for (const [name, state, steps] of [
        ["a send in a role, the dock's sheet", "#role-approve", sheet],
        ["a send in a role, a layer's page", "#role-layer", layer],
        ["a send in a role, refused", "#role-refused", refused],
    ]) {
        await part(browser, `1280, ${name}`, { ...desk, state }, steps);
        await part(browser, `390 dark, ${name}`, { ...phone, state }, steps);
        await part(browser, `1280, ${name}, long words`, { ...desk, state: `${state}-long` }, steps);
        await part(browser, `390 dark, ${name}, long words`, { ...phone, state: `${state}-long` }, steps);
    }
} catch (error) {
    bad++;
    console.log(`FAIL ${engine}: the walk could not be run (${String(error?.message ?? error).split("\n")[0]})`);
} finally {
    await browser?.close().catch(() => {});
}
console.log(bad ? `\n${bad} RED` : `\nall ok (${parts} parts)`);
process.exit(bad ? 1 : 0);
