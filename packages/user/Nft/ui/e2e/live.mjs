// live.mjs: NIFTY SHOWS WHAT CHANGED WITHOUT BEING LOADED AGAIN. The page of the nft service (../src, served at
// nft.<network>/ and drawn in Home's frame), a view of the service's client plugin: everything it shows is one live
// query of that plugin (../src/plugin-live.ts), so a new NFT, a Give, an Accept, a Take back, a Burn shows where it
// was made, in every other open window of the same account, and in the window of the other account it concerns, with
// no reload and nothing pressed there.
//
// TWO PEOPLE: A, with TWO WINDOWS of one browser, and B, with a browser of its own (its own passkey device).
//
//   1. A signs up by the host's invitation and is in Home (the welcome's page for a name and a picture, where Home
//      shows it, is passed by "Not now");
//   2. B signs up the same way, in a browser of its own;
//   3. A opens Nifty in Home (a link to it; where Home shows the store's page of it first, "Add app"). The page is
//      drawn for the account: its lists, nothing marked, nothing said;
//   4. a SECOND WINDOW of A's browser opens the page the same way, and is left alone from then on;
//   5. B opens the page in its own window;
//   6. A NEW NFT: "New NFT" in A's first window. A row of it shows there (its number is the network's to give), made
//      by A; the second window shows the same row with nothing pressed;
//   7. A GIVE THAT IS REFUSED: Give on that row, to a name that is no account. The plugin's words are on the row,
//      nothing is marked and nothing changes in the second window;
//   8. GIVEN TO B: Give on that row, B's name and a memo, Send. Both of A's windows show it "offered to @B" with
//      Take back; B's window shows it under "Offered to you", from A, with nothing pressed there;
//   9. ACCEPTED THERE: B presses Accept. It is under B's "Yours"; it is gone from both of A's windows, with nothing
//      pressed in either;
//  10. TAKEN BACK: A makes a second NFT and offers it to B (B's window shows the offer), then presses Take back: it
//      is A's alone again in both of A's windows, and the offer is gone from B's;
//  11. ACCEPT AT ONCE: B adds A under "Accept at once". A gives the second NFT to B again: it is under B's "Yours"
//      with nothing pressed there (and not left under "Offered to you"), and gone from both of A's windows. B then
//      presses Stop on A's row;
//  12. BURNED: A makes a third NFT and presses Burn on its row. The row asks once (nothing is sent by that press);
//      "Burn" pressed there, it is gone from both of A's windows;
//  13. nothing is wider than the window; narrow: every control is at least 44 by 44 (an "i" by the area around it);
//      the page says nothing of how it is built;
//  14. Home's Appearance (Settings) is the page's: Dark, then Light, each with the page opened again.
// THE PASSKEY'S PROMPTS are counted for each change and said in the step's line (who asked, for what); none is from
// another address than the vault's, and a change asks at most once.
// WHAT A PERSON FEELS is measured for each change and printed in the FELT lines at the end: from the press to
// "Pending", to the change confirmed (shown, no longer marked), and to each other window showing it. Each window
// writes down what it shows and when at every change of its page (it looks only); all read the device's one clock.
// Held to: "Pending" within a second of the press; every other window within 30 s, not loaded again (a mark set in
// it before the press is still there).
//
// NOT WALKED HERE: "Not live" (a node that sends no changes) and the line that lists are cut at 1000; a shared
// account, where what is asked becomes a proposal; an NFT given from the terminal view. The unit tests in ../src
// draw the first three from recorded answers and the dummy hooks.
//
// One engine and ONE SIZE a run (VIEW); with no VIEW, both sizes one after the other. Presses are made where the
// thing is drawn: one that is not in the window, or that something is drawn over, or (narrow) that is smaller than
// 44 by 44, is a RED. WebKit is Playwright's WebKit with a software passkey (Vault e2e/soft-passkey.mjs): NOT Safari.
// Steps 1 to 6 end the walk when they fail (the rest stands on them).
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
const APP = "nft";
/** The app whose welcome page Home shows a new account. */
const WELCOME = "profiles";
const words = (text) => (text ?? "").replace(/\s+/g, " ").trim();
const letters = (n) => Array.from({ length: n }, () => String.fromCharCode(97 + Math.floor(Math.random() * 26))).join("");
// (Free names: four characters or more, with a digit.)
const newName = (first) => `${first}${letters(5)}${Math.floor(Math.random() * 90) + 10}`;
const MEMO = `from a walk, ${letters(5)}`;
const NOBODY = `zz${letters(9)}`;
const tag = `[${ENGINE} ${VIEW}]`;
/** Words of how a thing is built: none belongs on the page. */
const BUILT = /\b(plugins?|wasm|graphql|pssz|pql|json|hooks?|supervisor|iframe|undefined|null|nan|quer(y|ies)|transactions?|blocks?|providers?|nodes?|rpc|https?)\b|\[object|_[a-z]/i;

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
let browser;
/** The two people: { name, context, soft, page, opened, home }. */
const people = [];
/** Nifty in A's first window and in its second, and in B's window (each a frame of Home). */
let first, second, third;
const asked = (who) => who?.soft?.asked.map((a) => `${a.op}@${a.rpId.split(".")[0]}${a.ok ? "" : "(refused)"}`) ?? [];
const finish = async () => {
    for (const t of felt) console.log(`FELT ${tag} ${t.label}: "Pending" ${ms(t.pending)}; confirmed ${ms(t.shown)}${t.others.map((o) => `; ${o.name} ${ms(o.at)}`).join("")}`);
    console.log(`${tag} ${passed} ok, ${failed} FAIL, ${reds.length} RED; prompts of the passkey: ${people.map((who) => `${who.name} ${asked(who).length} (${asked(who).join(", ")})`).join("; ")}`);
    await browser?.close().catch(() => {});
    process.exit(failed || reds.length ? 1 : 0);
};
/** The window a view is drawn in: itself, or (a frame of Home) the page that holds it. */
const windowOf = (view) => (typeof view.page === "function" ? view.page() : view);
const everyPage = () => people.flatMap((who) => who.context?.pages() ?? []);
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
        if (shots) for (const p of everyPage()) await p.screenshot({ path: `${shots}/live-fail-${ENGINE}-${VIEW}-${failed}-${n++}.png` }).catch(() => {});
        for (const p of everyPage()) console.log(`     at ${p.url().slice(0, 200)}: "${words(await p.locator("body").innerText().catch(() => "")).slice(0, 500)}"`);
        if (fatal) await finish();
    }
};
const notRun = (what) => console.log(`NOT RUN ${tag} ${what}`);
const pause = (n) => new Promise((done) => setTimeout(done, n));

