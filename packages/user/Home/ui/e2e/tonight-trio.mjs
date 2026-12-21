// THREE THINGS OF HOME'S, walked as one new person meets them (NOT RUN BY ITS AUTHOR: written for the integrator).
//
//   3. NO FLASH OF HOME'S OWN PAGE BEFORE THE WELCOME. The account is made by the host's sign-up (an invitation), and
//      the vault's window ends in Home at /?welcome=<inviter>&invite=<id>. FROM THE FIRST LINE OF THAT DOCUMENT a
//      recorder in the page writes down, at every change of the page and at every frame the browser draws, what
//      Home's own page shows (the landing page, its tiles, its sentence) and which app is in front. Between "signed
//      in" and "Profile's welcome page in front" NOT ONE of those may show the landing page. Screenshots are taken
//      beside it, as often as the engine gives them, for somebody to look at (SHOTS).
//   1. THE ACCOUNT PANEL SAYS WHICH: a new account has no shared accounts, and its panel says "You have no shared
//      accounts yet."; with every request to the role registry failing in the browser it says "Shared accounts could
//      not be read." with "Try again"; "Try again" asks again (counted), and once the registry answers, the first
//      line is back.
//   2. "<A> OPENED <B>" WITH BACK: the page of the app in front asks Home for another app (the message a link to it
//      makes: `open-app`, posted from that app's own frame). Home's row under the bar names both as the bar names
//      them; the app's frame starts under the row; "×" takes it down; "Back" is the first app where it was. A move
//      inside the same app, and an app the person opens from Home's own menu, show no row.
//
// Run for one engine; BOTH SIZES (1280x800, then 390x844) are walked, each in a browser of its own and with an
// account of its own. Presses are made where the thing is drawn: one that is not in the window is a RED (a row of a
// panel that scrolls is brought up by the wheel over the panel, as a person does, and that is said).
// WebKit is Playwright's WebKit with a software passkey (Vault e2e/soft-passkey.mjs): it is not Safari.
// One invitation of the host's sign-up service per size.
//
//   PSIBASE_HOST=<host> PSIBASE_CA=<the CA's directory> [WALK_BROWSER=webkit] [VIEW=1280x800] [SHOTS=<dir>]
//   [TRIO_A=<app> TRIO_B=<app>]   the two apps of part 2 (both among the new account's apps); else the first two
//   [PLAYWRIGHT_CORE=<a directory that holds node_modules/playwright-core>] [CHROME=<Chromium's executable>]
//       node tonight-trio.mjs <https-port>
import { execFileSync, spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import fs from "node:fs";
import path from "node:path";
import { createRequire } from "node:module";
import { fileURLToPath } from "node:url";
import { softPasskeys } from "../../../Vault/e2e/soft-passkey.mjs";
import { firstContact } from "../../../Supervisor/ui/e2e/first-contact.mjs";

const port = process.argv[2];
// (No size named: each size is walked by a run of its own, one after the other.)
if (!process.env.VIEW) {
    let bad = 0;
    for (const VIEW of ["1280x800", "390x844"]) bad += spawnSync(process.execPath, [fileURLToPath(import.meta.url), port], { stdio: "inherit", env: { ...process.env, VIEW } }).status === 0 ? 0 : 1;
    process.exit(bad ? 1 : 0);
}
const pw = createRequire(process.env.PLAYWRIGHT_CORE ? path.join(process.env.PLAYWRIGHT_CORE, "/") : path.join(process.cwd(), "/"))("playwright-core");
const ENGINE = process.env.WALK_BROWSER === "webkit" ? "webkit" : "chromium";
const [W, Hh] = process.env.VIEW.split("x").map(Number);
const VIEW = `${W}x${Hh}`;
const NARROW = W <= 700;
const host = process.env.PSIBASE_HOST;
const ca = process.env.PSIBASE_CA;
const root = `${host}:${port}`;
const T = 60000;
const shots = process.env.SHOTS;
if (shots) fs.mkdirSync(shots, { recursive: true });
const origin = (app) => `https://${app}.${root}`;
const HOME = origin("home");
const words = (text) => (text ?? "").replace(/\s+/g, " ").trim();
// (A free name: four characters or more, with a digit.)
const NAME = `t${Array.from({ length: 5 }, () => String.fromCharCode(97 + Math.floor(Math.random() * 26))).join("")}${Math.floor(Math.random() * 90) + 10}`;
const tag = `[${ENGINE} ${VIEW}]`;

let failed = 0, passed = 0;
const reds = [];
const notes = [];
const check = (ok, what) => {
    if (!ok) throw new Error(what);
};
const red = (what) => {
    reds.push(what);
    console.log(`     RED  ${what}`);
};
const note = (what) => {
    notes.push(what);
    console.log(`     note ${what}`);
};
let page, context, browser, soft;
let shotN = 0;
const shot = async (name, p = page) => {
    if (shots) await p.screenshot({ path: `${shots}/trio-${ENGINE}-${VIEW}-${String(++shotN).padStart(2, "0")}-${name}.png` }).catch(() => {});
};
const finish = async () => {
    console.log(`${tag} ${passed} ok, ${failed} FAIL, ${reds.length} RED, ${notes.length} note(s); prompts of the passkey: ${soft?.asked.map((a) => `${a.op}@${a.rpId.split(".")[0]}${a.ok ? "" : "(refused)"}`).join(", ")}`);
    await browser?.close().catch(() => {});
    process.exit(failed || reds.length ? 1 : 0);
};
/** A step: a FAIL ends the walk (what follows stands on it) unless `goOn`. */
const step = async (label, fn, goOn = false) => {
    try {
        const said = await fn();
        passed += 1;
        console.log(`ok   ${tag} ${label}${said ? ` — ${said}` : ""}`);
    } catch (e) {
        failed += 1;
        console.log(`FAIL ${tag} ${label} — ${String(e?.message ?? e).slice(0, 3000)}`);
        let n = 0;
        if (shots) for (const p of context?.pages() ?? []) await p.screenshot({ path: `${shots}/trio-fail-${ENGINE}-${VIEW}-${failed}-${n++}.png` }).catch(() => {});
        for (const p of context?.pages() ?? []) console.log(`     at ${p.url().replace(/#.*/, "#<fragment>").slice(0, 200)}: "${words(await p.locator("body").innerText().catch(() => "")).slice(0, 400)}"`);
        if (!goOn) await finish();
    }
};

// ------------------------------------------------------------------ the browser
if (ENGINE === "webkit") {
    browser = await pw.webkit.launch({ headless: true });
    context = await browser.newContext({ ignoreHTTPSErrors: true, viewport: { width: W, height: Hh } });
    await firstContact(context, "webkit");
} else {
    const exe = process.env.CHROME ?? path.join(process.env.HOME, "Library/Caches/ms-playwright/chromium-1255/chrome-mac-arm64", "Google Chrome for Testing.app/Contents/MacOS/Google Chrome for Testing");
    // (The node's own certificate is pinned: the leaf the CA signed.)
    const key = execFileSync("openssl", ["x509", "-in", path.join(ca, `${host}.pem`), "-pubkey", "-noout"]);
    const der = execFileSync("openssl", ["pkey", "-pubin", "-outform", "der"], { input: key });
    browser = await pw.chromium.launch({ executablePath: exe, headless: true, args: [`--ignore-certificate-errors-spki-list=${createHash("sha256").update(der).digest("base64")}`, "--disable-features=LocalNetworkAccessChecks"] });
    context = await browser.newContext({ viewport: { width: W, height: Hh } });
}
soft = await softPasskeys(context, { prf: true });

// ------------------------------------------------------------------ part 3's recorder
// IN EVERY DOCUMENT OF HOME'S, AT THE TOP OF THE TAB, FROM ITS FIRST LINE: what Home's own page shows, written down
// at every change of the page (which does not wait for a frame to be drawn) and at every frame the browser draws.
// A line is kept when what is seen CHANGES, with how many looks saw the same: a state that was up for one frame is
// in the list. Nothing here touches the page.
await context.addInitScript(() => {
    if (!location.host.startsWith("home.") || window.top !== window) return;
    const started = performance.now();
    const seen = [];
    let asked = false;
    window.__trio = { seen, looks: 0 };
    const drawn = (el) => !!el && el.getClientRects().length > 0 && getComputedStyle(el).visibility !== "hidden";
    const look = () => {
        const body = document.body;
        if (!body) return;
        window.__trio.looks += 1;
        asked ||= /[?&]welcome(=|&|$)/.test(location.search);
        const tiles = document.getElementById("tiles");
        const lead = document.getElementById("lead");
        const on = document.querySelector("#stage > iframe.on");
        let front = "";
        try {
            front = on ? new URL(on.src).host.split(".")[0] : "";
        } catch {
            front = "?";
        }
        const now = {
            signed: body.dataset.signed ?? "",
            view: body.dataset.view ?? "",
            // THE LANDING PAGE, or any piece of it, drawn.
            landing: drawn(document.getElementById("desktop")),
            // (The account's apps are the home screen's icons, `#track .slot`; `#tiles` holds the store's reason where it has none to show.)
            tiles: (drawn(tiles) ? tiles.childElementCount : 0) + [...document.querySelectorAll("#track .slot")].filter(drawn).length,
            lead: drawn(lead) ? (lead.textContent ?? "") : "",
            find: drawn(document.getElementById("find")),
            front,
            frontShown: !!on && !on.hasAttribute("data-waiting"),
            asked,
            known: window.__home?.welcomeKnown ?? "",
        };
        const key = JSON.stringify(now);
        const last = seen[seen.length - 1];
        if (last && last.key === key) return void (last.looks += 1);
        seen.push({ at: Math.round(performance.now() - started), looks: 1, key, ...now });
    };
    // (The document itself: at this script's first line it has no root element yet, and observing nothing throws.)
    new MutationObserver(look).observe(document, { subtree: true, childList: true, attributes: true, characterData: true });
    const frame = () => {
        look();
        requestAnimationFrame(frame);
    };
    requestAnimationFrame(frame);
});

let opened;
context.on("page", (p) => {
    if (page && p !== page) opened = p;
});
page = await context.newPage();

// ------------------------------------------------------------------ looking, then pressing where it is drawn
const inWindow = (box, vp) => !!box && box.y >= 0 && box.y + box.height <= vp.height && box.x >= 0 && box.x + box.width <= vp.width;
/** A row of a panel that scrolls is brought up by the wheel over that panel, as a person does. Said, not a RED. */
const wheelTo = async (p, loc, panel, what) => {
    const vp = p.viewportSize();
    let turned = 0;
    for (let i = 0; i < 12 && !inWindow(await loc.boundingBox(), vp); i++) {
        const within = await p.locator(panel).boundingBox();
        if (!within) break;
        await p.mouse.move(within.x + within.width / 2, within.y + Math.min(within.height, vp.height - within.y) / 2);
        await p.mouse.wheel(0, 160);
        turned += 160;
        await p.waitForTimeout(120);
    }
    if (turned) note(`${what}: under the fold of ${panel} at ${VIEW}; the panel was scrolled ${turned}px by the wheel to reach it`);
};
const press = async (p, selector, what, panel) => {
    const loc = typeof selector === "string" ? p.locator(selector).first() : selector;
    await loc.waitFor({ state: "visible", timeout: T });
    const label = words(await loc.innerText().catch(() => "")) || "(no words)";
    const vp = p.viewportSize();
    if (panel) await wheelTo(p, loc, panel, `${what}: "${label}"`);
    let box = await loc.boundingBox();
    if (!inWindow(box, vp)) {
        red(`NOT IN THE WINDOW without scrolling: ${what}: "${label}" — ${VIEW}: at y ${Math.round(box?.y ?? -1)} to ${Math.round((box?.y ?? 0) + (box?.height ?? 0))} of ${vp.height}`);
        await loc.scrollIntoViewIfNeeded().catch(() => {});
        await p.waitForTimeout(200);
        box = await loc.boundingBox();
    }
    check(box, `${what}: "${label}" is not drawn`);
    // (A phone's finger: 44 by 44 at the least.)
    if (NARROW && (box.width < 43.5 || box.height < 43.5)) red(`SMALLER THAN 44x44 at ${VIEW}: ${what}: "${label}" is ${Math.round(box.width)}x${Math.round(box.height)}`);
    const x = box.x + box.width / 2, y = box.y + box.height / 2;
    const covered = !(await loc.evaluate((el, [x, y]) => {
        const at = document.elementFromPoint(x, y);
        return !!at && (el === at || el.contains(at) || at.contains(el));
    }, [x, y]).catch(() => true));
    if (covered) red(`SOMETHING ELSE IS DRAWN OVER IT: ${what}: "${label}"`);
    await p.mouse.click(x, y);
    return label;
};
const hostOf = (p) => {
    try {
        return new URL(p.url()).host;
    } catch {
        return "";
    }
};
const homeState = (p = page) =>
    p.evaluate(() => ({ account: window.__home?.account ?? null, active: window.__home?.active ?? null, opened: window.__home?.opened ?? null, routes: window.__home?.routes ?? {}, frames: window.__home?.frames ?? [], known: window.__home?.welcomeKnown ?? null })).catch(() => ({}));
const drawnIn = (p, selector) => p.locator(selector).first().isVisible().catch(() => false);
const textOf = async (p, selector) => words(await p.locator(selector).first().innerText().catch(() => ""));
const until = async (what, fn, ms = T) => {
    const end = Date.now() + ms;
    for (;;) {
        const got = await fn().catch(() => undefined);
        if (got) return got;
        check(Date.now() < end, `${what}: not in ${ms / 1000} s`);
        await page.waitForTimeout(150);
    }
};

/** The vault's window, from the press of the invite's button to its end; `untilDone`: what ends this stretch. */
const throughVault = async (untilDone, what, ms = 150000) => {
    const end = Date.now() + ms;
    let acted = "";
    for (;;) {
        if (await untilDone()) return;
        check(Date.now() < end, `${what}: not in ${ms / 1000} s`);
        const v = opened && !opened.isClosed() ? opened : undefined;
        if (v && hostOf(v) === `vault.${root}`) {
            const title = words(await v.locator("#title").innerText().catch(() => ""));
            if (title !== "The account was not created" && (await v.locator("#act:not([hidden])").isVisible().catch(() => false))) {
                const label = words(await v.locator("#act").innerText().catch(() => ""));
                if (`${title}/${label}` !== acted) {
                    acted = `${title}/${label}`;
                    await press(v, "#act", `the vault's window, "${title}"`);
                }
            } else if (await v.locator("#fb-keep:not([hidden]) #fb-kept").isVisible().catch(() => false)) await press(v, "#fb-kept", "the vault's window: the passkey is kept");
        }
        // (No pause between looks while a page of Home's is up: part 3's pictures are taken here.)
        await picture();
        await page.waitForTimeout(40);
    }
};

// ------------------------------------------------------------------ part 3: the arrival, recorded
/** Pictures of Home's page for as long as the arrival lasts: one after the other, as fast as the engine gives them. */
const pictures = [];
let picturing = true;
const picture = async () => {
    if (!picturing || !shots) return;
    for (const p of context.pages()) {
        if (p.isClosed() || hostOf(p) !== `home.${root}`) continue;
        const n = pictures.length + 1;
        const file = `${shots}/trio-arrival-${ENGINE}-${VIEW}-${String(n).padStart(3, "0")}.png`;
        const before = Date.now();
        const state = await p.evaluate(() => ({ at: Math.round(performance.now()), signed: document.body?.dataset.signed ?? "", landing: !!document.getElementById("desktop") && !document.getElementById("desktop").hidden, front: window.__home?.active ?? null })).catch(() => null);
        if (!state) continue;
        await p.screenshot({ path: file }).catch(() => {});
        pictures.push({ n, file: path.basename(file), took: Date.now() - before, ...state });
    }
};
const recorded = (p = page) => p.evaluate(() => ({ looks: window.__trio?.looks ?? 0, seen: (window.__trio?.seen ?? []).map(({ key: _key, ...rest }) => rest) }));

await step(`3. ${NAME} SIGNS UP BY THE HOST'S INVITATION and arrives in Home: between "signed in" and Profile's welcome page NOTHING OF HOME'S LANDING PAGE IS DRAWN, not for one frame`, async () => {
    await page.goto(`${HOME}/`);
    await press(page, page.getByText("Sign up / Sign in", { exact: true }).first(), "Home, signed out");
    await page.waitForURL((u) => u.host === `supervisor.${root}`, { timeout: T });
    await press(page, "#view-welcome:not([hidden]) #start-providers button >> nth=0", "the sign-in page, New here?");
    await page.waitForURL((u) => u.host === `x-signup.${root}`, { timeout: T });
    await press(page, "#providers button >> nth=0", "the sign-up service's page");
    await page.waitForURL((u) => u.host === `invite.${root}` && u.pathname.startsWith("/i/"), { timeout: T });
    await page.locator("form #handle:not([disabled])").waitFor({ state: "visible", timeout: T });
    const field = await page.locator("form #handle").first().boundingBox();
    await page.mouse.click(field.x + field.width / 2, field.y + field.height / 2);
    await page.keyboard.type(NAME, { delay: 15 });
    await page.waitForFunction((want) => document.getElementById("handle-says")?.textContent?.includes(`${want} is free`), NAME, { timeout: T });
    await press(page, 'form button[type="submit"]', "the invite's page");
    // THE ARRIVAL: until an app is in front of Home as the new account (the welcome's first step), or, where none
    // comes, until Home has said for 15 s that nothing more is to be decided.
    let home, decidedAt = 0;
    await throughVault(async () => {
        for (const p of context.pages()) {
            if (p.isClosed() || hostOf(p) !== `home.${root}`) continue;
            const st = await homeState(p);
            if (st.account !== NAME) continue;
            home = p;
            if (st.active) return true;
            if (st.known === "decided") decidedAt ||= Date.now();
            if (decidedAt && Date.now() - decidedAt > 15000) return true;
        }
        return false;
    }, `did not end in Home as ${NAME}`);
    const invite = page;
    page = home;
    if (invite !== home) await invite.close().catch(() => {});
    opened = undefined;
    // (A little longer, recorded too: the step's own page comes up in its frame, and nothing of Home's shows after it.)
    for (const stop = Date.now() + 2500; Date.now() < stop; ) {
        await picture();
        await page.waitForTimeout(40);
    }
    picturing = false;
    const { looks, seen } = await recorded();
    const line = (s) => `+${s.at}ms x${s.looks} ${s.signed || "?"}${s.asked ? " welcome-asked" : ""} ${s.known || "-"} ${s.landing ? `LANDING(tiles ${s.tiles}, "${s.lead}"${s.find ? ", search" : ""})` : "ground"}${s.front ? ` front=${s.front}${s.frontShown ? "" : "(not drawn yet)"}` : ""}`;
    console.log(`     what Home showed, each change (${looks} looks in all; ${pictures.length} pictures${shots ? ` in ${shots}` : " not kept: no SHOTS"}):`);
    for (const s of seen) console.log(`       ${line(s)}`);
    if (pictures.length) console.log(`     pictures: ${pictures.map((x) => `${x.n}@${x.at}ms(${x.took}ms)${x.landing ? "LANDING" : ""}${x.front ? `:${x.front}` : ""}`).join(" ")}`);
    check(looks > 10 && seen.length > 0, `the recorder did not run in Home's page (${looks} looks)`);
    check(seen[0].signed !== "in", `the recorder started after Home was signed in (its first look: ${line(seen[0])}): the beginning was not seen`);
    check(seen.some((s) => s.asked), `the arrival did not ask for a welcome (no ?welcome in Home's address): ${home.url()}`);
    const signedAt = seen.findIndex((s) => s.signed === "in");
    check(signedAt >= 0, "Home was never seen signed in");
    const stepAt = seen.findIndex((s, i) => i >= signedAt && s.front !== "");
    check(stepAt >= 0, `NO WELCOME STEP CAME TO THE FRONT after the sign-up (is Profile one of a new account's apps on this network?): the last look: ${line(seen[seen.length - 1])}`);
    check(seen[stepAt].front === "profiles", `the app in front after the sign-up is ${seen[stepAt].front}, not Profile`);
    const flashes = seen.slice(0, stepAt + 1).filter((s) => s.landing || s.tiles > 0 || s.lead !== "" || s.find);
    check(flashes.length === 0, `HOME'S LANDING PAGE WAS DRAWN BEFORE THE WELCOME STEP, ${flashes.length} time(s): ${flashes.map(line).join(" | ")}`);
    const after = seen.slice(stepAt).filter((s) => s.landing);
    check(after.length === 0, `Home's landing page was drawn AFTER Profile came to the front: ${after.map(line).join(" | ")}`);
    const undecided = seen.slice(signedAt, stepAt).filter((s) => s.known === "undecided");
    const shown = await until("Profile's welcome page is drawn in its frame", async () => (await recorded()).seen.some((s) => s.front === "profiles" && s.frontShown), 30000);
    await shot("3-arrived");
    const flashed = pictures.filter((x) => x.landing);
    check(flashed.length === 0, `a picture caught Home's landing page: ${flashed.map((x) => x.file).join(", ")}`);
    return `signed in at +${seen[signedAt].at}ms, Profile in front at +${seen[stepAt].at}ms; in between ${seen.slice(signedAt, stepAt).reduce((n, s) => n + s.looks, 0)} looks, all the plain ground (${undecided.reduce((n, s) => n + s.looks, 0)} of them while the welcome was undecided); Profile's page drawn: ${!!shown}`;
});

// ------------------------------------------------------------------ part 1: the account panel
const ROLES = `https://roles.${root}/**`;
let blocked = 0;
const fails = (route) => (route.request().method() === "POST" ? ((blocked += 1), route.abort("failed")) : route.continue());
const openMe = async () => {
    if (!(await page.evaluate(() => document.body.dataset.panel === "me" && document.getElementById("panel-me")?.classList.contains("open")).catch(() => false))) await press(page, "#me", "the bar's account button");
    await page.locator("#panel-me.open").waitFor({ state: "visible", timeout: T });
};
const closeMe = async () => {
    if (await page.locator("#panel-me.open").isVisible().catch(() => false)) await press(page, "#me", "the bar's account button, to close its panel");
    await page.locator("#panel-me.open").waitFor({ state: "hidden", timeout: T });
};
const rolesSay = () =>
    page.evaluate(() => {
        const text = (id) => (document.getElementById(id)?.textContent ?? "").replace(/\s+/g, " ").trim();
        return { none: text("roles-none"), failed: text("roles-failed"), again: text("roles-again"), rows: document.querySelectorAll("#panel-me [data-role-enter]").length, head: [...document.querySelectorAll("#panel-me .head span")].map((s) => s.textContent).includes("Roles") };
    });

await step(`1a. ${NAME}'s account panel: the Roles heading and "You have no shared accounts yet."; no failure line, no "Try again"`, async () => {
    await openMe();
    const said = await until("the Roles section answers", async () => {
        const s = await rolesSay();
        return s.none || s.failed || s.rows ? s : undefined;
    }, 40000);
    await page.locator("#roles-none").scrollIntoViewIfNeeded().catch(() => {});
    await shot("1a-none");
    check(said.head && said.none === "You have no shared accounts yet." && said.failed === "" && said.again === "" && said.rows === 0, `the panel says ${JSON.stringify(said)}`);
    check(await drawnIn(page, "#roles-none"), "the line is in the page and not drawn");
    await closeMe();
    return JSON.stringify(said);
}, true);

await step(`1b. EVERY REQUEST TO THE ROLE REGISTRY FAILS in the browser: the panel says "Shared accounts could not be read." with "Try again", and NOT that there are none; "Try again" asks again; once the registry answers, "Try again" brings the first line back`, async () => {
    await context.route(ROLES, fails);
    // (What the browser asks that names the registry, wherever it is asked: said if the walk's hand was not on it.)
    const namesRoles = [];
    const hears = (r) => /roles/.test(r.url()) && namesRoles.push(`${r.method()} ${r.url().slice(0, 120)}`);
    context.on("request", hears);
    try {
        // (The panel keeps what the registry answered while the page is up: the page is loaded again, as a person
        // who opens Home again, so that the registry is asked anew.)
        await closeMe().catch(() => {});
        // (The registry is asked by the supervisor's host, which is a shared worker where the browser has one: a walk
        // can neither hear nor fail what a shared worker asks. From here the host runs in the supervisor's frame, the
        // way it does in a browser with no SharedWorker.)
        await context.addInitScript(() => {
            if (location.host.startsWith("supervisor.")) Object.defineProperty(window, "SharedWorker", { value: undefined, configurable: true });
        });
        await page.reload();
        await until(`Home is up again as ${NAME}`, async () => (await homeState(page)).account === NAME, T);
        await openMe();
        const said = await until("the Roles section says it could not be read", async () => {
            const s = await rolesSay();
            return s.failed || s.none || s.rows ? s : undefined;
        }, 60000);
        await page.locator("#roles-failed").scrollIntoViewIfNeeded().catch(() => {});
        await shot("1b-could-not-be-read");
        check(blocked > 0, `THE WALK DID NOT GET IN THE WAY of the registry's request in ${ENGINE} (none of ${ROLES} was seen; requests that name the registry: ${namesRoles.slice(0, 6).join(" | ") || "none that the walk can hear"}): the failure line is NOT SHOWN TO WORK here; the panel says ${JSON.stringify(said)}`);
        check(said.failed === "Shared accounts could not be read." && said.again === "Try again" && said.none === "" && said.rows === 0, `with ${blocked} request(s) failed the panel says ${JSON.stringify(said)}`);
        // "TRY AGAIN" WHILE IT STILL FAILS: asked again (a request more is seen), and the same line stands.
        const before = blocked;
        await press(page, "#roles-again", "the account panel, Roles", "#panel-me");
        await until(`"Try again" asks the registry again`, async () => blocked > before, 40000);
        const still = await until("the failure line is back after the second failure", async () => {
            const s = await rolesSay();
            return s.failed ? s : undefined;
        }, 40000);
        check(still.none === "" && (await page.locator("#panel-me.open").isVisible()), `after "Try again" failed: ${JSON.stringify(still)}; the panel stays open`);
        // THE REGISTRY ANSWERS AGAIN.
        await context.unroute(ROLES, fails);
        await press(page, "#roles-again", "the account panel, Roles", "#panel-me");
        const back = await until(`"Try again" brings the answer`, async () => {
            const s = await rolesSay();
            return s.none || s.rows ? s : undefined;
        }, 40000);
        await shot("1b-recovered");
        check(back.none === "You have no shared accounts yet." && back.failed === "" && back.again === "", `after the registry answered: ${JSON.stringify(back)}`);
        return `failed requests seen: ${blocked}; the lines: ${JSON.stringify(said)} → ${JSON.stringify(still)} → ${JSON.stringify(back)}`;
    } finally {
        await context.unroute(ROLES, fails).catch(() => {});
        await closeMe().catch(() => {});
    }
}, true);

// ------------------------------------------------------------------ part 2: "<A> opened <B>"
let A, B, nameA, nameB;
const frameOf = (app) => page.frames().find((f) => f.parentFrame() === page.mainFrame() && hostOf({ url: () => f.url() || "about:blank" }) === `${app}.${root}`);
/** The app is in front and its page is drawn in its frame. */
const inFront = (app) => until(`${app} in front, its page drawn`, async () => (await homeState()).active === app && (await page.evaluate((host) => [...document.querySelectorAll("#stage > iframe.on")].some((f) => new URL(f.src).host === host && !f.hasAttribute("data-waiting")), `${app}.${root}`)) && !!frameOf(app));
/** The person brings an app to the front by themselves, from Home's own menu (the bar's network button): the app's row among the open apps; an app that is not open, by "Home" there and its icon on the home screen. */
const byMenu = async (app) => {
    await press(page, "#net", "the bar's network button");
    await page.locator("#panel-net.open").waitFor({ state: "visible", timeout: T });
    const row = page.locator(`#panel-net [data-open="${app}"]:visible`).first();
    if (await row.isVisible().catch(() => false)) await press(page, row, "the network's menu, an open app", "#panel-net");
    else {
        await press(page, page.locator('#panel-net [data-do="desktop"]:visible').first(), "the network's menu, Home", "#panel-net");
        await press(page, `#track .slot[data-key="${app}"] .launch`, "the home screen, the app's icon");
    }
    await inFront(app);
};
/** The page of the app in front asks Home for an app: the message a link in it makes (common-lib `dock.open`), from its own frame. */
const asks = async (from, message) => {
    const frame = frameOf(from);
    check(frame, `${from} has no frame`);
    await frame.evaluate((m) => window.parent.postMessage({ dock: 1, type: "open-app", ...m }, "*"), message);
};
const row = () =>
    page.evaluate(() => {
        const box = (el) => {
            const r = el?.getBoundingClientRect();
            return r && r.width ? { top: Math.round(r.top), bottom: Math.round(r.bottom), left: Math.round(r.left), right: Math.round(r.right) } : null;
        };
        const line = document.getElementById("opened");
        const up = !!line && !line.hidden && line.getClientRects().length > 0;
        return {
            up,
            said: up ? (document.getElementById("opened-said")?.textContent ?? "") : "",
            back: up ? (document.getElementById("opened-back")?.textContent ?? "") : "",
            row: up ? box(line) : null,
            bar: box(document.getElementById("top")),
            stage: box(document.getElementById("stage")),
            frame: box(document.querySelector("#stage > iframe.on")),
            inBar: !!document.querySelector("#top #opened, #top [data-do^='opened']"),
            here: (document.querySelector("#here b")?.textContent ?? "").trim(),
        };
    });

await step(`2a. two of ${NAME}'s apps; the person opens the first by themselves, from the home screen: NO row under the bar`, async () => {
    // (The account's apps are the home screen's icons; a folder's key holds a colon, and the store is not one of the two.)
    const mine = await page.evaluate(() => [...document.querySelectorAll("#track .slot")].map((slot) => slot.dataset.key).filter((key) => !key.includes(":") && key !== "appstore"));
    A = process.env.TRIO_A ?? mine[0];
    B = process.env.TRIO_B ?? mine.find((app) => app !== A);
    check(A && B && A !== B && mine.includes(A) && mine.includes(B), `two apps of the account's are needed: it has ${JSON.stringify(mine)} (TRIO_A=${A}, TRIO_B=${B})`);
    await byMenu(A);
    nameA = (await row()).here;
    await page.waitForTimeout(800);
    const r = await row();
    check(!r.up && (await homeState()).opened === null, `a row is up after the person's own press: ${JSON.stringify(r)}`);
    return `the account's apps: ${mine.join(", ")}; A = ${A} ("${nameA}"), B = ${B}`;
});

await step(`2b. A's page asks Home for A's OWN place (a link to Home's address of it, as a post's permalink is): a move inside the same app, NO row`, async () => {
    await asks(A, { app: "home", path: `/@${A}/` });
    await page.waitForTimeout(1500);
    const [r, st] = [await row(), await homeState()];
    check(st.active === A && !r.up && st.opened === null, `after a move of its own: in front ${st.active}; row ${JSON.stringify(r)}`);
    return `in front: ${st.active}, at ${st.routes[A]}`;
}, true);

let placeA;
await step(`2c. A's PAGE ASKS HOME FOR B (nobody pressed anything in Home): B comes to the front and HOME SAYS SO in a row of its own under the bar, "<A> opened <B>." by the bar's names, with "Back" and "×"; B's frame starts under the row`, async () => {
    await inFront(A);
    placeA = (await homeState()).routes[A];
    await asks(A, { app: B, path: "/" });
    await inFront(B);
    const r = await until("the row is up", async () => {
        const now = await row();
        return now.up ? now : undefined;
    }, 10000);
    nameB = r.here;
    await shot("2c-opened");
    const st = await homeState();
    check(r.said === `${nameA} opened ${nameB}.`, `the row says "${r.said}"; the bar named them "${nameA}" and "${nameB}"`);
    check(r.back === "Back", `the row's button says "${r.back}"`);
    check(JSON.stringify(st.opened) === JSON.stringify({ asker: A, at: placeA, app: B }), `Home has ${JSON.stringify(st.opened)}; A was at ${placeA}`);
    check(!r.inBar && r.row.top >= r.bar.bottom - 1, `the row is IN THE BAR or over it: row ${JSON.stringify(r.row)}, bar ${JSON.stringify(r.bar)}`);
    check(r.stage.top >= r.row.bottom - 1 && r.frame && r.frame.top >= r.row.bottom - 1, `B'S PAGE IS UNDER THE ROW (covered): row ${JSON.stringify(r.row)}, stage ${JSON.stringify(r.stage)}, frame ${JSON.stringify(r.frame)}`);
    check(r.frame.bottom <= Hh + 1, `B's frame runs past the window: ${JSON.stringify(r.frame)} of ${Hh}`);
    // (It is not timed: still up after a while, with nothing pressed.)
    await page.waitForTimeout(6000);
    check((await row()).up, "the row went away by itself within 6 s");
    return `"${r.said}" at y ${r.row.top}–${r.row.bottom} (bar to ${r.bar.bottom}); B's frame from y ${r.frame.top}`;
});

await step(`2d. B's own move does not take the row down; "×" does, and B stays in front`, async () => {
    await asks(B, { app: "home", path: `/@${B}/` });
    await page.waitForTimeout(1200);
    check((await row()).up, "B took Home's row down by moving inside itself");
    await press(page, "#opened-close", "Home's row under the bar");
    await until("the row is gone", async () => !(await row()).up, 5000);
    const [r, st] = [await row(), await homeState()];
    check(st.active === B && st.opened === null && r.stage.top <= r.bar.bottom + 1, `after "×": in front ${st.active}; opened ${JSON.stringify(st.opened)}; the stage starts at ${r.stage.top} (bar to ${r.bar.bottom})`);
    return `in front: ${st.active}; the stage is back under the bar`;
}, true);

await step(`2e. the person opens A from Home's menu, A's page asks for B again, and "Back" IS A WHERE IT WAS: A in front at its place, no row, B still loaded`, async () => {
    await byMenu(A);
    check(!(await row()).up, "a row is up after the person's own press");
    placeA = (await homeState()).routes[A];
    await asks(A, { app: B, path: "/" });
    await inFront(B);
    await until("the row is up", async () => (await row()).up, 10000);
    await press(page, "#opened-back", "Home's row under the bar");
    await inFront(A);
    const [r, st] = [await row(), await homeState()];
    await shot("2e-back");
    check(st.active === A && st.routes[A] === placeA, `"Back" led to ${st.active} at ${st.routes[st.active]}; A was at ${placeA}`);
    check(!r.up && st.opened === null, `the row is still up after "Back": ${JSON.stringify(r)}`);
    check(st.frames.includes(B), `B was unloaded by "Back": frames ${JSON.stringify(st.frames)}`);
    check(new URL(page.url()).pathname.startsWith(`/@${A}`), `the tab's address after "Back": ${page.url()}`);
    return `in front: ${st.active} at ${st.routes[A]}; loaded: ${st.frames.join(", ")}`;
}, true);

await step(`2f. the row is up for B; the person opens another place from Home's own menu: the row is gone`, async () => {
    await asks(A, { app: B, path: "/" });
    await inFront(B);
    await until("the row is up", async () => (await row()).up, 10000);
    await byMenu(A);
    const [r, st] = [await row(), await homeState()];
    check(!r.up && st.opened === null && st.active === A, `after the person's own press: ${JSON.stringify(r)}; in front ${st.active}`);
    return "gone with the person's own move";
}, true);

await finish();
