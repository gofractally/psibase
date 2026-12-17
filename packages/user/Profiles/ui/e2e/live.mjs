// live.mjs: THE PROFILE PAGE SHOWS WHAT CHANGED WITHOUT BEING LOADED AGAIN. The page of the profiles service
// (../src, served at profiles.<network>/), a view of the service's client plugin: everything it shows is a live
// query of that plugin (../src/plugin-live.ts), so a save, a picture set or removed, shows where it was made and in
// every other open window of the same account, with no reload and nothing pressed there.
//
//   1. a new person signs up by the host's invitation and is in Home; the welcome's page for a name and a picture,
//      which Home shows a new account, is passed by "Not now" (the name is given on the Profile page, below);
//   2. the person opens Profile from Home: the account's menu, "Profile". Home shows the page in its frame. The
//      passkey is asked for once at the most on the way;
//   3. the page is drawn for the account: its name, no words, no picture, no app that reads profiles;
//   4. a SECOND WINDOW of the same browser opens the page the same way, and is left alone from then on;
//   5-6. THE NAME AND A FEW WORDS: typed and saved in the first window. They show on the card AT ONCE, marked
//      "Saving…" (within a second of the press), then unmarked, with "Saved" beside the button; the window was not
//      loaded again (a mark set in it before the press is still there). The second window shows them, on its card
//      and in its form, with nothing pressed in it and without having been loaded again;
//   7. A PICTURE: chosen in the first window (a file given to the browser's own chooser; its bytes go to the plugin
//      as bytes). It shows at once (from the bytes, marked "Saving…"), then from the network; the second window
//      shows it too;
//   8. THE PICTURE REMOVED in the first window: the letter is back in both;
//   9. THE FIRST WINDOW LOADED AGAIN comes back with what was saved, and the passkey is not asked for;
//  10. A QUIET WHILE (QUIET seconds, 125: longer than a call is waited for) in which both windows are only looked
//      at, then the words changed in the first: the second shows them with nothing pressed;
//  11. THE SECOND WINDOW CLOSED: a name saved in the first shows there as before. (That the closed window's live
//      queries were stopped is not something a page shows: a NOT RUN line names the unit tests that say it.)
//  12. nothing is wider than the window; narrow: every control is at least 44 by 44; outside "Details" the page
//      says nothing of how it is built;
//  13. Home's Appearance (Settings) is the page's: Dark, then Light, each after a reload of the page.
// THE PASSKEY'S PROMPTS are counted for each of 2 and 5 to 11 and said in the step's line (who asked, for what);
// none is from another address than the vault's, and a step asks at most once.
// WHAT A PERSON FEELS is measured for each change and printed in the FELT lines at the end: from the press (for a
// picture: from the file given to the chooser) to "Saving…", to the change confirmed, to "Saved", and to the second
// window showing it. Each window writes down what it shows and when at every change of its page (it looks only);
// both read the device's one clock.
//
// THE TERMINAL (`clpsi open profiles`, ../../cli-view) is NOT WALKED HERE: its outline is at the end of this file,
// printed as NOT RUN lines.
//
// One engine and ONE SIZE a run (VIEW); with no VIEW, both sizes one after the other. Presses are made where the
// thing is drawn: one that is not in the window, or that something is drawn over, or (narrow) that is smaller than
// 44 by 44, is a RED. WebKit is Playwright's WebKit with a software passkey (Vault e2e/soft-passkey.mjs): NOT Safari.
// Steps 1 to 4 end the walk when they fail (the rest stands on them).
//
//   PSIBASE_HOST=<host> PSIBASE_CA=<the CA's directory> [WALK_BROWSER=webkit] [VIEW=1280x800] [SHOTS=<dir>] [QUIET=125]
//   [PLAYWRIGHT_CORE=<a directory that holds node_modules/playwright-core>] [CHROME=<Chromium's executable>]
//       node live.mjs <https-port>
import { execFileSync, spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import fs from "node:fs";
import path from "node:path";
import { createRequire } from "node:module";
import { fileURLToPath } from "node:url";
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
const T = 60000;
const shots = process.env.SHOTS;
if (shots) fs.mkdirSync(shots, { recursive: true });
const HOME = `https://home.${root}`;
const APP = "profiles";
const words = (text) => (text ?? "").replace(/\s+/g, " ").trim();
const letters = (n) => Array.from({ length: n }, () => String.fromCharCode(97 + Math.floor(Math.random() * 26))).join("");
// (Free names: four characters or more, with a digit.)
const NAME = `p${letters(5)}${Math.floor(Math.random() * 90) + 10}`;
const SHOWN = `Walker ${letters(4)}`;
const SAID = `Out on a walk, ${letters(5)}`;
const SAID_LATER = `Back from the walk, ${letters(5)}`;
const SHOWN_LAST = `Walker ${letters(4)} again`;
/** How long nothing is done before step 11's change: longer than a call is waited for (120 s). */
const QUIET = Number(process.env.QUIET ?? 125) * 1000;
const tag = `[${ENGINE} ${VIEW}]`;
/** Words of how a thing is built: none belongs on the page outside "Details". */
const BUILT = /\b(plugins?|wasm|graphql|pssz|pql|json|hooks?|supervisor|iframe|undefined|null|nan|quer(y|ies)|transactions?|blocks?|providers?|nodes?|rpc|https?)\b|\[object|_[a-z]/i;
/** A picture to choose: a PNG of one red dot, as a file of this walk's own. */
const PICTURE = { name: "walker.png", mimeType: "image/png", buffer: Buffer.from("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8DwHwAFBQIAX8jx0gAAAABJRU5ErkJggg==", "base64") };

let failed = 0, passed = 0;
/** What each change felt like, for the lines at the end. */
const felt = [];
const ms = (n) => (Number.isFinite(n) ? `${n} ms` : "not seen");
const reds = [];
const check = (ok, what) => {
    if (!ok) throw new Error(what);
};
const red = (what) => {
    reds.push(what);
    console.log(`     RED  ${what}`);
};
/** Home's page; the Profile page in the first window and in the second (each a tab of its own, or a frame of Home). */
let page, first, second, context, browser, soft;
const asked = () => soft?.asked.map((a) => `${a.op}@${a.rpId.split(".")[0]}${a.ok ? "" : "(refused)"}`) ?? [];
const finish = async () => {
    for (const t of felt) console.log(`FELT ${tag} ${t.label}: "Saving…" ${ms(t.saving)}; confirmed ${ms(t.shown)}${Number.isFinite(t.saved) ? `; "Saved" ${ms(t.saved)}` : ""}${Number.isFinite(t.second) ? `; the second window ${ms(t.second)}${Number.isFinite(t.secondSaving) ? ` (marked "Saving…" there at ${ms(t.secondSaving)})` : ""}` : ""}`);
    console.log(`${tag} ${passed} ok, ${failed} FAIL, ${reds.length} RED; prompts of the passkey: ${asked().length} (${asked().join(", ")})`);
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
const step = async (label, fn, fatal = false) => {
    try {
        const said = await fn();
        passed += 1;
        console.log(`ok   ${tag} ${label}${said ? ` — ${said}` : ""}`);
    } catch (e) {
        failed += 1;
        console.log(`FAIL ${tag} ${label} — ${String(e?.message ?? e).slice(0, 3000)}`);
        let n = 0;
        if (shots) for (const p of context?.pages() ?? []) await p.screenshot({ path: `${shots}/live-fail-${ENGINE}-${VIEW}-${failed}-${n++}.png` }).catch(() => {});
        for (const p of context?.pages() ?? []) console.log(`     at ${p.url().slice(0, 200)}: "${words(await p.locator("body").innerText().catch(() => "")).slice(0, 500)}"`);
        if (fatal) await finish();
    }
};
const notRun = (what) => console.log(`NOT RUN ${tag} ${what}`);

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
let opened;
context.on("page", (p) => {
    if (page && p !== page) opened = p;
});
page = await context.newPage();

// ------------------------------------------------------------------ looking, then pressing where it is drawn
const inWindow = (box, vp) => !!box && box.y >= 0 && box.y + box.height <= vp.height && box.x >= 0 && box.x + box.width <= vp.width;
/** Presses a thing of a view (a window, or a frame of one) where it is drawn. `at`: "end" presses near the right end. */
const press = async (view, selector, what, at) => {
    const p = windowOf(view);
    const loc = typeof selector === "string" ? view.locator(selector).first() : selector;
    await loc.waitFor({ state: "visible", timeout: T });
    const label = words(await loc.innerText().catch(() => "")) || "(no words)";
    const vp = p.viewportSize();
    // (A menu slides in: the thing is looked at where it comes to rest, as a person waits for it.)
    let box = await loc.boundingBox();
    for (const end = Date.now() + 3000; Date.now() < end; ) {
        await p.evaluate(() => new Promise((drawn) => requestAnimationFrame(() => requestAnimationFrame(drawn))));
        const next = await loc.boundingBox();
        const still = !!box && !!next && box.x === next.x && box.y === next.y && box.width === next.width && box.height === next.height;
        box = next;
        if (still) break;
    }
    if (!inWindow(box, vp)) {
        // (The Profile page is longer than a phone's window: what is further down is scrolled to, as a person does.
        // What is NOT to need scrolling is said by the step that presses it: `at === "first-screen"`.)
        if (at === "first-screen") red(`NOT IN THE WINDOW without scrolling: ${what}: "${label}" — ${VIEW}: at y ${Math.round(box?.y ?? -1)} to ${Math.round((box?.y ?? 0) + (box?.height ?? 0))} of ${vp.height}`);
        await loc.scrollIntoViewIfNeeded().catch(() => {});
        box = await loc.boundingBox();
    }
    check(box, `${what}: "${label}" is not drawn`);
    // (A phone's finger: 44 by 44 at the least.)
    if (NARROW && (box.width < 43.5 || box.height < 43.5)) red(`SMALLER THAN 44x44 at ${VIEW}: ${what}: "${label}" is ${Math.round(box.width)}x${Math.round(box.height)}`);
    const x = at === "end" ? box.x + box.width - 12 : box.x + box.width / 2, y = box.y + box.height / 2;
    // (What is at that point of the WINDOW: the thing itself, or, for a thing in a frame, the frame that holds it.)
    const covered = !(await loc.evaluate((el) => {
        const r = el.getBoundingClientRect();
        const at = document.elementFromPoint(r.x + r.width / 2, r.y + r.height / 2);
        return !!at && (el === at || el.contains(at) || at.contains(el));
    }).catch(() => true));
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
const homeState = (p = page) => p.evaluate(() => ({ account: window.__home?.account ?? null, active: window.__home?.active ?? null, known: window.__home?.welcomeKnown ?? null, appearance: window.__home?.appearance ?? null })).catch(() => ({}));
const until = async (what, fn, ms = T) => {
    const end = Date.now() + ms;
    for (;;) {
        const got = await fn().catch(() => undefined);
        if (got) return got;
        check(Date.now() < end, `${what}: not in ${ms / 1000} s`);
        await page.waitForTimeout(150);
    }
};
const by = (testid) => `[data-testid="${testid}"]`;
/** What a Profile page shows now (run in the page). */
const snapshot = () => {
    const text = (node) => (node?.textContent ?? "").replace(/\s+/g, " ").trim();
    const seen = (node) => !!node && node.getClientRects().length > 0;
    const one = (testid) => document.querySelector(`[data-testid="${testid}"]`);
    return {
        who: text(document.getElementById("who")),
        banner: seen(document.getElementById("banner")) ? text(document.getElementById("banner")) : "",
        name: text(one("shown-name")),
        account: text(one("shown-account")),
        bio: text(one("shown-bio")),
        saving: seen(one("pending")),
        picture: one("face")?.querySelector("img")?.getAttribute("src") ?? "",
        letter: text(document.getElementById("letter")),
        field: one("display-name")?.value ?? "",
        fieldBio: one("bio")?.value ?? "",
        fieldOff: !!one("display-name")?.disabled,
        status: text(one("save-status")),
        pictureStatus: text(one("picture-status")),
        canRemove: seen(one("remove-picture")),
        granted: text(one("granted")),
        mark: window.__walkMark ?? null,
    };
};
const drawn = (view) => view.evaluate(snapshot);
/**
 * Writes down, in a window, what its page shows at each change of it and when (the device's clock, which both
 * windows share), and when the mouse was last pressed in it. It looks only: nothing of the page is touched.
 */
const record = (view) =>
    view.evaluate(`((snap) => {
        window.__walkRec?.stop();
        const log = [];
        let pressed = 0;
        const note = () => log.push({ at: Date.now(), ...snap() });
        const down = () => (pressed = Date.now());
        const watch = new MutationObserver(note);
        watch.observe(document.querySelector("main"), { subtree: true, childList: true, attributes: true, characterData: true });
        document.addEventListener("mousedown", down, true);
        window.__walkRec = { log, pressed: () => pressed, stop: () => (watch.disconnect(), document.removeEventListener("mousedown", down, true)) };
        note();
    })(${snapshot})`);
const recorded = (view) => view.evaluate(() => ({ pressed: window.__walkRec.pressed(), log: window.__walkRec.log }));
/** The page, drawn for the account: its name in the corner, the form open. */
const pageUp = (view) => until("the Profile page, drawn for the account", async () => {
    const d = await drawn(view);
    return d.who === `@${NAME}` && !d.fieldOff && d.granted && d.granted !== "Loading" ? d : undefined;
});
/** A mark in a window: gone if the window is loaded again. */
const mark = (view) => view.evaluate(() => (window.__walkMark = `${Date.now()}-${Math.random()}`));

// ------------------------------------------------------------------ 1: a new person
await step(`1. ${NAME} signs up by the host's invitation and is in Home`, async () => {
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
        for (const p of context.pages()) {
            if (p.isClosed() || hostOf(p) !== `home.${root}`) continue;
            const st = await homeState(p);
            if (st.account !== NAME) continue;
            if (st.known === "decided") decidedAt ||= Date.now();
            if (st.active || (decidedAt && Date.now() - decidedAt > 15000)) home = p;
        }
        const v = opened && !opened.isClosed() ? opened : undefined;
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
    page = home;
    if (invite !== home) await invite.close().catch(() => {});
    opened = undefined;
    // (The welcome's page for a name and a picture, where Home shows it: passed. The name is given on the Profile page.)
    let passedBy = "";
    if ((await homeState()).active === APP) {
        const welcome = await until("the welcome's page for a name and a picture", async () => {
            const f = page.frames().find((f) => hostOf(f) === `${APP}.${root}` && new URL(f.url()).pathname === "/welcome.html");
            return f && (await f.locator("#skip").isVisible()) ? f : undefined;
        });
        await shot(page, "welcome");
        passedBy = `; the welcome's page was passed by "${await press(welcome, "#skip", "the welcome's page for a name and a picture")}"`;
        await until("the welcome's page, gone", async () => !page.frames().some((f) => hostOf(f) === `${APP}.${root}` && new URL(f.url()).pathname === "/welcome.html"));
    }
    return `in Home as ${NAME}; the passkey was asked for ${asked().length} time(s): ${asked().join(", ")}${passedBy}`;
}, true);

// ------------------------------------------------------------------ 2: the way to the page
/** The Profile page's own document ("/"), in a window: the window itself, or a frame of it. */
const profileIn = (p) => (hostOf(p) === `${APP}.${root}` ? p : p.frames().find((f) => hostOf(f) === `${APP}.${root}` && new URL(f.url()).pathname === "/"));
/** Opens the Profile page from a window that shows Home, as a person does: the account's menu, "Profile". Returns the view and how it was reached. */
const openProfile = async (homePage) => {
    const before = asked().length;
    await homePage.bringToFront();
    if (!(await homePage.locator("#panel-me.open").isVisible().catch(() => false))) await press(homePage, "#me", "the bar's account button", "end");
    await homePage.locator("#panel-me.open").waitFor({ state: "visible", timeout: T });
    opened = undefined;
    const how = `the account's menu, "${await press(homePage, `#panel-me [data-open="${APP}"]`, "the account's menu")}"`;
    const view = await until("the Profile page", async () => profileIn(homePage) ?? (opened && !opened.isClosed() ? profileIn(opened) : undefined));
    await pageUp(view);
    const onTheWay = asked().slice(before);
    check(onTheWay.length <= 1 && onTheWay.every((a) => a === "get@vault"), `the passkey was asked for on the way: ${onTheWay.join(", ")}`);
    return { view, said: `${how}; ${view === windowOf(view) ? "in a tab of its own" : "in Home's frame"}; the passkey was asked for ${onTheWay.length} time(s) on the way${onTheWay.length ? ` (${onTheWay.join(", ")})` : ""}` };
};
await step(`2. ${NAME} opens Profile from Home; the passkey is asked for once at the most on the way`, async () => {
    const got = await openProfile(page);
    first = got.view;
    await shot(first, "page");
    return got.said;
}, true);

// ------------------------------------------------------------------ 3: a new account's page
await step(`3. the page is drawn for ${NAME}: its name, no words, no picture, no app that reads profiles`, async () => {
    const d = await drawn(first);
    check(d.name === `@${NAME}` && d.account === "", `the card shows "${d.name}" / "${d.account}"`);
    check(d.bio === "" && d.field === "", `a new account says "${d.bio}", and its form has "${d.field}"`);
    check(!d.picture && d.letter === NAME[0].toUpperCase() && !d.canRemove, `the picture: "${d.picture}", the letter "${d.letter}", Remove ${d.canRemove ? "offered" : "not offered"}`);
    check(d.granted === "No app reads profiles for you.", `the list of apps says "${d.granted}"`);
    check(!d.saving, 'the card is marked "Saving…" with nothing done');
    return `${d.name}, letter ${d.letter}, "${d.granted}"`;
}, true);

// ------------------------------------------------------------------ 4: a second window
await step("4. a second window of the same browser opens the page the same way", async () => {
    const other = await context.newPage();
    await other.goto(`${HOME}/`);
    await until(`Home as ${NAME} in the second window`, async () => (await homeState(other)).account === NAME);
    const got = await openProfile(other);
    second = got.view;
    await mark(second);
    return got.said;
}, true);

/**
 * One change made in the first window: what the passkey was asked for it, that neither window was loaded again, and
 * how long each thing a person sees took from the press (or from the time `make` returns: a file given to a chooser).
 */
const change = async (label, make, shown, saves = false) => {
    const before = asked().length;
    await windowOf(first).bringToFront();
    const mine = await mark(first);
    const theirs = second ? (await drawn(second)).mark : undefined;
    if (second) check(theirs, "the second window has no mark: it was loaded again before this step");
    await record(first);
    if (second) await record(second);
    const given = await make();
    const here = await until(`${label}, in the first window`, async () => {
        const d = await drawn(first);
        return shown(d) && !d.saving ? d : undefined;
    });
    check(here.mark === mine, `${label}: the first window was loaded again`);
    if (saves) await until(`"Saved" beside the button, for ${label}`, async () => (await drawn(first)).status === "Saved");
    // The second window: nothing is pressed in it, and it is not brought to the front.
    const there = second
        ? await until(`${label}, in the second window`, async () => {
              const d = await drawn(second);
              return shown(d) && !d.saving ? d : undefined;
          }, 30000)
        : undefined;
    if (second) check(there.mark === theirs, `${label}: the second window shows it only because it was loaded again`);
    // What was seen and when, as each window wrote it down.
    const a = await recorded(first);
    const b = second ? await recorded(second) : undefined;
    const from = typeof given === "number" ? given : a.pressed;
    const since = (log, fn, start = from) => log.find((d) => d.at >= start && fn(d))?.at;
    const savingAt = since(a.log, (d) => d.saving);
    const times = {
        label,
        saving: savingAt - from,
        shown: since(a.log, (d) => shown(d) && !d.saving, savingAt ?? from) - from,
        // ("Saved" of this press: the line beside the button was emptied at the press, and says it after.)
        saved: saves ? since(a.log, (d) => d.status === "Saved", since(a.log, (d) => d.status === "") ?? Infinity) - from : NaN,
        second: b ? since(b.log, (d) => shown(d) && !d.saving) - from : NaN,
        secondSaving: b ? since(b.log, (d) => d.saving) - from : NaN,
    };
    felt.push(times);
    if (!Number.isFinite(times.saving)) red(`${label}: the card was never marked "Saving…" on the way`);
    else if (times.saving > 1000) red(`${label}: "Saving…" showed ${times.saving} ms after the press: that is not at once`);
    const prompts = asked().slice(before);
    check(prompts.length <= 1 && prompts.every((p) => p.endsWith("@vault")), `${label}: the passkey was asked for ${prompts.length} time(s): ${prompts.join(", ")}`);
    const timed = `"Saving…" ${ms(times.saving)} after the press, confirmed ${ms(times.shown)}${saves ? `, "Saved" ${ms(times.saved)}` : ""}${second ? `, the second window ${ms(times.second)}` : ""}`;
    return { here, there, times, said: `the passkey was asked for ${prompts.length} time(s)${prompts.length ? ` (${prompts.join(", ")})` : ""}; ${timed}; ${second ? "neither window" : "the window"} was loaded again: no` };
};
/** Types over what a field holds, as a person does: the field pressed, all of it chosen with the keyboard, the new words typed. */
const retype = async (testid, what, text) => {
    await press(first, by(testid), what);
    await windowOf(first).keyboard.press("ControlOrMeta+a");
    await windowOf(first).keyboard.type(text, { delay: 10 });
};

// ------------------------------------------------------------------ 5 and 6: the name and the words
await step(`5-6. the name "${SHOWN}" and a few words, saved in the first window, show there at once as "Saving…", then "Saved", and in the second window with nothing pressed`, async () => {
    const got = await change(
        "the name and the words",
        async () => {
            await press(first, by("display-name"), "the Profile page, Display name", "first-screen");
            await windowOf(first).keyboard.type(SHOWN, { delay: 10 });
            await press(first, by("bio"), "the Profile page, A few words");
            await windowOf(first).keyboard.type(SAID, { delay: 10 });
            await press(first, by("save"), "the Profile page");
        },
        (d) => d.name === SHOWN && d.account === `@${NAME}` && d.bio === SAID,
        true,
    );
    check(Number.isFinite(got.times.saved), 'the page did not say "Saved" after the press');
    check(got.there.field === SHOWN && got.there.fieldBio === SAID, `the second window's form has "${got.there.field}" / "${got.there.fieldBio}"`);
    check(got.there.status === "", `the second window says "${got.there.status}" of a save it did not make`);
    await shot(first, "name-first");
    await shot(second, "name-second");
    return got.said;
});

// ------------------------------------------------------------------ 7: a picture
await step("7. a picture chosen in the first window shows there at once and then from the network, and in the second window", async () => {
    const got = await change(
        "the picture",
        async () => {
            const chooser = windowOf(first).waitForEvent("filechooser", { timeout: T });
            await press(first, by("choose-picture"), "the Profile page");
            const asks = await chooser;
            const given = Date.now();
            await asks.setFiles(PICTURE);
            return given;
        },
        (d) => !!d.picture && !d.picture.startsWith("blob:"),
    );
    check(got.here.pictureStatus === "", `the page says "${got.here.pictureStatus}" of the picture`);
    check(got.here.canRemove, '"Remove picture" is not offered with a picture set');
    // (It is a picture the network serves: the second window's is asked for, and drawn.)
    const natural = await until("the second window's picture, drawn", () => second.evaluate(() => document.querySelector('[data-testid="face"] img')?.naturalWidth ?? 0), 20000).catch(() => 0);
    check(natural > 0, `the second window's picture (${got.there.picture}) is not drawn`);
    await shot(second, "picture-second");
    return `${got.said}; shown from ${got.here.picture}`;
});

// ------------------------------------------------------------------ 8: the picture removed
await step("8. the picture removed in the first window: the letter is back in both", async () => {
    const got = await change("the picture removed", () => press(first, by("remove-picture"), "the Profile page").then(() => undefined), (d) => !d.picture && !d.canRemove);
    check(got.there.letter === SHOWN[0].toUpperCase(), `the second window's letter is "${got.there.letter}"`);
    return got.said;
});

// ------------------------------------------------------------------ 9: loaded again
await step("9. the first window loaded again comes back with what was saved", async () => {
    const before = asked().length;
    const w = windowOf(first);
    await w.bringToFront();
    await w.reload();
    // (Home's frame: Home is what was loaded again, at the app's address in it, and shows the app again by itself.)
    if (w !== first) first = await until("the Profile page in Home's frame, after Home was loaded again", async () => profileIn(w));
    await pageUp(first);
    const d = await until("what was saved, drawn", async () => {
        const now = await drawn(first);
        return now.name === SHOWN ? now : undefined;
    }, 30000);
    check(d.mark === null, "the window was not loaded again (its mark is still there)");
    check(d.bio === SAID && d.field === SHOWN && d.fieldBio === SAID, `after the reload: "${d.name}" / "${d.bio}", the form "${d.field}" / "${d.fieldBio}"`);
    check(!d.picture && !d.canRemove && d.letter === SHOWN[0].toUpperCase(), `after the reload the picture is "${d.picture}", the letter "${d.letter}"`);
    check(!d.saving && d.status === "" && d.banner === "", `after the reload the page says "${d.status}" / "${d.banner}"${d.saving ? ', marked "Saving…"' : ""}`);
    const prompts = asked().slice(before);
    check(prompts.length === 0, `the passkey was asked for after the reload: ${prompts.join(", ")}`);
    return `${w === first ? "the page" : "Home, which shows the page again by itself"} came back as it was saved; the passkey was not asked for`;
});

// ------------------------------------------------------------------ 10: a quiet while, then a change
await step(`10. ${QUIET / 1000} s with nothing done in either window, then the words changed in the first: the second shows them with nothing pressed`, async () => {
    const theirs = (await drawn(second)).mark;
    const start = Date.now();
    // (Both windows are looked at while the time passes: neither says anything, neither is loaded again.)
    for (;;) {
        const [a, b] = [await drawn(first), await drawn(second)];
        check(a.banner === "" && b.banner === "", `after ${Math.round((Date.now() - start) / 1000)} s of quiet a window says "${a.banner || b.banner}"`);
        check(a.who === `@${NAME}` && b.who === `@${NAME}` && b.mark === theirs, `after ${Math.round((Date.now() - start) / 1000)} s of quiet: the first is "${a.who}", the second "${b.who}"${b.mark === theirs ? "" : ", loaded again"}`);
        if (Date.now() - start >= QUIET) break;
        await page.waitForTimeout(1000);
    }
    const got = await change(
        "the words, after the quiet",
        async () => {
            await retype("bio", "the Profile page, A few words", SAID_LATER);
            await press(first, by("save"), "the Profile page");
        },
        (d) => d.bio === SAID_LATER && d.name === SHOWN,
        true,
    );
    check(got.there.fieldBio === SAID_LATER, `the second window's form has "${got.there.fieldBio}"`);
    return `quiet for ${Math.round((Date.now() - start) / 1000)} s; ${got.said}`;
});

// ------------------------------------------------------------------ 11: the second window closed
await step("11. the second window closed: the first goes on showing what is saved in it", async () => {
    await windowOf(second).close();
    second = undefined;
    const got = await change(
        "the name, with one window left",
        async () => {
            await retype("display-name", "the Profile page, Display name", SHOWN_LAST);
            await press(first, by("save"), "the Profile page");
        },
        (d) => d.name === SHOWN_LAST && d.bio === SAID_LATER,
        true,
    );
    return got.said;
});
notRun("that the closed window's live queries were stopped: nothing a page or a person can see says how many are open; it is the host's unit tests' (Supervisor ui src/host/host-live.test.ts, live-wasm.test.ts: a page that goes is stopped at the plugin too)");

// ------------------------------------------------------------------ 12: the width, a finger's size, the words
await step(`12. nothing is wider than the window${NARROW ? "; every control is at least 44 by 44" : ""}; outside "Details" the page says nothing of how it is built`, async () => {
    const seen = await first.evaluate(() => {
        const text = (node) => (node.textContent ?? "").replace(/\s+/g, " ").trim();
        const shown = (el) => el.getClientRects().length > 0;
        const over = [...document.querySelectorAll("main *")].filter((el) => shown(el) && el.getBoundingClientRect().right > window.innerWidth + 0.5);
        const outside = document.querySelector("main").cloneNode(true);
        outside.querySelectorAll("details > :not(summary)").forEach((el) => el.remove());
        return {
            page: document.documentElement.scrollWidth,
            window: window.innerWidth,
            over: over.slice(0, 3).map((el) => `${el.tagName.toLowerCase()} "${text(el).slice(0, 40)}"`),
            controls: [...document.querySelectorAll("main button, main a[href], main input, main textarea, main summary")].filter(shown).map((el) => ({ words: text(el).slice(0, 40) || el.id || el.tagName, w: el.getBoundingClientRect().width, h: el.getBoundingClientRect().height })),
            words: text(outside),
        };
    });
    check(seen.page <= seen.window && seen.over.length === 0, `the page is ${seen.page} wide in a window of ${seen.window}${seen.over.length ? `: ${seen.over.join("; ")}` : ""}`);
    check(seen.controls.length > 0, "no control was measured");
    const under = NARROW ? seen.controls.filter((c) => c.w < 43.5 || c.h < 43.5) : [];
    check(under.length === 0, under.map((c) => `"${c.words}" is ${Math.round(c.w)}x${Math.round(c.h)}`).join("; "));
    // (The account's own words and name are the person's, not the page's.)
    const built = BUILT.exec([SHOWN_LAST, SHOWN, SAID_LATER, SAID, NAME].reduce((left, own) => left.replaceAll(own, ""), seen.words));
    check(!built, `THE PAGE SAYS HOW IT IS BUILT, outside Details: "${built?.[0]}" in "${seen.words.slice(Math.max(0, (built?.index ?? 0) - 60), (built?.index ?? 0) + 60)}"`);
    return `${seen.page} of ${seen.window}; ${seen.controls.length} controls`;
});
notRun("an app asking to read profiles (Allow / Don't allow, with the app's reason shown), Stop, and \"Ask me again\": no app of the network asks through request_permission yet (Tokens is to be the first); the lists are walked when one does");

// ------------------------------------------------------------------ 13: dark and light
await step("13. Home's Appearance is the page's: Dark, then Light, each after a reload of the page", async () => {
    const look = () =>
        first.evaluate(() => {
            const lum = (rgb) => {
                const [r, g, b] = (rgb.match(/[\d.]+/g) ?? []).slice(0, 3).map(Number);
                return (0.2126 * r + 0.7152 * g + 0.0722 * b) / 255;
            };
            const body = getComputedStyle(document.body);
            const card = getComputedStyle(document.querySelector("main section") ?? document.body);
            return { ground: lum(body.backgroundColor), ink: lum(body.color), card: lum(card.backgroundColor), colours: `${body.backgroundColor} / ${body.color}` };
        });
    const set = async (which) => {
        await page.bringToFront();
        // (Where the page is Home's frame, Home is brought back by loading it: Settings are Home's own.)
        if (windowOf(first) === page) {
            await page.goto(`${HOME}/`);
            // (Home is pressed once it has drawn itself for the account, as a person waits for it.)
            await until(`Home as ${NAME}, loaded again`, async () => (await homeState()).account === NAME);
        }
        if (!(await page.locator("#settings").isVisible().catch(() => false))) {
            if (!(await page.locator("#panel-me.open").isVisible().catch(() => false))) await press(page, "#me", "the bar's account button", "end");
            await page.locator("#panel-me.open").waitFor({ state: "visible", timeout: T });
            await press(page, '#panel-me [data-do="me-settings"]', "the account's menu");
            await page.locator("#settings").waitFor({ state: "visible", timeout: T });
        }
        if (!(await page.locator(`#settings [data-do="look-${which}"]`).isVisible().catch(() => false))) await press(page, '#settings [data-settings-go="general"]', "Settings, the list of sections");
        await press(page, `#settings [data-do="look-${which}"]`, "Settings, General, Appearance");
        await until(`Home's appearance ${which}`, async () => (await homeState()).appearance === which);
        if (windowOf(first) === page) first = (await openProfile(page)).view;
        else {
            await windowOf(first).bringToFront();
            await windowOf(first).reload();
            await pageUp(first);
        }
        await shot(first, which);
        return look();
    };
    const dark = await set("dark");
    check(dark.ground < 0.2 && dark.ink > 0.6 && dark.card < 0.25, `set to Dark, the page is ${dark.colours}`);
    const light = await set("light");
    check(light.ground > 0.8 && light.ink < 0.3 && light.card > 0.85, `set to Light, the page is ${light.colours}`);
    // (After a reload the page is drawn from the plugin again: the name saved above is what it shows.)
    const d = await drawn(first);
    check(d.name === SHOWN_LAST && d.bio === SAID_LATER, `after the reloads the card shows "${d.name}" / "${d.bio}"`);
    return `Dark: ${dark.colours}; Light: ${light.colours}`;
});

// ------------------------------------------------------------------ the terminal: an outline, NOT RUN
// The terminal view (`clpsi open profiles`, packages/user/Profiles/cli-view) watches the same plugin's live queries
// and follows the same rules as the page. Its probe, to be written beside
// packages/user/KeyNotes/e2e/key-roots-terminal.mjs (its `clpsi` helpers and its sign-in through the browser):
//   a. the account of this walk signs a terminal in through the browser (the Vault's cli-login page), with a scratch
//      clpsi home of the probe's own (never ~/.clpsi);
//   b. `clpsi open profiles --headless --size 120x30 --keys "until:Your_profile dump"`: the screen has "Your
//      profile", "Display name  <the name saved in step 5>", "Picture        (none)   (c: choose one — PNG, JPEG, WebP
//      or GIF, at most 100 KiB)", and no word of BUILT;
//   c. LIVE, the browser to the terminal: with the view open (`--keys "until:Your_profile dump until:<the new
//      name> dump"`, the wait bounded at 5 s), the name is changed and saved on the page meanwhile; the second dump
//      has the new name WITHIN A FEW SECONDS of the page's "Saved" (the terminal is another instance of the plugin:
//      it learns of the change from the service's event, not from a read), and no key was sent to the terminal
//      between the dumps;
//   d. LIVE, the terminal to the browser, WITHIN A FEW SECONDS: the page is open in the browser (step 6's mark
//      still on it) and is only looked at, as the second window is: it writes down what it shows and when. In the
//      terminal: `--keys "until:Your_profile e …the edit's keys… Enter until:Saved dump"`; the first dump after
//      Enter has "(saving…)" on the heading. The page shows the new name, on its card and in its form, with nothing
//      pressed in it and without having been loaded again; from the terminal's "Saved" to the page showing it is
//      measured and printed as a FELT line (RED above 5 s: there is no wait of a minute or more anywhere), the
//      page's note "Not updating by itself right now. …" ([data-testid=not-followed]) is NOT shown, and the
//      passkey is not asked for in the browser;
//   i. NOT UPDATING BY ITSELF (a node started with room for no subscriber more, or the walk's own way to fill it):
//      the page shows the note "Not updating by itself right now. It refreshes when you open this page or make a
//      change." under the card, and the terminal view the same words with "this view". A name saved in the terminal
//      does NOT show in the open page while it is only looked at (30 s); it shows when the page is opened again
//      (Home's account menu, "Profile"), and when something is saved on the page. When the node has room again the
//      note goes by itself, on the page and in the terminal, and step d holds again;
//   e. a picture set on the page shows as "Picture        yes   (c: choose another, p: remove it)" in the open view,
//      and `p` there removes it: the page's letter is back without a reload;
//   g. a picture CHOSEN IN THE TERMINAL: `c` opens clpsi's own chooser of files (rust/clpsi/src/files.rs; headless:
//      the file the probe names for the next chooser), the plugin reads the file from the host, and the view says
//      "Your picture was set"; the page open in the browser shows the picture without a reload. A file that is no
//      picture: "That file is not a picture: a picture is a PNG, JPEG, WebP or GIF image."; one over 100 KiB: "That
//      file is <n> KiB: a picture is at most 100 KiB."; nothing chosen: "No file was chosen";
//   h. an app said no to (step for the approval page, "Don't allow") is listed under "Apps you said no to" with its
//      date; ↓ to it shows "(a: allow, g: ask me again)" on its line; `g` says "<app> is asked about again the next
//      time it wants to read profiles" and the line goes, on the page's "Apps you said no to" as well;
//   f. the passkey's prompts in the browser during c to e are counted and printed: none is expected, the terminal's
//      vault signs.
for (const part of [
    "the terminal view shows the profile (clpsi open profiles): outline b at the end of this file",
    "the terminal view follows a change made in the browser with no key pressed: outline c",
    "a change made in the terminal shows in the browser's open page within a few seconds, nothing pressed there: outline d",
    "while the node sends no changes the page and the terminal say so, and show a change when opened or after a save: outline i",
    "the picture, set in the browser and removed in the terminal: outline e",
    "a picture chosen in the terminal with the host's chooser shows in the browser: outline g",
    "an app said no to is listed in the terminal and asked about again from there: outline h",
])
    notRun(part);

await finish();
