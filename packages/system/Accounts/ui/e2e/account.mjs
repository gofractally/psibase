// account.mjs: THE ACCOUNTS PAGE, AS ONE NEW PERSON MEETS IT. The page of the accounts service (../src, served at
// accounts.<network>/): an account in tabs, a view of the service's client plugin.
//
//   1. the person signs up by the host's invitation and is in Home;
//   2. Home lists no Accounts app. The page's address in Home (`/@accounts/`) leads to it by one press, in a tab of
//      its own, where the person continues as the account they are; the passkey is asked for there once at the most (a
//      browser that keeps each address's storage apart asks; one that does not, does not);
//   3. the page draws the person's account: where they are, the name, its initial;
//   4. Profile says why the person may act as the account;
//   5. each tab the page offers shows content of its own, in a person's words (the walk says which tabs there are:
//      a tab the page can say nothing of is not offered, ../SPEC.md);
//   6. nothing is wider than the window, on any tab;
//   7. narrow: every control is at least 44 by 44;
//   8. Program, "Trusted apps": says that no app is trusted;
//   9. Program, "Replace program": the person is asked for a file. With a file: it is shown checked, the person
//      confirms, and the program is replaced (the passkey's prompts counted). WHAT FOLLOWS THE FILE HAS NOT BEEN
//      WALKED YET: on the day this was written the browser gave the page no file to choose, and the step ends
//      there, red, with the page's own words;
//  10. Home's Appearance (Settings) is the page's: Dark, then Light, each after a reload of the page.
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
//   [PROGRAM=<a service's program, a .wasm file: what step 9 chooses>]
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
/** Home's page, and the Accounts page's tab once it is open. */
let page, tab, context, browser, soft;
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
        red(`NOT IN THE WINDOW without scrolling: ${what}: "${label}" — ${VIEW}: at y ${Math.round(box?.y ?? -1)} to ${Math.round((box?.y ?? 0) + (box?.height ?? 0))} of ${vp.height}`);
        await loc.scrollIntoViewIfNeeded().catch(() => {});
        box = await loc.boundingBox();
    }
    check(box, `${what}: "${label}" is not drawn`);
    // (A phone's finger: 44 by 44 at the least.)
    if (NARROW && (box.width < 43.5 || box.height < 43.5)) red(`SMALLER THAN 44x44 at ${VIEW}: ${what}: "${label}" is ${Math.round(box.width)}x${Math.round(box.height)}`);
    const x = at === "end" ? box.x + box.width - 12 : box.x + box.width / 2, y = box.y + box.height / 2;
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
            hash: location.hash,
        };
    });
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
await step(`2. Home lists no Accounts app; the page's address in Home leads to it by one press, in a tab of its own, as ${NAME}; the passkey is asked for there once at the most`, async () => {
    const listed = await page.evaluate((app) => [...document.querySelectorAll("a[href], [data-app]")].filter((e) => e.dataset.app === app || new RegExp(`/@${app}(/|$)`).test(e.getAttribute("href") ?? "")).length, APP);
    check(listed === 0, `Home has ${listed} control(s) that lead to the Accounts page: the walk goes by the first one a person sees, and this step is to be written for it`);
    await page.goto(`${HOME}/@${APP}/`);
    const line = await until("Home's line for the address", async () => {
        const said = words(await page.locator("#stray").innerText().catch(() => ""));
        return said && (await page.locator("#stray-open").isVisible().catch(() => false)) ? said : undefined;
    });
    check(line.includes(`${APP}.${host}`), `Home's line is "${line}"`);
    check(!page.frames().some((f) => hostOf(f) === `${APP}.${root}`), "Home made a frame of the page beside its line");
    await shot(page, "home-line");
    opened = undefined;
    await press(page, "#stray-open", "Home's line for the address");
    tab = await until("the tab the press opens", async () => (opened && !opened.isClosed() ? opened : undefined));
    // (The network asks which account the page is opened as: the one press there is the account's own name.)
    const go = tab.locator("button.si-btn", { hasText: `Continue as ${NAME}` });
    await until(`"Continue as ${NAME}", or the page itself`, async () => hostOf(tab) === `${APP}.${root}` || (await go.isVisible().catch(() => false)));
    let continued = "";
    if (hostOf(tab) !== `${APP}.${root}`) {
        continued = `, "${await press(tab, go, "the network's question, which account")}"`;
        await tab.waitForURL((u) => u.host === `${APP}.${root}`, { timeout: T });
    }
    const d = await pageUp();
    await shot(tab, "page");
    check(tab.url() === `https://${APP}.${root}/` || tab.url().startsWith(`https://${APP}.${root}/#`), `the page is at ${tab.url()}`);
    // (A tab of another address: a browser that keeps each address's storage apart has the vault ask for the passkey
    // there once more. Never more than once, and never for anything but the vault.)
    const onTheWay = asked().slice(promptsAtSignUp);
    check(onTheWay.length <= 1 && onTheWay.every((a) => a === "get@vault"), `the passkey was asked for on the way: ${onTheWay.join(", ")}`);
    return `"${line}Open it"${continued}; the page is up at ${tab.url()} with the tabs ${d.tabs.map((t) => t.name).join(", ")}; the passkey was asked for ${onTheWay.length} time(s) on the way${onTheWay.length ? ` (${onTheWay.join(", ")})` : ""}`;
}, true);

