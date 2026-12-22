// account.mjs: THE ACCOUNTS PAGE, AS ONE NEW PERSON MEETS IT. The page of the accounts service (../src), SHOWN IN HOME
// (home.<network>/@accounts/<account>/<tab>, in Home's frame for it; never at its own address): an account in tabs,
// a view of the service's client plugin.
//
//   1. the person signs up by the host's invitation and is in Home;
//   2. Home's account menu has "Account settings". One press shows the page IN HOME, in Home's own frame for it, at
//      Home's address `/@accounts/<account>/profile`, as the account the person is. No tab or window is opened, the
//      tab never leaves Home, the page shows no sign-in of its own, and THE PASSKEY IS NOT ASKED FOR (in WebKit too:
//      the page is in Home's frame and acts through Home's session; counted);
//   3. the page draws the person's account, its name and its initial; WHERE THE PERSON IS is said once, by Home's
//      bar (it names Accounts): inside Home the page draws no path of its own;
//   4. Profile says why the person may act as the account;
//   5. each tab the page offers shows content of its own, in a person's words (the walk says which tabs there are:
//      a tab the page can say nothing of is not offered, ../SPEC.md);
//   6. nothing is wider than the window, on any tab;
//   7. narrow: every control is at least 44 by 44;
//   8. Services, "Apps you always trust": says that no app is trusted;
//   9. Services: the page says in one plain sentence where a service's program is replaced, and draws no button for
//      it. WITH A FILE (the file shown checked, the confirming press, the program replaced) IS NOT WALKED HERE, and
//      the walk says so in a line of its own: it is done in the terminal (../SPEC.md, `services.replace`);
//  10. Home's Appearance (Settings) is the page's: Dark, then Light, each after a reload of Home at the page's place;
//  11. Profile, "Your activity": the line is on the person's own profile, under "Signed in", and on no other
//      account's. One press shows Activity's page in the App Store, in Home, with "Add app" (a new person has not
//      added it); no tab opens and the tab stays in Home. THIS STEP NEEDS A NETWORK THAT HAS THE ACTIVITY PACKAGE
//      (every default set with Home has it): on one without, Home has no app to show and the step is a FAIL.
// (Not walked: the page's own address typed in a tab ending in Home needs the node's server half, which follows this branch.)
//
// NOT WALKED, and said so in a line of its own: another app asking to replace the program (no app of the network
// asks today), and "Remove" of a trusted app (there is none without such a request).
//
// One engine and ONE SIZE a run (VIEW); with no VIEW, both sizes one after the other. Presses are made where the
// thing is drawn: one that is not in the window, or that something is drawn over, or (narrow) that is smaller than
// 44 by 44, is a RED. WebKit is Playwright's WebKit with a software passkey (Vault e2e/soft-passkey.mjs): NOT Safari.
// Steps 1 and 2 end the walk when they fail (the rest stands on them); every other step is walked whatever the
// one before it said.
//
//   PSIBASE_HOST=<host> PSIBASE_CA=<the CA's directory> [WALK_BROWSER=webkit] [VIEW=1280x800] [SHOTS=<dir>]
//   [PLAYWRIGHT_CORE=<a directory that holds node_modules/playwright-core>] [CHROME=<Chromium's executable>]
//       node account.mjs <https-port>
import { execFileSync, spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import fs from "node:fs";
import path from "node:path";
import { createRequire } from "node:module";
import { fileURLToPath } from "node:url";
import { softPasskeys } from "../../../../user/Vault/e2e/soft-passkey.mjs";
import { firstContact } from "../../../../user/Supervisor/ui/e2e/first-contact.mjs";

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
const APP = "accounts";
const words = (text) => (text ?? "").replace(/\s+/g, " ").trim();
const letters = (n) => Array.from({ length: n }, () => String.fromCharCode(97 + Math.floor(Math.random() * 26))).join("");
// (Free names: four characters or more, with a digit.)
const NAME = `a${letters(5)}${Math.floor(Math.random() * 90) + 10}`;
const tag = `[${ENGINE} ${VIEW}]`;
/** Words of how a thing is built: none belongs on the page. */
const BUILT = /\b(plugins?|wasm|graphql|pssz|pql|json|hooks?|supervisor|iframe|undefined|null|nan|setcode|methods?|pick_files|rpc|https?|sha256)\b|\[object|_[a-z]/i;

let failed = 0, passed = 0;
const reds = [];
const check = (ok, what) => {
    if (!ok) throw new Error(what);
};
const red = (what) => {
    reds.push(what);
    console.log(`     RED  ${what}`);
};
/** Home's page, and the Accounts page once it is shown: THE FRAME Home made for it (`tab`: the name it had when it was a tab). */
let page, tab, context, browser, soft;
/** Whether `p` is a tab's page (a frame of one is not). */
const isPage = (p) => typeof p.mainFrame === "function";
/** The tab a page or a frame is drawn in. */
const topOf = (p) => (isPage(p) ? p : p.page());
/** Every address the top of Home's tab was at, in order (2: it never leaves Home). */
const tops = [];
const asked = () => soft?.asked.map((a) => `${a.op}@${a.rpId.split(".")[0]}${a.ok ? "" : "(refused)"}`) ?? [];
const finish = async () => {
    console.log(`${tag} ${passed} ok, ${failed} FAIL, ${reds.length} RED; prompts of the passkey: ${asked().length} (${asked().join(", ")})`);
    await browser?.close().catch(() => {});
    process.exit(failed || reds.length ? 1 : 0);
};
let shotN = 0;
/** A picture of a page as it is, for somebody to look at (SHOTS). */
const shot = async (p, name) => {
    if (shots) await p.screenshot({ path: `${shots}/account-${ENGINE}-${VIEW}-${String(++shotN).padStart(2, "0")}-${name}.png` }).catch(() => {});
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
        if (shots) for (const p of context?.pages() ?? []) await p.screenshot({ path: `${shots}/account-fail-${ENGINE}-${VIEW}-${failed}-${n++}.png` }).catch(() => {});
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
/** `at`: "end" presses near the right end (the account's button). */
const press = async (p, selector, what, at) => {
    const loc = typeof selector === "string" ? p.locator(selector).first() : selector;
    await loc.waitFor({ state: "visible", timeout: T });
    const label = words(await loc.innerText().catch(() => "")) || "(no words)";
    const top = topOf(p);
    const vp = top.viewportSize();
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
        red(`NOT IN THE WINDOW without scrolling: ${what}: "${label}" — ${VIEW}: at y ${Math.round(box?.y ?? -1)} to ${Math.round((box?.y ?? 0) + (box?.height ?? 0))} of ${vp.height}`);
        await loc.scrollIntoViewIfNeeded().catch(() => {});
        box = await loc.boundingBox();
    }
    check(box, `${what}: "${label}" is not drawn`);
    // (A phone's finger: 44 by 44 at the least.)
    if (NARROW && (box.width < 43.5 || box.height < 43.5)) red(`SMALLER THAN 44x44 at ${VIEW}: ${what}: "${label}" is ${Math.round(box.width)}x${Math.round(box.height)}`);
    const x = at === "end" ? box.x + box.width - 12 : box.x + box.width / 2, y = box.y + box.height / 2;
    // (In its own document, at its own place there; and, for a page in a frame, the frame itself is what the tab draws at that point.)
    const covered = !(await loc.evaluate((el, end) => {
        const r = el.getBoundingClientRect();
        const at = el.ownerDocument.elementFromPoint(end ? r.right - 12 : r.left + r.width / 2, r.top + r.height / 2);
        return !!at && (el === at || el.contains(at) || at.contains(el));
    }, at === "end").catch(() => true));
    const frameCovered = !isPage(p) && !(await (await p.frameElement()).evaluate((frame, [x, y]) => document.elementFromPoint(x, y) === frame, [x, y]).catch(() => true));
    if (covered || frameCovered) red(`SOMETHING ELSE IS DRAWN OVER IT: ${what}: "${label}"`);
    await top.mouse.click(x, y);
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
/** What the Accounts page shows now. */
const drawn = () =>
    tab.evaluate(() => {
        const text = (node) => (node?.textContent ?? "").replace(/\s+/g, " ").trim();
        const seen = (node) => !!node && node.getClientRects().length > 0;
        const one = (testid) => document.querySelector(`[data-testid="${testid}"]`);
        return {
            title: document.title,
            path: [...(one("path")?.querySelectorAll("span:not(.sep)") ?? [])].filter(seen).map(text),
            tabs: [...document.querySelectorAll('[role="tab"]')].filter(seen).map((b) => ({ id: b.dataset.testid.replace("tab-", ""), name: text(b), selected: b.getAttribute("aria-selected") === "true" })),
            panel: text(one("panel")),
            name: text(one("profile-name")),
            initial: text(one("profile-initial")),
            access: text(one("profile-access")),
            connecting: seen(one("connecting")),
            signedOut: seen(one("signed-out")),
            place: location.pathname,
        };
    });
/** The frame Home made for the Accounts page; undefined: there is none. */
const frameOfPage = () => page.frames().find((f) => f !== page.mainFrame() && f.parentFrame() === page.mainFrame() && hostOf(f) === `${APP}.${root}`);
/** Home's own address, as the tab shows it. */
const homeAt = () => {
    const u = new URL(page.url());
    return `${u.pathname}${u.search}${u.hash}`;
};
/** The page, drawn for the account (no "Connecting", somebody signed in, a tab's panel up). */
const pageUp = () => until("the Accounts page, drawn for an account", async () => {
    const d = await drawn();
    return !d.connecting && !d.signedOut && d.tabs.length > 0 && d.panel ? d : undefined;
});
const openTab = async (id) => {
    await press(tab, by(`tab-${id}`), "the page's tabs");
    return until(`the tab ${id}`, async () => {
        const d = await drawn();
        return d.tabs.find((t) => t.id === id)?.selected ? d : undefined;
    });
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
    return `in Home as ${NAME}; the passkey was asked for ${asked().length} time(s): ${asked().join(", ")}`;
}, true);
const promptsAtSignUp = asked().length;

// ------------------------------------------------------------------ 2: the way to the page
page.on("framenavigated", (f) => f === page.mainFrame() && tops.push(f.url()));
await step(`2. Home's account menu, "Account settings": the page is shown in Home at /@${APP}/${NAME}/profile as ${NAME}; no tab opens, the tab stays in Home, the page has no sign-in of its own, the passkey is not asked for`, async () => {
    const pagesBefore = context.pages().filter((p) => !p.isClosed()).length;
    opened = undefined;
    tops.length = 0;
    await press(page, "#me", "the bar's account button", "end");
    await page.locator("#panel-me.open").waitFor({ state: "visible", timeout: T });
    await shot(page, "account-menu");
    const row = await press(page, '#panel-me [data-do="account-settings"]', "the account's menu");
    check(row === "Account settings", `the menu's row says "${row}"`);
    // (Home asks the App Store and the network about the page's account before it frames it: waited for, not timed.)
    tab = await until("Home's frame of the Accounts page", async () => ((await homeState()).active === APP ? frameOfPage() : undefined));
    const d = await pageUp();
    await shot(page, "page");
    check(homeAt() === `/@${APP}/${NAME}/profile`, `Home is at ${homeAt()}`);
    check(tab.url() === `https://${APP}.${root}/${NAME}/profile`, `the page in the frame is at ${tab.url()}`);
    // (The account menu is closed: the page is in the stage, a full frame, not in the drop-down.)
    check(!(await page.locator("#panel-me.open").isVisible().catch(() => false)), "the account's menu is still open over the page");
    check(await (await tab.frameElement()).evaluate((frame) => !frame.closest(".panel")), "the page's frame is inside a panel of the bar");
    // (Nothing opened, and the tab never left Home.)
    check(!opened && context.pages().filter((p) => !p.isClosed()).length === pagesBefore, `a tab or window was opened: ${context.pages().map((p) => p.url()).join(", ")}`);
    const left = tops.filter((u) => new URL(u).host !== `home.${root}`);
    check(left.length === 0, `the tab left Home on the way: ${tops.join(" -> ")}`);
    // (No sign-in of its own: no such control in the page, drawn or not.)
    check((await tab.locator(by("sign-in")).count()) === 0 && !d.signedOut, "the page shows a sign-in of its own");
    // (THE PASSKEY: not once. The page acts through Home's session; nothing is entered at another address.)
    const onTheWay = asked().slice(promptsAtSignUp);
    check(onTheWay.length === 0, `the passkey was asked for on the way, ${onTheWay.length} time(s): ${onTheWay.join(", ")}`);
    return `"${row}"; Home at ${homeAt()}; the tabs ${d.tabs.map((t) => t.name).join(", ")}; passkey prompts on the way: 0 (${ENGINE})`;
}, true);

// ------------------------------------------------------------------ 3: the account
await step(`3. the page draws ${NAME}'s account, its name and its initial; Home's bar says where the person is, and the page draws no path of its own`, async () => {
    const d = await drawn();
    check(d.title === "Accounts", `the tab is titled "${d.title}"`);
    // (Where the person is: said by Home's bar, drawn in the window. The app's name there is the listing's, or the account's.)
    const here = page.locator("#here");
    const bar = words(await here.innerText().catch(() => ""));
    check(bar.toLowerCase() === "accounts", `Home's bar says the person is at "${bar}"`);
    check(inWindow(await here.boundingBox(), page.viewportSize()), "Home's bar does not draw where the person is in the window");
    // (Said once: inside Home the page's own path is not drawn.)
    check(d.path.length === 0, `the page draws a path of its own inside Home: "${d.path.join(" / ")}"`);
    check(d.name === `@${NAME}`, `the name drawn is "${d.name}", not @${NAME}`);
    check(d.initial === NAME[0].toUpperCase(), `the initial drawn is "${d.initial}"`);
    return `Home's bar: "${bar}"; no path in the page; ${d.name}, initial ${d.initial}`;
});

// ------------------------------------------------------------------ 4: why
await step(`4. Profile says why ${NAME} may act as the account`, async () => {
    const d = await openTab("profile");
    check(d.access === "Signed in", `Profile says: "${d.access}"`);
    return `"${d.access}"`;
});

// ------------------------------------------------------------------ 5: the tabs
let offered = [];
await step("5. each tab the page offers shows content of its own, in a person's words", async () => {
    offered = (await drawn()).tabs;
    check(offered.some((t) => t.id === "profile") && offered.some((t) => t.id === "services"), `the tabs are ${offered.map((t) => t.name).join(", ") || "none"}`);
    const out = [];
    const seen = new Set();
    for (const t of offered) {
        const d = await openTab(t.id);
        await shot(page, `tab-${t.id}`);
        // (The place is in the address: the page's own path, and Home's address over it.)
        check(d.place === `/${NAME}/${t.id}`, `the tab ${t.name} is at ${d.place} in the page`);
        await until(`Home's address for the tab ${t.name}`, async () => homeAt() === `/@${APP}/${NAME}/${t.id}`, 10000);
        // (Labels, not sentences: a tab shows something, and Profile the one label for the person's own account.)
        check(d.panel.length > 0, `the tab ${t.name} shows nothing`);
        if (t.id === "profile") check(d.access === "Signed in", `the tab ${t.name} says "${d.access}" of ${NAME}'s own account`);
        check(!seen.has(d.panel), `the tab ${t.name} shows what another tab shows`);
        seen.add(d.panel);
        const built = BUILT.exec(d.panel);
        check(!built, `the tab ${t.name} says "${built?.[0]}": "${d.panel.slice(Math.max(0, (built?.index ?? 0) - 60), (built?.index ?? 0) + 60)}"`);
        out.push(`${t.name}: ${d.panel.length} characters`);
    }
    const absent = ["security"].filter((id) => !offered.some((t) => t.id === id));
    return `${out.join("; ")}${absent.length ? `. NOT OFFERED by the page today: ${absent.join(", ")}` : ""}`;
});

// ------------------------------------------------------------------ 6: the width
await step("6. nothing is wider than the window, on any tab", async () => {
    const out = [];
    for (const t of offered) {
        await openTab(t.id);
        const wide = await tab.evaluate(() => {
            const text = (node) => (node.textContent ?? "").replace(/\s+/g, " ").trim().slice(0, 40);
            const over = [...document.querySelectorAll("#page *")].filter((el) => el.getClientRects().length > 0 && !el.closest(".tabs") && el.getBoundingClientRect().right > window.innerWidth + 0.5);
            return { page: document.documentElement.scrollWidth, window: window.innerWidth, over: over.slice(0, 3).map((el) => `${el.tagName.toLowerCase()} "${text(el)}" to ${Math.round(el.getBoundingClientRect().right)}`) };
        });
        check(wide.page <= wide.window && wide.over.length === 0, `the tab ${t.name} is ${wide.page} wide in a window of ${wide.window}${wide.over.length ? `: ${wide.over.join("; ")}` : ""}`);
        out.push(`${t.name} ${wide.page} of ${wide.window}`);
    }
    check(out.length > 0, "no tab was measured");
    return out.join("; ");
});

// ------------------------------------------------------------------ 7: a finger's size
if (NARROW)
    await step("7. narrow: every control is at least 44 by 44", async () => {
        let n = 0;
        for (const t of offered) {
            await openTab(t.id);
            const small = await tab.evaluate(() =>
                [...document.querySelectorAll("#page button, #page a[href], #page input, #page select, #page textarea, #page summary")]
                    .filter((el) => el.getClientRects().length > 0)
                    .map((el) => ({ words: (el.textContent ?? "").replace(/\s+/g, " ").trim().slice(0, 40) || el.getAttribute("aria-label") || el.tagName, w: el.getBoundingClientRect().width, h: el.getBoundingClientRect().height })),
            );
            n += small.length;
            const under = small.filter((c) => c.w < 43.5 || c.h < 43.5);
            check(under.length === 0, `on ${t.name}: ${under.map((c) => `"${c.words}" is ${Math.round(c.w)}x${Math.round(c.h)}`).join("; ")}`);
        }
        check(n > 0, "no control was measured");
        return `${n} controls on ${offered.length} tab(s)`;
    });

// ------------------------------------------------------------------ 8: trusted apps
await step('8. Services, "Apps you always trust": says that no app is trusted', async () => {
    await openTab("services");
    const list = await until("the list of trusted apps", async () => {
        const said = await tab.evaluate(() => {
            const box = document.querySelector('[data-testid="trusted"]');
            return box
                ? {
                      head: box.querySelector("h2")?.textContent ?? "",
                      empty: box.querySelector('[data-testid="trusted-empty"]')?.textContent ?? "",
                      rows: box.querySelectorAll('[data-testid="trusted-row"]').length,
                      notLive: document.querySelectorAll('[data-testid="not-live"]').length,
                      failed: document.querySelector('[data-testid="live-error"]')?.textContent ?? "",
                  }
                : undefined;
        });
        // (The list is what the plugin's live query says: until it has answered, the page says neither a row nor "none".)
        return said && (said.empty || said.rows || said.failed) ? said : undefined;
    }, 15000);
    check(list.failed === "", `the list could not be read: "${list.failed}"`);
    check(list.notLive === 0, "the list is marked as not kept current");
    check(list.head === "Apps you always trust", `the list is headed "${list.head}"`);
    check(list.rows === 0, `a new account has ${list.rows} trusted app(s)`);
    check(list.empty === "No app is trusted.", `the list says "${list.empty}"`);
    return `"${list.empty}"`;
});
notRun('Services, "Remove" of a trusted app, and another app asking to replace the program (Allow / Don\'t allow / Always trust): no app of this network asks for it today, so a new account has nothing to answer and nothing to remove');

// ------------------------------------------------------------------ 9: the program, and where it is replaced
await step(`9. Services: the page says ${NAME} in one plain sentence where the program is replaced, and draws no button for it`, async () => {
    await openTab("services");
    let chooser = false;
    const heard = () => void (chooser = true);
    page.on("filechooser", heard);
    const look = () =>
        tab.evaluate(() => {
            const text = (node) => (node?.textContent ?? "").replace(/\s+/g, " ").trim();
            const seen = (node) => !!node && node.getClientRects().length > 0;
            const card = document.querySelector('[data-testid="services"]');
            const said = card?.querySelector('[data-testid="services-elsewhere"]');
            return {
                card: text(card),
                said: seen(said) ? text(said) : "",
                buttons: [...(card?.querySelectorAll("button, a, input") ?? [])].filter(seen).map((b) => text(b) || b.tagName),
            };
        });
    // (The sentence, or a button: whichever the page draws in that place.)
    const came = await until("the sentence, or a button, under Services", async () => {
        const d = await look();
        return d.said || d.buttons.length ? d : undefined;
    }, 20000);
    page.off("filechooser", heard);
    await shot(page, "services-elsewhere");
    notRun("step 9 with a file: the person asked for a file, the file shown checked, the confirming press, the program replaced, the passkey's prompts for it: a page in a browser is given no file to choose today (../SPEC.md, services.replace); it is done in the terminal");
    check(!came.buttons.length, `a button is drawn under Services where no file can be asked for: ${came.buttons.map((b) => `"${b}"`).join(", ")}`);
    check(came.said === "Replacing the program is done from the terminal for now.", `the page says "${came.said}"`);
    const built = BUILT.exec(came.card);
    check(!built, `THE PAGE SAYS HOW IT IS BUILT under Services: "${came.card}" ("${built?.[0]}")`);
    // (A person can read it where it is: scrolled to, it is in the window.)
    const line = tab.locator(by("services-elsewhere"));
    await line.scrollIntoViewIfNeeded();
    check(inWindow(await line.boundingBox(), page.viewportSize()), "the sentence is not in the window when scrolled to");
    check(!chooser, "a file chooser opened with nothing pressed");
    return `"${came.said}"; no button`;
});

// ------------------------------------------------------------------ 10: dark and light
await step("10. Home's Appearance is the page's: Dark, then Light, each after a reload of Home at the page's place", async () => {
    const look = () =>
        tab.evaluate(() => {
            const lum = (rgb) => {
                const [r, g, b] = (rgb.match(/[\d.]+/g) ?? []).slice(0, 3).map(Number);
                return (0.2126 * r + 0.7152 * g + 0.0722 * b) / 255;
            };
            const body = getComputedStyle(document.body);
            const card = getComputedStyle(document.querySelector("#page section") ?? document.body);
            return { ground: lum(body.backgroundColor), ink: lum(body.color), card: lum(card.backgroundColor), sheets: document.styleSheets.length, colours: `${body.backgroundColor} / ${body.color}` };
        });
    const set = async (which) => {
        if (!(await page.locator("#settings").isVisible().catch(() => false))) {
            if (!(await page.locator("#panel-me.open").isVisible().catch(() => false))) await press(page, "#me", "the bar's account button", "end");
            await page.locator("#panel-me.open").waitFor({ state: "visible", timeout: T });
            await press(page, '#panel-me [data-do="me-settings"]', "the account's menu");
            await page.locator("#settings").waitFor({ state: "visible", timeout: T });
        }
        if (!(await page.locator(`#settings [data-do="look-${which}"]`).isVisible().catch(() => false))) await press(page, '#settings [data-settings-go="general"]', "Settings, the list of sections");
        await press(page, `#settings [data-do="look-${which}"]`, "Settings, General, Appearance");
        await until(`Home's appearance ${which}`, async () => (await homeState()).appearance === which);
        // (Home, loaded again at the page's place: the address alone brings the page back, in its frame.)
        await page.goto(`${HOME}/@${APP}/${NAME}/services`);
        tab = await until("Home's frame of the Accounts page, after the reload", async () => ((await homeState()).active === APP ? frameOfPage() : undefined));
        const d = await pageUp();
        check(d.place === `/${NAME}/services` && d.tabs.find((t) => t.id === "services")?.selected, `after the reload the page is at ${d.place}`);
        await shot(page, which);
        return look();
    };
    const dark = await set("dark");
    check(dark.sheets > 0, "the page has no style sheet");
    check(dark.ground < 0.2 && dark.ink > 0.6 && dark.card < 0.25, `set to Dark, the page is ${dark.colours}`);
    const light = await set("light");
    check(light.ground > 0.8 && light.ink < 0.3 && light.card > 0.85, `set to Light, the page is ${light.colours}`);
    return `Dark: ${dark.colours}; Light: ${light.colours}`;
});

// ------------------------------------------------------------------ 11: the way to what the person sent
const ACTIVITY = "activity";
await step(`11. Profile, "Your activity": on ${NAME}'s own profile and on no other account's; one press shows Activity's page in the App Store, in Home, with "Add app"`, async () => {
    const line = () =>
        tab.evaluate(() => {
            const a = document.querySelector('[data-testid="profile-activity"]');
            return a ? { words: (a.textContent ?? "").replace(/\s+/g, " ").trim(), to: a.href, under: document.querySelector('[data-testid="profile-access"]')?.nextElementSibling === a.parentElement } : null;
        });
    await openTab("profile");
    // ANOTHER ACCOUNT'S PROFILE (the service's own account: every network has it): no such line. A new person owns
    // no account whose row could be pressed, so the page is taken there BY ITS OWN CHANGE OF PLACE, in the document
    // that is up, as Back and Forward make one (../src/main.ts, the event of `placeEvent`). Not by loading Home at
    // that account's address: seen on a scratch chain, the page then shows the person's own account all the same.
    await tab.evaluate((to) => {
        history.pushState(null, "", to);
        window.dispatchEvent(new PopStateEvent("popstate"));
    }, `/${APP}/profile`);
    const other = await until(`the profile of @${APP}, and the page saying who is signed in`, async () => {
        const d = await drawn();
        const signedIn = words(await tab.locator(by("viewing")).innerText().catch(() => ""));
        return d.name === `@${APP}` && signedIn.startsWith(`You are signed in as @${NAME}.`) ? d : undefined;
    });
    check(other.access !== "Signed in", `the profile of @${APP} says "${other.access}" to ${NAME}`);
    // (Of an account that is not the person's the page says no fact today, so nothing drawn tells that its facts
    // have come: the line is looked for again and again for two seconds, and a single sight of it is the fault.)
    for (const end = Date.now() + 2000; Date.now() < end; await page.waitForTimeout(100)) {
        const there = await line();
        check(there === null, `the profile of @${APP} has the line "${there?.words}" (to ${there?.to})`);
    }
    await shot(page, "profile-of-another");
    // THE PERSON'S OWN, by the page's own press back to it: the line, under "Signed in", leading to Activity's place in Home.
    await press(tab, by("back"), `the profile of @${APP}`);
    const own = await until(`${NAME}'s own profile, with why ${NAME} may act as it`, async () => {
        const d = await drawn();
        return d.name === `@${NAME}` && d.access ? d : undefined;
    });
    check(own.access === "Signed in", `${NAME}'s own profile says "${own.access}"`);
    const said = await until(`the line on ${NAME}'s own profile`, line, 15000);
    await shot(page, "your-activity");
    check(said.words === "Your activity", `the line says "${said.words}"`);
    check(said.to === `${HOME}/@${ACTIVITY}/`, `the line leads to ${said.to}`);
    check(said.under, 'the line is not the one under "Signed in"');
    const pagesBefore = context.pages().filter((p) => !p.isClosed()).length;
    const promptsBefore = asked().length;
    opened = undefined;
    tops.length = 0;
    await press(tab, by("profile-activity"), "Profile");
    // (Home asks the App Store about the app before it shows anything of it: waited for, not timed.)
    const frameOf = (app) => page.frames().find((f) => f !== page.mainFrame() && f.parentFrame() === page.mainFrame() && hostOf(f) === `${app}.${root}`);
    const store = await until('Activity\'s page in the App Store, in Home, with "Add app"', async () => {
        const f = frameOf("appstore");
        return f && homeAt() === `/@appstore/app/${ACTIVITY}` && (await f.locator('button:has-text("Add app")').first().isVisible()) ? f : undefined;
    });
    await shot(page, "activity-in-the-store");
    const shown = words(await store.locator("body").innerText());
    check(/\bActivity\b/.test(shown), `the App Store's page says: "${shown.slice(0, 300)}"`);
    // (Not added, so not framed: nothing of Activity's own is loaded until the person adds it.)
    check(!frameOf(ACTIVITY), "Home framed Activity for a person who has not added it");
    check(!opened && context.pages().filter((p) => !p.isClosed()).length === pagesBefore, `a tab or window was opened: ${context.pages().map((p) => p.url()).join(", ")}`);
    const left = tops.filter((u) => new URL(u).host !== `home.${root}`);
    check(left.length === 0, `the tab left Home on the way: ${tops.join(" -> ")}`);
    const onTheWay = asked().slice(promptsBefore);
    check(onTheWay.length === 0, `the passkey was asked for on the way, ${onTheWay.length} time(s): ${onTheWay.join(", ")}`);
    const bar = words(await page.locator("#carried").innerText().catch(() => ""));
    return `@${APP}'s profile: no line; ${NAME}'s: "${said.words}" -> ${said.to}; pressed: Home at ${homeAt()}, the App Store's page with "Add app"; Home's line: "${bar}"`;
});

// (Not walked here: the page's own address typed in a tab ending in Home is walked with the node's server half, which follows this branch.)

await finish();