// ------------------------------------------------------------------ the browser, and a person's own part of it
if (ENGINE === "webkit") browser = await pw.webkit.launch({ headless: true });
else {
    const exe = process.env.CHROME ?? path.join(process.env.HOME, "Library/Caches/ms-playwright/chromium-1255/chrome-mac-arm64", "Google Chrome for Testing.app/Contents/MacOS/Google Chrome for Testing");
    // (The node's own certificate is pinned: the leaf the CA signed.)
    const key = execFileSync("openssl", ["x509", "-in", path.join(ca, `${host}.pem`), "-pubkey", "-noout"]);
    const der = execFileSync("openssl", ["pkey", "-pubin", "-outform", "der"], { input: key });
    browser = await pw.chromium.launch({ executablePath: exe, headless: true, args: [`--ignore-certificate-errors-spki-list=${createHash("sha256").update(der).digest("base64")}`, "--disable-features=LocalNetworkAccessChecks"] });
}
/** A person: a context of the browser of their own (nothing is shared with the other's), with a passkey device of their own. */
const person = async (name) => {
    const who = { name, opened: undefined, home: undefined };
    if (ENGINE === "webkit") {
        who.context = await browser.newContext({ ignoreHTTPSErrors: true, viewport: { width: W, height: Hh } });
        await firstContact(who.context, "webkit");
    } else who.context = await browser.newContext({ viewport: { width: W, height: Hh } });
    who.soft = await softPasskeys(who.context, { prf: true });
    who.context.on("page", (p) => {
        if (who.page && p !== who.page) who.opened = p;
    });
    who.page = await who.context.newPage();
    people.push(who);
    return who;
};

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
        // (The lists may be longer than a phone's window: what is further down is scrolled to, as a person does.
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
    // (A menu fades in as well as slides: for up to three seconds the thing is waited for, as a person waits for
    // it; what is over it after that is named.)
    const over = () =>
        loc.evaluate((el) => {
            const r = el.getBoundingClientRect();
            const at = document.elementFromPoint(r.x + r.width / 2, r.y + r.height / 2);
            if (!!at && (el === at || el.contains(at) || at.contains(el))) return "";
            return at ? `${at.tagName.toLowerCase()}${at.id ? `#${at.id}` : ""}${typeof at.className === "string" && at.className ? `.${at.className.trim().split(/\s+/).join(".")}` : ""}` : "nothing of the page";
        }).catch(() => "it could not be asked");
    let covering = await over();
    for (const end = Date.now() + 3000; covering && Date.now() < end; covering = await over()) await pause(100);
    if (covering) red(`SOMETHING ELSE IS DRAWN OVER IT: ${what}: "${label}" is under ${covering}`);
    // (A thing in a frame: the WINDOW must show that frame at that point. Home loads an app's frame before it brings
    // it on, and what is in a frame that is not yet on is drawn for nobody: a press there reaches Home, not the app.
    // It is waited for, as a person waits for the page to appear.)
    const holder = typeof view.frameElement === "function" && view !== p.mainFrame() ? await view.frameElement().catch(() => null) : null;
    if (holder) {
        const shown = () => holder.evaluate((frame, [px, py]) => document.elementFromPoint(px, py) === frame, [x, y]).catch(() => false);
        let on = await shown();
        for (const end = Date.now() + T; !on && Date.now() < end; on = await shown()) await pause(100);
        if (!on) red(`ITS FRAME IS NOT WHAT THE WINDOW SHOWS THERE: ${what}: "${label}"`);
    }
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
const pathOf = (p) => {
    try {
        return new URL(p.url()).pathname;
    } catch {
        return "";
    }
};
const homeState = (p) => p.evaluate(() => ({ account: window.__home?.account ?? null, active: window.__home?.active ?? null, known: window.__home?.welcomeKnown ?? null, appearance: window.__home?.appearance ?? null })).catch(() => ({}));
const until = async (what, fn, ms = T) => {
    const end = Date.now() + ms;
    for (;;) {
        const got = await fn().catch(() => undefined);
        if (got) return got;
        check(Date.now() < end, `${what}: not in ${ms / 1000} s`);
        await pause(150);
    }
};
const by = (testid) => `[data-testid="${testid}"]`;
/** The row of an NFT under "Yours", under "Offered to you"; the row of an issuer under "Accept at once". */
const yours = (id) => `[data-testid="owned-row"][data-id="${id}"]`;
const offered = (id) => `[data-testid="incoming-row"][data-id="${id}"]`;
const issuer = (name) => `[data-testid="issuer-row"][data-issuer="${name}"]`;
/** What a Nifty page shows now (run in the page). */
const snapshot = () => {
    const text = (node) => (node?.textContent ?? "").replace(/\s+/g, " ").trim();
    const seen = (node) => !!node && node.getClientRects().length > 0;
    const one = (testid) => document.querySelector(`[data-testid="${testid}"]`);
    const rows = (testid) =>
        [...document.querySelectorAll(`[data-testid="${testid}"]`)].map((row) => ({
            id: row.dataset.id ?? row.dataset.issuer ?? "",
            words: text(row.querySelector(".what")),
            buttons: [...row.querySelectorAll(".do button")].map(text),
            ask: text(row.querySelector('[data-testid="burn-ask"]')),
            form: !!row.querySelector('[data-testid="give-form"]'),
            said: text(row.querySelector('[data-testid="said"]')),
        }));
    const line = (id) => (seen(document.getElementById(id)) ? text(document.getElementById(id)) : "");
    const owned = rows("owned-row"), incoming = rows("incoming-row"), issuers = rows("issuer-row");
    return {
        who: text(document.getElementById("who")),
        banner: line("banner"),
        state: line("state"),
        lists: seen(one("lists")),
        pending: seen(one("pending")),
        notLive: seen(one("not-live")),
        more: seen(one("more")),
        owned,
        incoming,
        issuers,
        counts: [text(one("yours-count")), text(one("offered-count")), text(one("auto-count"))].join("/"),
        // Everything the plugin is shown to have said of something it did not do.
        said: [...[...owned, ...incoming, ...issuers].map((row) => row.said), line("mint-said"), line("add-said")].filter(Boolean),
        mark: window.__walkMark ?? null,
    };
};
const drawn = (view) => view.evaluate(snapshot);
/**
 * Writes down, in a window, what its page shows at each change of it and when (the device's clock, which all windows
 * share), and when the mouse was last pressed in it. It looks only: nothing of the page is touched.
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
/** The page, drawn for the account: its name, and the lists of an answer. */
const pageUp = (view, name) => until(`Nifty, drawn for ${name}`, async () => {
    const d = await drawn(view);
    return d.who === `@${name}` && d.lists ? d : undefined;
});
/** A mark in a window: gone if the window is loaded again. */
const mark = (view) => view.evaluate(() => (window.__walkMark = `${Date.now()}-${Math.random()}`));
const row = (d, id) => d.owned.find((r) => r.id === String(id));
const offer = (d, id) => d.incoming.find((r) => r.id === String(id));
const same = (a, b) => JSON.stringify(a) === JSON.stringify(b);

