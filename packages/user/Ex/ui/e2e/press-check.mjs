// THE RULES OF A PRESS (press.mjs), CHECKED IN A BROWSER WITH NO CHAIN AND NO SERVER: each case is a small page of
// its own, written here, on which a person could or could not press the thing; the page counts what was really
// pressed on it, and that count is what is compared. And what the dock's page has DRAWN, and where a tab in it comes
// to rest (`homeDrawn`, `restInHome`): on a page in the shape of Home's own, answered here with no request leaving.
//
//   EX_PLAYWRIGHT=<folder> node e2e/press-check.mjs        EX_ENGINES=chromium,webkit
//
// EX_PLAYWRIGHT: the node_modules folder that holds playwright-core (told, not guessed, as for ex-mock.mjs).
import fs from "node:fs";
import { createRequire } from "node:module";
import path from "node:path";
import { choose, homeDrawn, press, reds, restInHome, scrolled, type, until } from "./press.mjs";

const at = process.env.EX_PLAYWRIGHT;
if (!at || !fs.existsSync(at)) {
    console.error(`press-check: EX_PLAYWRIGHT ${at ? `names ${at}, which is not there` : "is not set"}: the node_modules folder that holds playwright-core`);
    process.exit(2);
}
const pw = createRequire(path.join(at, path.sep))("playwright-core");
const ENGINES = (process.env.EX_ENGINES ?? "chromium,webkit").split(",");

const ok = (cond, text) => {
    if (!cond) throw new Error(text);
};
/** The failure of something that must fail: its words. */
const refused = async (doing, what) => {
    let said;
    try {
        await doing();
    } catch (e) {
        said = String(e?.message ?? e);
    }
    ok(said !== undefined, `${what}: it went through`);
    return said;
};
const p = { tag: "[press-check]", view: "800x600" };
// (Every page counts the presses that really reached it, by the id of what took each.)
const COUNT = `<script>window.hits = {}; document.addEventListener("click", (e) => { const id = e.target.id || e.target.tagName.toLowerCase(); hits[id] = (hits[id] ?? 0) + 1; }, true);</script>`;
const doc = (body) => `<!doctype html><html><body style="margin:0;font:16px sans-serif">${COUNT}${body}</body></html>`;
const BUTTON = `<button id="t" style="position:absolute;left:100px;top:100px;width:120px;height:40px">Go</button>`;
const hits = (scope) => scope.evaluate(() => window.hits);
const same = (a, b) => JSON.stringify(a) === JSON.stringify(b);
/** A page with one frame (the app's), and what else the case puts over or beside it. */
const framed = async (page, inside, beside = "") => {
    await page.setContent(doc(`<iframe id="app" style="position:absolute;left:0;top:0;width:400px;height:300px;border:0"></iframe>${beside}`));
    await page.locator("#app").evaluate((frame, html) => void (frame.srcdoc = html), doc(inside));
    const app = await (await page.locator("#app").elementHandle()).contentFrame();
    await app.locator("#t").waitFor();
    return app;
};

// HOME'S OWN PAGE AS IT IS SERVED, in shape (the ids and the `hidden` marks of Home's index.html): every screen of
// Home's is in it from the first byte, hidden, and so is a frame of its own that is never shown.
const HOME = `<header id="top" style="height:40px">Network</header><main id="stage"><section id="welcome" hidden><button class="press" data-do="sign-in">Sign in</button></section><section id="desktop" hidden><div id="launcher-root"></div><section id="store-screen" hidden><div id="store">Apps of this network</div></section></section><div id="note" hidden></div></main><iframe id="opener" title="" hidden></iframe>`;
const HOSTS = { home: "home.net.test", signIn: "supervisor.net.test" };
const PLACE = "/@ex/?market=4&atab=balances";
/** The tab at Home's address of an app's place, Home's page running `script`; every address of the network is answered here (no request leaves). */
const atHome = async (page, script) => {
    await page.route("https://*.net.test/**", (route) => {
        const host = new URL(route.request().url()).host;
        const body = host === HOSTS.home ? doc(`${HOME}<script>${script}</script>`) : host === HOSTS.signIn ? doc("<h1>Sign in</h1><p>Continue with your passkey</p>") : doc("<p>an app's page</p>");
        return route.fulfill({ contentType: "text/html", body });
    });
    await page.goto(`https://${HOSTS.home}${PLACE}`);
};
const FRAME = `const f = document.createElement("iframe"); f.id = "app"; f.src = "https://ex.net.test/?market=4&atab=balances"; f.style.cssText = "position:absolute;left:0;top:40px;width:600px;height:400px;border:0"; document.body.append(f);`;

