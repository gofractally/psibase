// live.mjs: THE PROFILE PAGE SHOWS WHAT CHANGED WITHOUT BEING LOADED AGAIN. The page of the profiles service
// (../src, served at profiles.<network>/), a view of the service's client plugin: everything it shows is a live
// query of that plugin (../src/plugin-live.ts), so a save, a picture set or removed, shows where it was made and in
// every other open window of the same account, with no reload and nothing pressed there.
//
// **************************************************************************************************************
// WRITTEN, NOT RUN. This walk was written with the page (2026-12-17) and has not been run against a chain: no chain
// was started for that work. The selectors of Home, the sign-in pages and the vault are those of
// packages/system/Accounts/ui/e2e/account.mjs as it was that day; the way from Home to the Profile page (step 2) is
// written for both ways a person may be led there, and which one the network has is for the first run to say. Read
// its first run as the walk's own test, and correct the walk where it is the walk that is wrong.
// **************************************************************************************************************
//
//   1. a new person signs up by the host's invitation and is in Home (the welcome's page for a name and a picture,
//      where Home shows it, is passed by "Not now": the name is given on the Profile page, below);
//   2. the person opens Profile: by the first control of Home that leads to it, or, where Home lists none, by the
//      page's address in Home and the one press there. The passkey is asked for once at the most on the way;
//   3. the page is drawn for the account: its name, no words, no picture, no app that reads profiles;
//   4. a SECOND WINDOW of the same browser opens the page the same way, and is left alone from then on;
//   5. THE NAME: typed and saved in the first window. It shows on the card AT ONCE, marked "Saving…", then unmarked
//      with "Saved"; the window was not loaded again (a mark set in it before the press is still there);
//   6. the second window shows the new name, on its card and in its form, with nothing pressed in it and without
//      having been loaded again;
//   7. A PICTURE: chosen in the first window (a file given to the browser's own chooser). It shows at once (from
//      the bytes, marked "Saving…"), then from the network; the second window shows it too;
//   8. THE PICTURE REMOVED in the first window: the letter is back in both;
//   9. nothing is wider than the window; narrow: every control is at least 44 by 44; outside "Details" the page
//      says nothing of how it is built;
//  10. THE PASSKEY'S PROMPTS are counted for each of 5, 7 and 8 and printed (who asked, for what); none is from
//      another address than the vault's, and a step asks at most once;
//  11. Home's Appearance (Settings) is the page's: Dark, then Light, each after a reload of the page.
//
// THE TERMINAL (`clpsi open profiles`, ../../cli-view) is NOT WALKED HERE: its outline is at the end of this file,
// printed as NOT RUN lines.
//
// One engine and ONE SIZE a run (VIEW); with no VIEW, both sizes one after the other. Presses are made where the
// thing is drawn: one that is not in the window, or that something is drawn over, or (narrow) that is smaller than
// 44 by 44, is a RED. WebKit is Playwright's WebKit with a software passkey (Vault e2e/soft-passkey.mjs): NOT Safari.
// Steps 1 to 4 end the walk when they fail (the rest stands on them).
//
//   PSIBASE_HOST=<host> PSIBASE_CA=<the CA's directory> [WALK_BROWSER=webkit] [VIEW=1280x800] [SHOTS=<dir>]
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
const tag = `[${ENGINE} ${VIEW}]`;
/** Words of how a thing is built: none belongs on the page outside "Details". */
const BUILT = /\b(plugins?|wasm|graphql|pssz|pql|json|hooks?|supervisor|iframe|undefined|null|nan|quer(y|ies)|transactions?|blocks?|providers?|nodes?|rpc|https?)\b|\[object|_[a-z]/i;
/** A picture to choose: a PNG of one red dot, as a file of this walk's own. */
const PICTURE = { name: "walker.png", mimeType: "image/png", buffer: Buffer.from("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8DwHwAFBQIAX8jx0gAAAABJRU5ErkJggg==", "base64") };

let failed = 0, passed = 0;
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
/** What a Profile page shows now. */
const drawn = (view) =>
    view.evaluate(() => {
        const text = (node) => (node?.textContent ?? "").replace(/\s+/g, " ").trim();
        const seen = (node) => !!node && node.getClientRects().length > 0;
        const one = (testid) => document.querySelector(`[data-testid="${testid}"]`);
        return {
            who: text(document.getElementById("who")),
            name: text(one("shown-name")),
            account: text(one("shown-account")),
            bio: text(one("shown-bio")),
            saving: seen(one("pending")),
            picture: one("face")?.querySelector("img")?.getAttribute("src") ?? "",
            letter: text(document.getElementById("letter")),
            field: one("display-name")?.value ?? "",
            fieldOff: !!one("display-name")?.disabled,
            status: text(one("save-status")),
            pictureStatus: text(one("picture-status")),
            canRemove: seen(one("remove-picture")),
            granted: text(one("granted")),
            mark: window.__walkMark ?? null,
        };
    });
/** The page, drawn for the account: its name in the corner, the form open. */
const pageUp = (view) => until("the Profile page, drawn for the account", async () => {
    const d = await drawn(view);
    return d.who === `@${NAME}` && !d.fieldOff && d.granted && d.granted !== "Loading" ? d : undefined;
});
/** A mark in a window: gone if the window is loaded again. */
const mark = (view) => view.evaluate(() => (window.__walkMark = `${Date.now()}-${Math.random()}`));
/** Watches a window's card for "Saving…", from now: `seen()` says whether it showed at all (it may be short). */
const watchSaving = async (view) => {
    await view.evaluate(() => {
        const chip = document.querySelector('[data-testid="pending"]');
        window.__walkSaving = !chip.hidden;
        window.__walkSavingWatch?.disconnect();
        window.__walkSavingWatch = new MutationObserver(() => {
            if (!chip.hidden) window.__walkSaving = true;
        });
        window.__walkSavingWatch.observe(chip, { attributes: true });
    });
    return () => view.evaluate(() => window.__walkSaving === true);
};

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
    const welcome = page.frames().find((f) => hostOf(f) === `${APP}.${root}` && new URL(f.url()).pathname === "/welcome.html");
    const passedBy = welcome ? `; the welcome's page was passed by "${await press(welcome, "#skip", "the welcome's page for a name and a picture")}"` : "";
    return `in Home as ${NAME}; the passkey was asked for ${asked().length} time(s): ${asked().join(", ")}${passedBy}`;
}, true);