// ------------------------------------------------------------------ 1 and 2: two new people
/** A new person signs up by the host's invitation, in their own browser, and is in Home. */
const signUp = async (who) => {
    let page = who.page;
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
    await page.keyboard.type(who.name, { delay: 15 });
    await page.waitForFunction((want) => document.getElementById("handle-says")?.textContent?.includes(`${want} is free`), who.name, { timeout: T });
    await press(page, 'form button[type="submit"]', "the invite's page");
    // (The vault's window, to its end: Home as the new account, with the welcome's first page in front or none to come.)
    let home, acted = "", decidedAt = 0;
    for (const end = Date.now() + 150000; !home; ) {
        check(Date.now() < end, `did not end in Home as ${who.name} in 150 s`);
        for (const p of who.context.pages()) {
            if (p.isClosed() || hostOf(p) !== `home.${root}`) continue;
            const st = await homeState(p);
            if (st.account !== who.name) continue;
            if (st.known === "decided") decidedAt ||= Date.now();
            if (st.active || (decidedAt && Date.now() - decidedAt > 15000)) home = p;
        }
        const v = who.opened && !who.opened.isClosed() ? who.opened : undefined;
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
        if (!home) await pause(100);
    }
    const invite = page;
    who.page = who.home = page = home;
    if (invite !== home) await invite.close().catch(() => {});
    who.opened = undefined;
    // (The welcome's page for a name and a picture, where Home shows it: passed.)
    let passedBy = "";
    if ((await homeState(page)).active === WELCOME) {
        const welcome = await until("the welcome's page for a name and a picture", async () => {
            const f = page.frames().find((f) => hostOf(f) === `${WELCOME}.${root}` && pathOf(f) === "/welcome.html");
            return f && (await f.locator("#skip").isVisible()) ? f : undefined;
        });
        passedBy = `; the welcome's page was passed by "${await press(welcome, "#skip", "the welcome's page for a name and a picture")}"`;
        await until("the welcome's page, gone", async () => !page.frames().some((f) => hostOf(f) === `${WELCOME}.${root}` && pathOf(f) === "/welcome.html"));
    }
    return `in Home as ${who.name}; the passkey was asked for ${asked(who).length} time(s): ${asked(who).join(", ")}${passedBy}`;
};
const A = await person(newName("a"));
await step(`1. ${A.name} signs up by the host's invitation and is in Home`, () => signUp(A), true);
const B = await person(newName("b"));
await step(`2. ${B.name} signs up the same way, in a browser of its own`, () => signUp(B), true);

