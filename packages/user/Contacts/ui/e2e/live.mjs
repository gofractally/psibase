// live.mjs: THE CONTACTS PAGE SHOWS WHAT CHANGED WITHOUT BEING LOADED AGAIN. The page of the contacts service
// (../src, served at contacts.<network>/), a view of the service's client plugin: everything it shows is a live
// query of that plugin (../src/lib/plugin.ts), so a contact added, changed or removed shows by the query's next
// answer, and what the OTHER PERSON says of themselves in Profile shows in the row with nothing pressed here.
// (In the pattern of Profiles' walk, ../../../Profiles/ui/e2e/live.mjs.)
//
// TWO PEOPLE, each in a browser context of their own (their own passkey): A keeps the contacts, B is the contact.
//
//   1. A and B sign up by the host's invitation and are in Home; the welcome's page is passed by "Not now";
//   2. A opens Contacts from Home: its icon on the home screen.
//      Home shows the page in its frame; it says there are no contacts yet;
//   3. A CONTACT ADDED: "Add a contact", B's account typed, "Add". The row shows, and the count, with the window not
//      loaded again (a mark set in it before the press is still there);
//   4. PROFILE'S QUESTION comes up over Contacts (asked once, by the page's own call): A presses its Allow, and
//      the line under the list says people are shown as their profiles say;
//   5. THE OTHER PERSON CHANGES THEIR NAME: B opens Profile from Home and saves a display name. A's row shows it
//      with NOTHING PRESSED in A's window (the last press there was before B's) and without a reload;
//   6. A NICKNAME: A presses the row (the sheet shows the person as the row had them: B's new name), types a
//      nickname, "Save": the row's first line is the nickname, its second the account and B's name;
//   7. THE PAGE LOADED AGAIN comes back with the contact as it was, and the passkey is not asked for;
//   8. THE APPS SHEET: the "More" button, "Apps that may look up names": the sheet opens, and is closed again by
//      its own close button; the list is under it as before;
//   9. nothing is wider than the window; narrow: every control is at least 44 by 44; the page says nothing of how
//      it is built;
//  10. REMOVED: the row pressed, "Remove", "Remove" again: the page says there are no contacts, not loaded again.
// THE PASSKEY'S PROMPTS are counted for each step and said in its line; none is from another address than the
// vault's, and a step asks at most once.
// NOT RUN lines say what the walk does not do, and why (the "Not live" mark; an app in the apps sheet).
//
// One engine and ONE SIZE a run (VIEW); with no VIEW, both sizes one after the other. Presses are made where the
// thing is drawn: one that is not in the window, or that something is drawn over, or (narrow) that is smaller than
// 44 by 44, is a RED. WebKit is Playwright's WebKit with a software passkey (Vault e2e/soft-passkey.mjs): NOT Safari.
// Steps 1 to 3 end the walk when they fail (the rest stands on them). UNTIL=<n>: the walk ends after step n.
//
//   PSIBASE_HOST=<host> PSIBASE_CA=<the CA's directory> [WALK_BROWSER=webkit] [VIEW=1280x800] [SHOTS=<dir>] [UNTIL=<n>] [WAIT=<seconds a thing is waited for, 60>]
//   [PLAYWRIGHT_CORE=<a directory that holds node_modules/playwright-core>] [CHROME=<Chromium's executable>]
//       node live.mjs <https-port>
import { execFileSync, spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import fs from "node:fs";
import path from "node:path";
import { createRequire } from "node:module";
import { fileURLToPath } from "node:url";
import { atRest, menuDrawnForGood } from "../../../../system/MultiAuth/ui/e2e/press.mjs";
import { softPasskeys } from "../../../Vault/e2e/soft-passkey.mjs";
import { firstContact } from "../../../Supervisor/ui/e2e/first-contact.mjs";

const port = process.argv[2];
const lacking = ["PSIBASE_HOST", "PSIBASE_CA"].filter((name) => !process.env[name]);
if (!/^\d+$/.test(port ?? "") || lacking.length) {
    console.error(`not started: ${lacking.length ? `not set: ${lacking.join(", ")}` : "the first argument is the chain's https port"} (see the top of this file)`);
    process.exit(2);
}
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
const T = Number(process.env.WAIT ?? 60) * 1000;
const UNTIL = Number(process.env.UNTIL ?? 99);
const shots = process.env.SHOTS;
if (shots) fs.mkdirSync(shots, { recursive: true });
const HOME = `https://home.${root}`;
const APP = "contacts";
const PROFILE = "profiles";
const words = (text) => (text ?? "").replace(/\s+/g, " ").trim();
const letters = (n) => Array.from({ length: n }, () => String.fromCharCode(97 + Math.floor(Math.random() * 26))).join("");
// (Free names: four characters or more, with a digit.)
const NAME_A = `c${letters(5)}${Math.floor(Math.random() * 90) + 10}`;
const NAME_B = `d${letters(5)}${Math.floor(Math.random() * 90) + 10}`;
const SHOWN_B = `Walker ${letters(4)}`;
const NICK = `Pal ${letters(4)}`;
const tag = `[${ENGINE} ${VIEW}]`;
/** Words of how a thing is built: none belongs on the page. */
const BUILT = /\b(plugins?|wasm|graphql|pssz|pql|json|hooks?|supervisor|iframe|undefined|null|nan|quer(y|ies)|transactions?|blocks?|providers?|nodes?|rpc|https?)\b|\[object|_[a-z]/i;

let failed = 0, passed = 0;
const reds = [];
const check = (ok, what) => {
    if (!ok) throw new Error(what);
};
const red = (what) => {
    reds.push(what);
    console.log(`     RED  ${what}`);
};
/** The two people's devices; A's Contacts page (a frame of Home, or a tab of its own). */
let A, B, contacts, browser;
const devices = [];
const askedOf = (d) => d?.soft.asked.map((a) => `${a.op}@${a.rpId.split(".")[0]}${a.ok ? "" : "(refused)"}`) ?? [];
const finish = async () => {
    console.log(`${tag} ${passed} ok, ${failed} FAIL, ${reds.length} RED; prompts of the passkey: ${devices.map((d) => `${d.label} ${askedOf(d).length} (${askedOf(d).join(", ")})`).join("; ")}`);
    await browser?.close().catch(() => {});
    process.exit(failed || reds.length ? 1 : 0);
};
/** The window a view is drawn in: itself, or (a frame of Home) the page that holds it. */
const windowOf = (view) => (typeof view.page === "function" ? view.page() : view);
let shotN = 0;
const shot = async (view, name) => {
    if (shots) await windowOf(view).screenshot({ path: `${shots}/live-${ENGINE}-${VIEW}-${String(++shotN).padStart(2, "0")}-${name}.png` }).catch(() => {});
};
/** A step. `fatal`: a FAIL ends the walk (what follows stands on it). */
const step = async (n, label, fn, fatal = false) => {
    if (n > UNTIL) return;
    try {
        const said = await fn();
        passed += 1;
        console.log(`ok   ${tag} ${label}${said ? ` — ${said}` : ""}`);
    } catch (e) {
        failed += 1;
        console.log(`FAIL ${tag} ${label} — ${String(e?.message ?? e).slice(0, 3000)}`);
        let k = 0;
        for (const d of devices)
            for (const p of d.context.pages()) {
                if (shots) await p.screenshot({ path: `${shots}/live-fail-${ENGINE}-${VIEW}-${failed}-${k++}.png` }).catch(() => {});
                console.log(`     ${d.label} at ${p.url().slice(0, 200)}: "${words(await p.locator("body").innerText().catch(() => "")).slice(0, 300)}"`);
                for (const f of p.frames().slice(1)) console.log(`       frame ${f.url().slice(0, 120)}: "${words(await f.locator("body").innerText({ timeout: 2000 }).catch(() => "")).slice(0, 400)}"`);
            }
        for (const d of devices) for (const line of d.log.splice(0).slice(-6)) console.log(`     ${d.label} DIAG ${line}`);
        if (fatal) await finish();
    }
};
const notRun = (what) => console.log(`NOT RUN ${tag} ${what}`);

// ------------------------------------------------------------------ the browser, and a device for each person
if (ENGINE === "webkit") browser = await pw.webkit.launch({ headless: true });
else {
    const exe = process.env.CHROME ?? path.join(process.env.HOME, "Library/Caches/ms-playwright/chromium-1255/chrome-mac-arm64", "Google Chrome for Testing.app/Contents/MacOS/Google Chrome for Testing");
    // (The node's own certificate is pinned: the leaf the CA signed.)
    const key = execFileSync("openssl", ["x509", "-in", path.join(ca, `${host}.pem`), "-pubkey", "-noout"]);
    const der = execFileSync("openssl", ["pkey", "-pubin", "-outform", "der"], { input: key });
    browser = await pw.chromium.launch({ executablePath: exe, headless: true, args: [`--ignore-certificate-errors-spki-list=${createHash("sha256").update(der).digest("base64")}`, "--disable-features=LocalNetworkAccessChecks"] });
}
const device = async (label, name) => {
    const context = ENGINE === "webkit" ? await browser.newContext({ ignoreHTTPSErrors: true, viewport: { width: W, height: Hh } }) : await browser.newContext({ viewport: { width: W, height: Hh } });
    await firstContact(context, ENGINE);
    const d = { label, name, context, soft: await softPasskeys(context, { prf: true }), opened: undefined, page: undefined };
    context.on("page", (p) => {
        if (d.page && p !== d.page) d.opened = p;
    });
    // (What the pages complain of, for a FAIL's lines: nothing is decided by it.)
    d.log = [];
    context.on("console", (m) => {
        if (m.type() === "error" || m.type() === "warning") d.log.push(`${m.type()}: ${m.text().slice(0, 300)}`);
    });
    context.on("weberror", (e) => d.log.push(`error: ${String(e.error()?.message ?? e.error()).slice(0, 300)}`));
    d.page = await context.newPage();
    devices.push(d);
    return d;
};

// ------------------------------------------------------------------ looking, then pressing where it is drawn
const inWindow = (box, vp) => !!box && box.y >= 0 && box.y + box.height <= vp.height && box.x >= 0 && box.x + box.width <= vp.width;
/** Presses a thing of a view (a window, or a frame of one) where it is drawn. `at`: "end" presses near the right end. */
const press = async (view, selector, what, at) => {
    const p = windowOf(view);
    const loc = typeof selector === "string" ? view.locator(selector).first() : selector;
    await loc.waitFor({ state: "visible", timeout: T });
    const label = words(await loc.innerText().catch(() => "")) || words(await loc.getAttribute("aria-label").catch(() => "")) || "(no words)";
    const vp = p.viewportSize();
    // (A page in a frame of the window is pressed once the WINDOW shows that frame: a page can be ready inside a
    // frame its holder has not drawn yet, and a person presses what they see.)
    const holder = view !== p && view.parentFrame?.() === p.mainFrame() ? await view.frameElement() : undefined;
    if (holder)
        for (const end = Date.now() + 15000; ; ) {
            const shown = await holder.evaluate((el) => {
                const r = el.getBoundingClientRect();
                return r.width > 0 && document.elementFromPoint(r.x + r.width / 2, r.y + r.height / 2) === el;
            }).catch(() => false);
            if (shown) break;
            check(Date.now() < end, `${what}: "${label}": the window does not show the frame it is in`);
            await new Promise((go) => setTimeout(go, 50));
        }
    // (A menu slides in: the thing is looked at where it comes to rest, as a person waits for it. By the walks'
    // library's `atRest` (MultiAuth ui/e2e/press.mjs): two looks that agree before the menu has begun to move are not rest.)
    let box = await atRest(p, loc);
    if (!inWindow(box, vp)) {
        // (What is further down is scrolled to, as a person does. What is NOT to need scrolling is said by the step
        // that presses it: `at === "first-screen"`.)
        if (at === "first-screen") red(`NOT IN THE WINDOW without scrolling: ${what}: "${label}" — ${VIEW}: at y ${Math.round(box?.y ?? -1)} to ${Math.round((box?.y ?? 0) + (box?.height ?? 0))} of ${vp.height}`);
        await loc.scrollIntoViewIfNeeded().catch(() => {});
        box = await loc.boundingBox();
    }
    check(box, `${what}: "${label}" is not drawn`);
    // (A phone's finger: 44 by 44 at the least.)
    if (NARROW && (box.width < 43.5 || box.height < 43.5)) red(`SMALLER THAN 44x44 at ${VIEW}: ${what}: "${label}" is ${Math.round(box.width)}x${Math.round(box.height)}`);
    const x = at === "end" ? box.x + box.width - 12 : box.x + box.width / 2, y = box.y + box.height / 2;
    // (What is at that point of the WINDOW: the thing itself, or, for a thing in a frame, the frame that holds it.)
    // (A sheet that was closed fades for a moment over what is under it: a person waits that moment, and no longer.)
    let covered = true;
    for (const end = Date.now() + 1000; covered; ) {
        covered = !(await loc.evaluate((el) => {
            const r = el.getBoundingClientRect();
            const at = document.elementFromPoint(r.x + r.width / 2, r.y + r.height / 2);
            return !!at && (el === at || el.contains(at) || at.contains(el));
        }).catch(() => true));
        if (Date.now() > end) break;
        if (covered) await new Promise((go) => setTimeout(go, 50));
    }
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
const homeState = (p) => p.evaluate(() => ({ account: window.__home?.account ?? null, active: window.__home?.active ?? null, known: window.__home?.welcomeKnown ?? null })).catch(() => ({}));
const until = async (what, fn, ms = T) => {
    const end = Date.now() + ms;
    for (;;) {
        const got = await fn().catch(() => undefined);
        if (got) return got;
        check(Date.now() < end, `${what}: not in ${ms / 1000} s`);
        await new Promise((go) => setTimeout(go, 150));
    }
};
const by = (testid) => `[data-testid="${testid}"]`;
/** An app's own page ("/") in a window: the window itself, or a frame of it. */
const appIn = (p, app) => (hostOf(p) === `${app}.${root}` ? p : p.frames().find((f) => hostOf(f) === `${app}.${root}` && new URL(f.url()).pathname === "/"));
/** What the Contacts page shows now (run in the page). */
const snapshot = () => {
    const text = (node) => (node?.textContent ?? "").replace(/\s+/g, " ").trim();
    const seen = (node) => !!node && node.getClientRects().length > 0;
    const one = (testid, under = document) => under.querySelector(`[data-testid="${testid}"]`);
    // (A sheet that was closed is still there while it fades: "closing", and not gone.)
    const sheet = ["add-form", "change-form", "remove-confirm", "apps"].find((id) => seen(one(id))) ?? (document.querySelector('[role="dialog"]') ? "closing" : "");
    return {
        none: seen(one("no-contacts")),
        count: text(one("count")),
        notLive: seen(one("not-live")),
        rows: [...document.querySelectorAll('[data-testid="contact-row"]')].map((row) => ({ account: row.getAttribute("data-account"), name: text(one("name", row)), who: text(one("who", row)), bio: text(one("bio", row)), note: text(one("note", row)) })),
        line: text(one("profiles-line")),
        fault: seen(one("fault")) ? text(one("fault")) : "",
        sheet,
        title: sheet && sheet !== "closing" ? text(one(sheet).querySelector("h2")) : "",
        said: text(one("said")),
        sheetName: text(one("profile-name")),
        sheetApps: document.querySelectorAll('[data-testid="app-row"]').length,
        mark: window.__walkMark ?? null,
        pressed: window.__walkPressed ?? 0,
    };
};
const drawn = () => contacts.evaluate(snapshot);
/** A mark in A's Contacts page (gone if it is loaded again), and the time of the last press in it from now on. */
const mark = () =>
    contacts.evaluate(() => {
        if (!window.__walkMark) document.addEventListener("mousedown", () => (window.__walkPressed = Date.now()), true);
        return (window.__walkMark ??= `${Date.now()}-${Math.random()}`);
    });
const prompts = (d, before, label) => {
    const got = askedOf(d).slice(before);
    check(got.length <= 1 && got.every((p) => p.endsWith("@vault")), `${label}: ${d.label}'s passkey was asked for ${got.length} time(s): ${got.join(", ")}`);
    return `the passkey was asked for ${got.length} time(s)${got.length ? ` (${got.join(", ")})` : ""}`;
};

// ------------------------------------------------------------------ 1: two new people
const signUp = async (d) => {
    const NAME = d.name;
    let page = d.page;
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
    // (The vault's window, to its end: Home as the new account, with the welcome's first page in front or none to come.)
    let home, acted = "", decidedAt = 0;
    for (const end = Date.now() + 150000; !home; ) {
        check(Date.now() < end, `did not end in Home as ${NAME} in 150 s`);
        for (const p of d.context.pages()) {
            if (p.isClosed() || hostOf(p) !== `home.${root}`) continue;
            const st = await homeState(p);
            if (st.account !== NAME) continue;
            if (st.known === "decided") decidedAt ||= Date.now();
            if (st.active || (decidedAt && Date.now() - decidedAt > 15000)) home = p;
        }
        const v = d.opened && !d.opened.isClosed() ? d.opened : undefined;
        if (!home && v && hostOf(v) === `vault.${root}`) {
            const title = words(await v.locator("#title").innerText().catch(() => ""));
            if (title !== "The account was not created" && (await v.locator("#act:not([hidden])").isVisible().catch(() => false))) {
                const label = words(await v.locator("#act").innerText().catch(() => ""));
                if (`${title}/${label}` !== acted) {
                    acted = `${title}/${label}`;
                    await press(v, "#act", `the vault's window, "${title}"`);
                }
            } else if (await v.locator("#fb-keep:not([hidden]) #fb-kept").isVisible().catch(() => false)) await press(v, "#fb-kept", "the vault's window: the passkey is kept");
        }
        if (!home) await page.waitForTimeout(100);
    }
    const invite = page;
    d.page = page = home;
    if (invite !== home) await invite.close().catch(() => {});
    d.opened = undefined;
    // (The welcome's page for a name and a picture, where Home shows it: passed.)
    let passedBy = "";
    if ((await homeState(page)).active === PROFILE) {
        const welcome = await until("the welcome's page for a name and a picture", async () => {
            const f = page.frames().find((f) => hostOf(f) === `${PROFILE}.${root}` && new URL(f.url()).pathname === "/welcome.html");
            return f && (await f.locator("#skip").isVisible()) ? f : undefined;
        });
        passedBy = `; the welcome's page was passed by "${await press(welcome, "#skip", "the welcome's page for a name and a picture")}"`;
        await until("the welcome's page, gone", async () => !page.frames().some((f) => hostOf(f) === `${PROFILE}.${root}` && new URL(f.url()).pathname === "/welcome.html"));
    }
    return `in Home as ${NAME}; the passkey was asked for ${askedOf(d).length} time(s): ${askedOf(d).join(", ")}${passedBy}`;
};
A = await device("A", NAME_A);
B = await device("B", NAME_B);
await step(1, `1a. ${NAME_A} (who keeps the contacts) signs up by the host's invitation and is in Home`, () => signUp(A), true);
await step(1, `1b. ${NAME_B} (the contact) signs up the same way, in a browser context of their own`, () => signUp(B), true);

// ------------------------------------------------------------------ 2: the way to the page
/**
 * Opens an app from a window that shows Home, as a person does. `from`: "home" (the app's icon on Home's home screen,
 * which is brought to the front first where it is not: from the store's list by its "‹ Home", from an app by the
 * network's button and "Home"; an icon that is not in the window as it stands, on another page or in a folder, is a
 * RED: this walk's people have few apps and arrange none) or "me" (the account's menu).
 */
const openApp = async (d, app, from) => {
    const before = askedOf(d).length;
    const p = d.page;
    await p.bringToFront();
    d.opened = undefined;
    let how;
    if (from === "me") {
        if (!(await p.locator("#panel-me.open").isVisible().catch(() => false))) await press(p, "#me", "the bar's account button", "end");
        await p.locator("#panel-me.open").waitFor({ state: "visible", timeout: T });
        // (A row of the account's menu is looked for once the menu is drawn for good, by the library's wait: Home
        // draws its rows anew whenever what they say changes.)
        await menuDrawnForGood(p, "#panel-me.open", "the account's menu");
        how = `the account's menu, "${await press(p, `#panel-me [data-open="${app}"]`, "the account's menu")}"`;
    } else {
        // (The menu's "Home" is in it twice, as a row and as a cell of a phone's grid, and one of the two is shown:
        // `>> visible=true`, never a colon and "visible", which the page's build would make a rule of its stylesheet from.)
        const screen = p.locator("#launcher-root:not([hidden]) #track");
        how = "Home's home screen";
        if (await p.locator("#store-screen:not([hidden]) #store-back").isVisible().catch(() => false)) how = `the store's list, "${await press(p, "#store-back", "the store's list")}"; ${how}`;
        else if (!(await screen.isVisible().catch(() => false))) {
            if (!(await p.locator("#panel-net.open").isVisible().catch(() => false))) await press(p, "#net", "the bar's network button");
            await p.locator("#panel-net.open").waitFor({ state: "visible", timeout: T });
            how = `the network's menu, "${await press(p, '#panel-net.open [data-do="desktop"] >> visible=true', "the network's menu")}"; ${how}`;
        }
        await screen.waitFor({ state: "visible", timeout: T });
        how += `, "${await press(p, `#track .slot[data-key="${app}"] .launch`, "the home screen: the app's icon", "first-screen")}"`;
    }
    const view = await until(`the page of ${app}`, async () => appIn(p, app) ?? (d.opened && !d.opened.isClosed() ? appIn(d.opened, app) : undefined));
    return { view, before, said: `${how}; ${view === windowOf(view) ? "in a tab of its own" : "in Home's frame"}` };
};
/** A's Contacts page, drawn for the account: the empty page, or the list. */
const pageUp = () => until("the Contacts page, drawn for the account", async () => {
    const d = await drawn();
    return d.none || d.count ? d : undefined;
});
await step(2, `2. ${NAME_A} opens Contacts from Home; the page says there are no contacts yet`, async () => {
    const got = await openApp(A, APP, "home");
    contacts = got.view;
    const d = await pageUp();
    check(d.none && d.rows.length === 0 && !d.count, `a new account's page shows ${d.rows.length} row(s), "${d.count}"`);
    check(!d.notLive && !d.fault, `a new account's page says "${d.fault}"${d.notLive ? ', marked "Not live"' : ""}`);
    await shot(contacts, "empty");
    return `${got.said}; ${prompts(A, got.before, "on the way")}`;
}, true);

// ------------------------------------------------------------------ 3: a contact added
await step(3, `3. ${NAME_B} added as a contact shows in the list, and the count, with the page not loaded again`, async () => {
    const before = askedOf(A).length;
    const mine = await mark();
    await press(contacts, by("add"), "the Contacts page", "first-screen");
    await until('the sheet "Add a contact"', async () => (await drawn()).sheet === "add-form");
    await press(contacts, "#contact-who", "Add a contact, Account");
    await windowOf(contacts).keyboard.type(NAME_B, { delay: 10 });
    await press(contacts, `${by("add-form")} button[type="submit"]`, "Add a contact");
    const from = Date.now();
    const d = await until(`${NAME_B} in the list`, async () => {
        const now = await drawn();
        check(!now.said, `the sheet says "${now.said}"`);
        return now.rows.some((row) => row.account === NAME_B) ? now : undefined;
    });
    const took = Date.now() - from;
    check(d.mark === mine, "the page was loaded again");
    check(d.rows.length === 1 && d.rows[0].name === NAME_B && d.rows[0].who === `@${NAME_B}`, `the row shows "${d.rows[0]?.name}" / "${d.rows[0]?.who}" (${d.rows.length} row(s))`);
    check(d.count === "1 contact · kept on this device only", `the count says "${d.count}"`);
    await until("the sheet, gone", async () => (await drawn()).sheet === "");
    check(!d.notLive && !d.fault, `the page says "${d.fault}"${d.notLive ? ', marked "Not live"' : ""}`);
    await shot(contacts, "added");
    return `"${d.count}"; the row ${took} ms after the press; not loaded again; ${prompts(A, before, "adding")}`;
}, true);

// ------------------------------------------------------------------ 4: Profile's question
/** A sheet of `app` that Home shows over the app in front. */
const sheetOf = (d, app) => d.page.frames().find((f) => hostOf(f) === `${app}.${root}` && new URL(f.url()).pathname === "/approve.html" && !f.isDetached());
await step(4, `4. Profile's question comes up over Contacts, once; ${NAME_A} presses its Allow, and the list says people are shown as their profiles say`, async () => {
    const before = askedOf(A).length;
    const mine = (await drawn()).mark;
    const sheet = await until("Profile's question", async () => {
        const f = sheetOf(A, PROFILE);
        return f && (await f.locator(by("approve-yes")).isVisible()) ? f : undefined;
    }, 30000);
    const bar = words(await A.page.locator("#ask-app").innerText().catch(() => ""));
    const asks = `${words(await sheet.locator(by("approve-asker")).innerText().catch(() => ""))} ${words(await sheet.locator(by("approve-asks")).innerText().catch(() => ""))}`;
    check(/contacts/i.test(`${bar} ${asks}`), `the question does not name Contacts: "${bar}" / "${asks}"`);
    await shot(A.page, "question");
    const pressed = await press(sheet, by("approve-yes"), "Profile's question");
    await until("Profile's question, gone", async () => !sheetOf(A, PROFILE)).catch(async (e) => {
        const now = await sheet.evaluate(() => ({ says: document.getElementById("status")?.textContent ?? "", waits: !!document.getElementById("allow")?.disabled, body: document.body.innerText.replace(/\s+/g, " ").slice(0, 200) })).catch(() => ({}));
        throw new Error(`${e.message}; the question ${now.waits ? "is waiting for its answer to be kept" : "was not pressed, or was let go of"}${now.says ? `, and says "${now.says}"` : ""}: "${now.body}"`);
    });
    const d = await until("the line under the list, saying profiles are shown", async () => {
        const now = await drawn();
        return /as their profiles say/.test(now.line) ? now : undefined;
    }, 30000);
    check(d.mark === mine, "the page was loaded again");
    // (Asked once: no second question comes after the answer.)
    await new Promise((go) => setTimeout(go, 1500));
    check(!sheetOf(A, PROFILE), "Profile asks again after the answer");
    return `Home's bar: "${bar}"; "${asks.slice(0, 160)}"; pressed "${pressed}"; then: "${d.line.slice(0, 60)}"; ${prompts(A, before, "answering")}`;
});

// ------------------------------------------------------------------ 5: the other person changes their name
await step(5, `5. ${NAME_B} saves the display name "${SHOWN_B}" in Profile: ${NAME_A}'s row shows it with nothing pressed in ${NAME_A}'s window`, async () => {
    const beforeA = askedOf(A).length, beforeB = askedOf(B).length;
    const was = await drawn();
    check(was.rows[0]?.name === NAME_B, `before the change the row shows "${was.rows[0]?.name}"`);
    const got = await openApp(B, PROFILE, "me");
    const profile = got.view;
    await until(`${NAME_B}'s Profile page`, async () => (await profile.locator(`${by("display-name")}:not([disabled])`).isVisible()) && words(await profile.locator("#who").innerText()) === `@${NAME_B}`);
    await press(profile, by("display-name"), "the Profile page, Display name");
    await windowOf(profile).keyboard.type(SHOWN_B, { delay: 10 });
    await press(profile, by("save"), "the Profile page");
    const from = Date.now();
    await until(`"Saved" in ${NAME_B}'s Profile`, async () => words(await profile.locator(by("save-status")).innerText()) === "Saved");
    const saved = Date.now() - from;
    // A's window: nothing is pressed in it, and it is not brought to the front.
    const d = await until(`"${SHOWN_B}" in ${NAME_A}'s row`, async () => {
        const now = await drawn();
        return now.rows[0]?.name === SHOWN_B ? now : undefined;
    });
    const took = Date.now() - from;
    check(d.mark === was.mark, `${NAME_A}'s page shows it only because it was loaded again`);
    check(d.pressed === was.pressed && d.pressed < from, `${NAME_A}'s window was pressed meanwhile`);
    check(d.rows[0].who === `@${NAME_B}`, `the row's second line is "${d.rows[0].who}"`);
    check(!d.notLive && !d.fault, `the page says "${d.fault}"${d.notLive ? ', marked "Not live"' : ""}`);
    await shot(contacts, "named");
    return `"Saved" there ${saved} ms after the press; the row here ${took} ms after it; nothing pressed here, not loaded again; ${NAME_B}: ${prompts(B, beforeB, "saving the name")}; ${NAME_A}: ${prompts(A, beforeA, "looking")}`;
});

// ------------------------------------------------------------------ 6: a nickname
await step(6, `6. the nickname "${NICK}", saved in the row's sheet, is the row's first line; the account and "${SHOWN_B}" its second`, async () => {
    const before = askedOf(A).length;
    await windowOf(contacts).bringToFront();
    const mine = (await drawn()).mark;
    await press(contacts, `${by("contact-row")}[data-account="${NAME_B}"]`, "the list");
    const sheet = await until('the sheet "Change a contact"', async () => {
        const now = await drawn();
        return now.sheet === "change-form" ? now : undefined;
    });
    // (The sheet shows the person as the row had them: what the other person saved, with nothing read anew.)
    check(sheet.sheetName === SHOWN_B, `the sheet shows the person as "${sheet.sheetName}"`);
    await press(contacts, "#contact-called", "Change a contact, Nickname");
    await windowOf(contacts).keyboard.type(NICK, { delay: 10 });
    await press(contacts, `${by("change-form")} button[type="submit"]`, "Change a contact");
    const from = Date.now();
    const d = await until(`"${NICK}" in the row`, async () => {
        const now = await drawn();
        check(!now.said, `the sheet says "${now.said}"`);
        return now.rows[0]?.name === NICK && now.sheet === "" ? now : undefined;
    });
    check(d.mark === mine, "the page was loaded again");
    check(d.rows.length === 1 && d.rows[0].who === `@${NAME_B} · ${SHOWN_B}`, `the row's second line is "${d.rows[0].who}"`);
    await shot(contacts, "nickname");
    return `the row ${Date.now() - from} ms after the press: "${d.rows[0].name}" / "${d.rows[0].who}"; ${prompts(A, before, "saving the nickname")}`;
});

// ------------------------------------------------------------------ 7: loaded again
await step(7, "7. the page loaded again comes back with the contact as it was", async () => {
    const before = askedOf(A).length;
    const w = windowOf(contacts);
    await w.bringToFront();
    await w.reload();
    // (Home's frame: Home is what was loaded again, at the app's address in it, and shows the app again by itself.)
    if (w !== contacts) contacts = await until("the Contacts page in Home's frame, after Home was loaded again", async () => appIn(w, APP));
    const d = await until("the contact, drawn as it was", async () => {
        const now = await drawn();
        return now.rows[0]?.name === NICK && now.rows[0]?.who === `@${NAME_B} · ${SHOWN_B}` ? now : undefined;
    }, 45000);
    check(d.mark === null, "the window was not loaded again (its mark is still there)");
    check(d.rows.length === 1 && d.count === "1 contact · kept on this device only", `after the reload: ${d.rows.length} row(s), "${d.count}"`);
    check(/as their profiles say/.test(d.line) && !d.notLive && !d.fault, `after the reload the page says "${d.line}" / "${d.fault}"${d.notLive ? ', marked "Not live"' : ""}`);
    await new Promise((go) => setTimeout(go, 1500));
    check(!sheetOf(A, PROFILE), "Profile asks again after the reload");
    const got = askedOf(A).slice(before);
    check(got.length === 0, `the passkey was asked for after the reload: ${got.join(", ")}`);
    return `${w === contacts ? "the page" : "Home, which shows the page again by itself"} came back with "${d.rows[0].name}" / "${d.rows[0].who}"; the passkey was not asked for; Profile did not ask again`;
});

// ------------------------------------------------------------------ 8: the apps sheet
await step(8, '8. "Apps that may look up names" opens from the More button and is closed by its own button; the list is under it as before', async () => {
    const before = askedOf(A).length;
    const mine = await mark();
    await press(contacts, by("more-menu"), "the Contacts page", "first-screen");
    const item = contacts.getByRole("menuitem", { name: "Apps that may look up names" });
    await press(contacts, item, "the More menu");
    const d = await until("the apps sheet", async () => {
        const now = await drawn();
        return now.sheet === "apps" ? now : undefined;
    });
    check(d.title === "Apps that may look up names in your contacts", `the sheet's title is "${d.title}"`);
    check(d.sheetApps === 0, `a new account's sheet lists ${d.sheetApps} app(s)`);
    check(!d.fault, `the page says "${d.fault}"`);
    await shot(contacts, "apps");
    await press(contacts, `${by("dialog")} [data-slot="dialog-close"]`, "the apps sheet, its close button");
    const after = await until("the apps sheet, gone", async () => {
        const now = await drawn();
        return now.sheet === "" ? now : undefined;
    });
    check(after.mark === mine && after.rows.length === 1 && after.rows[0].name === NICK, `after the sheet: ${after.rows.length} row(s), "${after.rows[0]?.name}"${after.mark === mine ? "" : ", loaded again"}`);
    return `"${d.title}", no app; closed; ${prompts(A, before, "the apps sheet")}`;
});
notRun("an app in the apps sheet, and \"Take it back\": an app is there once the person allowed it to look up names, which another app's page has to ask for (Chat's \"Search my contacts\": Chat e2e/first-run.mjs walks the question); the sheet's rows are the page's unit tests' (../src/app.test.tsx)");

// ------------------------------------------------------------------ 9: the width, a finger's size, the words
await step(9, `9. nothing is wider than the window${NARROW ? "; every control is at least 44 by 44" : ""}; the page says nothing of how it is built`, async () => {
    const seen = await contacts.evaluate(() => {
        const text = (node) => (node.textContent ?? "").replace(/\s+/g, " ").trim();
        const shown = (el) => el.getClientRects().length > 0;
        const over = [...document.querySelectorAll("main *")].filter((el) => shown(el) && el.getBoundingClientRect().right > window.innerWidth + 0.5);
        return {
            page: document.documentElement.scrollWidth,
            window: window.innerWidth,
            over: over.slice(0, 3).map((el) => `${el.tagName.toLowerCase()} "${text(el).slice(0, 40)}"`),
            controls: [...document.querySelectorAll("main button, main a[href], main input, main textarea")].filter(shown).map((el) => ({ words: text(el).slice(0, 40) || el.getAttribute("aria-label") || el.tagName, w: el.getBoundingClientRect().width, h: el.getBoundingClientRect().height })),
            words: text(document.querySelector("main")),
        };
    });
    check(seen.page <= seen.window && seen.over.length === 0, `the page is ${seen.page} wide in a window of ${seen.window}${seen.over.length ? `: ${seen.over.join("; ")}` : ""}`);
    check(seen.controls.length > 0, "no control was measured");
    const under = NARROW ? seen.controls.filter((c) => c.w < 43.5 || c.h < 43.5) : [];
    check(under.length === 0, under.map((c) => `"${c.words}" is ${Math.round(c.w)}x${Math.round(c.h)}`).join("; "));
    // (The people's own words and names are theirs, not the page's.)
    const built = BUILT.exec([SHOWN_B, NICK, NAME_B, NAME_A].reduce((left, own) => left.replaceAll(own, ""), seen.words));
    check(!built, `THE PAGE SAYS HOW IT IS BUILT: "${built?.[0]}" in "${seen.words.slice(Math.max(0, (built?.index ?? 0) - 60), (built?.index ?? 0) + 60)}"`);
    return `${seen.page} of ${seen.window}; ${seen.controls.length} controls`;
});

// ------------------------------------------------------------------ 10: removed
await step(10, `10. ${NAME_B} removed: the page says there are no contacts, not loaded again`, async () => {
    const before = askedOf(A).length;
    const mine = await mark();
    await press(contacts, `${by("contact-row")}[data-account="${NAME_B}"]`, "the list");
    await until('the sheet "Change a contact"', async () => (await drawn()).sheet === "change-form");
    await press(contacts, contacts.locator(by("change-form")).getByRole("button", { name: "Remove", exact: true }), "Change a contact");
    const ask = await until("the question before removing", async () => {
        const now = await drawn();
        return now.sheet === "remove-confirm" ? now : undefined;
    });
    check(ask.title === `Remove ${NAME_B} from your contacts?`, `the question is "${ask.title}"`);
    check(ask.rows.length === 1, "the row went before the answer");
    await press(contacts, contacts.locator(by("remove-confirm")).getByRole("button", { name: "Remove", exact: true }), "the question before removing");
    const from = Date.now();
    const d = await until("the page with no contacts", async () => {
        const now = await drawn();
        check(!now.said, `the sheet says "${now.said}"`);
        return now.none && now.rows.length === 0 && now.sheet === "" ? now : undefined;
    });
    check(d.mark === mine, "the page was loaded again");
    await shot(contacts, "removed");
    return `no contacts ${Date.now() - from} ms after the press; not loaded again; ${prompts(A, before, "removing")}`;
});
notRun('the "Not live" mark: the page shows it when the plugin\'s answer says it is not kept current (the node keeps no more open, or Profile\'s answers ended); a walk cannot bring a node to that honestly. It is the page\'s and the plugin\'s unit tests\' (../src/app.test.tsx "Not live"; client-plugin tests/live.rs)');
notRun("finding, \"Show more\" (more than 20 contacts), saving the list as a file and bringing one in: not part of this walk; the page's unit tests have them");

await finish();
