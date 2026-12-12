// "IMPROVE YOUR EXPERIENCE" (Home's README, decisions 32, 38, 39): the level's one offer, its sheet, and the shown
// how-to of installing, in a headless Chromium that is told which browser and device it is.
//
// One new account signs up at Home. Then, for the same signed-in tab, the browser is told a width, a scheme, a user
// agent, touch, reduced motion and a display mode (the DevTools protocol's emulation), the dock is loaded again, and
// the walk reads what the dock drew:
//
//   signed out                       nothing is offered
//   1280, 701, 390 px; light, dark   the bar's item (wide) or the panel's first row (narrow), ONLY at the level web;
//                                    it opens the sheet; the sheet's words, its two cards, the three modes with the
//                                    one that is not built marked; the keyboard stays in it; Escape and Done close it
//                                    and the keyboard goes back; nothing is wider than the window; the bar's item
//                                    touches nothing in the bar (also with a long name squeezed in, and at every
//                                    width from 701 up)
//   as an iPhone's Safari            the Share-sheet example: three drawn scenes, one shown at a time, the step marked
//   as a Mac's Safari                File, Add to Dock
//   as Android Chrome                nothing claimed until the browser offers; then the phone's example with a button
//   as Firefox on a computer         a plain statement, no picture, no button
//   desktop Chromium                 "not offered" until a `beforeinstallprompt` (made here: a headless browser offers
//                                    none); then the example with a button, and THE BUTTON CALLS THE EVENT'S prompt()
//   reduced motion                   three numbered stills, nothing cycles
//   display-mode: standalone         (the browser's answer to that one question made yes: see below) the level is
//                                    "installed": no item, no row; Settings has Reload
//   as the desktop app               (its user agent's word) no item
//   Settings, and the page of ways   the same example, the same steps, from the same component
//
//   node improve.mjs <port>
//
// Environment: as front.mjs (PSIBASE_HOST, PSIBASE_SCHEME, PLAYWRIGHT_CORE, CHROME, NODE_EXTRA_CA_CERTS), and SHOTS (a
// directory for the pictures; default /tmp/home-dock/improve). The chain must have sign-up open (the development
// provider). Prints `ok` / `FAIL` a line a check and a count last; exits 1 if any failed. It changes nothing of the
// chain but the account it makes. NOT RUN IN SAFARI, FIREFOX, OR ON A PHONE: Chromium is told it is each of them.
import fs from "node:fs";
import { createRequire } from "node:module";
import os from "node:os";
import path from "node:path";

const pwHome = process.env.PLAYWRIGHT_CORE ?? path.join(os.homedir(), "agents/psibase-page-load/tools/page-load");
const { chromium } = createRequire(path.join(pwHome, "package.json"))("playwright-core");

const port = process.argv[2];
if (!/^\d+$/.test(port ?? "")) {
    console.error("usage: node improve.mjs <port>   (there is no default port)");
    process.exit(2);
}
const HOST = process.env.PSIBASE_HOST ?? "psibase.localhost";
const SCHEME = process.env.PSIBASE_SCHEME ?? "https";
const root = `${HOST}:${port}`;
const HOME = `${SCHEME}://home.${root}`;
const SHOTS = process.env.SHOTS ?? "/tmp/home-dock/improve";
fs.mkdirSync(SHOTS, { recursive: true });
const exe =
    process.env.CHROME ??
    path.join(os.homedir(), "Library/Caches/ms-playwright/chromium-1255/chrome-mac-arm64", "Google Chrome for Testing.app/Contents/MacOS/Google Chrome for Testing");
const rand = () => Array.from({ length: 6 }, () => String.fromCharCode(97 + Math.floor(Math.random() * 26))).join("");
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const T = 60000;

let passed = 0;
let failed = 0;
const hold = (ok, what, seen = "") => {
    if (ok) passed++;
    else failed++;
    console.log(`${ok ? "ok  " : "FAIL"} ${what}${ok || seen === "" ? "" : `  [${typeof seen === "string" ? seen : JSON.stringify(seen)}]`}`);
    return ok;
};

const UA = {
    iphone: "Mozilla/5.0 (iPhone; CPU iPhone OS 18_1 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.1 Mobile/15E148 Safari/604.1",
    macSafari: "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.1 Safari/605.1.15",
    android: "Mozilla/5.0 (Linux; Android 14; Pixel 8) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Mobile Safari/537.36",
    firefox: "Mozilla/5.0 (Macintosh; Intel Mac OS X 10.15; rv:133.0) Gecko/20100101 Firefox/133.0",
};

const browser = await chromium.launch({ executablePath: exe, headless: true });
const context = await browser.newContext({ viewport: { width: 1280, height: 900 } });
const page = await context.newPage();
const errors = [];
page.on("pageerror", (e) => errors.push(e.message.slice(0, 200)));
const cdp = await context.newCDPSession(page);
await cdp.send("WebAuthn.enable");
await cdp.send("WebAuthn.addVirtualAuthenticator", {
    options: { protocol: "ctap2", ctap2Version: "ctap2_1", transport: "internal", hasResidentKey: true, hasUserVerification: true, isUserVerified: true, hasPrf: true, hasLargeBlob: true, automaticPresenceSimulation: true },
});
const REAL_UA = await page.evaluate(() => navigator.userAgent);
// THE INSTALLED APP'S WINDOW cannot be had from a headless browser, and the DevTools protocol does not emulate
// `display-mode` here: while `__walk_display` is set in the dock's storage, the browser's answer to the one question
// the dock asks, `matchMedia("(display-mode: standalone)")`, is made yes.
await context.addInitScript(() => {
    let on = false;
    try {
        on = localStorage.getItem("__walk_display") === "standalone";
    } catch {
        // (A document with no storage.)
    }
    if (!on) return;
    const ask = window.matchMedia.bind(window);
    window.matchMedia = (query) => {
        const real = ask(query);
        if (query !== "(display-mode: standalone)") return real;
        return { matches: true, media: query, onchange: null, addEventListener() {}, removeEventListener() {}, addListener() {}, removeListener() {}, dispatchEvent: () => false };
    };
});
const visible = (loc) => loc.first().isVisible().catch(() => false);
// (A picture is taken with what moves held at its start: a ring that pulses is then in it, whole.)
const shot = (name, loc) => (loc ?? page).screenshot({ path: path.join(SHOTS, `${name}.png`), animations: "disabled" }).catch((e) => console.log(`     (no picture ${name}: ${e.message.split("\n")[0]})`));