// ------------------------------------------------------------------ 2: the way to the page
/** The Profile page's own document ("/"), in a window: the window itself, or a frame of it. */
const profileIn = (p) => (hostOf(p) === `${APP}.${root}` ? p : p.frames().find((f) => hostOf(f) === `${APP}.${root}` && new URL(f.url()).pathname === "/"));
/** Opens the Profile page from a window that shows Home, as a person does. Returns the view and how it was reached. */
const openProfile = async (homePage) => {
    const before = asked().length;
    // The first control of Home that leads to Profile, where there is one.
    const control = homePage.locator(`[data-app="${APP}"], a[href*="/@${APP}/"]`).first();
    let how;
    if (await control.isVisible().catch(() => false)) how = `Home's "${await press(homePage, control, "Home, the way to Profile")}"`;
    else {
        // Home lists none: the page's address in Home, and what Home says of it.
        await homePage.goto(`${HOME}/@${APP}/`);
        how = `the address ${HOME}/@${APP}/`;
    }
    opened = undefined;
    const view = await until("the Profile page, or Home's line for its address", async () => {
        const here = profileIn(homePage) ?? (opened && !opened.isClosed() ? profileIn(opened) : undefined);
        if (here) return here;
        if (await homePage.locator("#stray-open").isVisible().catch(() => false)) {
            how += `, then "${await press(homePage, "#stray-open", "Home's line for the address")}"`;
            const tab = await until("the tab the press opens", async () => (opened && !opened.isClosed() ? opened : undefined));
            // (The network asks which account the page is opened as: the one press there is the account's own name.)
            const go = tab.locator("button.si-btn", { hasText: `Continue as ${NAME}` });
            await until(`"Continue as ${NAME}", or the page itself`, async () => hostOf(tab) === `${APP}.${root}` || (await go.isVisible().catch(() => false)));
            if (hostOf(tab) !== `${APP}.${root}`) {
                how += `, then "${await press(tab, go, "the network's question, which account")}"`;
                await tab.waitForURL((u) => u.host === `${APP}.${root}`, { timeout: T });
            }
            return tab;
        }
        return undefined;
    });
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

/** One change made in the first window: what the passkey was asked for it, and that neither window was loaded again. */
const change = async (label, make, shown) => {
    const before = asked().length;
    await windowOf(first).bringToFront();
    const mine = await mark(first);
    const theirs = (await drawn(second)).mark;
    check(theirs, "the second window has no mark: it was loaded again before this step");
    const saving = await watchSaving(first);
    await make();
    const here = await until(`${label}, in the first window`, async () => {
        const d = await drawn(first);
        return shown(d) && !d.saving ? d : undefined;
    });
    check(here.mark === mine, `${label}: the first window was loaded again`);
    const marked = await saving();
    if (!marked) red(`${label}: the card was never marked "Saving…" on the way`);
    // The second window: nothing is pressed in it, and it is not brought to the front.
    const there = await until(`${label}, in the second window`, async () => {
        const d = await drawn(second);
        return shown(d) && !d.saving ? d : undefined;
    }, 30000);
    check(there.mark === theirs, `${label}: the second window shows it only because it was loaded again`);
    const prompts = asked().slice(before);
    check(prompts.length <= 1 && prompts.every((a) => a.endsWith("@vault")), `${label}: the passkey was asked for ${prompts.length} time(s): ${prompts.join(", ")}`);
    return { here, there, said: `the passkey was asked for ${prompts.length} time(s)${prompts.length ? ` (${prompts.join(", ")})` : ""}; "Saving…" ${marked ? "was shown" : "was NOT shown"}; neither window was loaded again` };
};

// ------------------------------------------------------------------ 5 and 6: the name
await step(`5-6. the name "${SHOWN}", saved in the first window, shows there at once and then as saved, and in the second window with nothing pressed`, async () => {
    const got = await change(
        "the name",
        async () => {
            await press(first, by("display-name"), "the Profile page, Display name", "first-screen");
            await windowOf(first).keyboard.type(SHOWN, { delay: 10 });
            await press(first, by("save"), "the Profile page");
        },
        (d) => d.name === SHOWN && d.account === `@${NAME}`,
    );
    await until('"Saved"', async () => (await drawn(first)).status === "Saved");
    check(got.there.field === SHOWN, `the second window's form has "${got.there.field}"`);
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
            await (await chooser).setFiles(PICTURE);
        },
        (d) => !!d.picture && !d.picture.startsWith("blob:"),
    );
    check(got.here.pictureStatus === "", `the page says "${got.here.pictureStatus}" of the picture`);
    check(got.here.canRemove, '"Remove picture" is not offered with a picture set');
    // (It is a picture the network serves: the second window's is asked for, and drawn.)
    const natural = await second.evaluate(() => document.querySelector('[data-testid="face"] img')?.naturalWidth ?? 0);
    check(natural > 0, `the second window's picture (${got.there.picture}) is not drawn`);
    await shot(second, "picture-second");
    return `${got.said}; shown from ${got.here.picture}`;
});