// ------------------------------------------------------------------ 3 to 5: the way to the page
/** Nifty's own document ("/"), in a window that shows Home: a frame of it. */
const niftyIn = (p) => p.frames().find((f) => hostOf(f) === `${APP}.${root}` && pathOf(f) === "/");
/** Opens Nifty in a window of `who` that shows Home, by a link to it. Returns the view and how it was reached. */
const openNifty = async (who, homePage) => {
    const before = asked(who).length;
    await homePage.bringToFront();
    await homePage.goto(`${HOME}/@${APP}/`);
    await until(`Home as ${who.name}`, async () => (await homeState(homePage)).account === who.name);
    const how = await until("Nifty in Home's frame, or the store's page of it", async () => {
        if (niftyIn(homePage)) return "Home opened the page at once";
        const store = homePage.frames().find((f) => hostOf(f) === `appstore.${root}`);
        // (The store draws "Add app" before it knows who is signed in, and keeps it disabled until then: it is
        // pressed once it can be, as a person waits for a dimmed button.)
        const add = store?.locator("button:has-text('Add app')");
        if (add && (await add.isVisible().catch(() => false)) && (await add.isEnabled().catch(() => false))) return `the store's page of it, "${await press(store, "button:has-text('Add app')", "the store's page of Nifty")}"`;
    });
    // (After "Add app" Home opens the place the link named by itself; where it has not in a while, the link is followed again.)
    for (const end = Date.now() + 15000; !niftyIn(homePage) && Date.now() < end; ) await pause(250);
    if (!niftyIn(homePage)) await homePage.goto(`${HOME}/@${APP}/`);
    const view = await until("Nifty in Home's frame", async () => niftyIn(homePage));
    await pageUp(view, who.name);
    const onTheWay = asked(who).slice(before);
    check(onTheWay.length <= 1 && onTheWay.every((a) => a === "get@vault"), `the passkey was asked for on the way: ${onTheWay.join(", ")}`);
    return { view, said: `${how}; in Home's frame; the passkey was asked for ${onTheWay.length} time(s) on the way${onTheWay.length ? ` (${onTheWay.join(", ")})` : ""}` };
};
/** What a page at rest is held to: nothing marked, nothing said, no notice over it. */
const atRest = (d, whose) => {
    check(!d.pending, `${whose}: marked "Pending" with nothing done`);
    check(!d.notLive, `${whose}: says "Not live"`);
    check(d.banner === "" && d.state === "" && d.said.length === 0, `${whose} says "${[d.banner, d.state, ...d.said].filter(Boolean).join(" / ")}"`);
    check(!d.more, `${whose}: says its lists are cut`);
};
await step(`3. ${A.name} opens Nifty in Home: the page is drawn for the account, nothing marked, nothing said`, async () => {
    const got = await openNifty(A, A.home);
    first = got.view;
    await shot(first, "page");
    const d = await drawn(first);
    atRest(d, "the page");
    const inDock = await first.evaluate(() => ({ dock: document.documentElement.dataset.dock ?? null, chrome: [...document.querySelectorAll("[data-dock-hide]")].map((el) => getComputedStyle(el).display) }));
    check(inDock.dock === "1" && inDock.chrome.every((display) => display === "none"), `in Home's frame the page ${inDock.dock === "1" ? "still draws its own title and account" : "does not know it is in the dock"} (${inDock.chrome.join(", ")})`);
    return `${got.said}; Yours/Offered to you/Accept at once: ${d.counts}`;
}, true);
await step("4. a second window of the same browser opens the page the same way", async () => {
    const other = await A.context.newPage();
    const got = await openNifty(A, other);
    second = got.view;
    await mark(second);
    check(same((await drawn(second)).owned, (await drawn(first)).owned), "the two windows of one account do not list the same NFTs");
    return got.said;
}, true);
await step(`5. ${B.name} opens the page in its own window`, async () => {
    const got = await openNifty(B, B.home);
    third = got.view;
    await mark(third);
    atRest(await drawn(third), `${B.name}'s page`);
    return got.said;
}, true);

