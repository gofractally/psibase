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
//   a Chromium that has not offered  the menu's path for that browser and version, drawn; and WHY, found by the page:
//                                    all in order (possible causes named), the manifest broken (a request answered
//                                    here), no worker (its file refused here); and under the steps THE BRANCH: "If
//                                    the menu says “Open in …” instead of “Install …”, it is already installed"
//   installed already, in a tab      (the browser's answer made here) NO INSTALL STEPS: "Already installed", how to
//                                    open it in that browser's labels, how it gets its new name, what is not the app;
//                                    the card and the row in Settings do not say "Install"; also when the browser
//                                    offered its question too; at 1280, 701 and 390 px in both schemes; and the
//                                    manifest the browser is sent names the app by its id as a whole address
//   the two cards                    as high as each other where they are side by side, their presses at the foot
//   the provider                     named with its host wherever the word is said
//   the network's name and logo      as its profile says (the chain must be branded: brand-psinet.sh), in the bar
//                                    and the sheet
//   the desktop app's download       the button for the platform the browser says it is, the file from the network's
//                                    Files (the chain must have one published: downloads/publish.sh), and THE FILE
//                                    DOWNLOADED HAS THE SHA-256 THE LIST NAMES; a platform with no build has no button
//
//   node improve.mjs <port>
//
// Environment: as front.mjs (PSIBASE_HOST, PSIBASE_SCHEME, PLAYWRIGHT_CORE, CHROME, NODE_EXTRA_CA_CERTS), and SHOTS (a
// directory for the pictures; default /tmp/home-dock/improve). The chain must have sign-up open (the development
// provider). Prints `ok` / `FAIL` a line a check and a count last; exits 1 if any failed. It changes nothing of the
// chain but the account it makes. NOT RUN IN SAFARI, FIREFOX, OR ON A PHONE: Chromium is told it is each of them.
import { createHash } from "node:crypto";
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
    macChrome: "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36",
    winChrome: "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36",
    winEdge: "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36 Edg/131.0.0.0",
    linuxChrome: "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36",
    samsung: "Mozilla/5.0 (Linux; Android 14; SAMSUNG SM-S921B) AppleWebKit/537.36 (KHTML, like Gecko) SamsungBrowser/26.0 Chrome/122.0.0.0 Mobile Safari/537.36",
};
/** What a Chromium says of itself in its structured word (`navigator.userAgentData`): the browser, the system, the processor. */
const told = (brand, version, platform, architecture, bitness = "64", mobile = false) => ({
    brands: [{ brand: "Chromium", version }, { brand, version }, { brand: "Not/A)Brand", version: "8" }],
    fullVersionList: [{ brand: "Chromium", version: `${version}.0.0.0` }, { brand, version: `${version}.0.0.0` }],
    platform,
    platformVersion: "15.0.0",
    architecture,
    bitness,
    model: "",
    mobile,
});
/** The network's root host: who "the provider" is. */
const NET = HOST;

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
    let related = null;
    try {
        on = localStorage.getItem("__walk_display") === "standalone";
        related = localStorage.getItem("__walk_related");
    } catch {
        // (A document with no storage.)
    }
    // INSTALLED ALREADY cannot be had from a headless browser either: while `__walk_related` is set, the browser's
    // answer to `getInstalledRelatedApps()` is made the one an installed dock gets.
    if (related === "installed") navigator.getInstalledRelatedApps = async () => [{ platform: "webapp", url: `${location.origin}/manifest.webmanifest`, id: `${location.origin}/` }];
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
const become = async ({ width = 1280, height = 900, ua = REAL_UA, meta, touch = 0, scheme = "light", reduced = false, display = "browser", related = null, at = "/" } = {}) => {
    await cdp.send("Emulation.setUserAgentOverride", { userAgent: ua, ...(meta ? { userAgentMetadata: meta } : {}) });
    await cdp.send("Emulation.setTouchEmulationEnabled", { enabled: touch > 0, maxTouchPoints: Math.max(touch, 1) });
    await page.setViewportSize({ width, height });
    await cdp.send("Emulation.setEmulatedMedia", {
        features: [
            { name: "prefers-color-scheme", value: scheme },
            { name: "prefers-reduced-motion", value: reduced ? "reduce" : "no-preference" },
        ],
    });
    if (new URL(page.url()).host === `home.${root}`)
        await page.evaluate(
            ([display, related]) => {
                if (display === "standalone") localStorage.setItem("__walk_display", display);
                else localStorage.removeItem("__walk_display");
                if (related) localStorage.setItem("__walk_related", related);
                else localStorage.removeItem("__walk_related");
            },
            [display, related],
        );
    await go(`${HOME}${at}`);
    if (at === "/") {
        await page.waitForFunction(() => !!window.__home_pwa && document.body.dataset.signed === "in" && !!document.querySelector("#me .avatar"), null, { timeout: T });
        await sleep(400);
    }
};
/** Goes to an address; once more if the browser gave the first try up (a page that loaded itself again under it). */
const go = (address) => page.goto(address, { waitUntil: "domcontentloaded" }).catch(() => sleep(1500).then(() => page.goto(address, { waitUntil: "domcontentloaded" })));
const pwaNow = () => page.evaluate(() => ({ way: window.__home_pwa.way, level: window.__home_pwa.level, improve: window.__home_pwa.improve, sheet: window.__home_pwa.sheet, standalone: window.__home_pwa.standalone }));
/** (Asked once more if the page was loading itself again under the question: a worker that took the page a moment after the load does that.) */
const pwa = () =>
    pwaNow().catch(async () => {
        console.log("     (the dock loaded itself again under the walk; waited for)");
        await sleep(1500);
        await page.waitForFunction(() => !!window.__home_pwa && document.body.dataset.signed === "in" && !!document.querySelector("#me .avatar"), null, { timeout: T });
        await sleep(400);
        return pwaNow();
    });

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
            note: text("#improve-installed .up-note"),
            noteSmaller: (() => {
                const note = d.querySelector("#improve-installed .up-note");
                return !!note && parseFloat(getComputedStyle(note).fontSize) < parseFloat(getComputedStyle(d.querySelector("#improve-installed h3")).fontSize);
            })(),
            lead: text("#improve-installed > ul > li.up-lead b"),
            all: d.querySelector(".up").innerText,
            net: { name: text("#improve-net"), logo: d.querySelector("#improve-net img")?.naturalWidth ?? 0 },
            download: (() => {
                const block = d.querySelector("#improve-downloads");
                if (!block) return null;
                const get = block.querySelector("#improve-download");
                return {
                    state: block.dataset.state,
                    button: get?.textContent ?? null,
                    href: get?.getAttribute("href") ?? null,
                    none: block.querySelector("#improve-nobuild")?.textContent ?? null,
                    fact: block.querySelector(".d-fact")?.textContent ?? null,
                    sha: block.querySelector(".d-sha code")?.textContent ?? null,
                    warn: block.querySelector(".d-warn")?.textContent ?? null,
                    others: [...block.querySelectorAll("#improve-others li")].map((li) => li.textContent),
                    gets: block.querySelectorAll(".d-get").length,
                };
            })(),
            why: (() => {
                const why = d.querySelector(".x-why");
                if (!why) return null;
                return {
                    verdict: why.dataset.verdict,
                    head: why.querySelector(".x-head")?.textContent ?? null,
                    says: why.querySelector(".x-verdict")?.textContent ?? null,
                    causes: [...why.querySelectorAll(".x-causes li")].map((li) => li.textContent),
                    checks: Object.fromEntries([...why.querySelectorAll(".x-checks li")].map((li) => [li.dataset.check, li.dataset.state])),
                    texts: [...why.querySelectorAll(".x-checks li span")].map((span) => span.textContent),
                    marks: [...why.querySelectorAll(".x-checks li b")].map((b) => b.textContent + "/" + b.getAttribute("aria-label")),
                    todo: why.querySelector(".x-todo")?.textContent ?? null,
                    first: why === why.parentElement.firstElementChild,
                };
            })(),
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
                notes: [...x.querySelectorAll(".x-notes li")].map((li) => li.textContent),
                why: !!x.querySelector(".x-why"),
                stage: !!stage,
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
/** The two cards: where they are, and where their presses end. */
const cards = () =>
    page.evaluate(() => {
        const box = (el) => {
            const r = el.getBoundingClientRect();
            return { top: r.top, bottom: r.bottom, left: r.left, right: r.right, height: r.height };
        };
        const a = box(document.getElementById("improve-installed"));
        const b = box(document.getElementById("improve-app"));
        const foot = (sel) => {
            const all = [...document.querySelectorAll(sel)].filter((el) => el.offsetParent !== null);
            return all.length ? all.at(-1).getBoundingClientRect().bottom : null;
        };
        return { a, b, beside: Math.abs(a.top - b.top) < 1 && b.left >= a.right, under: b.top >= a.bottom, install: foot("#improve-installed .x-btn"), get: foot("#improve-app .d-get"), how: foot("#improve-app .d-how") };
    });