// ------------------------------------------------------------------ 8: the picture removed
await step("8. the picture removed in the first window: the letter is back in both", async () => {
    const got = await change("the picture removed", () => press(first, by("remove-picture"), "the Profile page"), (d) => !d.picture && !d.canRemove);
    check(got.there.letter === SHOWN[0].toUpperCase(), `the second window's letter is "${got.there.letter}"`);
    return got.said;
});

// ------------------------------------------------------------------ 9: the width, a finger's size, the words
await step(`9. nothing is wider than the window${NARROW ? "; every control is at least 44 by 44" : ""}; outside "Details" the page says nothing of how it is built`, async () => {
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
    const built = BUILT.exec(seen.words.replaceAll(SHOWN, "").replaceAll(NAME, ""));
    check(!built, `THE PAGE SAYS HOW IT IS BUILT, outside Details: "${built?.[0]}" in "${seen.words.slice(Math.max(0, (built?.index ?? 0) - 60), (built?.index ?? 0) + 60)}"`);
    return `${seen.page} of ${seen.window}; ${seen.controls.length} controls`;
});
notRun("an app asking to read profiles (Allow / Don't allow, with the app's reason shown), Stop, and \"Ask me again\": no app of the network asks through request_permission yet (Tokens is to be the first); the lists are walked when one does");

// ------------------------------------------------------------------ 11: dark and light
await step("11. Home's Appearance is the page's: Dark, then Light, each after a reload of the page", async () => {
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
        if (windowOf(first) === page) await page.goto(`${HOME}/`);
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
    check(d.name === SHOWN, `after the reloads the card shows "${d.name}"`);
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
//   c. LIVE, the browser to the terminal: with the view open (`--keys "until:Your_profile dump wait:20000 dump"`),
//      the name is changed and saved on the page meanwhile; the second dump has the new name, and no key was sent
//      to the terminal between the dumps;
//   d. LIVE, the terminal to the browser: `--keys "until:Your_profile e …the edit's keys… Enter until:Saved dump"`;
//      the first dump after Enter has "(saving…)" on the heading; the page open in the browser shows the new name
//      with its mark (step 6's) still there;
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
    "a change made in the terminal view shows in the browser's open page: outline d",
    "the picture, set in the browser and removed in the terminal: outline e",
    "a picture chosen in the terminal with the host's chooser shows in the browser: outline g",
    "an app said no to is listed in the terminal and asked about again from there: outline h",
])
    notRun(part);

await finish();