/**
 * One change, made by `who` in the window `actor`: what the passkey was asked for it, that no window was loaded
 * again, and how long each thing a person sees took from the press. `shown`: what the window it is made in shows
 * of it once the network has it. `others`: the windows that are to show it with NOTHING PRESSED in them, each with
 * what it is to show ({ view, name, shown }).
 */
const change = async (label, who, actor, make, shown, others = []) => {
    const before = asked(who).length;
    await windowOf(actor).bringToFront();
    const mine = await mark(actor);
    const theirs = [];
    for (const o of others) {
        const had = (await drawn(o.view)).mark;
        check(had, `${o.name} has no mark: it was loaded again before this step`);
        theirs.push(had);
    }
    await record(actor);
    for (const o of others) await record(o.view);
    await make();
    const here = await until(`${label}, in the window it was made in`, async () => {
        const d = await drawn(actor);
        return shown(d) && !d.pending ? d : undefined;
    });
    check(here.mark === mine, `${label}: the window it was made in was loaded again`);
    check(here.said.length === 0, `${label}: the page says "${here.said.join(" / ")}"`);
    // The other windows: nothing is pressed in them, and they are not brought to the front.
    const there = [];
    for (const [i, o] of others.entries()) {
        const d = await until(`${label}, in ${o.name}`, async () => {
            const now = await drawn(o.view);
            return o.shown(now) && !now.pending ? now : undefined;
        }, 30000);
        check(d.mark === theirs[i], `${label}: ${o.name} shows it only because it was loaded again`);
        there.push(d);
    }
    // What was seen and when, as each window wrote it down.
    const a = await recorded(actor);
    const from = a.pressed;
    const since = (log, fn, start = from) => log.find((d) => d.at >= start && fn(d))?.at;
    const pendingAt = since(a.log, (d) => d.pending);
    const times = { label, pending: pendingAt - from, shown: since(a.log, (d) => shown(d) && !d.pending, pendingAt ?? from) - from, others: [] };
    for (const o of others) times.others.push({ name: o.name, at: since((await recorded(o.view)).log, (d) => o.shown(d) && !d.pending) - from });
    felt.push(times);
    if (!Number.isFinite(times.pending)) red(`${label}: the page was never marked "Pending" on the way`);
    else if (times.pending > 1000) red(`${label}: "Pending" showed ${times.pending} ms after the press: that is not at once`);
    const prompts = asked(who).slice(before);
    check(prompts.length <= 1 && prompts.every((p) => p.endsWith("@vault")), `${label}: the passkey was asked for ${prompts.length} time(s): ${prompts.join(", ")}`);
    const timed = `"Pending" ${ms(times.pending)} after the press, confirmed ${ms(times.shown)}${times.others.map((o) => `, ${o.name} ${ms(o.at)}`).join("")}`;
    return { here, there, times, said: `the passkey was asked for ${prompts.length} time(s)${prompts.length ? ` (${prompts.join(", ")})` : ""}; ${timed}; no window was loaded again` };
};
/** A's second window, and B's window, as windows that are only looked at. */
const inSecond = (shown) => ({ view: second, name: "the second window", shown });
const inThird = (shown) => ({ view: third, name: `${B.name}'s window`, shown });
/** A new NFT, made in A's first window: its number, which the network gives. */
const mintOne = async (label) => {
    const had = new Set((await drawn(first)).owned.map((r) => r.id));
    const fresh = (d) => d.owned.find((r) => !had.has(r.id));
    const got = await change(label, A, first, () => press(first, by("mint"), "Nifty, Yours"), (d) => !!fresh(d), [inSecond((d) => !!fresh(d))]);
    const made = fresh(got.here);
    check(made.words === `#${made.id} by @${A.name}` && same(made.buttons, ["Give", "Burn"]), `the new NFT's row says "${made.words}" and offers ${made.buttons.join(", ")}`);
    check(got.here.owned.length === had.size + 1, `one press of "New NFT" made ${got.here.owned.length - had.size} rows`);
    check(same(got.there[0].owned, got.here.owned), "the second window does not list the same NFTs");
    return { id: made.id, said: got.said };
};
/** Give, in A's first window: the row's form, the account and a memo typed, Send. */
const give = async (id, to, memo) => {
    await press(first, `${yours(id)} ${by("give")}`, `Nifty, the row of #${id}`);
    await press(first, `${yours(id)} ${by("give-to")}`, "the Give form, the account");
    await windowOf(first).keyboard.type(to, { delay: 10 });
    if (memo) {
        await press(first, `${yours(id)} ${by("give-memo")}`, "the Give form, the memo");
        await windowOf(first).keyboard.type(memo, { delay: 10 });
    }
    await press(first, `${yours(id)} ${by("give-send")}`, "the Give form");
};
const onOffer = (id) => (d) => row(d, id)?.words === `#${id} by @${A.name} offered to @${B.name}` && same(row(d, id).buttons, ["Take back"]);
const free = (id) => (d) => row(d, id)?.words === `#${id} by @${A.name}` && same(row(d, id).buttons, ["Give", "Burn"]);
const offeredToB = (id) => (d) => offer(d, id)?.words === `#${id} by @${A.name} from @${A.name}` && same(offer(d, id).buttons, ["Accept"]);