/** Sign-up through Home with the development provider. Ends at Home, signed in. (As front.mjs.) */
const signUp = async (name) => {
    await page.locator('#welcome button[data-do="sign-in"]').click({ timeout: T });
    await page.waitForURL((u) => u.host === `supervisor.${root}`, { timeout: T });
    await sleep(800);
    const end = Date.now() + 150000;
    let started = false, how = false, named = false, kept = false, continued = 0;
    for (;;) {
        if (Date.now() > end) throw new Error(`the sign-up did not end; at ${page.url()}`);
        const host = new URL(page.url()).host;
        if (host === `home.${root}` && named) break;
        const signup = host.startsWith("x-signup.");
        const go = page.locator("button.si-btn", { hasText: `Continue as ${name}` });
        if (host === `supervisor.${root}` && named && continued < 3 && (await visible(go))) {
            await go.click().catch(() => {});
            continued++;
        } else if (!started && !signup && (await visible(page.locator("#view-welcome:not([hidden]) #start-providers button")))) {
            await page.locator("#start-providers button >> nth=0").click();
            started = true;
            await sleep(800);
        } else if (!how && signup && (await visible(page.locator("#providers button")))) {
            await page.locator("#providers button >> nth=0").click();
            how = true;
            await sleep(800);
        } else if (!named && signup && (await visible(page.locator("#form:not([hidden]) #create")))) {
            if ((await page.inputValue("#name")) !== name) await page.fill("#name", name);
            await page.waitForSelector("#create:not([disabled])", { timeout: T });
            await page.locator("#create").click();
            named = true;
            await sleep(1200);
        } else if (!kept && (await visible(page.locator("#fb-keep:not([hidden]) #fb-kept")))) {
            await page.click("#fb-kept");
            kept = true;
        }
        await sleep(300);
    }
    await sleep(1500);
};

/**
 * Tells the browser what it is, and loads the dock again. `ua`: a user agent (default: the browser's own); `touch`:
 * touch points; `scheme`, `reduced`, `display`: what the device prefers and how the window is shown.
 */
const become = async ({ width = 1280, height = 900, ua = REAL_UA, touch = 0, scheme = "light", reduced = false, display = "browser", at = "/" } = {}) => {
    await cdp.send("Emulation.setUserAgentOverride", { userAgent: ua });
    await cdp.send("Emulation.setTouchEmulationEnabled", { enabled: touch > 0, maxTouchPoints: Math.max(touch, 1) });
    await page.setViewportSize({ width, height });
    await cdp.send("Emulation.setEmulatedMedia", {
        features: [
            { name: "prefers-color-scheme", value: scheme },
            { name: "prefers-reduced-motion", value: reduced ? "reduce" : "no-preference" },
        ],
    });
    if (new URL(page.url()).host === `home.${root}`) await page.evaluate((display) => (display === "standalone" ? localStorage.setItem("__walk_display", display) : localStorage.removeItem("__walk_display")), display);
    await page.goto(`${HOME}${at}`);
    if (at === "/") {
        await page.waitForFunction(() => !!window.__home_pwa && document.body.dataset.signed === "in" && !!document.querySelector("#me .avatar"), null, { timeout: T });
        await sleep(400);
    }
};
const pwa = () => page.evaluate(() => ({ way: window.__home_pwa.way, level: window.__home_pwa.level, improve: window.__home_pwa.improve, sheet: window.__home_pwa.sheet, standalone: window.__home_pwa.standalone }));

/** What the bar holds and where: the item, and whether it touches a part of the bar or leaves the window. */
const bar = () =>
    page.evaluate(() => {
        const up = document.getElementById("up");
        const shown = !!up && !up.hidden && getComputedStyle(up).display !== "none";
        const box = (el) => {
            const r = el.getBoundingClientRect();
            return { left: r.left, right: r.right, top: r.top, bottom: r.bottom, width: r.width };
        };
        const parts = [...document.querySelectorAll("#top .l, #top .slash, #here, #top .r")].filter((part) => part.offsetParent !== null).map((part) => ({ id: part.id || part.className, ...box(part) }));
        if (!shown) return { shown, parts };
        const mine = box(up);
        const touches = parts.filter((part) => mine.left < part.right && part.left < mine.right).map((part) => part.id);
        const top = box(document.getElementById("top"));
        const style = getComputedStyle(up);
        return {
            shown,
            mode: up.dataset.mode,
            mine,
            touches,
            inside: mine.left >= 0 && mine.right <= innerWidth && mine.top >= top.top && mine.bottom <= top.bottom,
            offCentre: Math.abs((mine.left + mine.right) / 2 - innerWidth / 2),
            name: up.getAttribute("aria-label"),
            words: up.querySelector("span") && getComputedStyle(up.querySelector("span")).display !== "none" ? up.querySelector("span").textContent : "",
            glyph: !!up.querySelector("svg.tri"),
            fill: style.backgroundColor,
            colour: style.color,
            dim: getComputedStyle(document.body).getPropertyValue("--dim").trim(),
        };
    });
