// THE MOCK OF A PERSON'S IMAGE, USED AS A PERSON USES IT: the built mock (`yarn mock:image`:
// ../mock-dist/image-mock.html, one file) opened FROM DISK in a headless browser, at a phone's width and a
// desktop's, light and dark. Nothing is listened on and nothing leaves the machine: a request of the page to
// anywhere is written down and is a failure.
//
// WHY. The unit tests draw the page in happy-dom, which lays nothing out, draws no SVG and has no colour scheme.
// Here a browser does: that the images are drawn at their sizes, that nothing is wider than the screen, that a
// control a person is to use can be reached and takes a real click, that a picture from the browser's own chooser
// is shown, and that both schemes are drawn.
//
// WHAT IS WALKED, at each width and scheme, each on a line of its own ("ok" / "FAIL"):
//   1  Who is who: ten people as rows and large, each image drawn at its size; the copy has the same name and
//      picture as the one it copies and another rim; nothing is wider than the screen
//   2  the "i" opens the examples, with the credit and its link last; it closes
//   3  Pick a name: typed with the keyboard, the field writes it as a name is written and the image is that
//      name's, in a place that does not move; emptied, the place is empty
//   4  Your profile, nothing bought: the three prices; a name typed and the rim taken off show at once; Pay says
//      the sum, is the one main button, and when clicked the person has that much less and the rim reads "Paid"
//   5  cannot pay: the two controls that cost more than 60 PSI are off and their prices red, the third is on
//   6  prices that could not be read: said, nothing to pay, and Refresh reads them
//   7  prices of nothing: "Free" three times
//   8  a picture bought: another is half; one chosen in the browser's own chooser is shown inside the rim
//   9  everything bought: the picture alone, no rim, "Paid"
//  10  the page asked nothing of anywhere, and the console said nothing
//
//   cd packages/user/Profiles/ui && yarn mock:image
//   PLAYWRIGHT_CORE=<dir holding node_modules/playwright-core> [ENGINE=webkit] [OUT=<folder for pictures>] node e2e/image-walk.mjs
//   MOCK=<a page> for another build of the mock; CHROME=<path> for another Chromium.
// Pictures are written only where OUT names a folder. Playwright's WebKit is not Safari.
import fs from "node:fs";
import { createRequire } from "node:module";
import os from "node:os";
import path from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

const here = path.dirname(fileURLToPath(import.meta.url));
const ENGINE = process.env.ENGINE === "webkit" ? "webkit" : "chromium";
const MOCK = process.env.MOCK ?? path.join(here, "../mock-dist/image-mock.html");
const OUT = process.env.OUT ?? "";
const T = 15000;
/** A picture to choose: a PNG of one red dot. */
const PICTURE = { name: "walker.png", mimeType: "image/png", buffer: Buffer.from("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8DwHwAFBQIAX8jx0gAAAABJRU5ErkJggg==", "base64") };

const notStarted = (why) => {
    console.error(`not started: ${why} (see the top of this file)`);
    process.exit(2);
};
if (!process.env.PLAYWRIGHT_CORE) notStarted("PLAYWRIGHT_CORE is not set");
if (!fs.existsSync(MOCK)) notStarted(`the mock is not built: ${MOCK}`);
if (OUT) fs.mkdirSync(OUT, { recursive: true });

const pw = createRequire(path.join(process.env.PLAYWRIGHT_CORE, "package.json"))("playwright-core");
const exe = process.env.CHROME ?? path.join(os.homedir(), "Library/Caches/ms-playwright/chromium-1255/chrome-mac-arm64", "Google Chrome for Testing.app/Contents/MacOS/Google Chrome for Testing");
const browser = ENGINE === "webkit" ? await pw.webkit.launch({ headless: true }) : await pw.chromium.launch({ executablePath: exe, headless: true });
const from = Date.now();
const counts = { ok: 0, fail: 0 };
// (A walk that hangs ends, and says so.)
const guard = setTimeout(() => {
    console.log(`FAIL [${ENGINE}] the walk did not end in 5 minutes`);
    process.exit(1);
}, 300_000);
const check = (ok, what) => {
    if (!ok) throw new Error(what);
};
const same = (got, wanted, what) => check(JSON.stringify(got) === JSON.stringify(wanted), `${what}: ${JSON.stringify(got)}, not ${JSON.stringify(wanted)}`);