// ------------------------------------------------------------------ 6: a new NFT
let one, two, three;
await step(`6. "New NFT" in the first window: a row of it shows there, and in the second window with nothing pressed`, async () => {
    const got = await mintOne("a new NFT");
    one = got.id;
    await shot(first, "minted-first");
    await shot(second, "minted-second");
    return `#${one}; ${got.said}`;
}, true);

// ------------------------------------------------------------------ 7: a Give that is refused
await step(`7. Give to "${NOBODY}", which is no account: the plugin's words are on the row, and nothing changes`, async () => {
    const before = await drawn(second);
    await windowOf(first).bringToFront();
    await give(one, NOBODY, "");
    const d = await until("the plugin's words on the row", async () => {
        const now = await drawn(first);
        return row(now, one)?.said ? now : undefined;
    });
    check(same(d.said, [row(d, one).said]), `the page says more than the row does: "${d.said.join(" / ")}"`);
    check(row(d, one).form && !d.pending, `after the refusal the form is ${row(d, one).form ? "open" : "closed"}${d.pending ? ', and the page is marked "Pending"' : ""}`);
    const after = await drawn(second);
    check(same(after.owned, before.owned) && after.said.length === 0, "the second window shows something of a Give that was refused");
    await shot(first, "refused");
    const said = row(d, one).said;
    await press(first, `${yours(one)} ${by("give-cancel")}`, "the Give form");
    await until("the form closed, and the words gone with it", async () => {
        const now = await drawn(first);
        return !row(now, one).form && now.said.length === 0;
    });
    return `"${said}"`;
});

// ------------------------------------------------------------------ 8: given to B
await step(`8. #${one} given to ${B.name} with a memo: on offer in both of ${A.name}'s windows, and under "Offered to you" in ${B.name}'s, with nothing pressed there`, async () => {
    const got = await change(`#${one} offered to ${B.name}`, A, first, () => give(one, B.name, MEMO), onOffer(one), [inSecond(onOffer(one)), inThird(offeredToB(one))]);
    check(!row(got.here, one).form, "the Give form is still open on a row that is on offer");
    // (A memo is what was typed: nothing on the page draws it as an account's name.)
    await shot(first, "offered-first");
    await shot(third, "offered-third");
    return got.said;
});