// ------------------------------------------------------------------ 3: the account
await step(`3. the page draws ${NAME}'s account: where the person is, the name, its initial`, async () => {
    const d = await drawn();
    check(d.title === "Accounts", `the tab is titled "${d.title}"`);
    check(d.path.length === 3 && d.path[1] === "Accounts" && d.path[2] === NAME && d.path[0].length > 0, `where the person is: "${d.path.join(" / ")}"`);
    check(d.name === `@${NAME}`, `the name drawn is "${d.name}", not @${NAME}`);
    check(d.initial === NAME[0].toUpperCase(), `the initial drawn is "${d.initial}"`);
    return `"${d.path.join(" / ")}", ${d.name}, initial ${d.initial}`;
});

// ------------------------------------------------------------------ 4: why
await step(`4. Profile says why ${NAME} may act as the account`, async () => {
    const d = await openTab("profile");
    check(d.access === "You can act as this account because you are signed in as it.", `Profile says: "${d.access}"`);
    return `"${d.access}"`;
});

// ------------------------------------------------------------------ 5: the tabs
let offered = [];
await step("5. each tab the page offers shows content of its own, in a person's words", async () => {
    offered = (await drawn()).tabs;
    check(offered.some((t) => t.id === "profile") && offered.some((t) => t.id === "program"), `the tabs are ${offered.map((t) => t.name).join(", ") || "none"}`);
    const out = [];
    const seen = new Set();
    for (const t of offered) {
        const d = await openTab(t.id);
        await shot(tab, `tab-${t.id}`);
        check(d.hash === (t.id === "profile" ? d.hash : `#${t.id}`), `the tab ${t.name} is at ${d.hash}`);
        check(d.panel.length >= 40, `the tab ${t.name} shows "${d.panel}"`);
        check(!seen.has(d.panel), `the tab ${t.name} shows what another tab shows`);
        seen.add(d.panel);
        const built = BUILT.exec(d.panel);
        check(!built, `the tab ${t.name} says "${built?.[0]}": "${d.panel.slice(Math.max(0, (built?.index ?? 0) - 60), (built?.index ?? 0) + 60)}"`);
        out.push(`${t.name}: ${d.panel.length} characters`);
    }
    const absent = ["security", "authority"].filter((id) => !offered.some((t) => t.id === id));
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
await step('8. Program, "Trusted apps": says that no app is trusted', async () => {
    await openTab("program");
    const list = await until("the list of trusted apps", async () => {
        const said = await tab.evaluate(() => {
            const box = document.querySelector('[data-testid="trusted"]');
            return box ? { head: box.querySelector("h2")?.textContent ?? "", empty: box.querySelector('[data-testid="trusted-empty"]')?.textContent ?? "", rows: box.querySelectorAll('[data-testid="trusted-row"]').length } : undefined;
        });
        return said;
    }, 15000);
    check(list.head === "Trusted apps", `the list is headed "${list.head}"`);
    check(list.rows === 0, `a new account has ${list.rows} trusted app(s)`);
    check(list.empty === "No app is trusted.", `the list says "${list.empty}"`);
    return `"${list.empty}"`;
});
notRun('Program, "Remove" of a trusted app, and another app asking to replace the program (Allow / Don\'t allow / Always trust): no app of this network asks for it today, so a new account has nothing to answer and nothing to remove');

// ------------------------------------------------------------------ 9: the program, from a file
await step(`9. Program, "Replace program": ${NAME} is asked for a file; with one, it is shown checked, confirmed, and replaced`, async () => {
    await openTab("program");
    const before = asked().length;
    let chooser;
    const heard = (c) => void (chooser = c);
    tab.on("filechooser", heard);
    await press(tab, by("program-replace"), "Program");
    // (The chooser, or what the page says instead: whichever comes.)
    const came = await until("the chooser, or the page's answer", async () => {
        if (chooser) return { chooser };
        const notice = words(await tab.locator(by("program-notice")).innerText().catch(() => ""));
        return notice ? { notice } : undefined;
    }, 20000);
    tab.off("filechooser", heard);
    if (came.notice) {
        await shot(tab, "program-no-file");
        const built = BUILT.exec(came.notice);
        if (built) red(`THE PAGE SAYS HOW IT IS BUILT: "${came.notice}" ("${built[0]}")`);
        notRun("step 9 after the file: the file shown checked, the confirming press, the program replaced, the passkey's prompts for it");
        throw new Error(`the person is asked for no file: the page says "${came.notice}"`);
    }
    // (PROGRAM: a service's program. Without one the walk has no file to give, and says so.)
    check(process.env.PROGRAM && fs.existsSync(process.env.PROGRAM), "the chooser opened, and the walk was given no program to choose (PROGRAM)");
    const file = process.env.PROGRAM;
    await came.chooser.setFiles(file);
    const confirm = await until("the file, shown checked", async () => words(await tab.locator(by("program-confirm")).innerText().catch(() => "")));
    check(confirm.includes(path.basename(file)) && confirm.includes(NAME), `the page asks: "${confirm}"`);
    const checked = words(await tab.locator(by("program-checked")).innerText());
    check(checked.startsWith("The file was checked on this device and is a program."), `the page says of the file: "${checked}"`);
    await press(tab, by("program-confirm-replace"), "Program, the confirming step");
    const end = await until("the program replaced, or why not", async () => words(await tab.locator(`${by("program-notice")}, ${by("program-failed")}`).first().innerText().catch(() => "")), 90000);
    check(end === "The program was replaced." || end === "The program was added.", `the page says "${end}"`);
    return `"${confirm}", "${end}"; the passkey was asked for ${asked().length - before} time(s) for it: ${asked().slice(before).join(", ") || "none"}`;
});

// ------------------------------------------------------------------ 10: dark and light
await step("10. Home's Appearance is the page's: Dark, then Light, each after a reload of the page", async () => {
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
        await page.bringToFront();
        if (!(await page.locator("#settings").isVisible().catch(() => false))) {
            if (!(await page.locator("#panel-me.open").isVisible().catch(() => false))) await press(page, "#me", "the bar's account button", "end");
            await page.locator("#panel-me.open").waitFor({ state: "visible", timeout: T });
            await press(page, '#panel-me [data-do="me-settings"]', "the account's menu");
            await page.locator("#settings").waitFor({ state: "visible", timeout: T });
        }
        if (!(await page.locator(`#settings [data-do="look-${which}"]`).isVisible().catch(() => false))) await press(page, '#settings [data-settings-go="general"]', "Settings, the list of sections");
        await press(page, `#settings [data-do="look-${which}"]`, "Settings, General, Appearance");
        await until(`Home's appearance ${which}`, async () => (await homeState()).appearance === which);
        await tab.bringToFront();
        await tab.reload();
        await pageUp();
        await shot(tab, which);
        return look();
    };
    const dark = await set("dark");
    check(dark.sheets > 0, "the page has no style sheet");
    check(dark.ground < 0.2 && dark.ink > 0.6 && dark.card < 0.25, `set to Dark, the page is ${dark.colours}`);
    const light = await set("light");
    check(light.ground > 0.8 && light.ink < 0.3 && light.card > 0.85, `set to Light, the page is ${light.colours}`);
    return `Dark: ${dark.colours}; Light: ${light.colours}`;
});

await finish();