/** Nothing is wider than the window: the page itself, and everything in the open sheet. */
const overflow = () =>
    page.evaluate(() => {
        const wide = [];
        if (document.documentElement.scrollWidth > innerWidth) wide.push(`document ${document.documentElement.scrollWidth}`);
        const room = document.querySelector("#improve[open] .up-room");
        if (room) {
            if (room.scrollWidth > room.clientWidth) wide.push(`sheet ${room.scrollWidth}>${room.clientWidth}`);
            for (const el of room.querySelectorAll("*")) {
                const r = el.getBoundingClientRect();
                // (A ring around an entry is drawn over the edge of a drawn device, which cuts it: not counted.)
                if (r.width && (r.left < -0.5 || r.right > innerWidth + 0.5) && !el.closest(".x-phone, .x-desk")) wide.push(`${el.tagName}.${el.className} ${Math.round(r.left)}..${Math.round(r.right)}`);
            }
        }
        return wide;
    });
/** What the open sheet says. */
const sheet = () =>
    page.evaluate(() => {
        const d = document.getElementById("improve");
        if (!d?.open) return null;
        const text = (sel) => d.querySelector(sel)?.textContent ?? null;
        const x = d.querySelector(".x");
        const stage = x?.querySelector(".x-stage");
        const r = d.querySelector(".up").getBoundingClientRect();
        return {
            head: text("#improve-head"),
            here: text("#improve-here"),
            cards: [...d.querySelectorAll(".up-card h3")].map((h) => h.textContent),
            tag: text("#improve-installed .up-tag"),
            gains: [...d.querySelectorAll("#improve-installed > ul > li")].map((li) => li.textContent),
            modes: [...d.querySelectorAll(".up-mode")].map((m) => ({ id: m.dataset.mode, title: m.querySelector("b").textContent, unbuilt: m.querySelector("i")?.textContent ?? null })),
            build: d.querySelector("#improve-build")?.getAttribute("href") ?? null,
            buildWords: text("#improve-build"),
            elsewhere: text("#improve-elsewhere"),
            focusInside: d.contains(document.activeElement),
            focusOn: document.activeElement?.className || document.activeElement?.id || document.activeElement?.tagName,
            top: Math.round(r.top),
            barBottom: Math.round(document.getElementById("top").getBoundingClientRect().bottom),
            ground: getComputedStyle(d.querySelector(".up")).backgroundColor,
            card: getComputedStyle(d.querySelector(".up-card")).backgroundColor,
            ink: getComputedStyle(d.querySelector(".up")).color,
            example: x && {
                way: x.dataset.way,
                title: x.querySelector(".x-head")?.textContent ?? null,
                plain: x.querySelector(".x-plain")?.textContent ?? null,
                steps: [...x.querySelectorAll(".x-steps li")].map((li) => li.textContent),
                on: [...x.querySelectorAll(".x-steps li")].map((li) => li.classList.contains("on")),
                current: [...x.querySelectorAll(".x-steps li")].map((li) => li.getAttribute("aria-current") === "step"),
                at: stage ? Number(stage.dataset.at) : null,
                role: stage?.getAttribute("role") ?? null,
                label: stage?.getAttribute("aria-label") ?? null,
                frame: stage?.dataset.frame ?? null,
                scenes: stage ? [...stage.children].map((s) => Number(getComputedStyle(s).opacity)) : [],
                numbers: stage ? [...stage.querySelectorAll(".x-n")].map((n) => (getComputedStyle(n).display === "none" ? null : n.textContent)) : [],
                rings: x.querySelectorAll(".x-ring").length,
                ringMoves: [...x.querySelectorAll(".x-ring")].some((ring) => getComputedStyle(ring).animationName !== "none"),
                images: x.querySelectorAll("img, picture, video, canvas").length,
                button: x.querySelector(".x-btn")?.textContent ?? null,
            },
        };
    });
/** Opens the sheet as a person does at this width: the bar's item, or the network's button and the panel's first row. */
const openSheet = async () => {
    if ((await pwa()).improve === "row") {
        await page.click("#net");
        await page.waitForSelector("#panel-net.open #pwa-improve", { timeout: 5000 });
        await sleep(250);
        await page.click("#pwa-improve");
    } else await page.click("#up");
    await page.waitForFunction(() => window.__home_pwa.sheet && !!document.querySelector("#improve .up-card"), null, { timeout: 5000 });
    await sleep(350);
};
const closeSheet = async () => {
    if (!(await pwa()).sheet) return;
    await page.keyboard.press("Escape");
    await page.waitForFunction(() => !window.__home_pwa.sheet, null, { timeout: 5000 });
};
/** The browser offers its install question (a headless one never does): the event, with a `prompt` that counts its calls. */
const offerInstall = (outcome = "accepted") =>
    page.evaluate((outcome) => {
        window.__asked = 0;
        const event = new Event("beforeinstallprompt", { cancelable: true });
        event.prompt = async () => void window.__asked++;
        event.userChoice = Promise.resolve({ outcome });
        window.dispatchEvent(event);
        return event.defaultPrevented;
    }, outcome);