// ------------------------------------------------------------------ 9: accepted there
await step(`9. ${B.name} presses Accept: it is under ${B.name}'s "Yours", and gone from both of ${A.name}'s windows with nothing pressed in either`, async () => {
    const theirs = (d) => !offer(d, one) && d.owned.find((r) => r.id === String(one))?.words === `#${one} by @${A.name}`;
    const gone = (d) => !row(d, one);
    const got = await change(`#${one} accepted by ${B.name}`, B, third, () => press(third, `${offered(one)} ${by("accept")}`, `Nifty, the row of #${one}`), theirs, [{ view: first, name: "the first window", shown: gone }, inSecond(gone)]);
    check(same(row(got.here, one).buttons, ["Give", "Burn"]), `${B.name}'s row of #${one} offers ${row(got.here, one).buttons.join(", ")}`);
    await shot(third, "accepted-third");
    return got.said;
});

// ------------------------------------------------------------------ 10: an offer taken back
await step(`10. a second NFT, offered to ${B.name} and taken back before it is accepted: ${A.name}'s alone again in both windows, and the offer gone from ${B.name}'s`, async () => {
    const made = await mintOne("a second NFT");
    two = made.id;
    const offeredIt = await change(`#${two} offered to ${B.name}`, A, first, () => give(two, B.name, ""), onOffer(two), [inSecond(onOffer(two)), inThird(offeredToB(two))]);
    const got = await change(`the offer of #${two} taken back`, A, first, () => press(first, `${yours(two)} ${by("take-back")}`, `Nifty, the row of #${two}`), free(two), [inSecond(free(two)), inThird((d) => !offer(d, two) && !row(d, two))]);
    return `#${two}; offered: ${offeredIt.said}; taken back: ${got.said}`;
});

// ------------------------------------------------------------------ 11: accept at once
await step(`11. ${B.name} accepts ${A.name}'s NFTs at once: one given then is ${B.name}'s with nothing pressed there; then Stop`, async () => {
    check(two, "there is no second NFT to give (step 10)");
    const listed = (d) => d.issuers.some((r) => r.words === `@${A.name}` && same(r.buttons, ["Stop"]));
    const added = await change(`${A.name} added under Accept at once`, B, third, async () => {
        await press(third, by("issuer"), "Nifty, Accept at once");
        await windowOf(third).keyboard.type(A.name, { delay: 10 });
        await press(third, by("add"), "Nifty, Accept at once");
    }, listed);
    // (Added: the field is free for the next.)
    await until("the field emptied after Add", async () => (await third.evaluate(() => document.querySelector('[data-testid="issuer"]').value)) === "", 10000);
    // What it means is one step away: the "i" beside the list's name.
    const tip = await third.evaluate(() => document.querySelector("#auto-title .info-tip")?.textContent ?? "");
    check(/become yours as soon as they are sent/.test(tip), `the "i" of Accept at once says "${tip}"`);
    const theirs = (d) => !offer(d, two) && d.owned.find((r) => r.id === String(two))?.words === `#${two} by @${A.name}`;
    const gone = (d) => !row(d, two);
    const landed = await change(`#${two} given to ${B.name}, who accepts at once`, A, first, () => give(two, B.name, MEMO), gone, [inSecond(gone), inThird(theirs)]);
    await shot(third, "landed-third");
    const stopped = await change(`${A.name} stopped under Accept at once`, B, third, () => press(third, `${issuer(A.name)} ${by("stop")}`, `Nifty, the row of ${A.name}`), (d) => !listed(d));
    return `added: ${added.said}; given: ${landed.said}; stopped: ${stopped.said}`;
});

// ------------------------------------------------------------------ 12: burned
await step("12. a third NFT burned: the row asks once, and then it is gone from both windows", async () => {
    const made = await mintOne("a third NFT");
    three = made.id;
    let asks = "";
    const gone = (d) => !row(d, three);
    const got = await change(`#${three} burned`, A, first, async () => {
        await press(first, `${yours(three)} ${by("burn")}`, `Nifty, the row of #${three}`);
        // (The first press sends nothing: the row asks, and the NFT is where it was in both windows.)
        const d = await until("the row's question", async () => {
            const now = await drawn(first);
            return row(now, three)?.ask ? now : undefined;
        });
        asks = row(d, three).ask;
        check(asks === `Burn #${three}? It cannot be undone.` && same(row(d, three).buttons, ["Burn", "Cancel"]), `the row asks "${asks}" and offers ${row(d, three).buttons.join(", ")}`);
        check(!d.pending && !!row(await drawn(second), three), "the first press of Burn already changed something");
        await shot(first, "burn-asked");
        await press(first, `${yours(three)} ${by("burn-yes")}`, `Nifty, the row of #${three}, asked`);
    }, gone, [inSecond(gone)]);
    return `#${three}; asked "${asks}"; ${got.said}`;
});
notRun("\"Not live\" and the line that lists are cut at 1000: a node that sends no changes, and an account with more than 1000 NFTs, are not made here (../src/page.test.ts and plugin-live.test.ts draw both from recorded answers)");