const cases = [
    ["in the window and on top: pressed, once", async (page) => {
        await page.setContent(doc(BUTTON));
        ok((await press(p, page, page, "#t", "the thing")) === "Go", "the press did not answer the thing's words");
        ok(same(await hits(page), { t: 1 }), `pressed: ${JSON.stringify(await hits(page))}`);
    }],
    ["something else on top that stays: the step fails, says what is on top, and NOTHING is pressed", async (page) => {
        await page.setContent(doc(`${BUTTON}<div id="cover" class="scrim" style="position:fixed;inset:0"></div>`));
        const said = await refused(() => press(p, page, page, "#t", "the thing", { patience: 500 }), "a covered thing");
        ok(/the thing: "Go" WAS NOT PRESSED: on top of it: div#cover\.scrim/.test(said), `it said: ${said}`);
        ok(same(await hits(page), {}), `something was pressed all the same: ${JSON.stringify(await hits(page))}`);
        ok(reds.length === 0, `a red was said and the walk would go on: ${reds.join(" | ")}`);
    }],
    ["something else on top that goes by itself: waited for, then pressed", async (page) => {
        await page.setContent(doc(`${BUTTON}<div id="cover" style="position:fixed;inset:0"></div>`));
        await page.evaluate(() => void setTimeout(() => document.getElementById("cover").remove(), 600));
        await press(p, page, page, "#t", "the thing", { patience: 4000 });
        ok(same(await hits(page), { t: 1 }), `pressed: ${JSON.stringify(await hits(page))}`);
    }],
    ["in the app's frame, which is what the window shows there: pressed", async (page) => {
        const app = await framed(page, BUTTON);
        await press(p, page, app, "#t", "the thing");
        ok(same(await hits(app), { t: 1 }), `pressed in the frame: ${JSON.stringify(await hits(app))}`);
    }],
    ["in the app's frame with ANOTHER frame over it (the wallet's page over the app): not pressed, and the other frame is not pressed either", async (page) => {
        const over = `<iframe id="wallet" style="position:absolute;left:0;top:0;width:400px;height:300px;border:0"></iframe>`;
        const app = await framed(page, BUTTON, over);
        await page.locator("#wallet").evaluate((frame, html) => void (frame.srcdoc = html), doc(`<button id="approve" style="position:absolute;left:100px;top:100px;width:120px;height:40px">Approve</button>`));
        const wallet = await (await page.locator("#wallet").elementHandle()).contentFrame();
        await wallet.locator("#approve").waitFor();
        const said = await refused(() => press(p, page, app, "#t", "the thing", { patience: 500 }), "a thing under another app's frame");
        ok(/WAS NOT PRESSED: in the window, on top of its frame: iframe#wallet/.test(said), `it said: ${said}`);
        ok(same(await hits(wallet), {}), `THE OTHER FRAME'S BUTTON WAS PRESSED: ${JSON.stringify(await hits(wallet))}`);
        ok(same(await hits(app), {}), `pressed in the app's frame: ${JSON.stringify(await hits(app))}`);
    }],
    ["in the app's frame with something of the window's own page over it (the dock's bar): not pressed", async (page) => {
        const app = await framed(page, BUTTON, `<div id="bar" style="position:absolute;left:0;top:80px;width:400px;height:80px"><button id="block">Block</button></div>`);
        const said = await refused(() => press(p, page, app, "#t", "the thing", { patience: 500 }), "a thing under the window's own bar");
        ok(/WAS NOT PRESSED: in the window, on top of its frame: div#bar/.test(said), `it said: ${said}`);
        ok(same(await hits(page), {}) && same(await hits(app), {}), `pressed: ${JSON.stringify([await hits(page), await hits(app)])}`);
    }],
    ["cut off by a pane (its centre is outside what the pane shows, an ancestor is drawn there): not pressed", async (page) => {
        await page.setContent(doc(`<div id="pane" style="position:absolute;left:50px;top:50px;width:300px;height:100px;overflow:auto"><div style="height:80px"></div><button id="t" style="display:block;width:120px;height:60px">Row</button><div style="height:300px"></div></div>`));
        const said = await refused(() => press(p, page, page, "#t", "the row", { patience: 500 }), "a row its pane cuts off");
        ok(/the row: "Row" WAS NOT PRESSED: it is cut off there by div#pane/.test(said), `it said: ${said}`);
        ok(same(await hits(page), {}), `something was pressed all the same: ${JSON.stringify(await hits(page))}`);
    }],
    ["cut off by a pane, on a page a person scrolls: scrolled to in its pane, pressed, and said", async (page) => {
        await page.setContent(doc(`<div id="pane" style="position:absolute;left:50px;top:50px;width:300px;height:100px;overflow:auto"><div style="height:80px"></div><button id="t" style="display:block;width:120px;height:60px">Row</button><div style="height:300px"></div></div>`));
        await press(p, page, page, "#t", "the row", { scroll: true, patience: 2000 });
        ok(same(await hits(page), { t: 1 }), `pressed: ${JSON.stringify(await hits(page))}`);
        ok([...scrolled].some((line) => line.includes("the row")), "the scrolling was not noted");
    }],
    ["an ancestor on top INSIDE the thing's own box (words that take no pointer, in a row that does): the row is pressed there", async (page) => {
        await page.setContent(doc(`<div id="row" style="position:absolute;left:100px;top:100px;width:200px;height:40px"><span id="t" style="pointer-events:none;display:inline-block;width:120px;height:30px">Words</span></div>`));
        await press(p, page, page, "#t", "the words", { patience: 500 });
        ok(same(await hits(page), { row: 1 }), `pressed: ${JSON.stringify(await hits(page))}`);
    }],
    ["a button that is off: the step fails with \"is disabled\", and nothing is pressed", async (page) => {
        await page.setContent(doc(BUTTON.replace("<button ", "<button disabled ")));
        const said = await refused(() => press(p, page, page, "#t", "the button", { patience: 500 }), "a button that is off");
        ok(/the button: "Go" WAS NOT PRESSED: it is disabled/.test(said), `it said: ${said}`);
        ok(same(await hits(page), {}), `pressed: ${JSON.stringify(await hits(page))}`);
    }],
    ["a thing that is marked off for those who do not see it (aria-disabled): not pressed either", async (page) => {
        await page.setContent(doc(BUTTON.replace("<button ", '<button aria-disabled="true" ')));
        const said = await refused(() => press(p, page, page, "#t", "the button", { patience: 500 }), "a button marked off");
        ok(/WAS NOT PRESSED: it is disabled/.test(said), `it said: ${said}`);
        ok(same(await hits(page), {}), `pressed: ${JSON.stringify(await hits(page))}`);
    }],
    ["a button that is off for a moment: waited for, then pressed", async (page) => {
        await page.setContent(doc(BUTTON.replace("<button ", "<button disabled ")));
        await page.evaluate(() => void setTimeout(() => void (document.getElementById("t").disabled = false), 600));
        await press(p, page, page, "#t", "the button", { patience: 4000 });
        ok(same(await hits(page), { t: 1 }), `pressed: ${JSON.stringify(await hits(page))}`);
    }],
    ["not in the window: a red, scrolled to, and pressed (the walk goes on, and fails at its end)", async (page) => {
        await page.setContent(doc(BUTTON.replace("top:100px", "top:2000px")));
        await press(p, page, page, "#t", "the thing");
        ok(same(await hits(page), { t: 1 }), `pressed: ${JSON.stringify(await hits(page))}`);
        ok(reds.length === 1 && reds[0].includes("NOT IN THE WINDOW without scrolling: the thing"), `the reds: ${reds.join(" | ") || "none"}`);
    }],
    ["typed into a field that took the press: what stood there is gone, the keys are in it", async (page) => {
        await page.setContent(doc(`<input id="f" value="old" style="position:absolute;left:100px;top:100px;width:200px;height:30px"><input id="other" style="position:absolute;left:100px;top:200px">`));
        await page.locator("#other").focus();
        await type(p, page, page, "#f", "abc", "the field");
        ok((await page.locator("#f").inputValue()) === "abc" && (await page.locator("#other").inputValue()) === "", `the fields: "${await page.locator("#f").inputValue()}", "${await page.locator("#other").inputValue()}"`);
    }],
    ["a field that does not take the press: the step fails, and NOTHING is typed there", async (page) => {
        await page.setContent(doc(`<div id="row" style="position:absolute;left:100px;top:100px;width:220px;height:40px"><input id="f" value="old" style="pointer-events:none;width:200px;height:30px"></div>`));
        const said = await refused(() => type(p, page, page, "#f", "abc", "the field", { patience: 500 }), "a field that takes no press");
        ok(/the field: .* DID NOT TAKE THE PRESS/.test(said), `it said: ${said}`);
        ok((await page.locator("#f").inputValue()) === "old", `THE FIELD WAS TYPED INTO: "${await page.locator("#f").inputValue()}"`);
    }],
    ["a field that takes the press and not the keys (they stay where they were): the step fails, and nothing is typed anywhere", async (page) => {
        await page.setContent(doc(`<input id="f" value="old" onmousedown="event.preventDefault()" style="position:absolute;left:100px;top:100px;width:200px;height:30px"><input id="other" style="position:absolute;left:100px;top:200px">`));
        await page.locator("#other").focus();
        const said = await refused(() => type(p, page, page, "#f", "abc", "the field"), "a field that does not get the keys");
        ok(/the field: the field has the keys after the press: not in 3 s/.test(said), `it said: ${said}`);
        ok((await page.locator("#f").inputValue()) === "old" && (await page.locator("#other").inputValue()) === "", `TYPED: "${await page.locator("#f").inputValue()}", "${await page.locator("#other").inputValue()}"`);
    }],
    ["chosen from a list that took the press", async (page) => {
        await page.setContent(doc(`<select id="s" style="position:absolute;left:100px;top:100px;width:200px;height:30px"><option value="a">A</option><option value="b">B</option></select>`));
        await choose(p, page, page, "#s", "b", "the list");
        ok((await page.locator("#s").inputValue()) === "b", `the list says "${await page.locator("#s").inputValue()}"`);
    }],
    ["a list that does not take the press: the step fails, and NOTHING is chosen", async (page) => {
        await page.setContent(doc(`<div id="row" style="position:absolute;left:100px;top:100px;width:220px;height:40px"><select id="s" style="pointer-events:none;width:200px;height:30px"><option value="a">A</option><option value="b">B</option></select></div>`));
        const said = await refused(() => choose(p, page, page, "#s", "b", "the list", { patience: 500 }), "a list that takes no press");
        ok(/the list: .* DID NOT TAKE THE PRESS/.test(said), `it said: ${said}`);
        ok((await page.locator("#s").inputValue()) === "a", `THE LIST WAS CHOSEN FROM: "${await page.locator("#s").inputValue()}"`);
    }],
    ["a press inside a wait: when the wait runs out, its failure says what was on top", async (page) => {
        await page.setContent(doc(`${BUTTON}<div id="cover" style="position:fixed;inset:0"></div>`));
        const said = await refused(() => until("the thing pressed", async () => (await press(p, page, page, "#t", "the thing", { patience: 300 })) && true, 1200), "a wait around a covered thing");
        ok(/^the thing pressed: not in 1\.2 s \(the thing: "Go" WAS NOT PRESSED: on top of it: div#cover/.test(said), `it said: ${said}`);
        ok(same(await hits(page), {}), `pressed: ${JSON.stringify(await hits(page))}`);
    }],
    ["what Home has drawn is what is DRAWN: its screens are all in its page as served, hidden, and it has drawn none of them", async (page) => {
        await atHome(page, "window.__home = { account: null, active: null };");
        const drawn = async (change, want, what) => {
            await page.evaluate(change);
            const got = await homeDrawn(page);
            ok(got === want, `${what}: it says ${got === undefined ? "nothing" : `"${got}"`}`);
        };
        await drawn(() => {}, undefined, "as served, with Home's own word that nobody is signed in");
        await drawn(() => void (document.querySelector("#launcher-root").innerHTML = '<div id="track" style="height:300px"><div class="slot">Exchange</div></div>'), undefined, "icons in a desktop that is not shown");
        await drawn(() => void (document.querySelector("#welcome").hidden = false), "its signed-out screen", "the welcome shown");
        await drawn(() => void ((document.querySelector("#welcome").hidden = true), (document.querySelector("#desktop").hidden = false)), "its home screen", "the desktop shown, with an icon");
        await drawn(() => document.querySelector(".slot").remove(), undefined, "the desktop shown before it has an icon");
        await drawn(() => void ((document.querySelector("#launcher-root").hidden = true), (document.querySelector("#store-screen").hidden = false)), "the store's list", "the store's list shown");
        await drawn(() => void ((document.querySelector("#desktop").hidden = true), (document.querySelector("#note").hidden = false)), undefined, "a note with no words");
        await drawn(() => void (document.querySelector("#note").textContent = "  Taking you to\n sign in  "), 'its note over an app\'s place ("Taking you to sign in")', "a note with words");
        await drawn(new Function(`document.querySelector("#note").hidden = true; ${FRAME} f.style.height = "60px";`), undefined, "a frame too low to be an app's page");
        await drawn(() => void (document.querySelector("#app").style.height = "400px"), "the app ex in front", "an app's frame");
        await drawn(() => void (document.querySelector("#app").style.visibility = "hidden"), undefined, "an app's frame that is not shown");
    }],
    ["Home says nobody is signed in, frames the app, and only then takes the tab to the sign-in page: the tab's rest is the sign-in page, not the Home it passed through", async (page) => {
        await atHome(page, `window.__home = { account: null, active: "ex" }; setTimeout(() => { ${FRAME} }, 3000); setTimeout(() => location.assign("https://${HOSTS.signIn}/sign-in.html?app=home&path=" + encodeURIComponent(location.pathname + location.search)), 5500);`);
        // (Its word from the first moment; the app's frame three seconds in; the tab taken on two and a half seconds after that.)
        ok(await page.evaluate(() => window.__home?.account === null), "the page of the case did not say its word");
        const rest = await restInHome(page, HOSTS, 20000);
        ok(rest.at === "the network's sign-in page", `the rest is said to be ${rest.at}${rest.screen ? `, with ${rest.screen} drawn` : ""}, at ${page.url()}`);
        const at = new URL(page.url());
        ok(at.searchParams.get("app") === "home" && at.searchParams.get("path") === PLACE, `the sign-in page was told ${at.search}`);
    }],
    ["Home draws its signed-out screen and stays: the tab's rest is Home, with that screen, at the place", async (page) => {
        await atHome(page, `window.__home = { account: null, active: null }; setTimeout(() => void (document.querySelector("#welcome").hidden = false), 400);`);
        const from = Date.now();
        const rest = await restInHome(page, HOSTS, 20000);
        ok(rest.at === "Home" && rest.screen === "its signed-out screen", `the rest is said to be ${rest.at}, with ${rest.screen || "nothing"} drawn`);
        ok(Date.now() - from >= 4000, `it was called a rest after ${Date.now() - from} ms`);
        ok(new URL(page.url()).pathname + new URL(page.url()).search === PLACE, `the tab is at ${page.url()}`);
    }],
    ["Home says nobody is signed in and never draws a screen: no rest, and the wait's failure says nothing of Home's is drawn", async (page) => {
        await atHome(page, "window.__home = { account: null, active: null };");
        const said = await refused(() => restInHome(page, HOSTS, 1500), "a Home that draws nothing");
        ok(/^the tab comes to rest: Home with a screen drawn, or the network's sign-in page: not in 1\.5 s \(nothing of Home's is drawn at https:\/\/home\.net\.test\/@ex\//.test(said), `it said: ${said}`);
    }],
]; // prettier-ignore

const results = [];
let failed = 0;
for (const engine of ENGINES) {
    const browser = await pw[engine].launch({ headless: true });
    try {
        for (const [name, run] of cases) {
            const context = await browser.newContext({ viewport: { width: 800, height: 600 } });
            reds.length = 0;
            scrolled.clear();
            const from = Date.now();
            try {
                await run(await context.newPage());
                results.push(`ok    ${engine} ${name}  (${((Date.now() - from) / 1000).toFixed(1)} s)`);
            } catch (e) {
                failed += 1;
                results.push(`FAIL  ${engine} ${name}: ${String(e?.message ?? e).split("\n")[0]}`);
            }
            await context.close();
        }
    } finally {
        await browser.close();
    }
}
console.log(results.join("\n"));
console.log(`${ENGINES.length * cases.length} cases, ${failed} failed`);
process.exit(failed ? 1 : 0);
