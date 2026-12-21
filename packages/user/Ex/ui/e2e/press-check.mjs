// THE RULES OF A PRESS (press.mjs), CHECKED IN A BROWSER WITH NO CHAIN AND NO SERVER: each case is a small page of
// its own, written here, on which a person could or could not press the thing; the page counts what was really
// pressed on it, and that count is what is compared.
//
//   EX_PLAYWRIGHT=<folder> node e2e/press-check.mjs        EX_ENGINES=chromium,webkit
//
// EX_PLAYWRIGHT: the node_modules folder that holds playwright-core (told, not guessed, as for ex-mock.mjs).
import fs from "node:fs";
import { createRequire } from "node:module";
import path from "node:path";
import { choose, press, reds, scrolled, type, until } from "./press.mjs";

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