// ------------------------------------------------------------------ 13: the width, a finger's size, the words
await step(`13. nothing is wider than the window${NARROW ? "; every control is at least 44 by 44" : ""}; the page says nothing of how it is built`, async () => {
    const seen = await first.evaluate(() => {
        const text = (node) => (node.textContent ?? "").replace(/\s+/g, " ").trim();
        const shown = (el) => el.getClientRects().length > 0;
        const over = [...document.querySelectorAll("main *")].filter((el) => shown(el) && el.getBoundingClientRect().right > window.innerWidth + 0.5);
        // (An "i" is a small mark with a finger's area around it: that area is what is measured.)
        const size = (el) => {
            const box = el.getBoundingClientRect();
            const around = el.classList.contains("info") ? getComputedStyle(el, "::after") : undefined;
            return { w: Math.max(box.width, parseFloat(around?.width ?? "0") || 0), h: Math.max(box.height, parseFloat(around?.height ?? "0") || 0) };
        };
        return {
            page: document.documentElement.scrollWidth,
            window: window.innerWidth,
            over: over.slice(0, 3).map((el) => `${el.tagName.toLowerCase()} "${text(el).slice(0, 40)}"`),
            controls: [...document.querySelectorAll("main button, main a[href], main input, main textarea, main summary")].filter(shown).map((el) => ({ words: text(el).slice(0, 40) || el.id || el.tagName, ...size(el) })),
            words: text(document.querySelector("main")),
        };
    });
    check(seen.page <= seen.window && seen.over.length === 0, `the page is ${seen.page} wide in a window of ${seen.window}${seen.over.length ? `: ${seen.over.join("; ")}` : ""}`);
    check(seen.controls.length > 0, "no control was measured");
    const under = NARROW ? seen.controls.filter((c) => c.w < 43.5 || c.h < 43.5) : [];
    check(under.length === 0, under.map((c) => `"${c.words}" is ${Math.round(c.w)}x${Math.round(c.h)}`).join("; "));
    // (The accounts' names are theirs, not the page's.)
    const built = BUILT.exec([A.name, B.name].reduce((left, own) => left.replaceAll(own, ""), seen.words));
    check(!built, `THE PAGE SAYS HOW IT IS BUILT: "${built?.[0]}" in "${seen.words.slice(Math.max(0, (built?.index ?? 0) - 60), (built?.index ?? 0) + 60)}"`);
    return `${seen.page} of ${seen.window}; ${seen.controls.length} controls`;
});

// ------------------------------------------------------------------ 14: dark and light
await step("14. Home's Appearance is the page's: Dark, then Light, each with the page opened again", async () => {
    const page = A.home;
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
        // (The page is Home's frame: Home is brought back by loading it; Settings are Home's own.)
        await page.goto(`${HOME}/`);
        // (Home is pressed once it has drawn itself for the account, as a person waits for it.)
        await until(`Home as ${A.name}, loaded again`, async () => (await homeState(page)).account === A.name);
        if (!(await page.locator("#settings").isVisible().catch(() => false))) {
            if (!(await page.locator("#panel-me.open").isVisible().catch(() => false))) await press(page, "#me", "the bar's account button", "end");
            await page.locator("#panel-me.open").waitFor({ state: "visible", timeout: T });
            await press(page, '#panel-me [data-do="me-settings"]', "the account's menu");
            await page.locator("#settings").waitFor({ state: "visible", timeout: T });
        }
        if (!(await page.locator(`#settings [data-do="look-${which}"]`).isVisible().catch(() => false))) await press(page, '#settings [data-settings-go="general"]', "Settings, the list of sections");
        await press(page, `#settings [data-do="look-${which}"]`, "Settings, General, Appearance");
        await until(`Home's appearance ${which}`, async () => (await homeState(page)).appearance === which);
        first = (await openNifty(A, page)).view;
        await shot(first, which);
        return look();
    };
    const dark = await set("dark");
    check(dark.ground < 0.2 && dark.ink > 0.6 && dark.card < 0.25, `set to Dark, the page is ${dark.colours}`);
    const light = await set("light");
    check(light.ground > 0.8 && light.ink < 0.3 && light.card > 0.85, `set to Light, the page is ${light.colours}`);
    // (Opened again, the page is drawn from the plugin again: what was made, given and burned above is what it shows.)
    const d = await drawn(first);
    check(!row(d, one) && !row(d, two) && !row(d, three), `opened again, the page lists ${[one, two, three].filter((id) => row(d, id)).map((id) => `#${id}`).join(", ")}, which ${A.name} no longer has`);
    return `Dark: ${dark.colours}; Light: ${light.colours}`;
});

await finish();