try {
    for (const width of [390, 1280])
        for (const scheme of ["light", "dark"]) {
            const at = `${width} ${scheme}`;
            const context = await browser.newContext({ viewport: { width, height: width < 600 ? 844 : 800 }, deviceScaleFactor: width < 600 ? 2 : 1, colorScheme: scheme });
            /** What the page asked for of anywhere but the disk and itself. */
            const strays = [];
            await context.route(
                (url) => url.protocol !== "file:" && url.protocol !== "data:" && url.protocol !== "blob:",
                (route) => {
                    strays.push(route.request().url());
                    return route.abort();
                },
            );
            const view = await context.newPage();
            const consoleSaid = [];
            view.on("console", (m) => (m.type() === "error" || m.type() === "warning") && consoleSaid.push(m.text().slice(0, 300)));
            view.on("pageerror", (e) => consoleSaid.push(`(error) ${String(e?.message ?? e).slice(0, 300)}`));

            const step = async (label, fn) => {
                try {
                    const said = await fn();
                    counts.ok += 1;
                    console.log(`ok   [${ENGINE} ${at}] ${label}${said ? ` — ${said}` : ""}`);
                } catch (e) {
                    counts.fail += 1;
                    console.log(`FAIL [${ENGINE} ${at}] ${label} — ${String(e?.message ?? e).slice(0, 1500)}`);
                }
            };
            const open = async (show) => {
                await view.goto(`${pathToFileURL(MOCK).href}${show ? `?show=${show}` : ""}`);
                await view.locator("#page > *").first().waitFor({ state: "visible", timeout: T });
            };
            const by = (testid) => view.locator(`[data-testid="${testid}"]`);
            const words = async (testid) => (await by(testid).innerText()).replace(/\s+/g, " ").trim();
            const picture = async (name) => {
                if (OUT) await view.screenshot({ path: path.join(OUT, `${ENGINE}-${name}-${width}-${scheme}.png`), fullPage: true });
            };
            /** A click as a person's: the control is shown, on, and inside the screen once scrolled to. */
            const click = async (target) => {
                await target.scrollIntoViewIfNeeded({ timeout: T });
                const box = await target.boundingBox();
                const screen = view.viewportSize();
                check(box && box.x >= 0 && box.y >= 0 && box.x + box.width <= screen.width + 0.5 && box.y + box.height <= screen.height + 0.5, `not inside the screen: ${JSON.stringify(box)}`);
                await target.click({ timeout: T });
            };
            const notWider = async () => {
                const [content, screen] = await view.evaluate(() => [document.documentElement.scrollWidth, window.innerWidth]);
                check(content <= screen, `the page is ${content} px wide on a screen of ${screen}`);
            };
            const colourOf = (testid) => by(testid).evaluate((element) => getComputedStyle(element).color);

            await step("1. Who is who: ten people as rows and large; the copy has the same name and picture and another rim", async () => {
                await open("");
                // (The scheme is the device's: the page's own ground is light or dark with it.)
                const ground = await view.evaluate(() => getComputedStyle(document.body).backgroundColor);
                same(ground, scheme === "dark" ? "rgb(15, 17, 21)" : "rgb(245, 246, 248)", "the page's ground");
                const drawn = await view.evaluate(() => {
                    const of = (list) =>
                        [...document.querySelectorAll(`[data-testid="${list}"] > li`)].map((one) => {
                            const svg = one.querySelector(".image svg");
                            const box = svg.getBoundingClientRect();
                            const picture = svg.querySelector("image");
                            const first = svg.firstElementChild;
                            return {
                                account: one.getAttribute("data-account"),
                                shown: one.querySelector(".shown").textContent,
                                side: [Math.round(box.width), Math.round(box.height)],
                                picture: picture ? picture.getAttribute("href") : "",
                                // What is round the picture, or the robot: the first shape, and how it is filled.
                                rim: first.tagName.toLowerCase() === "image" ? "" : `${first.tagName} ${first.getAttribute("d") ?? first.getAttribute("r")} ${first.getAttribute("fill")}`,
                                robot: !!svg.querySelector("g path"),
                            };
                        });
                    return { rows: of("rows"), cards: of("cards") };
                });
                same([drawn.rows.length, drawn.cards.length], [10, 10], "how many people");
                for (const one of drawn.rows) same(one.side, [36, 36], `${one.account}'s image in a row`);
                for (const one of drawn.cards) same(one.side, [96, 96], `${one.account}'s image, large`);
                for (const list of [drawn.rows, drawn.cards]) {
                    const [first, copy] = list;
                    check(first.account !== copy.account, "the copy is another account");
                    same([copy.shown, copy.picture === first.picture, !!first.picture], [first.shown, true, true], "the copy's name and picture");
                    check(first.rim && copy.rim && first.rim !== copy.rim, `the copy's rim is the same: ${copy.rim.slice(0, 80)}`);
                    same([list.filter((one) => one.rim && one.robot).length > 0, list.filter((one) => one.rim && one.picture).length > 0, list.filter((one) => !one.rim && one.picture).length > 0], [true, true, true], "a rim with a robot, a rim with a picture, a picture alone");
                }
                // Every picture a person is to see was loaded and is drawn.
                const pictures = await view.evaluate(() => [...document.querySelectorAll("#page svg image")].map((image) => image.getBoundingClientRect().width > 0));
                check(pictures.length > 0 && pictures.every(Boolean), "a picture is not drawn");
                // Under the page, once: what of this is a stand-in, and what is not decided.
                const foot = (await view.locator("footer").innerText()).replace(/\s+/g, " ");
                for (const said of ["The prices are stand-ins", "moves with the market", "nobody is charged today", "an average name of that length (3,018.4 and 8.1 PSI)", "the plain price is 2,683 and 7.2, the dearest 5,366 and 14.4", "generated from the account and never stored"])
                    check(foot.includes(said), `the foot does not say "${said}": ${foot}`);
                await notWider();
                await picture("people");
                return `${drawn.rows[0].shown} twice, rims ${drawn.rows[0].rim.split(" ").pop()} and ${drawn.rows[1].rim.split(" ").pop()}`;
            });

            await step('2. the "i" opens the examples, with the credit and its link last; it closes', async () => {
                await click(by("why"));
                await by("why-dialog").waitFor({ state: "visible", timeout: T });
                same(await view.locator('[data-testid="why-dialog"] h2').innerText(), "Why does every account have its own image?", "the title");
                same(await view.locator('[data-testid="why-dialog"] .cases > li').count(), 3, "the examples");
                const images = await view.evaluate(() => [...document.querySelectorAll('[data-testid="why-dialog"] .image svg')].map((svg) => Math.round(svg.getBoundingClientRect().width)));
                same(images, [56, 56, 56, 56, 56], "the examples' drawings");
                const credit = await words("credit");
                check(/Zikri Kader/.test(credit) && /Robohash/.test(credit) && /CC BY 4\.0/.test(credit) && /changes/.test(credit), `the credit: ${credit}`);
                same(await view.locator('[data-testid="credit"] a').getAttribute("href"), "https://creativecommons.org/licenses/by/4.0/", "the licence's link");
                // The whole of it is inside the screen, or can be scrolled to inside it.
                const box = await by("why-dialog").boundingBox();
                check(box.x >= 0 && box.x + box.width <= view.viewportSize().width, `the examples are wider than the screen: ${JSON.stringify(box)}`);
                await picture("why");
                await click(by("why-close"));
                await by("why-dialog").waitFor({ state: "detached", timeout: T });
            });

            await step("3. Pick a name: the field writes it as a name is written, and the image is that name's, in a place that does not move", async () => {
                await open("name");
                const place = by("typed-image");
                const empty = await place.boundingBox();
                same([Math.round(empty.width), Math.round(empty.height)], [64, 64], "the image's place");
                same(await place.locator("svg").getAttribute("aria-label"), "", "nothing typed: nobody's image");
                same(await place.locator("svg > *").count(), 1, "nothing typed: an empty place");
                await click(by("pick"));
                const seen = [];
                for (const key of "Maya Okafor") {
                    await view.keyboard.type(key);
                    seen.push(await place.locator("svg").getAttribute("aria-label"));
                }
                same(await by("pick").inputValue(), "maya-okafor", "the field");
                same(seen, ["m", "ma", "may", "maya", "maya-", "maya-o", "maya-ok", "maya-oka", "maya-okaf", "maya-okafo", "maya-okafor"], "the image at each keystroke");
                check((await place.locator("svg g path").count()) > 0, "no robot is drawn");
                same(await place.boundingBox(), empty, "the image's place after typing");
                await notWider();
                await picture("name");
                await by("pick").fill("");
                same(await place.locator("svg").getAttribute("aria-label"), "", "emptied: nobody's image");
            });

            await step("4. Your profile, nothing bought: what is chosen shows at once; Pay says the sum, and paying takes it", async () => {
                await open("none");
                same([await words("picture-price"), await words("rim-price"), await words("shown-as-price")], ["103.6 PSI", "3,018.4 PSI", "8.1 PSI"], "the prices");
                same(await words("has"), "You have 5,000 PSI", "what the person has");
                same((await by("preview-image").boundingBox()).width, 128, "the person's image");
                const coins = await view.evaluate(() => [...document.querySelectorAll("#page img.coin")].map((coin) => coin.complete && coin.naturalWidth > 0));
                check(coins.length >= 4 && coins.every(Boolean), "a token's coin is not drawn");
                await picture("none");
                await click(by("shown-as"));
                await view.keyboard.type("Alice Liddell");
                same([await words("preview-name"), await words("preview-account")], ["Alice Liddell", "alice7"], "as others will see it");
                const rimmed = await by("preview-image").locator("svg > *").count();
                await click(by("no-rim"));
                check((await by("preview-image").locator("svg > *").count()) < rimmed, "the rim is still drawn");
                same(await words("pay"), "Pay 3,026.5 PSI", "the sum");
                same(await view.locator("#page button.primary:visible").count(), 1, "main buttons");
                await notWider();
                await picture("chosen");
                await click(by("pay"));
                await by("pending").waitFor({ state: "visible", timeout: T });
                await by("pending").waitFor({ state: "hidden", timeout: T });
                same([await words("has"), await words("rim-price"), await words("preview-name")], ["You have 1,973.5 PSI", "Paid", "Alice Liddell"], "after paying");
                check(await by("pay").isDisabled(), "there is still something to pay");
            });

            await step("5. cannot pay: what costs more than the person has is off and its price red; what they can pay is on", async () => {
                await open("short");
                same(await words("has"), "You have 60 PSI", "what the person has");
                same([await by("choose-picture").isDisabled(), await by("no-rim").isDisabled(), await by("shown-as").isDisabled()], [true, true, false], "which controls are off");
                const [red, alsoRed, plain] = [await colourOf("picture-price"), await colourOf("rim-price"), await colourOf("shown-as-price")];
                same(red, scheme === "dark" ? "rgb(255, 138, 122)" : "rgb(180, 35, 24)", "the colour of a price that cannot be paid");
                check(alsoRed === red && plain !== red, `the prices' colours: ${red}, ${alsoRed}, ${plain}`);
                same(await by("choose-picture").getAttribute("title"), "You have 60 PSI", "why the control is off");
                await notWider();
                await picture("short");
            });

            await step("6. prices that could not be read: said, nothing to pay, and Refresh reads them", async () => {
                await open("unread");
                same(await view.locator('[data-testid="prices-unread"] span').innerText(), "Prices could not be read", "what is said");
                same([await words("picture-price"), await words("rim-price"), await words("shown-as-price")], ["", "", ""], "no price is made up");
                check(await by("pay").isDisabled(), "something can be paid");
                await notWider();
                await picture("unread");
                await click(by("refresh"));
                await by("prices-unread").waitFor({ state: "hidden", timeout: T });
                same([await words("picture-price"), await words("rim-price"), await words("shown-as-price")], ["103.6 PSI", "3,018.4 PSI", "8.1 PSI"], "the prices, read");
            });

            await step('7. prices of nothing: "Free" three times', async () => {
                await open("free");
                same([await words("picture-price"), await words("rim-price"), await words("shown-as-price")], ["Free", "Free", "Free"], "the prices");
                check(!(await by("has").isVisible()), "what the person has is shown though nothing costs anything");
                await picture("free");
            });

            await step("8. a picture bought: another is half, and one chosen in the browser's own chooser is shown inside the rim", async () => {
                await open("picture");
                same(await words("picture-price"), "103.6 51.8 PSI", "the price of another picture");
                same(await view.locator('[data-testid="picture-price"] s').evaluate((struck) => getComputedStyle(struck).textDecorationLine), "line-through", "the whole price");
                await picture("picture");
                const before = await by("preview-image").locator("svg image").getAttribute("href");
                const chooser = view.waitForEvent("filechooser", { timeout: T });
                await click(by("choose-picture"));
                await (await chooser).setFiles(PICTURE);
                await view.waitForFunction((was) => document.querySelector('[data-testid="preview-image"] svg image')?.getAttribute("href") !== was, before, { timeout: T });
                const now = await by("preview-image").locator("svg image").getAttribute("href");
                check(now.startsWith("data:image/jpeg;base64,"), `the picture shown is ${now.slice(0, 40)}`);
                check((await by("preview-image").locator("svg > *").count()) > 1, "the picture has no rim round it");
                same(await words("pay"), "Pay 51.8 PSI", "what the new picture costs");
            });

            await step('9. everything bought: the picture alone, no rim, "Paid"', async () => {
                await open("all");
                same(await by("preview-image").locator("svg > *").evaluateAll((shapes) => shapes.map((shape) => shape.tagName.toLowerCase())), ["image"], "what the image is made of");
                same([await words("rim-price"), await words("preview-name"), await words("preview-account")], ["Paid", "Alice Liddell", "alice7"], "what the person has");
                check(await by("no-rim").isChecked(), "the switch does not say that there is no rim");
                await notWider();
                await picture("all");
            });

            await step("10. the page asked nothing of anywhere, and the console said nothing", async () => {
                same(strays, [], "asked for");
                same(consoleSaid, [], "the console");
            });
            await context.close();
        }
} finally {
    clearTimeout(guard);
    await browser.close();
}
console.log(`${counts.fail ? "FAILED" : "passed"} [${ENGINE}]: ${counts.ok} ok, ${counts.fail} failed, ${((Date.now() - from) / 1000).toFixed(1)} s`);
process.exit(counts.fail ? 1 : 0);