const lum = (rgb) => {
    const [r, g, b] = rgb.match(/[\d.]+/g).map(Number);
    return (0.2126 * r + 0.7152 * g + 0.0722 * b) / 255;
};
const same = (a, b) => JSON.stringify(a) === JSON.stringify(b);

try {
    // ----------------------------------------------------------------- signed out
    await page.goto(`${HOME}/`);
    await page.waitForSelector('#welcome button[data-do="sign-in"]', { timeout: T });
    await sleep(500);
    {
        const b = await bar();
        hold(!b.shown, "signed out: nothing is offered in the bar", b);
    }
    const name = `imp${rand()}`;
    await signUp(name);
    console.log(`signed up as ${name}`);

    // ----------------------------------------------------------------- three widths, two schemes
    const grounds = {};
    for (const scheme of ["light", "dark"])
        for (const width of [1280, 701, 390]) {
            const tag = `${width} ${scheme}`;
            await become({ width, height: width === 390 ? 844 : 900, scheme });
            const state = await pwa();
            const narrow = width <= 700;
            hold(state.level === "web" && state.improve === (narrow ? "row" : "bar"), `${tag}: a tab of a browser is the level web, and the offer is ${narrow ? "the panel's row" : "the bar's item"}`, state);
            hold(same(await overflow(), []), `${tag}: nothing is wider than the window`, await overflow());
            const b = await bar();
            if (!narrow) {
                hold(b.shown && b.glyph && b.name === "Improve your experience", `${tag}: the bar has the item: a triangle, and its name for a reader`, b);
                hold(b.shown && b.touches.length === 0 && b.inside, `${tag}: the item touches nothing in the bar and is inside it`, b);
                hold(b.shown && b.offCentre <= 1, `${tag}: it is at the bar's centre`, b.offCentre);
                hold(b.shown && b.fill === "rgba(0, 0, 0, 0)", `${tag}: it has no ground of its own, in the bar's muted colour`, [b.fill, b.colour]);
                if (width === 1280) hold(b.mode === "full" && b.words === "Improve your experience", `${tag}: with its words`, b);
                await shot(`bar-${width}-${scheme}`, page.locator("#top"));
            } else {
                hold(!b.shown, `${tag}: the bar has no item`, b);
                await page.click("#net");
                await page.waitForSelector("#panel-net.open", { timeout: 5000 });
                await sleep(300);
                const row = await page.evaluate(() => {
                    const panel = document.getElementById("panel-net");
                    const first = panel.firstElementChild;
                    const head = panel.querySelector(".head");
                    const other = [...panel.querySelectorAll("button.item, a.item")].find((item) => item.id !== "pwa-improve" && item.offsetParent !== null);
                    return {
                        first: first?.id,
                        text: first?.textContent,
                        tag: first?.tagName,
                        height: first?.getBoundingClientRect().height,
                        beforeHead: !!head && !!(first.compareDocumentPosition(head) & Node.DOCUMENT_POSITION_FOLLOWING),
                        headText: head?.textContent,
                        glyph: !!first?.querySelector("svg.tri"),
                        chevron: first?.lastElementChild?.textContent,
                        buttonsInside: first?.querySelectorAll("button, a").length,
                        otherHeight: other?.getBoundingClientRect().height ?? null,
                        rowsMin: parseFloat(getComputedStyle(first).minHeight),
                    };
                });
                hold(row.first === "pwa-improve" && row.beforeHead && /favourites/i.test(row.headText ?? ""), `${tag}: the panel's first row is the offer, above Favourites`, row);
                hold(row.tag === "BUTTON" && row.glyph && /^Improve your experience›$/.test(row.text) && row.buttonsInside === 0, `${tag}: one ordinary row: the triangle, the words, a chevron; no heading, no buttons in it`, row);
                hold(row.height === row.rowsMin && (row.otherHeight === null || row.otherHeight === row.height), `${tag}: as high as any row of the panel (${row.height})`, row);
                await shot(`panel-${width}-${scheme}`);
                await page.keyboard.press("Escape");
                await sleep(250);
            }

            await openSheet();
            const s = await sheet();
            hold(!!s && s.head === "Improve your experience" && /^You are here: Web, a browser tab\./.test(s.here), `${tag}: the sheet opens and says where the person is`, s && [s.head, s.here]);
            hold(same(s.cards, ["Installed app (PWA)", "Desktop app"]) && s.tag === "Next step", `${tag}: two cards, the installed app marked as the next step`, [s.cards, s.tag]);
            hold(
                s.gains.length === 3 && /^Remembers your settings/.test(s.gains[0]) && /still need it today/.test(s.gains[2]) && !/works? offline/i.test(s.gains.join(" ")),
                `${tag}: three gains, what it remembers first, offline as it is built`,
                s.gains,
            );
            hold(
                same(s.modes.map((m) => [m.id, m.title, m.unbuilt]), [["light", "Light", null], ["state", "Full State", "Not built into the app yet."], ["full", "Full Validator", null]]),
                `${tag}: the desktop app's three modes, Full State marked as not built`,
                s.modes,
            );
            if (narrow) hold(s.build === null && /^On a computer\. /.test(s.elsewhere ?? ""), `${tag}: the desktop card has no press, and says "On a computer."`, [s.build, s.elsewhere]);
            else hold(s.build === "/ways.html#way-build" && s.buildWords === "How to build it" && s.elsewhere === null, `${tag}: the desktop card's press leads to how it is built`, [s.build, s.buildWords]);
            hold(s.top >= s.barBottom, `${tag}: the sheet is under the bar (it drops from there)`, [s.top, s.barBottom]);
            hold(s.focusInside, `${tag}: the keyboard is in the sheet`, s.focusOn);
            // (The keyboard stays inside it: Tab, more times than it has places to go.)
            let escaped = "";
            for (let i = 0; i < 12 && !escaped; i++) {
                await page.keyboard.press("Tab");
                escaped = await page.evaluate(() => (document.getElementById("improve").contains(document.activeElement) || document.activeElement === document.body ? "" : document.activeElement.id || document.activeElement.tagName));
            }
            hold(!escaped, `${tag}: Tab never leaves the sheet`, escaped);
            hold(same(await overflow(), []), `${tag}: nothing in the open sheet is wider than the window`, await overflow());
            grounds[tag] = s.ground;
            hold(scheme === "light" ? lum(s.ground) > 0.8 && lum(s.ink) < 0.3 : lum(s.ground) < 0.2 && lum(s.ink) > 0.7, `${tag}: the sheet is in the ${scheme} palette`, [s.ground, s.card, s.ink]);
            await shot(`sheet-${width}-${scheme}`);
            await page.keyboard.press("Escape");
            await sleep(300);
            const after = await page.evaluate(() => ({ open: window.__home_pwa.sheet, focus: document.activeElement?.id }));
            hold(!after.open && after.focus === (narrow ? "net" : "up"), `${tag}: Escape closes it, and the keyboard is back where it came from`, after);
            await openSheet();
            await page.click("#improve .up-done");
            await sleep(300);
            hold(!(await pwa()).sheet, `${tag}: Done closes it`);
        }

    // ----------------------------------------------------------------- the bar's item never touches the bar's own
    await become({ width: 701 });
    {
        const widths = [];
        for (let width = 701; width <= 1280; width += 53) {
            await page.setViewportSize({ width, height: 900 });
            await sleep(180);
            const b = await bar();
            if (!b.shown || b.touches.length || !b.inside) widths.push([width, b]);
        }
        hold(widths.length === 0, "from 701 to 1280 px wide the item is there, inside the bar, touching nothing", widths);
        await page.setViewportSize({ width: 701, height: 900 });
        await sleep(200);
        // (A long name in the bar's left part, as an app with a long name in front would put there.)
        await page.evaluate(() => (document.querySelector("#here b").textContent = "An app with a rather long name here"));
        await sleep(300);
        const squeezed = await bar();
        hold(squeezed.shown && squeezed.mode === "glyph" && squeezed.words === "" && squeezed.name === "Improve your experience", "701 px with no room for the words: the words go, the glyph stays, under the same name", squeezed);
        hold(squeezed.shown && squeezed.touches.length === 0 && squeezed.inside, "and it still touches nothing", squeezed);
        await shot("bar-701-squeezed", page.locator("#top"));
        await page.evaluate(() => (document.querySelector("#here b").textContent = "An app whose name is so long that it leaves the bar no room at all for anything else, not even a glyph of thirty-two pixels"));
        await sleep(300);
        const none = await bar();
        hold(!none.shown || (none.touches.length === 0 && none.inside), "with no room at all it is not there rather than over something", none);
    }

    // ----------------------------------------------------------------- the example for each browser and device
    const examples = {};
    const example = async (label, options, expect) => {
        await become(options);
        if (options.offer) hold(await offerInstall(), `${label}: the browser's own question is held back (its banner is not shown)`);
        await openSheet();
        const s = await sheet();
        const x = s.example;
        examples[label] = x;
        hold(!!x && x.way === expect.way, `${label}: the example is "${expect.way}"`, x && x.way);
        hold(x.title === expect.title, `${label}: it is called "${expect.title}"`, x.title);
        if (expect.steps) {
            hold(x.steps.length === 3 && expect.steps.every((re, i) => re.test(x.steps[i])), `${label}: its three steps, in the browser's own names`, x.steps);
            hold(x.scenes.length === 3 && x.frame === expect.frame && x.images === 0 && x.rings >= 2, `${label}: three scenes drawn as a ${expect.frame === "phone" ? "phone" : "computer"}, from no picture file, with where to press ringed`, [x.scenes, x.frame, x.images, x.rings]);
            hold(x.role === "img" && x.label === x.steps.join(" "), `${label}: to a reader the stage is one picture whose text is the steps`, [x.role, x.label]);
            hold(x.scenes.filter((o) => o > 0.5).length === 1 && x.on.filter(Boolean).length === 1 && x.on.indexOf(true) === x.at && same(x.on, x.current), `${label}: one scene is shown, and its step is the one marked (also for a reader)`, x);
            // It goes on to the next scene by itself, and the mark follows.
            const was = x.at;
            await page.waitForFunction((was) => Number(document.querySelector("#improve .x-stage").dataset.at) !== was, was, { timeout: 6000 }).catch(() => {});
            await sleep(500);
            const next = (await sheet()).example;
            hold(next.at === (was + 1) % 3 && next.on.indexOf(true) === next.at && next.scenes.filter((o) => o > 0.5).length === 1 && next.scenes[next.at] > 0.5, `${label}: the scenes cycle and the marked step follows`, [was, next.at, next.on, next.scenes]);
        } else {
            hold(x.steps.length === 0 && x.scenes.length === 0 && x.button === null && expect.plain.test(x.plain ?? ""), `${label}: a plain statement: no picture, no steps, no button`, x);
        }
        hold(expect.button ? expect.button.test(x.button ?? "") : x.button === null, expect.button ? `${label}: one button, "${x.button}"` : `${label}: no button that could not install`, x.button);
        hold(same(await overflow(), []), `${label}: nothing is wider than the window`, await overflow());
        // (The picture: with the first scene on.)
        await page.waitForFunction(() => !document.querySelector("#improve .x-stage") || document.querySelector("#improve .x-stage").dataset.at === "0", null, { timeout: 8000 }).catch(() => {});
        await sleep(450);
        await shot(`example-${label}`, page.locator("#improve-installed"));
        return s;
    };

    await example(
        "iphone-safari",
        { width: 390, height: 844, ua: UA.iphone, touch: 5 },
        { way: "ios", title: "How to install: On this iPhone, in Safari", frame: "phone", steps: [/^Tap the Share button\.$/, /^Choose “Add to Home Screen”\.$/, /from your Home Screen and sign in once, with the same passkey\.$/] },
    );
    await shot("sheet-iphone-390-light");
    {
        // THE SAME EXAMPLE IN SETTINGS: one component, the same steps.
        await closeSheet();
        await page.click("#me");
        await page.waitForSelector("#panel-me.open", { timeout: 5000 });
        await page.locator('#panel-me [data-do="me-settings"]').click();
        await page.waitForSelector("#panel-me #pwa-install", { timeout: 5000 });
        const before = await page.evaluate(() => ({ expanded: document.getElementById("pwa-install").getAttribute("aria-expanded"), text: document.getElementById("pwa-install").textContent, shown: !!document.querySelector("#panel-me .x") }));
        await page.click("#pwa-install");
        await page.waitForSelector("#panel-me .x", { timeout: 5000 });
        await sleep(300);
        const inSettings = await page.evaluate(() => {
            const x = document.querySelector("#panel-me .x");
            return { way: x.dataset.way, steps: [...x.querySelectorAll(".x-steps li")].map((li) => li.textContent), expanded: document.getElementById("pwa-install").getAttribute("aria-expanded"), loose: document.querySelectorAll("#panel-me .pwa-steps").length };
        });
        hold(before.expanded === "false" && !before.shown && /^Install /.test(before.text), "Settings (as an iPhone): a row \"Install <network>\", closed at first", before);
        hold(inSettings.way === "ios" && same(inSettings.steps, examples["iphone-safari"].steps) && inSettings.expanded === "true" && inSettings.loose === 0, "Settings: the row opens the same example with the same steps (one component; no list of steps of its own)", inSettings);
        hold(same(await overflow(), []), "Settings with the example open: nothing is wider than the window", await overflow());
        await shot("settings-iphone-390-light");
        await page.keyboard.press("Escape");
        await sleep(250);
    }
    await example(
        "mac-safari",
        { width: 1280, ua: UA.macSafari },
        { way: "mac-safari", title: "How to install: On this Mac, in Safari", frame: "desk", steps: [/^Open Safari’s File menu\.$/, /^Choose “Add to Dock”\.$/, /from the Dock and sign in once, with the same passkey\.$/] },
    );
    await example("android-not-offered", { width: 412, height: 915, ua: UA.android, touch: 5 }, { way: "unoffered", title: "This browser has not offered to install it", plain: /may be installed already.*browser’s menu/ });
    await example(
        "android-chrome",
        { width: 412, height: 915, ua: UA.android, touch: 5, offer: true },
        { way: "android", title: "How to install: On this phone, in Chrome", frame: "phone", button: /^Install \S+/, steps: [/^Press “Install .*” below \(or the ⋮ menu, “Install app”\)\.$/, /^Say “Install” when Chrome asks\.$/, /from your home screen\.$/] },
    ).catch(async (e) => hold(false, `android-chrome: ${e.message.split("\n")[0]}`));
    await example("firefox", { width: 1280, ua: UA.firefox }, { way: "cannot", title: "This browser cannot install it", plain: /^Firefox on a computer does not install a web app like this one\..*works here as a tab\..*Safari, Chrome or Edge\.$/ });
    {
        const settings = await page.evaluate(() => window.__home_pwa.way);
        await closeSheet();
        await page.click("#me");
        await page.waitForSelector("#panel-me.open", { timeout: 5000 });
        await page.locator('#panel-me [data-do="me-settings"]').click();
        await sleep(300);
        hold(settings === "cannot" && !(await visible(page.locator("#panel-me #pwa-install"))), "Settings (as Firefox): no row that could install nothing");
        await page.keyboard.press("Escape");
    }
    await example("chromium-not-offered", { width: 1280 }, { way: "unoffered", title: "This browser has not offered to install it", plain: /may be installed already.*may not allow it here/ });
    {
        const s = await example(
            "chromium-desktop",
            { width: 1280, offer: true },
            { way: "prompt", title: "How to install: In this browser", frame: "desk", button: /^Install \S+/, steps: [/^Press “Install .*” below\.$/, /^Say “Install” when the browser asks\.$/, /opens in a window of its own, signed in as you are now\.$/] },
        );
        await shot("sheet-chromium-1280-light");
        hold(s.example.steps[0].includes(`“${s.example.button}”`), "chromium-desktop: the first step names the very button under it", [s.example.steps[0], s.example.button]);
        hold((await page.evaluate(() => window.__asked)) === 0, "chromium-desktop: the browser is asked nothing before the press");
        await page.click("#improve .x-btn");
        await sleep(500);
        hold((await page.evaluate(() => window.__asked)) === 1, "chromium-desktop: the button calls the browser's own prompt(), once", await page.evaluate(() => window.__asked));
        const used = (await sheet()).example;
        hold(used.way === "unoffered" && used.button === null, "and a question that was asked is not offered again (the browser gives it once)", used);
        // The browser says it was installed.
        await page.evaluate(() => window.dispatchEvent(new Event("appinstalled")));
        await sleep(400);
        const done = await sheet();
        const state = await pwa();
        hold(done.example.way === "installed" && /is installed on this device/.test(done.example.plain ?? "") && done.tag === null, "installed from this tab: the sheet says so, and no longer calls it the next step", [done.example, done.tag]);
        hold(state.level === "installed" && state.improve === null && !(await bar()).shown, "and the bar's item is gone", state);
        await shot("example-installed", page.locator("#improve-installed"));
        await closeSheet();
    }
    {
        // The same button in Settings asks the same question.
        await become({ width: 1280 });
        await offerInstall("dismissed");
        await page.click("#me");
        await page.waitForSelector("#panel-me.open", { timeout: 5000 });
        await page.locator('#panel-me [data-do="me-settings"]').click();
        await page.waitForSelector("#panel-me #pwa-install", { timeout: 5000 });
        await page.click("#pwa-install");
        await page.waitForSelector("#panel-me .x .x-btn", { timeout: 5000 });
        await sleep(300);
        const out = await page.evaluate(() => {
            const panel = document.getElementById("panel-me").getBoundingClientRect();
            return [...document.querySelectorAll("#panel-me .x, #panel-me .x *")]
                .filter((el) => !el.closest(".x-desk, .x-phone") || el.matches(".x-desk, .x-phone"))
                .filter((el) => {
                    const r = el.getBoundingClientRect();
                    return r.width > 0 && (r.left < panel.left - 0.5 || r.right > panel.right + 0.5);
                })
                .map((el) => `${el.tagName}.${el.className} ${Math.round(el.getBoundingClientRect().left)}..${Math.round(el.getBoundingClientRect().right)} of ${Math.round(panel.left)}..${Math.round(panel.right)}`);
        });
        hold(out.length === 0, "Settings (desktop Chromium that offered): the example fits the account's panel", out);
        await shot("settings-chromium-1280-light");
        await page.click("#panel-me .x .x-btn");
        await sleep(500);
        hold((await page.evaluate(() => window.__asked)) === 1, "Settings: its button calls the browser's prompt() too", await page.evaluate(() => window.__asked));
        hold((await pwa()).level === "web" && (await bar()).shown, "a person who said no to the browser is still on the web, and the item stays");
        await page.keyboard.press("Escape");
    }

    // ----------------------------------------------------------------- reduced motion
    for (const [label, options] of [["iphone", { width: 390, height: 1500, ua: UA.iphone, touch: 5, reduced: true }], ["mac-safari", { width: 1280, height: 1100, ua: UA.macSafari, reduced: true, scheme: "dark" }]]) {
        await become(options);
        await openSheet();
        const first = (await sheet()).example;
        await sleep(2 * 2200 + 600);
        const later = (await sheet()).example;
        hold(first.scenes.every((o) => o === 1) && same(first.numbers, ["1", "2", "3"]), `reduced motion (${label}): the three scenes are stills, all shown, numbered 1 2 3`, [first.scenes, first.numbers]);
        hold(first.at === 0 && later.at === 0 && !later.ringMoves, `reduced motion (${label}): nothing cycles and no ring pulses`, [first.at, later.at, later.ringMoves]);
        hold(same(await overflow(), []), `reduced motion (${label}): nothing is wider than the window`, await overflow());
        await shot(`reduced-${label}`, page.locator("#improve-installed"));
        await closeSheet();
    }

    // ----------------------------------------------------------------- the installed app, and the desktop app
    for (const width of [1280, 390]) {
        await become({ width, height: width === 390 ? 844 : 900, display: "standalone" });
        const state = await pwa();
        hold(state.standalone && state.level === "installed" && state.improve === null && state.way === "installed", `standalone display-mode, ${width}: the level is "installed" and nothing is offered`, state);
        hold(!(await bar()).shown, `standalone, ${width}: the bar has no item`);
        await page.click("#net");
        await page.waitForSelector("#panel-net.open", { timeout: 5000 });
        await sleep(300);
        const panel = await page.evaluate(() => ({ row: !!document.getElementById("pwa-improve"), level: !!document.getElementById("pwa-level"), first: document.getElementById("panel-net").firstElementChild?.className }));
        hold(!panel.row && !panel.level && panel.first === "head", `standalone, ${width}: the network's panel begins with Favourites`, panel);
        await page.keyboard.press("Escape");
        await sleep(200);
        if (width === 1280) {
            await page.click("#me");
            await page.waitForSelector("#panel-me.open", { timeout: 5000 });
            await page.locator('#panel-me [data-do="me-settings"]').click();
            await sleep(300);
            hold((await visible(page.locator("#panel-me #pwa-reload"))) && !(await visible(page.locator("#panel-me #pwa-install"))), "standalone: Settings has Reload and no row to install");
            await page.keyboard.press("Escape");
        }
    }
    for (const [mode, level] of [["light", "light"], ["full", "full"]]) {
        await become({ width: 1280, ua: `${UA.macSafari} psibrowser/0.1.0 (${mode})` });
        const state = await pwa();
        hold(state.level === level && state.improve === null && !(await bar()).shown, `as the desktop app in ${mode} mode: nothing is offered`, state);
    }

    // ----------------------------------------------------------------- what is gone
    await become({ width: 1280 });
    {
        // (The bar stays in sight over the sheet. A press on it is a press beside the sheet: it closes the sheet and does nothing else.)
        await openSheet();
        const net = await page.evaluate(() => {
            const r = document.getElementById("net").getBoundingClientRect();
            return [r.left + r.width / 2, r.top + r.height / 2];
        });
        await page.mouse.click(net[0], net[1]);
        await sleep(300);
        const after = await page.evaluate(() => ({ sheet: window.__home_pwa.sheet, panel: document.body.dataset.panel ?? null }));
        hold(!after.sheet && after.panel === null, "a press on the bar while the sheet is open closes the sheet, and opens nothing", after);
    }
    {
        const gone = await page.evaluate(() => ({
            card: !!document.getElementById("pwa-card"),
            level: !!document.getElementById("pwa-level"),
            notNow: [...document.querySelectorAll("#desktop button")].some((b) => b.textContent.trim() === "Not now"),
            kept: localStorage.getItem("home.pwa.v1"),
            hooks: ["later", "card"].filter((name) => name in window.__home_pwa),
        }));
        hold(!gone.card && !gone.level && !gone.notNow && gone.kept === null && gone.hooks.length === 0, "the landing page has no invitation card, the panel no level block, and nothing is kept about a \"Not now\"", gone);
    }

    // ----------------------------------------------------------------- the page of ways
    for (const [label, options, way] of [
        ["1280, desktop Chromium", { width: 1280, at: "/ways.html" }, "unoffered"],
        ["390 dark, as an iPhone", { width: 390, height: 844, ua: UA.iphone, touch: 5, scheme: "dark", at: "/ways.html" }, "ios"],
        ["701, as a Mac's Safari", { width: 701, ua: UA.macSafari, at: "/ways.html" }, "mac-safari"],
    ]) {
        await become(options);
        await page.waitForSelector("#way-app .w-mode", { timeout: T });
        await sleep(300);
        const w = await page.evaluate(() => ({
            cards: [...document.querySelectorAll(".w-cards > .w-card > h2")].map((h) => h.textContent),
            modes: [...document.querySelectorAll("#way-app .w-mode")].map((m) => [m.id, m.querySelector("h3").textContent, m.querySelector(".w-unbuilt")?.textContent ?? null, !!m.querySelector("pre")]),
            now: document.querySelector("[data-now]")?.id,
            next: document.querySelector("[data-next]")?.id,
            x: document.querySelector("#way-installed .x")?.dataset.way,
            steps: [...document.querySelectorAll("#way-installed .x .x-steps li")].map((li) => li.textContent),
            stepBox: (() => {
                const li = document.querySelector("#way-installed .x .x-steps li");
                return li ? getComputedStyle(li, "::before").position : null;
            })(),
            columns: [...document.querySelectorAll("thead th")].map((th) => th.textContent),
            note: document.querySelector(".w-note")?.textContent,
            build: !!document.getElementById("way-build"),
            wide: document.documentElement.scrollWidth > innerWidth,
            old: !!document.querySelector('a[href="/"].w-press'),
        }));
        hold(same(w.cards, ["Web", "Installed app (PWA)", "Desktop app"]), `ways (${label}): three cards: Web, Installed app (PWA), Desktop app`, w.cards);
        hold(
            same(w.modes, [["way-light", "Light", null, true], ["way-state", "Full State", "Not built into the app yet.", false], ["way-full", "Full Validator", null, true]]),
            `ways (${label}): the desktop app's card holds three modes; Full State is marked not built and has no way to start it`,
            w.modes,
        );
        hold(w.now === "way-web" && w.next === "way-installed", `ways (${label}): "You are here" on Web, the next step on the installed app`, [w.now, w.next]);
        hold(w.x === way && !w.old && (way === "unoffered" || (w.steps.length === 3 && w.stepBox === "static")), `ways (${label}): the installed card shows the same example ("${way}")`, [w.x, w.steps, w.stepBox]);
        hold(same(w.columns, ["Web", "Installed (PWA)", "Desktop app, Light", "Desktop app, Full Validator"]) && /Full State has no column/.test(w.note ?? "") && w.build, `ways (${label}): the table's columns are the levels, and it says why Full State has none`, [w.columns, w.note]);
        hold(!w.wide, `ways (${label}): nothing is wider than the window`);
        if (way === "ios") hold(same(w.steps, examples["iphone-safari"].steps), "ways: the steps are the sheet's, word for word", w.steps);
        await shot(`ways-${options.width}-${options.scheme ?? "light"}`);
    }
    {
        // "How to build it" leads to that part of the page.
        await become({ width: 1280 });
        await openSheet();
        await page.click("#improve-build");
        await page.waitForURL((u) => u.pathname === "/ways.html" && u.hash === "#way-build", { timeout: T });
        await page.waitForSelector("#way-build", { timeout: T });
        await sleep(400);
        const seen = await page.evaluate(() => {
            const r = document.getElementById("way-build").getBoundingClientRect();
            return { top: r.top, bottom: r.bottom, h: innerHeight, text: document.getElementById("way-build").textContent };
        });
        hold(seen.top >= 0 && seen.top < seen.h && /Build from source.*cargo build --release.*no download yet/s.test(seen.text), "\"How to build it\" opens the page of ways at how the desktop app is built, in sight", seen);
    }
    hold(errors.length === 0, "no page raised an error", errors.slice(0, 5));
} catch (e) {
    hold(false, `the walk stopped: ${e.message.split("\n").slice(0, 3).join(" | ")}`);
    await shot("stopped");
}

console.log(`${passed} held, ${failed} broken`);
await browser.close();
process.exit(failed ? 1 : 0);