/** Wherever the word "provider" is said under `sel`, it is said with who that is; and no mark of the words is left unfilled. */
const providerSaid = (sel) =>
    page.evaluate(
        ([sel, net]) => {
            const text = document.querySelector(sel)?.innerText ?? "";
            return { said: (text.match(/provider/gi) ?? []).length, named: text.split(`provider (${net})`).length - 1, marks: (text.match(/\{[a-z]+\}/g) ?? []).length, pwa: /\bPWA\b/.test(text) };
        },
        [sel, NET],
    );
/** Brings the example of the open sheet to the top of what is seen, for a picture of it (its steps or words, and what is under them). */
const toExample = () => page.evaluate(() => document.querySelector("#improve .x .x-steps, #improve .x .x-done")?.scrollIntoView({ block: "start" })).then(() => sleep(150));
/** Waits for the reason the browser has not offered to be found and drawn. */
const whyFound = () => page.waitForFunction(() => { const why = document.querySelector("#improve .x-why"); return !!why && why.dataset.verdict !== "checking"; }, null, { timeout: 15000 }).then(() => sleep(300));
const sha256 = (file) => createHash("sha256").update(fs.readFileSync(file)).digest("hex");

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
    await go(`${HOME}/`);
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
            // (The network's name and logo come from its profile a moment after the first load, and are kept on the device.)
            await page.waitForSelector("#net-logo", { timeout: T });
            await sleep(200);
            const state = await pwa();
            const narrow = width <= 700;
            {
                const net = await page.evaluate(() => {
                    const logo = document.getElementById("net-logo");
                    const r = logo.getBoundingClientRect();
                    return { src: logo.src.slice(0, 22), natural: logo.naturalWidth, w: r.width, h: r.height, inBar: !!logo.closest("#top"), button: document.getElementById("net").getAttribute("aria-label") ?? document.getElementById("net").textContent, title: document.title };
                });
                hold(net.inBar && net.src === "data:image/png;base64," && net.natural === 128 && net.w === net.h && net.w >= 16 && net.w <= 32, `${tag}: the bar shows the network's own logo (its profile's picture, ${net.w} px square)`, net);
                hold(/Psinet/.test(net.button ?? ""), `${tag}: and its name as people read it, "Psinet"`, net);
            }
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
            hold(same(s.cards, ["Install as an app", "Desktop app"]) && s.tag === "Next step", `${tag}: two cards, the first called what installing is called here, marked as the next step`, [s.cards, s.tag]);
            hold(s.note === "progressive web app" && s.noteSmaller && !/\bPWA\b/.test(s.all), `${tag}: the technical name is a small note beside the title, and "PWA" is nowhere`, [s.note, s.noteSmaller]);
            hold(
                s.gains.length === 5 && s.lead === "Keeps what is yours." && /^Keeps what is yours\. Chrome may clear what a site has stored on this device when the device runs short of room\..*not cleared to make room/.test(s.gains[0]) && !/more room|seven days/.test(s.gains[0]),
                `${tag}: THE FIRST REASON FIRST, titled, and said as this browser does it`,
                s.gains[0],
            );
            hold(
                same(s.gains.slice(1), ["Remembers your settings from one visit to the next.", "Opens with no network (some apps inside still need it today).", "A window of its own: apps stay inside it.", "Starts faster."]) && !/works? offline/i.test(s.all),
                `${tag}: then settings, offline in the owner's words (this build's worker holds the shell), and the two lesser points last`,
                s.gains.slice(1),
            );
            hold(s.net.name === "Psinet" && s.net.logo === 128 && /^You are here: Web/.test(s.here), `${tag}: the sheet names the network, with its logo`, s.net);
            {
                const said = await providerSaid("#improve .up");
                hold(said.said >= 2 && said.said === said.named && said.marks === 0, `${tag}: "provider" is said ${said.said} times in the sheet, each time with who it is (${NET})`, said);
                const c = await cards();
                if (narrow) hold(c.under && !c.beside, `${tag}: the two cards are stacked`, c);
                else {
                    hold(c.beside && Math.abs(c.a.height - c.b.height) <= 0.5 && Math.abs(c.a.bottom - c.b.bottom) <= 0.5, `${tag}: the two cards are side by side and equally high (${c.a.height} and ${c.b.height})`, c);
                    hold(c.how !== null && c.b.bottom - Math.max(c.how, c.get ?? 0) > 0 && c.b.bottom - Math.max(c.how, c.get ?? 0) <= 40, `${tag}: the desktop card's presses are at its foot`, c);
                }
            }
            hold(
                same(s.modes.map((m) => [m.id, m.title, m.unbuilt]), [["light", "Light", null], ["state", "Full State", "Not built into the app yet."], ["full", "Full Validator", null]]),
                `${tag}: the desktop app's three modes, Full State marked as not built`,
                s.modes,
            );
            if (narrow) hold(s.build === null && /^On a computer\. /.test(s.elsewhere ?? ""), `${tag}: the desktop card has no press, and says "On a computer."`, [s.build, s.elsewhere]);
            else hold(s.build === "/ways.html#way-build" && s.buildWords === "How to build it" && s.elsewhere === null && !!s.download, `${tag}: the desktop card has the download's block, and a press that leads to how it is built`, [s.build, s.buildWords, s.download]);
            hold(s.top >= s.barBottom, `${tag}: the sheet is under the bar (it drops from there)`, [s.top, s.barBottom]);
            hold(s.focusInside, `${tag}: the keyboard is in the sheet`, s.focusOn);
            // (The keyboard stays inside it: Tab, more times than it has places to go.)
            let escaped = "";
            for (let i = 0; i < 16 && !escaped; i++) {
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
        if (expect.card) hold(s.cards[0] === expect.card && s.note === "progressive web app", `${label}: the card is called "${expect.card}"`, [s.cards, s.note]);
        if (expect.keeps) hold(expect.keeps.test(s.gains[0]), `${label}: what a tab forgets is said as this browser does it`, s.gains[0]);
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
        { way: "ios", title: "How to install: On this iPhone, in Safari", frame: "phone", card: "Install to Home Screen", keeps: /^Keeps what is yours\. Safari clears what a site has stored on this device when about seven days of using Safari pass without a visit to it\. An app on your Home Screen is not cleared that way/, steps: [/^Tap the Share button\.$/, /^Choose “Add to Home Screen”\.$/, /from your Home Screen and sign in once, with the same passkey\.$/] },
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
        hold(before.expanded === "false" && !before.shown && /^Install to Home Screen/.test(before.text) && /progressive web app/.test(before.text) && !/PWA/.test(before.text), "Settings (as an iPhone): a row \"Install to Home Screen\", closed at first", before);
        hold(inSettings.way === "ios" && same(inSettings.steps, examples["iphone-safari"].steps) && inSettings.expanded === "true" && inSettings.loose === 0, "Settings: the row opens the same example with the same steps (one component; no list of steps of its own)", inSettings);
        hold(same(await overflow(), []), "Settings with the example open: nothing is wider than the window", await overflow());
        await shot("settings-iphone-390-light");
        await page.keyboard.press("Escape");
        await sleep(250);
    }
    await example(
        "mac-safari",
        { width: 1280, ua: UA.macSafari },
        { way: "mac-safari", title: "How to install: On this Mac, in Safari", frame: "desk", card: "Install to your Dock", keeps: /Safari clears .* seven days .* An app in your Dock is not cleared that way/, steps: [/^Open Safari’s File menu\.$/, /^Choose “Add to Dock”\.$/, /from the Dock and sign in once, with the same passkey\.$/] },
    );
    {
        // A CHROMIUM THAT HAS NOT OFFERED: the menu's own path, for that browser, drawn; and under it why (below).
        const s = await example(
            "android-not-offered",
            { width: 412, height: 915, ua: UA.android, meta: told("Google Chrome", "131", "Android", "arm", "64", true), touch: 5 },
            { way: "menu", title: "How to install: On this phone, in Chrome", frame: "phone", card: "Install to Home Screen", steps: [/^Tap the ⋮ menu at the top right\.$/, /^Choose “Add to Home screen”, then “Install”/, /from your home screen\.$/] },
        );
        hold(!!s.why && /^Why Chrome has not offered it$/.test(s.why.head ?? ""), "android-not-offered: and why Chrome has not offered it is worked out under the steps", s.why);
    }
    await example(
        "samsung-internet",
        { width: 412, height: 915, ua: UA.samsung, touch: 5 },
        { way: "menu", title: "How to install: On this phone, in Samsung Internet", frame: "phone", card: "Install to Home Screen", steps: [/./, /./, /./] },
    );
    console.log(`     (Samsung Internet's steps: ${JSON.stringify(examples["samsung-internet"].steps)})`);
    await example(
        "edge-windows",
        { width: 1280, ua: UA.winEdge, meta: told("Microsoft Edge", "131", "Windows", "x86") },
        { way: "menu", title: "How to install: On this computer, in Edge", frame: "desk", card: "Install as an app", keeps: /^Keeps what is yours\. Edge may clear/, steps: [/./, /./, /./] },
    );
    console.log(`     (Edge's steps: ${JSON.stringify(examples["edge-windows"].steps)})`);
    await example(
        "chrome-windows",
        { width: 1280, ua: UA.winChrome, meta: told("Google Chrome", "131", "Windows", "x86") },
        { way: "menu", title: "How to install: On this computer, in Chrome", frame: "desk", steps: [/address bar.*⋮ menu/, /“Cast, save, and share”.*“Install .*…”.*“Install page as app…”/, /^Say “Install”\./] },
    );
    await example(
        "android-chrome",
        { width: 412, height: 915, ua: UA.android, touch: 5, offer: true },
        { way: "android", title: "How to install: On this phone, in Chrome", frame: "phone", button: /^Install \S+/, steps: [/^Press “Install .*” below\.$/, /^Say “Install” when Chrome asks\.$/, /from your home screen\.$/] },
    ).catch(async (e) => hold(false, `android-chrome: ${e.message.split("\n")[0]}`));
    await example("firefox", { width: 1280, ua: UA.firefox }, { way: "cannot", title: "This page cannot start the install in Firefox", keeps: /^Keeps what is yours\. Firefox may clear .* until you allow it to keep it/, plain: /^Firefox gives a page no way to start an install.*If your Firefox can install a site as an app, it shows that itself: look in the address bar and in the Firefox menu.*works here as a tab all the same\. Safari, Chrome and Edge can install it/ });
    hold(!/does not install|cannot install/i.test(examples.firefox.plain), "firefox: nothing is claimed of Firefox itself (a recent one may install a site as an app)", examples.firefox.plain);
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
    // ----------------------------------------------------------------- not offered: the menu's path, and WHY
    {
        // (1) EVERYTHING IN ORDER, and no offer: a headless browser never offers. Nothing is claimed as the cause.
        const s = await example(
            "chromium-not-offered",
            { width: 1280 },
            { way: "menu", title: "How to install: On this Mac, in Chrome", frame: "desk", steps: [/^Look at the right end of the address bar\. If an install icon is there .*open the ⋮ menu at the top right\.$/, /“Cast, save, and share”.*then “Install Psinet…”.*“Install page as app…”/, /^Say “Install”\. Psinet opens in a window of its own, signed in as you are now\.$/] },
        );
        await whyFound();
        const why = (await sheet()).why;
        hold(why.verdict === "clear" && same(why.checks, { secure: "pass", manifest: "pass", worker: "pass" }), "not offered, all in order: the page checked the address, the manifest and the worker, and all three are in order (it claims nothing of whether it is installed)", why);
        hold(/^Everything this page can check is in order: Chrome can install Psinet\./.test(why.says ?? "") && !why.first, "it says so, UNDER the steps, and claims no cause", why.says);
        hold(why.causes.length === 4 && /^It is installed already, and Chrome did not tell this page: if the menu says “Open in …” instead of “Install …”, it is already installed: choose that\.$/.test(why.causes[0]) && /closed its offer before/.test(why.causes[1]) && /private window.*cannot tell/.test(why.causes[2]) && /has not decided yet/.test(why.causes[3]), "what may hold the offer back is named as possible, INSTALLED ALREADY FIRST: then an offer closed before, a private window, a browser that has not decided yet", why.causes);
        hold(s.example.notes.length === 2 && s.example.notes[0] === "If the menu says “Open in …” instead of “Install …”, it is already installed: choose that." && /^“Create shortcut…” in the same menu is not the install: .*Do not press it instead\.$/.test(s.example.notes[1]), "under the steps, THE BRANCH in plain words (the menu says “Open in …”: it is installed, choose that), and that “Create shortcut…” is not the install", s.example.notes);
        {
            // THE MANIFEST THE BROWSER IS SENT names the app by its id as a whole address: without it a Chromium on a
            // computer never answers that the dock is installed (README, decision 44).
            const sent = await page.evaluate(async () => (await (await fetch(document.querySelector('link[rel="manifest"]').href, { cache: "no-store" })).json()).related_applications);
            hold(same(sent, [{ platform: "webapp", url: "/manifest.webmanifest", id: `${SCHEME}://home.${root}/` }]), "the manifest as sent names itself as the related web app BY ITS ID, a whole address at this host", sent);
        }
        hold(/^What to do: install it from the menu, as shown above\./.test(why.todo ?? ""), "and it ends with what to do", why.todo);
        hold(why.marks.every((mark) => mark === "✓/in order"), "each check has a mark that is not only a colour, and a name for a reader", why.marks);
        hold(same(await overflow(), []), "not offered, all in order: nothing is wider than the window", await overflow());
        await shot("why-all-in-order", page.locator("#improve-installed"));
        await shot("sheet-why-all-in-order-1280-light");
        console.log(`     (the checks: ${JSON.stringify(why.texts)})`);
        await closeSheet();
        await become({ width: 390, height: 844, ua: UA.android, meta: told("Google Chrome", "131", "Android", "arm", "64", true), touch: 5, scheme: "dark" });
        await openSheet();
        await whyFound();
        hold(same(await overflow(), []), "the same at 390 px, dark: nothing is wider than the window", await overflow());
        await shot("why-all-in-order-390-dark", page.locator("#improve-installed"));
        {
            const notes = (await sheet()).example.notes;
            hold(same(notes, ["If the menu says “Open …” with the app’s name instead of “Add to Home screen”, it is already installed: choose that."]), "as Android Chrome: the branch under the steps, in its menu's words", notes);
        }
        await toExample();
        await shot("sheet-not-told-android-390-dark");
        await closeSheet();
        // (The steps with the branch under them, in the other scheme and on a narrow window of a computer.)
        for (const [width, scheme] of [[1280, "dark"], [600, "light"], [600, "dark"]]) {
            await become({ width, scheme });
            await openSheet();
            await whyFound();
            const x = (await sheet()).example;
            hold(x.way === "menu" && x.notes.length === 2 && same(await overflow(), []), `not told, ${width} px ${scheme}: the steps, the branch under them, and nothing wider than the window`, [x.way, x.notes, await overflow()]);
            await toExample();
            await shot(`sheet-not-told-chrome-${width}-${scheme}`);
            await closeSheet();
        }

        // (2) THE MANIFEST BROKEN: the page is given another manifest's address, and the request is answered here.
        for (const [label, body, status, expect] of [
            ["missing", "", 404, /^App manifest: the manifest did not come \(the answer was 404\)$/],
            ["lacking", JSON.stringify({ name: "Psinet", start_url: "/", display: "browser", icons: [{ src: "/icons/icon-192.png", sizes: "192x192", type: "image/png" }] }), 200, /^App manifest: .*display is “browser”.*no 512 px icon/],
        ]) {
            await become({ width: 1280 });
            await context.route("**/walk.webmanifest", (route) => route.fulfill({ status, contentType: "application/manifest+json", body }));
            await page.evaluate(() => (document.querySelector('link[rel="manifest"]').href = "/walk.webmanifest"));
            await openSheet();
            await whyFound();
            const s = await sheet();
            const text = s.why.texts[1];
            hold(s.why.verdict === "ours" && s.why.checks.manifest === "fail" && expect.test(text), `manifest ${label}: the check fails, and says what is wrong with it`, s.why);
            hold(/^This is our fault, not yours\./.test(s.why.says ?? "") && s.why.first && s.why.causes.length === 0, `manifest ${label}: it is said to be OUR fault, before the steps, and no other cause is named`, [s.why.says, s.why.first]);
            hold(new RegExp(`^It is for the provider \\(${NET.replace(/\./g, "\\.")}\\) to put right`).test(s.why.todo ?? ""), `manifest ${label}: who puts it right is named with its host`, s.why.todo);
            hold(same(await overflow(), []), `manifest ${label}: nothing is wider than the window`, await overflow());
            await shot(`why-manifest-${label}`, page.locator("#improve-installed"));
            await closeSheet();
            await context.unroute("**/walk.webmanifest");
        }

        // (3) NO WORKER: at the end of the walk (the browser is left without one).

        // (4) INSTALLED ALREADY, IN A TAB: the browser's answer to "which related apps are installed" is made an
        // installed dock's. NO INSTALL STEPS ARE SHOWN: that it is installed, and how to open it (decision 44).
        const OPEN_CHROME = "Psinet is already installed on this device, so Chrome has no “Install …” for it here. To open it, press the open-in-app icon at the right end of the address bar; or open the ⋮ menu at the top right, choose “Cast, save, and share” (without Cast it says “Save and Share”), then “Open in …”. Chrome names the app there as it was installed.";
        for (const [width, scheme] of [[1280, "light"], [1280, "dark"], [701, "light"], [701, "dark"], [600, "light"], [600, "dark"]]) {
            await become({ width, scheme, related: "installed" });
            await openSheet();
            await page.waitForFunction(() => document.querySelector("#improve .x")?.dataset.way === "open", null, { timeout: 5000 }).catch(() => {});
            const s = await sheet();
            const x = s.example;
            const at = `installed already, ${width} px ${scheme}`;
            hold(x.way === "open" && x.title === "Already installed" && x.plain === OPEN_CHROME, `${at}: "Already installed", and how to open it in Chrome's own labels`, [x.way, x.title, x.plain]);
            hold(x.steps.length === 0 && !x.stage && !x.button && !x.why && x.rings === 0, `${at}: NO INSTALL STEPS, no drawn menu, no button, no list of why it was not offered`, x);
            hold(x.notes.length === 3 && /^It is also in Launchpad or Spotlight/.test(x.notes[0]) && /^Is it there under an earlier name\? Chrome keeps the name an app was installed under until it reads the app’s details again\. To have the name it has now \(Psinet\) at once: open the installed app, open its ⋮ menu and choose “Uninstall …”, then install it again from this page\. What it has stored on this device stays, unless you tick “Also delete data from Chrome \(…\)” when Chrome asks\.$/.test(x.notes[1]) && /^“Create shortcut…” in the same menu is not the app/.test(x.notes[2]), `${at}: where else it is, how it gets its new name and what is kept, and that “Create shortcut…” is not the app`, x.notes);
            hold(!/Open in Psinet|Uninstall Psinet|Install Psinet/.test([x.plain, ...x.notes].join(" ")), `${at}: the name it was installed under is not guessed (“Open in …”), and no entry “Install Psinet…” is promised`, [x.plain, x.notes]);
            hold(s.cards[0] === "Installed as an app" && s.tag === "Already on this device", `${at}: the card is the installed app's and is marked as there already, not "Next step"`, [s.cards[0], s.tag]);
            hold(/^Keeps what is yours\./.test(s.gains[0]), `${at}: why to use it stands as before`, s.gains[0]);
            hold(same(await overflow(), []), `${at}: nothing is wider than the window`, await overflow());
            await toExample();
            await shot(`open-chrome-${width}-${scheme}`);
            if (width === 1280 && scheme === "light") await shot("open-chrome-card", page.locator("#improve-installed"));
            await closeSheet();
        }
        // (The browser offered its question AND says it is installed: what is installed is not installed again.)
        await become({ width: 1280, related: "installed" });
        hold(await offerInstall(), "installed already, and the browser offers its question too: the question is held back");
        await openSheet();
        {
            const x = (await sheet()).example;
            hold(x.way === "open" && !x.button, "installed already wins over the browser's offer: no button to install it again", x);
            await closeSheet();
        }
        // (Settings: the row does not say "Install", and opens the same words.)
        await become({ width: 1280, related: "installed" });
        await page.click("#me");
        await page.waitForSelector("#panel-me.open", { timeout: 5000 });
        await page.locator('#panel-me [data-do="me-settings"]').click();
        await page.waitForSelector("#panel-me #pwa-install", { timeout: 5000 });
        {
            const row = await page.evaluate(() => document.getElementById("pwa-install").textContent);
            hold(/^Installed as an app/.test(row) && /Psinet is already installed here: how to open it/.test(row) && !/Install as an app/.test(row), "installed already, Settings: the row says it is installed here and shows how to open it", row);
            await page.click("#pwa-install");
            await page.waitForSelector("#panel-me .x", { timeout: 5000 });
            const inSettings = await page.evaluate(() => ({ way: document.querySelector("#panel-me .x").dataset.way, plain: document.querySelector("#panel-me .x .x-plain").textContent }));
            hold(inSettings.way === "open" && inSettings.plain === OPEN_CHROME, "installed already, Settings: the same words from the same component", inSettings);
            await shot("open-chrome-settings");
            await page.keyboard.press("Escape");
        }
        // (Edge, and Chrome on Android: each by its own menu.)
        await become({ width: 1280, ua: UA.winEdge, meta: told("Microsoft Edge", "131", "Windows", "x86"), related: "installed" });
        await openSheet();
        {
            const x = (await sheet()).example;
            hold(x.way === "open" && /^Psinet is already installed on this device, so Edge has no “Install …” for it here\. To open it, open the ··· menu at the top right \(“Settings and more”\), choose “Apps”, then “Open in …”\. “Manage apps”, in the same place, lists what is installed\.$/.test(x.plain) && x.steps.length === 0, "installed already, as Edge: its Apps menu, “Open in …”, and Manage apps", x);
            hold(same(await overflow(), []), "installed already, as Edge: nothing is wider than the window", await overflow());
            await shot("open-edge-1280-light");
            await closeSheet();
        }
        for (const scheme of ["light", "dark"]) {
            await become({ width: 390, height: 844, ua: UA.android, meta: told("Google Chrome", "131", "Android", "arm", "64", true), touch: 5, scheme, related: "installed" });
            await openSheet();
            const s = await sheet();
            const x = s.example;
            hold(x.way === "open" && x.plain === "Psinet is already installed on this phone, so there is nothing to install. Open it from your home screen or your list of apps. In Chrome’s ⋮ menu, “Open …” with its name stands where “Add to Home screen” would be." && x.steps.length === 0 && !x.why, `installed already, on a phone (390 px ${scheme}): open it from the home screen, and no steps`, x);
            hold(s.cards[0] === "Installed to Home Screen", `installed already, on a phone (${scheme}): the card is called by where the phone puts it`, s.cards[0]);
            hold(same(await overflow(), []), `installed already, 390 px ${scheme}: nothing is wider than the window`, await overflow());
            await toExample();
            await shot(`open-android-390-${scheme}`);
            await closeSheet();
        }
        await become({ width: 1280 });
    }

    // ----------------------------------------------------------------- the desktop app's download
    {
        const address = `${SCHEME}://ipfs.${root}/@home/downloads/`;
        const list = [
            ["mac-arm", { ua: UA.macChrome, meta: told("Google Chrome", "131", "macOS", "arm") }, "file", "Download for macOS (Apple silicon)"],
            ["mac-safari (no processor said)", { ua: UA.macSafari }, "file", "Download for macOS (Apple silicon)"],
            ["mac-intel", { ua: UA.macChrome, meta: told("Google Chrome", "131", "macOS", "x86") }, "none", "Not built for macOS (Intel) yet. It is built from source."],
            ["windows-x64", { ua: UA.winChrome, meta: told("Google Chrome", "131", "Windows", "x86") }, "none", "Not built for Windows (x64) yet. It is built from source."],
            ["windows-arm", { ua: UA.winChrome, meta: told("Google Chrome", "131", "Windows", "arm") }, "none", "Not built for Windows (arm64) yet. It is built from source."],
            ["linux-x64", { ua: UA.linuxChrome, meta: told("Google Chrome", "131", "Linux", "x86") }, "none", "Not built for Linux (x64) yet. It is built from source."],
        ];
        for (const [label, options, state, words] of list) {
            await become({ width: 1280, ...options });
            await openSheet();
            await page.waitForFunction(() => document.querySelector("#improve-downloads")?.dataset.state !== "asking", null, { timeout: T });
            await sleep(300);
            const s = await sheet();
            const d = s.download;
            if (state === "file") {
                hold(d.state === "file" && d.button === words && d.gets === 1 && d.none === null, `download (${label}): one button, "${words}"`, d);
                hold(d.href?.startsWith(address) && /^psibrowser-[\d.]+-macos-arm64\.tar\.gz$/.test(d.href.slice(address.length)) && !/sites/.test(d.href), `download (${label}): it is the file's address in the network's Files`, d.href);
                hold(/^psibrowser [\d.]+, built \d{4}-\d\d-\d\d · [\d.]+ MB\. /.test(d.fact ?? "") && d.fact.includes(`ipfs.${root}`) && /^[0-9a-f]{64}$/.test(d.sha ?? ""), `download (${label}): beside it the version, the size, where it comes from, and its SHA-256`, [d.fact, d.sha]);
                hold(/not notarized/i.test(d.warn ?? ""), `download (${label}): and that Apple has not notarized it`, d.warn);
            } else {
                hold(d.state === "none" && d.none === words && d.gets === 0 && d.button === null, `download (${label}): no button; "${words}"`, d);
                hold(s.build === "/ways.html#way-build", `download (${label}): and the way to build it from source`, s.build);
            }
            hold(d.others.length === 1 && /^macOS \(Apple silicon\) [\d.]+ MB$/.test(d.others[0]), `download (${label}): "Other platforms" lists every build there is`, d.others);
            const c = await cards();
            hold(c.beside && Math.abs(c.a.height - c.b.height) <= 0.5, `download (${label}): the two cards are equally high (${c.a.height}, ${c.b.height})`, c);
            hold(same(await overflow(), []), `download (${label}): nothing is wider than the window`, await overflow());
            await shot(`download-${label.split(" ")[0]}`, page.locator("#improve .up-cards"));
            await closeSheet();
        }
        // THE PRESSES ARE LEVEL when both cards have one: the browser offered, and there is a build.
        await become({ width: 1280, ua: UA.macChrome, meta: told("Google Chrome", "131", "macOS", "arm") });
        await offerInstall();
        await openSheet();
        await page.waitForFunction(() => document.querySelector("#improve-downloads")?.dataset.state === "file", null, { timeout: T });
        await sleep(300);
        {
            const c = await cards();
            hold(c.beside && Math.abs(c.a.height - c.b.height) <= 0.5 && c.install !== null && c.get !== null && Math.abs(c.install - c.get) <= 1, `both cards with a press: equally high, and the two presses end on one line (${c.install}, ${c.get})`, c);
            await shot("cards-both-presses-1280", page.locator("#improve .up-cards"));
            await page.setViewportSize({ width: 701, height: 900 });
            await sleep(400);
            const m = await cards();
            hold(m.beside && Math.abs(m.a.height - m.b.height) <= 0.5 && Math.abs(m.install - m.get) <= 1, `the same at 701 px (${m.a.height}, ${m.b.height}; ${m.install}, ${m.get})`, m);
            await shot("cards-both-presses-701", page.locator("#improve .up-cards"));
            await page.setViewportSize({ width: 1280, height: 900 });
            await sleep(300);
        }
        // THE BUTTON DOWNLOADS THE FILE, and the file is the one the list names.
        {
            const d = (await sheet()).download;
            const [got] = await Promise.all([page.waitForEvent("download", { timeout: T }), page.click("#improve-download")]);
            const file = path.join(SHOTS, "downloaded.bin");
            await got.saveAs(file);
            const size = fs.statSync(file).size;
            const sum = sha256(file);
            hold(sum === d.sha && size > 1_000_000, `THE BUTTON DOWNLOADS A FILE (${got.suggestedFilename()}, ${size} bytes) WHOSE SHA-256 IS THE ONE THE LIST NAMES (${sum})`, [sum, d.sha, got.url()]);
            hold(got.url() === d.href && new URL(got.url()).host === `ipfs.${root}`, "from the network's Files", got.url());
            fs.rmSync(file);
            hold(new URL(page.url()).host === `home.${root}` && (await pwa()).sheet, "and the dock stays as it was");
            await closeSheet();
        }
        // A NETWORK WITH NO LIST: said, no button.
        await become({ width: 1280, ua: UA.macChrome, meta: told("Google Chrome", "131", "macOS", "arm") });
        await context.route("**/proxy/ipfs/@home/downloads/downloads.pjson", (route) => route.fulfill({ status: 404, body: "" }));
        await go(`${HOME}/`);
        await page.waitForFunction(() => !!window.__home_pwa && document.body.dataset.signed === "in" && !!document.querySelector("#me .avatar"), null, { timeout: T });
        await openSheet();
        await page.waitForFunction(() => document.querySelector("#improve-downloads")?.dataset.state !== "asking", null, { timeout: T });
        {
            const d = (await sheet()).download;
            hold(d.state === "unpublished" && d.gets === 0 && /It is built from source\.$/.test(d.none ?? ""), "a network that has published no download: said, no button, and the way to build it", d);
            await shot("download-unpublished", page.locator("#improve .up-cards"));
            await closeSheet();
        }
        await context.unroute("**/proxy/ipfs/@home/downloads/downloads.pjson");
        await become({ width: 1280 });
    }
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
        hold(used.way === "menu" && used.button === null, "and a question that was asked is not offered again (the browser gives it once): the menu's path is shown", used);
        // The browser says it was installed.
        await page.evaluate(() => window.dispatchEvent(new Event("appinstalled")));
        await sleep(400);
        const done = await sheet();
        const state = await pwa();
        hold(done.example.way === "open" && /is already installed on this device.*“Open in …”/.test(done.example.plain ?? "") && done.example.steps.length === 0 && !done.example.button && done.tag === null, "installed from this tab: the tab is then one whose browser has it installed (the same words: how to open it), and nothing calls it the next step", [done.example, done.tag]);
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

    // ----------------------------------------------------------------- the sheet yields to an approval
    {
        // (The dock raises an app's approval page by showing `#ask` over the app in front: that is made here, since
        // this chain has no app that asks for one. The sheet is a modal dialog: under it nothing can be pressed.)
        await become({ width: 1280 });
        await openSheet();
        await page.evaluate(() => (document.getElementById("ask").hidden = false));
        await sleep(300);
        const raised = await page.evaluate(() => ({ sheet: window.__home_pwa.sheet, up: !document.getElementById("up").hidden, dialog: !!document.querySelector("dialog[open]") }));
        hold(!raised.sheet && !raised.dialog, "an approval is raised while the sheet is open: the sheet closes, so the approval can be pressed", raised);
        hold(!raised.up, "and while it is up the bar's item is not there to open the sheet over it", raised);
        await page.evaluate(() => document.getElementById("up").click());
        await sleep(200);
        hold(!(await pwa()).sheet, "nor does a press that reaches it open one");
        await page.evaluate(() => (document.getElementById("ask").hidden = true));
        await sleep(300);
        hold((await bar()).shown, "the approval gone: the item is back");
        await openSheet();
        hold((await pwa()).sheet, "and the sheet opens again");
        await closeSheet();
    }

    // ----------------------------------------------------------------- the page of ways
    for (const [label, options, way, installTitle, column] of [
        ["1280, desktop Chromium", { width: 1280, at: "/ways.html" }, "menu", "Install as an app", "Installed as an app"],
        ["390 dark, as an iPhone", { width: 390, height: 844, ua: UA.iphone, touch: 5, scheme: "dark", at: "/ways.html" }, "ios", "Install to Home Screen", "Installed to Home Screen"],
        ["701, as a Mac's Safari", { width: 701, ua: UA.macSafari, at: "/ways.html" }, "mac-safari", "Install to your Dock", "Installed to your Dock"],
    ]) {
        await become(options);
        await page.waitForSelector("#way-app .w-mode", { timeout: T });
        await page.waitForFunction(() => document.querySelector("#get-downloads")?.dataset.state !== "asking" && /Psinet/.test(document.title), null, { timeout: T });
        await sleep(300);
        const w = await page.evaluate(() => ({
            cards: [...document.querySelectorAll(".w-cards > .w-card > h2")].map((h) => h.firstChild.textContent),
            pwaNote: document.querySelector("#way-installed h2 .w-pwa")?.textContent ?? null,
            keeps: document.querySelector("#way-keeps")?.textContent ?? null,
            keepsFirst: document.querySelector("#way-installed .w-gets")?.firstElementChild?.id === "way-keeps",
            lesser: [...document.querySelectorAll("#way-installed .w-gets li.w-lesser")].map((li) => li.textContent),
            wasm: /wasm/i.test(document.body.innerText),
            gets: [...document.querySelectorAll("#way-installed .w-gets li")].map((li) => li.textContent).slice(1),
            title: document.title,
            download: { state: document.querySelector("#get-downloads")?.dataset.state, button: document.querySelector("#get-download")?.textContent ?? null, none: document.querySelector("#get-nobuild")?.textContent ?? null, ids: document.querySelectorAll("#way-build").length },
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
        hold(same(w.cards, ["Web", installTitle, "Desktop app"]) && w.pwaNote === "progressive web app", `ways (${label}): three cards: Web, ${installTitle} (with the small note), Desktop app`, [w.cards, w.pwaNote]);
        hold(w.keepsFirst && /^Keeps what is yours\. /.test(w.keeps ?? "") && same(w.gets, ["Remembers your settings from one visit to the next.", "Opens with no network (some apps inside still need it today).", "A window of its own: apps stay inside it.", "Starts faster."]), `ways (${label}): the installed card's first reason first, then the owner's order`, [w.keeps, w.gets]);
        hold(same(w.lesser, ["A window of its own: apps stay inside it.", "Starts faster."]) && !w.wasm, `ways (${label}): the two lesser points are last and marked so; no builders' term is said`, w.lesser);
        hold(way === "ios" || way === "mac-safari" ? /Safari clears .* seven days/.test(w.keeps) : /Chrome may clear .* runs short of room/.test(w.keeps), `ways (${label}): said as this browser does it`, w.keeps);
        {
            const said = await providerSaid("main, body");
            hold(said.said >= 8 && said.said === said.named && said.marks === 0 && !said.pwa, `ways (${label}): "provider" is said ${said.said} times, each time with who it is; and "PWA" nowhere`, said);
        }
        hold(/Psinet/.test(w.title), `ways (${label}): the network by its own name`, w.title);
        hold(w.download.ids === 1 && (options.width === 390 ? true : w.download.state === "file" && /^Download for macOS/.test(w.download.button ?? "")), `ways (${label}): the download for this platform, from the network's Files`, w.download);
        hold(
            same(w.modes, [["way-light", "Light", null, true], ["way-state", "Full State", "Not built into the app yet.", false], ["way-full", "Full Validator", null, true]]),
            `ways (${label}): the desktop app's card holds three modes; Full State is marked not built and has no way to start it`,
            w.modes,
        );
        hold(w.now === "way-web" && w.next === "way-installed", `ways (${label}): "You are here" on Web, the next step on the installed app`, [w.now, w.next]);
        hold(w.x === way && !w.old && w.steps.length === 3 && w.stepBox === "static", `ways (${label}): the installed card shows the same example ("${way}")`, [w.x, w.steps, w.stepBox]);
        hold(same(w.columns, ["Web", column, "Desktop app, Light", "Desktop app, Full Validator"]) && /Full State has no column/.test(w.note ?? "") && w.build, `ways (${label}): the table's columns are the levels, and it says why Full State has none`, [w.columns, w.note]);
        hold(!w.wide, `ways (${label}): nothing is wider than the window`);
        if (way === "ios") hold(same(w.steps, examples["iphone-safari"].steps), "ways: the steps are the sheet's, word for word", w.steps);
        await shot(`ways-${options.width}-${options.scheme ?? "light"}`);
    }
    {
        // THE BROWSER'S OFFER ARRIVES UNDER A READER: only the installed card's part is drawn again; the page is not moved.
        await go(`${HOME}/`);
        await become({ width: 1280, height: 700, at: "/ways.html#way-build" });
        await page.waitForSelector("#way-build", { timeout: T });
        await page.waitForFunction(() => document.querySelector("#get-downloads")?.dataset.state !== "asking" && /Psinet/.test(document.title), null, { timeout: T });
        await sleep(400);
        const before = await page.evaluate(() => {
            window.scrollTo(0, 120);
            document.querySelector("main").dataset.walk = "same";
            document.getElementById("way-app").dataset.walk = "same";
            return { y: scrollY, way: document.querySelector("#way-installed .x").dataset.way };
        });
        await offerInstall();
        await sleep(500);
        const after = await page.evaluate(() => ({ y: scrollY, way: document.querySelector("#way-installed .x").dataset.way, main: document.querySelector("main")?.dataset.walk, app: document.getElementById("way-app")?.dataset.walk, button: document.querySelector("#way-installed .x-btn")?.textContent ?? null }));
        hold(before.way === "menu" && after.way === "prompt" && /^Install /.test(after.button ?? ""), "ways: the browser offers after the page was drawn: the installed card shows the button", [before, after]);
        hold(after.main === "same" && after.app === "same" && after.y === before.y && before.y === 120, "ways: and only that card was drawn again: the rest of the page is the same nodes, and the reader was not moved", [before, after]);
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
        hold(seen.top >= -1 && seen.top < seen.h && /Build from source.*cargo build --release.*built and run on a Mac only/s.test(seen.text), "\"How to build it\" opens the page of ways at how the desktop app is built, in sight", seen);
    }
    {
        // ------------------------------------------------------------- not offered, (3): NO WORKER
        // The one there is is removed and its file refused, so the page that loads has none. LAST: the browser is
        // left without a worker (one that is removed and made again takes its pages over more than once).
        await become({ width: 1280 });
        await context.route("**/sw.js*", (route) => route.abort());
        await page.evaluate(async () => {
            for (const made of await navigator.serviceWorker.getRegistrations()) await made.unregister();
        });
        await go(`${HOME}/`);
        await page.waitForFunction(() => !!window.__home_pwa && document.body.dataset.signed === "in" && !!document.querySelector("#me .avatar"), null, { timeout: T });
        await sleep(600);
        {
            const has = await page.evaluate(async () => ({ made: !!(await navigator.serviceWorker.getRegistration("/")), controller: !!navigator.serviceWorker.controller }));
            await openSheet();
            await whyFound();
            const s = await sheet();
            hold(!has.made && !has.controller && s.why.verdict === "ours" && s.why.checks.worker === "fail" && s.why.checks.manifest === "pass", "no worker: the worker's check fails, the others stand", [has, s.why]);
            hold(/^This is our fault, not yours\./.test(s.why.says ?? "") && s.why.first, "no worker: said to be our fault, before the steps", s.why.says);
            hold(s.why.texts[2] === "Service worker: none is registered", "no worker: and it says none is registered", s.why.texts[2]);
            // WHAT ONLY THE WORKER GIVES IS NOT SAID while it does not hold the shell (as in a build made with no worker).
            hold(same(s.gains.slice(1), ["Remembers your settings from one visit to the next.", "A window of its own: apps stay inside it."]) && !/no network|faster/i.test(s.gains.join(" ")), "no worker: the sheet does not say it opens with no network, nor that it starts faster", s.gains);
            {
                // (In a tab of its own: the page of ways of the same browser, which has no worker either.)
                const other = await context.newPage();
                await other.goto(`${HOME}/ways.html`);
                await other.waitForSelector("#way-installed .w-gets", { timeout: T });
                await sleep(500);
                const gets = await other.evaluate(() => [...document.querySelectorAll("#way-installed .w-gets li")].map((li) => li.textContent).slice(1));
                hold(same(gets, ["Remembers your settings from one visit to the next.", "A window of its own: apps stay inside it."]), "no worker: nor does the page of ways", gets);
                await other.close();
            }
            await shot("why-no-worker", page.locator("#improve-installed"));
            await closeSheet();
        }
        await context.unroute("**/sw.js*");
    }
    hold(errors.length === 0, "no page raised an error", errors.slice(0, 5));
} catch (e) {
    hold(false, `the walk stopped: ${e.message.split("\n").slice(0, 3).join(" | ")}${(e.stack ?? "").split("\n").filter((line) => /improve\.mjs/.test(line)).map((line) => ` @${line.trim().split(":").slice(-2).join(":")}`).join("")}`);
    await shot("stopped");
}

console.log(`${passed} held, ${failed} broken`);
await browser.close();
process.exit(failed ? 1 : 0);
