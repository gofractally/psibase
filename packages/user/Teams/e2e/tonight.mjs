// TEAMS ON A PRODUCTION-MODE CHAIN, AS TWO PEOPLE USE IT. Each has a browser of their own and a passkey of their
// own; each signs up through the host's sign-up (an invite), lands in Home, adds Teams from the App Store in Home.
// A makes a team and invites B; B joins; each sees what the other wrote.
//
// The chain has the package installed (`psibase install Teams`, or booted with it): the package lists itself in the
// store, and nothing else is done for it. Nothing here is given a key, a flag or a secret.
//
// Run for one engine; BOTH SIZES (1280x800, then 390x844) are walked, each by a run of its own. Presses are made
// where the thing is drawn: one that is not in the window without scrolling, or that something else is drawn over,
// is a RED. The passkey's prompts are counted, for each person. WebKit is Playwright's WebKit with a software
// passkey (Vault e2e/soft-passkey.mjs): it is not Safari. Chromium takes the same software passkey, so that both
// engines are asked and counted the same way. (Supervisor ui/e2e/signup-steps.mjs `carryOn` is not used: its
// passkeys are Chromium's own virtual device, which WebKit does not have. The way through the sign-up here is
// Supervisor ui/e2e/two-accounts.mjs's, which is walked in both engines.)
// Two invitations of the host's sign-up service per size.
//
// NEVER RUN BY ITS AUTHOR (no chain was to be started for it): its first run is the integrator's. What it presses
// in Home, the store, the sign-up and the vault's window is taken from walks that are run on head (two-accounts.mjs,
// Home ui/e2e/safari-walk.mjs); what it presses in Teams is the page's own (site/js/app.js).
//
//   PSIBASE_HOST=<host> PSIBASE_CA=<the CA's directory> [WALK_BROWSER=webkit] [VIEW=1280x800] [SHOTS=<dir>]
//   [PLAYWRIGHT_CORE=<a directory that holds node_modules/playwright-core>] [CHROME=<Chromium's executable>]
//       node tonight.mjs <https-port>
import { execFileSync, spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import fs from "node:fs";
import path from "node:path";
import { createRequire } from "node:module";
import { fileURLToPath } from "node:url";
import { softPasskeys } from "../../Vault/e2e/soft-passkey.mjs";
import { firstContact } from "../../Supervisor/ui/e2e/first-contact.mjs";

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
const APP = "teams";
const shots = process.env.SHOTS;
if (shots) fs.mkdirSync(shots, { recursive: true });
const origin = (app) => `https://${app}.${root}`;
const words = (text) => (text ?? "").replace(/\s+/g, " ").trim();
// (A free name has four characters or more and a digit in it.)
const letters = () => Array.from({ length: 5 }, () => String.fromCharCode(97 + Math.floor(Math.random() * 26))).join("");
const A = `a${letters()}${Math.floor(Math.random() * 90) + 10}`;
const B = `b${letters()}${Math.floor(Math.random() * 90) + 10}`;
const tag = `[${ENGINE} ${VIEW}]`;

let failed = 0,
    passed = 0,
    invitations = 0;
const reds = [];
const check = (ok, what) => {
    if (!ok) throw new Error(what);
};
const red = (what) => {
    reds.push(what);
    console.log(`     RED  ${what}`);
};
const people = [];
let browser;
const prompts = (p) => p.soft.asked.map((a) => `${a.op}@${a.rpId.split(".")[0]}${a.ok ? "" : "(refused)"}`);
const finish = async () => {
    console.log(`${tag} ${passed} ok, ${failed} FAIL, ${reds.length} RED; invitations of the sign-up service used: ${invitations}`);
    for (const p of people) console.log(`${tag} prompts of ${p.name}'s passkey: ${prompts(p).length}: ${prompts(p).join(", ") || "none"}`);
    await browser?.close().catch(() => {});
    process.exit(failed ? 1 : 0);
};
const step = async (label, fn) => {
    try {
        const said = await fn();
        passed += 1;
        console.log(`ok   ${tag} ${label}${said ? ` — ${said}` : ""}`);
    } catch (e) {
        failed += 1;
        console.log(`FAIL ${tag} ${label} — ${String(e?.message ?? e).slice(0, 3000)}`);
        for (const p of people) {
            let n = 0;
            for (const page of p.context.pages()) {
                if (shots) await page.screenshot({ path: `${shots}/fail-${ENGINE}-${VIEW}-${p.name}-${n++}.png` }).catch(() => {});
                console.log(`     ${p.name} at ${page.url().replace(/#.*/, "#<fragment>").slice(0, 200)}: "${words(await page.locator("body").innerText().catch(() => "")).slice(0, 300)}"`);
                // (What Teams itself says, with what lies under its Details.)
                const teams = teamsOf(page);
                if (teams) console.log(`     ${p.name}'s Teams page: "${words(await teams.locator("body").innerText().catch(() => "")).slice(0, 400)}" details: "${words((await teams.locator("details.behind p").allTextContents().catch(() => [])).join(" / "))}"`);
            }
            console.log(`     ${p.name}'s console, last lines: ${p.said.slice(-6).join(" | ")}`);
        }
        await finish();
    }
};

// ------------------------------------------------------------------ the browser, and a person in it
if (ENGINE === "webkit") browser = await pw.webkit.launch({ headless: true });
else {
    const exe = process.env.CHROME ?? path.join(process.env.HOME, "Library/Caches/ms-playwright/chromium-1255/chrome-mac-arm64", "Google Chrome for Testing.app/Contents/MacOS/Google Chrome for Testing");
    // (The node's own certificate is pinned: the leaf the scratch CA signed.)
    const key = execFileSync("openssl", ["x509", "-in", path.join(ca, `${host}.pem`), "-pubkey", "-noout"]);
    const der = execFileSync("openssl", ["pkey", "-pubin", "-outform", "der"], { input: key });
    browser = await pw.chromium.launch({ executablePath: exe, headless: true, args: [`--ignore-certificate-errors-spki-list=${createHash("sha256").update(der).digest("base64")}`, "--disable-features=LocalNetworkAccessChecks"] });
}
const hostOf = (page) => {
    try {
        return new URL(page.url()).host;
    } catch {
        return "";
    }
};
/** The app's frame in Home: a frame of Home's own page, at the app's host. */
const frameIn = (page, app) => page.frames().find((f) => f.parentFrame() === page.mainFrame() && hostOf(f) === `${app}.${root}`);
const teamsOf = (page) => frameIn(page, APP);

/** A person: a browser profile of their own (nothing is shared with the other's), and a passkey device of their own. */
const person = async (name) => {
    const context = await browser.newContext({ viewport: { width: W, height: Hh }, ...(ENGINE === "webkit" ? { ignoreHTTPSErrors: true } : {}) });
    if (ENGINE === "webkit") await firstContact(context, "webkit");
    const p = { name, context, soft: await softPasskeys(context, { prf: true }), said: [], opened: undefined, page: undefined };
    const listen = (page) => {
        page.on("console", (m) => (m.type() === "error" || m.type() === "warning") && p.said.push(`${hostOf(page).split(".")[0]}: ${m.text().slice(0, 200)}`));
        page.on("pageerror", (e) => p.said.push(`${hostOf(page).split(".")[0]} threw: ${String(e).slice(0, 200)}`));
    };
    context.on("page", (page) => {
        listen(page);
        if (p.page && page !== p.page) p.opened = page;
    });
    p.page = await context.newPage();
    people.push(p);
    return p;
};

// ------------------------------------------------------------------ looking, then pressing where it is drawn
/** Presses what `locator` (of Home's page or of a frame in it) draws, at its middle, if a person could: in the window and with nothing over it. */
const press = async (p, locator, what) => {
    const loc = locator.first();
    await loc.waitFor({ state: "visible", timeout: T });
    const label = words(await loc.innerText().catch(() => "")) || words(await loc.getAttribute("aria-label").catch(() => "")) || "(no words)";
    // (A locator's box is in the tab's window, whichever frame it is of.)
    let box = await loc.boundingBox();
    const vp = p.page.viewportSize();
    const page = loc.page();
    if (!box || box.y < 0 || box.y + box.height > vp.height || box.x < 0 || box.x + box.width > vp.width) {
        red(`NOT IN THE WINDOW without scrolling: ${p.name}, ${what}: "${label}" — at y ${Math.round(box?.y ?? -1)} to ${Math.round((box?.y ?? 0) + (box?.height ?? 0))} of ${vp.height}`);
        await loc.scrollIntoViewIfNeeded().catch(() => {});
        await page.waitForTimeout(200);
        box = await loc.boundingBox();
    }
    check(box, `${what}: "${label}" is not drawn`);
    // (Asked in the element's own document, at its own middle there.)
    const covered = !(await loc
        .evaluate((el) => {
            const r = el.getBoundingClientRect();
            const at = el.ownerDocument.elementFromPoint(r.left + r.width / 2, r.top + r.height / 2);
            return !!at && (el === at || el.contains(at) || at.contains(el));
        })
        .catch(() => true));
    if (covered) red(`SOMETHING ELSE IS DRAWN OVER IT: ${p.name}, ${what}: "${label}"`);
    if (box.width < 44 || box.height < 44) {
        // (Said once for each control: a thing to press is 44 points each way. A link in a sentence is not held to it.)
        const key = `${what}/${label}`;
        if (!press.small.has(key) && (await loc.evaluate((el) => el.tagName === "BUTTON" || el.tagName === "INPUT").catch(() => false))) (press.small.add(key), console.log(`     note ${what}: "${label}" is ${Math.round(box.width)}x${Math.round(box.height)}`));
    }
    await page.mouse.click(box.x + box.width / 2, box.y + box.height / 2);
    return label;
};
press.small = new Set();
/** Types into a field a person pressed first. */
const type = async (p, locator, text, what) => {
    await press(p, locator, what);
    await locator.page().keyboard.type(text, { delay: 15 });
};
const until = async (p, what, f, ms = T) => {
    const end = Date.now() + ms;
    for (;;) {
        if (await f().catch(() => false)) return;
        check(Date.now() < end, `${p.name} waited ${ms / 1000} s for ${what}`);
        await p.page.waitForTimeout(300);
    }
};
const homeState = (page) => page.evaluate(() => ({ account: window.__home?.account ?? null, active: window.__home?.active ?? null })).catch(() => ({}));

// ------------------------------------------------------------------ signing up (Supervisor ui/e2e/two-accounts.mjs)
/** The vault's window, from the press of "Create passkey" to its end; `done`: what ends this stretch. */
const throughVault = async (p, done, what, ms = 150000) => {
    const end = Date.now() + ms;
    let acted = "";
    for (;;) {
        if (await done()) return;
        check(Date.now() < end, `${what}: not in ${ms / 1000} s`);
        const v = p.opened && !p.opened.isClosed() ? p.opened : undefined;
        if (v && hostOf(v) === `vault.${root}`) {
            const title = words(await v.locator("#title").innerText().catch(() => ""));
            if (title !== "The account was not created" && (await v.locator("#act:not([hidden])").isVisible().catch(() => false))) {
                const label = words(await v.locator("#act").innerText().catch(() => ""));
                if (`${title}/${label}` !== acted) {
                    acted = `${title}/${label}`;
                    await press(p, v.locator("#act"), `the vault's window, "${title}"`);
                }
            } else if (await v.locator("#fb-keep:not([hidden]) #fb-kept").isVisible().catch(() => false)) await press(p, v.locator("#fb-kept"), "the vault's window: the passkey is kept");
        }
        await p.page.waitForTimeout(300);
    }
};
const signUp = async (p) => {
    const page = p.page;
    await page.goto(`${origin("home")}/`);
    await press(p, page.getByText("Sign up / Sign in", { exact: true }), "Home, signed out");
    await page.waitForURL((u) => u.host === `supervisor.${root}`, { timeout: T });
    await press(p, page.locator("#view-welcome:not([hidden]) #start-providers button >> nth=0"), "the sign-in page, New here?");
    await page.waitForURL((u) => u.host === `x-signup.${root}`, { timeout: T });
    await press(p, page.locator("#providers button >> nth=0"), "the sign-up service's page");
    invitations += 1;
    await page.waitForURL((u) => u.host === `invite.${root}` && u.pathname.startsWith("/i/"), { timeout: T });
    await type(p, page.locator("form #handle:not([disabled])"), p.name, "the invite's page, the name");
    await page.waitForFunction((want) => document.getElementById("handle-says")?.textContent?.includes(`${want} is free`), p.name, { timeout: T });
    await press(p, page.locator('form button[type="submit"]'), "the invite's page");
    let home;
    await throughVault(
        p,
        async () => {
            for (const at of p.context.pages()) if (!at.isClosed() && hostOf(at) === `home.${root}` && (await homeState(at)).account === p.name) return (home = at), true;
            return false;
        },
        `${p.name} did not end in Home`,
    );
    if (page !== home) await page.close().catch(() => {});
    p.page = home;
    p.opened = undefined;
    await home.waitForTimeout(2000);
    return `Home: ${JSON.stringify(await homeState(home))}; prompts: ${prompts(p).join(", ")}`;
};

// ------------------------------------------------------------------ in Home
/**
 * Another app's question, which Home puts on top (Profiles: may Teams show names; Files: room for Teams in the
 * person's files), once the person can answer it: whose it is, its words, and its frame. None: undefined.
 */
const questionOf = async (p) => {
    const ask = p.page.frames().find((f) => f.parentFrame() === p.page.mainFrame() && hostOf(f).endsWith(`.${root}`) && new URL(f.url()).pathname === "/approve.html");
    // (Home gives the page on top no press for a moment after it appears: `.hold`.)
    if (!ask || !(await p.page.locator("#ask:not([hidden]):not(.hold)").isVisible().catch(() => false)) || !(await ask.locator("#allow").isVisible().catch(() => false)) || words(await ask.locator("#allow").innerText()) === "") return undefined;
    const from = hostOf(ask).split(".")[0];
    return { ask, from, says: `${from}: ${words(await ask.locator("#asks").innerText().catch(() => ""))}` };
};
/** The person reads the question and allows it. The answer: its words. */
const allow = async (p, question) => {
    await press(p, question.ask.locator("#allow"), `the question of ${question.from}`);
    await until(p, "the question to be taken away", async () => !p.page.frames().includes(question.ask) || question.ask.isDetached(), 60000);
    return question.says;
};
/**
 * Questions are allowed while `done` is waited for; the words of each are the answer. `leave`: whose questions are
 * LEFT UNANSWERED meanwhile ("*": everybody's), for a step that holds what is drawn before the person answers.
 */
const allowing = async (p, what, done, ms = 120000, leave = []) => {
    const asked = [];
    const end = Date.now() + ms;
    for (;;) {
        if (await done().catch(() => false)) return asked;
        const question = await questionOf(p);
        check(Date.now() < end, `${p.name} waited ${ms / 1000} s for ${what}${asked.length ? `; allowed meanwhile: ${asked.join(" / ")}` : ""}${question ? `; on screen, unanswered: ${question.says}` : ""}`);
        if (question && !leave.includes("*") && !leave.includes(question.from)) asked.push(await allow(p, question));
        await p.page.waitForTimeout(300);
    }
};
/** Profiles' question, asked once a team is on screen, in its own words. */
const NAMES = "May @teams show people's names and pictures?";
/**
 * THE TEAM IS DRAWN BEFORE THE PERSON IS ASKED ABOUT NAMES: with the team `name` on screen (every other app's
 * question on the way allowed, Profiles' left unanswered the whole time), the people in it are shown by their
 * accounts; only then is Profiles' question waited for, read, and allowed. The answer: what was allowed.
 */
const teamThenNames = async (p, name) => {
    const teams = teamsOf(p.page);
    const asked = await allowing(p, `the team ${name}, drawn while nobody has answered Profiles`, async () => words(await teams.locator(".side h1").innerText()) === name && (await teams.locator(".card").count()) === 0, 180000, ["profiles"]).catch(async (e) => {
        throw new Error(`${e.message}; the form says: "${words(await teams.locator(".card .problem").innerText().catch(() => ""))}" (${words((await teams.locator(".card .problem details p").allTextContents().catch(() => [])).join(" / "))})`);
    });
    let question;
    await until(p, "Profiles' question about names, after the team was drawn", async () => (question = await questionOf(p))?.from === "profiles", T);
    check(question.says === `profiles: ${NAMES}`, `the question says: ${question.says}`);
    // (Still drawn behind the question, which nobody has answered.)
    check(words(await teams.locator(".side h1").innerText()) === name, `with the question up, Teams shows "${words(await teams.locator(".side h1").innerText())}"`);
    asked.push(await allow(p, question));
    return asked;
};
/** Home's own way to the App Store, pressed; then the store's card of Teams, its Add, and its Open. */
const addFromStore = async (p) => {
    const page = p.page;
    const way = page.locator('[data-open="appstore"]');
    // (Home's own list of the store, with its way to the store itself, is behind the App Store's icon on the home screen.)
    const icon = page.locator('#track .slot[data-key="appstore"] .launch');
    // A NEW ACCOUNT'S FIRST SCREEN IS A WELCOME PAGE (Profile's: a name and a picture, or "Not now"). The person
    // answers it as it offers, "Not now", and each one after it the same way, until Home shows its own screen.
    const shows = async () => {
        if (await icon.isVisible().catch(() => false)) return true;
        for (let i = 0; i < (await way.count()); i++) if (await way.nth(i).isVisible().catch(() => false)) return true;
        return false;
    };
    const welcomes = [];
    await until(
        p,
        "Home's way to the App Store to be drawn",
        async () => {
            if (await shows()) return true;
            const welcome = page.frames().find((f) => f.parentFrame() === page.mainFrame() && hostOf(f).endsWith(`.${root}`) && new URL(f.url()).pathname === "/welcome.html");
            if (welcome && (await welcome.locator("#skip").isVisible().catch(() => false))) {
                welcomes.push(`${hostOf(welcome).split(".")[0]}: "${await press(p, welcome.locator("#skip"), `the welcome page of ${hostOf(welcome).split(".")[0]}`).catch(() => "?")}"`);
                await page.waitForTimeout(500);
            }
            return false;
        },
        30000,
    ).catch(() => undefined);
    if (welcomes.length) console.log(`     note ${p.name} answered the welcome: ${welcomes.join(", ")}`);
    if (await icon.isVisible().catch(() => false)) {
        await press(p, icon, "Home, the App Store's icon");
        await page.waitForSelector("#store-screen:not([hidden])", { timeout: T }).catch(() => undefined);
    }
    let shown;
    for (let i = 0; i < (await way.count()); i++) if (await way.nth(i).isVisible().catch(() => false)) shown ??= way.nth(i);
    if (shown) await press(p, shown, "Home, the App Store");
    else {
        // (Not one press away at this size: said, and the store is gone to by Home's own address for it.)
        red(`${p.name}: Home draws no way to the App Store on its first screen at ${VIEW}`);
        await page.goto(`${origin("home")}/@appstore/`);
    }
    let store;
    await until(p, "the App Store in Home", async () => !!(store = frameIn(page, "appstore")) && (await store.locator('[data-testid="cards"], [data-testid="app-page"]').count()) > 0, 90000);
    const card = store.locator(`[data-testid="app-card"][data-app="${APP}"]`);
    if (!(await card.first().isVisible().catch(() => false))) {
        // (Not among the first cards: the person searches for it by its name.)
        await type(p, store.locator('[data-testid="search"]'), "Teams", "the store's search");
    }
    // (A card lower in the store's list is brought up as a person brings it up, by scrolling the list: said.)
    await card.first().waitFor({ timeout: T });
    const at = await card.first().boundingBox();
    if (at && (at.y < 0 || at.y + at.height > Hh)) {
        await card.first().scrollIntoViewIfNeeded();
        console.log(`     note ${p.name} scrolled the store's list to Teams' card (it was at y ${Math.round(at.y)} to ${Math.round(at.y + at.height)} of ${Hh})`);
    }
    const listed = words(await card.first().innerText({ timeout: T }));
    check(listed.includes("Teams"), `the store's card says "${listed}"`);
    await press(p, card, "the store's card of Teams");
    await store.locator(`[data-testid="app-page"][data-app="${APP}"]`).waitFor({ timeout: T });
    await press(p, store.locator('[data-testid="add-app"]'), "the store's page of Teams");
    await store.locator('[data-testid="in-dock"]').waitFor({ timeout: 120000 });
    return listed.slice(0, 120);
};
/**
 * From the store's page of Teams, Open: Teams in Home, ITS FIRST SCREEN DRAWN BEFORE ANY QUESTION IS ANSWERED. No
 * question is answered here (a page that waited for one would never be drawn, and this stops); and with the first
 * screen drawn none is on screen either: the first screen has its one thing to do and nothing over it.
 */
const openTeams = async (p) => {
    const store = frameIn(p.page, "appstore");
    if (store && (await store.locator('[data-testid="open-app"]').isVisible().catch(() => false))) await press(p, store.locator('[data-testid="open-app"]'), "the store's page of Teams, Open");
    else await press(p, p.page.locator(`[data-open="${APP}"]`), "Home, Teams");
    await allowing(p, "Teams' first screen in Home, with no question answered", async () => !!teamsOf(p.page) && (await teamsOf(p.page).locator("#app:not([aria-busy])").count()) === 1, 120000, ["*"]);
    const teams = teamsOf(p.page);
    const cannot = words(await teams.locator("#cannot-start").innerText({ timeout: 500 }).catch(() => ""));
    check(cannot === "", `Teams could not start: "${cannot}" (${words((await teams.locator("#cannot-start details p").allTextContents().catch(() => [])).join(" / "))})`);
    check((await homeState(p.page)).account === p.name, `Home is ${JSON.stringify(await homeState(p.page))}`);
    // The app's page asks through Home's frame and makes no frame of its own (its policy allows none).
    check(teams.childFrames().length === 0, `Teams' page holds ${teams.childFrames().length} frame(s) of its own: ${teams.childFrames().map((f) => f.url().slice(0, 80)).join(", ")}`);
    // With no team yet: "Create a team", in view, and no question over it.
    const card = teams.locator('.card input[name="team"]');
    await card.waitFor({ timeout: T });
    const title = words(await teams.locator(".card h2").first().innerText().catch(() => ""));
    check(title === "Create a team", `the first screen's card is titled "${title}"`);
    const over = await questionOf(p);
    check(!over, `over Teams' first screen a question is on screen: ${over?.says}`);
    return `"${title}", and no question on screen`;
};

// ------------------------------------------------------------------ in Teams
/** On a narrow window one pane is drawn at a time: Back, until the lists are. */
const toLists = async (p) => {
    const teams = teamsOf(p.page);
    for (let i = 0; i < 3; i++) {
        const pane = await teams.locator("#app").getAttribute("data-pane");
        if (!NARROW || pane === "side") return;
        await press(p, teams.locator(`#app > .${pane} .back`), "Teams, Back");
    }
};
const toConversation = async (p, id, title) => {
    const teams = teamsOf(p.page);
    if (words(await teams.locator(".main h2").innerText().catch(() => "")) === title && (await teams.locator(".main textarea").isVisible().catch(() => false))) return;
    await toLists(p);
    await press(p, teams.locator(`[data-conversation="${id}"]`), `Teams, ${title}`);
    await until(p, title, async () => words(await teams.locator(".main h2").innerText()) === title && (await teams.locator(".main textarea").isVisible()));
};
const say = async (p, text) => {
    const teams = teamsOf(p.page);
    await type(p, teams.locator(".main textarea"), text, "Teams, the message box");
    // (The arrow where it is drawn; Return where a keyboard sends.)
    if (await teams.locator(".main .send").isVisible().catch(() => false)) await press(p, teams.locator(".main .send"), "Teams, Send");
    else await p.page.keyboard.press("Enter");
};
/** `text` among the conversation's lines. What the page said meanwhile (a refusal is on screen for seconds only) is in the failure. */
const reads = async (p, text, ms = 120000) => {
    const teams = teamsOf(p.page);
    const meanwhile = new Set();
    const asked = await allowing(
        p,
        `"${text}" in ${words(await teams.locator(".main h2").innerText().catch(() => ""))}`,
        async () => {
            const notice = words(await teams.locator("#notice").innerText({ timeout: 100 }).catch(() => ""));
            if (notice) meanwhile.add(notice);
            return (await teams.locator(".main .line p").allInnerTexts()).some((t) => t.includes(text));
        },
        ms,
    ).catch((e) => {
        throw new Error(`${e.message}${meanwhile.size ? `; Teams said: ${[...meanwhile].join(" / ")}` : ""}`);
    });
    return asked;
};
const shot = async (p, name) => shots && (await p.page.screenshot({ path: `${shots}/${ENGINE}-${VIEW}-${name}.png` }).catch(() => {}));

// ------------------------------------------------------------------ the walk
const a = await person(A);
const b = await person(B);

await step(`${A} signs up by the host's sign-up, from Home: in Home as ${A}`, () => signUp(a));
await step(`${B} signs up the same way, in a browser of their own: in Home as ${B}`, () => signUp(b));

await step(`${A} finds Teams in the App Store, in Home, and adds it: the package listed itself`, async () => {
    const listed = await addFromStore(a);
    await shot(a, "01-store-added");
    return listed;
});
await step(`${A} opens it: Teams draws its first screen in Home, as ${A}, BEFORE ANY QUESTION IS ANSWERED and with none on screen, with no frame of its own and no refusal; with no team yet it offers to make one`, async () => {
    const first = await openTeams(a);
    await shot(a, "02-first-open");
    return first;
});
await step(`${A} makes the team Fractally: THE TEAM IS DRAWN BEFORE ${A} IS ASKED ABOUT NAMES ("${NAMES}", then allowed); it opens in # general, and what ${A} writes there is read back from their own files`, async () => {
    const teams = teamsOf(a.page);
    await type(a, teams.locator('.card input[name="team"]'), "Fractally", "Create a team, the name");
    await press(a, teams.locator(".card .primary"), "Create a team");
    const asked = await teamThenNames(a, "Fractally");
    await toConversation(a, "general", "# general");
    await say(a, `Welcome to the team, from ${A}.`);
    asked.push(...(await reads(a, `Welcome to the team, from ${A}.`)));
    await shot(a, "03-team-made");
    return `allowed on the way: ${asked.join(" / ") || "nothing was asked"}`;
});

await step(`${B} adds Teams from the App Store too (their first transaction: their keys are published with it, so a teammate can lock an invitation for them)`, async () => addFromStore(b));

await step(`${A} invites ${B}: the field takes a name as it is typed, and Teams says the invitation was made`, async () => {
    const teams = teamsOf(a.page);
    await toLists(a);
    await press(a, teams.locator('.side header button[aria-label="Invite people"]'), "Teams, Invite people");
    const field = teams.locator(".card input.person");
    await field.waitFor({ timeout: T });
    // What the field says to a browser and a password manager: an example, no name of its own.
    const says = await field.evaluate((el) => ({ name: el.getAttribute("name"), placeholder: el.getAttribute("placeholder"), autocomplete: el.getAttribute("autocomplete"), form: el.getAttribute("data-form-type") }));
    check(says.name === null && says.placeholder === "alice" && says.autocomplete === "off" && says.form === "other", `the field says ${JSON.stringify(says)}`);
    // (Typed as a person might: the page puts it in its form, nobody is asked to fix it.)
    await type(a, field, ` @${B.toUpperCase()}`, "Invite people, who");
    check((await field.inputValue()) === B, `typing " @${B.toUpperCase()}" left "${await field.inputValue()}" in the field`);
    await press(a, teams.locator(".card .primary"), "Invite people, Send invitation");
    let said = "";
    const asked = await allowing(a, "Teams to say the invitation was made", async () => (said = words(await teams.locator("#notice").innerText({ timeout: 200 }).catch(() => ""))).includes("was invited") || (await teams.locator(".card .problem:not(:empty)").count()) > 0, 180000);
    const problem = words(await teams.locator(".card .problem").innerText().catch(() => ""));
    check(said.includes(`${B} was invited`), `the invitation was refused: "${problem}" (${words((await teams.locator(".card .problem details p").allTextContents().catch(() => [])).join(" / "))}); Teams said "${said}"`);
    await shot(a, "04-invited");
    return `"${said}"; allowed on the way: ${asked.join(" / ") || "nothing was asked"}`;
});

await step(`${B} opens Teams (its first screen drawn before any question is answered) and joins from ${A}'s invitation: the team is drawn before ${B} is asked about names, and ${B} reads what ${A} wrote before they joined`, async () => {
    const asked = [];
    await openTeams(b);
    const teams = teamsOf(b.page);
    await press(b, teams.locator("#have-invitation"), "Create a team, Were you invited?");
    const field = teams.locator(".card input.person");
    await type(b, field, A, "Join a team, who invited you");
    await press(b, teams.locator(".card .primary"), "Join a team, Join");
    asked.push(...(await teamThenNames(b, "Fractally")));
    await toConversation(b, "general", "# general");
    asked.push(...(await reads(b, `Welcome to the team, from ${A}.`)));
    await shot(b, "05-joined");
    return `allowed on the way: ${asked.join(" / ") || "nothing was asked"}`;
});

await step(`${B} writes in # general, and ${A}'s page shows it without ${A} doing anything`, async () => {
    await say(b, `Hello, from ${B}.`);
    await reads(b, `Hello, from ${B}.`);
    await toConversation(a, "general", "# general");
    await reads(a, `Hello, from ${B}.`, 150000);
    const members = await teamsOf(a.page).locator(".main header .members span").innerText().catch(() => "");
    await shot(a, "06-a-sees-b");
    return `${A}'s page counts ${words(members)} member(s)`;
});

await step(`${A} answers, and ${B}'s page shows it without ${B} doing anything`, async () => {
    await say(a, `Seen, ${B}.`);
    await reads(a, `Seen, ${B}.`);
    await reads(b, `Seen, ${B}.`, 150000);
    await shot(b, "07-b-sees-a");
});

await step("the passkey was asked for once by each person, to make it, and never again; neither page of Teams made a frame or said it could not reach the keys", async () => {
    for (const p of people) {
        const teams = teamsOf(p.page);
        check(teams && teams.childFrames().length === 0, `${p.name}'s Teams page holds a frame of its own`);
        const blocked = p.said.filter((line) => /Content Security Policy|Refused to frame/i.test(line) && line.startsWith(`${APP}:`));
        check(blocked.length === 0, `${p.name}'s Teams page was refused something by its policy: ${blocked.slice(0, 3).join(" | ")}`);
        // (More than the one that made it is said, and the walk goes on: how many a person meets is what is counted.)
        if (prompts(p).join(", ") !== "create@vault") red(`${p.name}'s passkey was asked ${prompts(p).length} time(s): ${prompts(p).join(", ")}`);
    }
    return people.map((p) => `${p.name}: ${prompts(p).join(", ")}`).join("; ");
});

// AN APP IS USED IN HOME, NEVER AT ITS OWN ADDRESS: the one visit of this walk that does not enter by www or Home.
// In a tab of its own, so that the person's Home is left as it is. What is true today and must stay true: the visit
// LEAVES THE APP'S HOST, and nothing of the app is drawn there on the way: not its content, and no sign-in of its
// own. (Where the node has no session for the app's host it sends the visit on before the app's page is loaded;
// where it has one the page hands the tab to Home itself, common-lib `onlyInHome`.)
await step(`${A} opens Teams's own address in a tab of its own: the visit leaves Teams's host, and Teams's page draws nothing of its own there, no content and no sign-in`, async () => {
    const tab = await a.context.newPage();
    const here = `teams.${root}`;
    const went = [];
    const drawn = [];
    const supervisorFramed = [];
    tab.on("framenavigated", (f) => {
        if (f === tab.mainFrame()) went.push(f.url());
        else if (hostOf(tab) === here && f.url().includes(`//supervisor.${root}/`)) supervisorFramed.push(f.url());
    });
    // (Every document of the app's host that is not the node's own entering page: what it shows is kept.)
    tab.on("domcontentloaded", async () => {
        try {
            const u = new URL(tab.url());
            if (u.host === here && u.pathname !== "/common/enter") drawn.push(`${u.pathname}: "${words(await tab.locator("body").innerText({ timeout: 2000 })).slice(0, 200)}"`);
        } catch {
            /* the document was left before it could be read: nothing of it was there to see */
        }
    });
    await tab.goto(`https://${here}/`, { waitUntil: "commit" });
    await tab.waitForURL((u) => u.host !== here, { timeout: T });
    await tab.waitForLoadState("domcontentloaded").catch(() => {});
    const by = went.map((u) => new URL(u).host.split(".")[0]).filter((h, i, all) => h !== all[i - 1]);
    const said = drawn.filter((d) => !/: ""$/.test(d));
    check(said.length === 0, `Teams's page drew something at its own address: ${said.join(" | ")}`);
    check(supervisorFramed.length === 0, `Teams's page framed the supervisor at its own address: ${supervisorFramed.slice(0, 2).join(" | ")}`);
    const ended = new URL(tab.url());
    await tab.close();
    return `${by.join(" > ")}; ended at ${ended.host.split(".")[0]}${ended.pathname}`;
});
await finish();
