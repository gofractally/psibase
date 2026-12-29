// settings.mjs: HOME'S SETTINGS, AS ONE NEW PERSON MEETS THEM. Settings are a full frame of the dock's own, opened from
// the account's menu, at an address of their own (`/#settings/<section>`).
//
//   1. the person signs up by the host's invitation and is in Home;
//   2. "Settings" in the account's menu opens the frame (wide: the sections down the side, General open; narrow: the
//      sections as a list); the menu has ONE row for it and no setting of its own;
//   3. each section, by the list's own row: General, Apps, Published keys; each says its name, and has its rows;
//   4. Appearance is changed and HOLDS AFTER A RELOAD; what was written is the one stored value there is, under the
//      account's own name (no second store);
//   5. a reload on a section returns to that section; an address of a section that does not exist shows General;
//   6. narrow: the section's row back shows the list; the browser's Back does the same; Back again leaves Settings.
//      Wide: Back leaves Settings;
//   7a. the person ACCEPTS AN INVITATION to a shared account. The walk makes the account on the chain in step 1: an
//      account of the walk's own makes it (auth-multi::newAccount), is its one member and invites the person. Nobody
//      is made a member by somebody else (MultiAuth service/src/lib.rs), so the person accepts as a person does: the
//      account menu's "＋ New shared account", the invitation there, ONE press of "Accept": one transaction, no
//      passkey prompt (the walks' own way of it: MultiAuth ui/e2e/accept-invite.mjs);
//   7b. IN THAT ROLE: "Settings" is that role's own page, the person's sections are not there, and what is set there
//      is kept apart from the person's own. (The page the invitation was accepted on is in front when the role is
//      entered: Home loads it afresh as the role, and the walk opens the menu once it is drawn again, `behindAgain`.)
//
// One engine and ONE SIZE a run (VIEW); with no VIEW, both sizes one after the other. Presses are made where the
// thing is drawn: one that is not in the window, or that something is drawn over, or (narrow) that is smaller than
// 44 by 44, is a RED. WebKit is Playwright's WebKit with a software passkey (Vault e2e/soft-passkey.mjs): NOT Safari.
//
// A CHAIN MADE FOR TESTING: the walk makes an account of its own with no key (`psibase create -i`: the chain has
// auth-any) and sends as it and as the first producer through the node's own socket, unsigned. A node in production
// mode has neither, and this walk's first step ends there.
//
//   PSIBASE_HOST=<host> PSIBASE_CA=<the CA's directory> PSIBASE=<the psibase command line> CHAIN_DIR=<the chain's
//   directory: its socket and psi-token> [WALK_BROWSER=webkit] [VIEW=1280x800] [SHOTS=<dir>]
//   [PLAYWRIGHT_CORE=<a directory that holds node_modules/playwright-core>] [CHROME=<Chromium's executable>]
//   [WALK_PROXY=http://127.0.0.1:<port>: in WebKit, a proxy that takes the chain's names to the node, where no name
//   server is asked; Chromium is launched knowing the chain's names as this machine and no other name at all]
//       node settings.mjs <https-port>
// With that proxy brought up for the run, and stopped after it (./with-proxy.mjs, which sets WALK_PROXY in WebKit):
//       node with-proxy.mjs settings.mjs <https-port>
import { execFileSync, spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import fs from "node:fs";
import path from "node:path";
import { createRequire } from "node:module";
import { fileURLToPath } from "node:url";
import { softPasskeys } from "../../../Vault/e2e/soft-passkey.mjs";
import { firstContact } from "../../../Supervisor/ui/e2e/first-contact.mjs";
import { isHashed, kindOf } from "../../../Tokens/ui/e2e/names.mjs";
import { acceptInvitation } from "../../../../system/MultiAuth/ui/e2e/accept-invite.mjs";
import { chainTool } from "./chain-tool.mjs";
import { filed } from "./filed.mjs";

const port = process.argv[2];
const lacking = ["PSIBASE_HOST", "PSIBASE_CA", "PSIBASE", "CHAIN_DIR"].filter((name) => !process.env[name]);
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
const words = (text) => (text ?? "").replace(/\s+/g, " ").trim();
const letters = (n) => Array.from({ length: n }, () => String.fromCharCode(97 + Math.floor(Math.random() * 26))).join("");
// (Free names: four characters or more, with a digit.)
const NAME = `s${letters(5)}${Math.floor(Math.random() * 90) + 10}`;
// (THE SHARED ACCOUNT IS MADE BY ITS SERVICE, auth-multi::newAccount: the accounts service takes from a service only a
// name of eight characters or more whose number reads back as the name, and about half the names of this shape are
// stored hashed instead (Tokens ui/e2e/names.mjs). Drawn until one is of the readable kind.)
const TEAM = (() => {
    for (let i = 0; i < 10000; i++) {
        const name = `tm${letters(5)}${Math.floor(Math.random() * 90) + 10}`;
        if (!isHashed(name)) return name;
    }
    throw new Error("no readable name was found under tm in 10000 tries");
})();
const MATE = `mt${letters(5)}${Math.floor(Math.random() * 90) + 10}`;
const tag = `[${ENGINE} ${VIEW}]`;
const { P, fuel } = chainTool({ cli: process.env.PSIBASE, chainDir: process.env.CHAIN_DIR, host });

let failed = 0, passed = 0;
const reds = [];
const check = (ok, what) => {
    if (!ok) throw new Error(what);
};
const red = (what) => {
    reds.push(what);
    console.log(`     RED  ${what}`);
};
let page, context, browser, soft;
const finish = async () => {
    console.log(`${tag} ${passed} ok, ${failed} FAIL, ${reds.length} RED; prompts of the passkey: ${soft?.asked.map((a) => `${a.op}@${a.rpId.split(".")[0]}${a.ok ? "" : "(refused)"}`).join(", ")}`);
    await browser?.close().catch(() => {});
    process.exit(failed || reds.length ? 1 : 0);
};
let shotN = 0;
/** A picture of the page as it is, for somebody to look at (SHOTS). */
const shot = async (name) => {
    // (Once the menu that was pressed has slid away.)
    await page.locator("#panel-me").waitFor({ state: "hidden", timeout: 3000 }).catch(() => {});
    if (shots) await page.screenshot({ path: `${shots}/settings-${ENGINE}-${VIEW}-${String(++shotN).padStart(2, "0")}-${name}.png` }).catch(() => {});
};
/** A step: a FAIL ends the walk (what follows stands on it). */
const step = async (label, fn) => {
    try {
        const said = await fn();
        passed += 1;
        console.log(`ok   ${tag} ${label}${said ? ` — ${said}` : ""}`);
    } catch (e) {
        failed += 1;
        console.log(`FAIL ${tag} ${label} — ${String(e?.message ?? e).slice(0, 3000)}`);
        let n = 0;
        if (shots) for (const p of context?.pages() ?? []) await p.screenshot({ path: `${shots}/settings-fail-${ENGINE}-${VIEW}-${failed}-${n++}.png` }).catch(() => {});
        for (const p of context?.pages() ?? []) console.log(`     at ${p.url().slice(0, 200)}: "${words(await p.locator("body").innerText().catch(() => "")).slice(0, 500)}"`);
        await finish();
    }
};

// ------------------------------------------------------------------ the browser
// (WALK_PROXY, in WebKit: where no name server is to be asked for the chain's names, a proxy on this machine that
// takes the browser's connections to them to the node. The browser's own TLS goes through it untouched. Chromium is
// told the names itself, below.)
const proxied = process.env.WALK_PROXY ? { proxy: { server: process.env.WALK_PROXY } } : {};
if (ENGINE === "webkit") {
    browser = await pw.webkit.launch({ headless: true });
    context = await browser.newContext({ ignoreHTTPSErrors: true, viewport: { width: W, height: Hh }, ...proxied });
    await firstContact(context, "webkit");
} else {
    const exe = process.env.CHROME ?? path.join(process.env.HOME, "Library/Caches/ms-playwright/chromium-1255/chrome-mac-arm64", "Google Chrome for Testing.app/Contents/MacOS/Google Chrome for Testing");
    // (THE CHAIN'S NAMES ARE THIS MACHINE AND NO OTHER NAME IS ANY ADDRESS, as lib.mjs launches it: what the browser
    // asks for by itself, of its maker's hosts, is not looked up and goes nowhere.)
    const only = `--host-resolver-rules=MAP ${host} 127.0.0.1, MAP *.${host} 127.0.0.1, MAP * ~NOTFOUND, EXCLUDE 127.0.0.1`;
    // (The node's own certificate is pinned: the leaf the CA signed.)
    const key = execFileSync("openssl", ["x509", "-in", path.join(ca, `${host}.pem`), "-pubkey", "-noout"]);
    const der = execFileSync("openssl", ["pkey", "-pubin", "-outform", "der"], { input: key });
    browser = await pw.chromium.launch({ executablePath: exe, headless: true, args: [`--ignore-certificate-errors-spki-list=${createHash("sha256").update(der).digest("base64")}`, "--disable-features=LocalNetworkAccessChecks", only] });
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
/** `at`: "end" presses near the right end (the account's button: its left part, in a role, is the way back out of the role). */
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
    // (WHAT IS AT THAT POINT: the thing, or something of it. The dock puts a panel's rows anew when what they say
    // changes (an answer came; never under a press, press-hold.ts): a row put anew in the instant it was looked at is
    // not in the page any more, and the row that is there now is asked about, AT THE SAME POINT: one that moved is
    // still a red.)
    const there = () => loc.evaluate((el, [x, y]) => {
        if (!el.isConnected) return "anew";
        const at = document.elementFromPoint(x, y);
        return !!at && (el === at || el.contains(at) || at.contains(el));
    }, [x, y]).catch(() => false);
    let seen = await there();
    for (let again = 0; seen === "anew" && again < 3; again++) seen = await there();
    if (seen !== true) red(`SOMETHING ELSE IS DRAWN OVER IT: ${what}: "${label}"`);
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
const homeState = (p = page) => p.evaluate(() => ({ account: window.__home?.account ?? null, active: window.__home?.active ?? null, known: window.__home?.welcomeKnown ?? null, role: window.__home?.role?.path?.slice(1) ?? [], appearance: window.__home?.appearance ?? null })).catch(() => ({}));
const until = async (what, fn, ms = T) => {
    const end = Date.now() + ms;
    for (;;) {
        const got = await fn().catch(() => undefined);
        if (got) return got;
        check(Date.now() < end, `${what}: not in ${ms / 1000} s`);
        await page.waitForTimeout(150);
    }
};
/** What Settings shows now. */
const shown = () =>
    page.evaluate(() => {
        const text = (node) => (node?.textContent ?? "").replace(/\s+/g, " ").trim();
        const seen = (node) => !!node && node.getClientRects().length > 0;
        const root = document.getElementById("settings");
        return {
            up: seen(root),
            hash: location.pathname + location.hash,
            title: text(root?.querySelector("#st-title")),
            section: root?.querySelector(".st-pane")?.dataset.section ?? null,
            list: [...(root?.querySelectorAll(".st-list [data-settings-go]") ?? [])].filter(seen).map((b) => b.dataset.settingsGo),
            back: seen(root?.querySelector(".st-back")),
            look: root?.querySelector('[role="radio"][aria-checked="true"]')?.dataset.do ?? null,
            desktop: seen(document.getElementById("desktop")),
            tab: document.title,
        };
    });
/** Every stored copy of Home's settings on this device: the key it is under, and the appearance it holds. */
const stored = () =>
    page.evaluate(() =>
        Object.fromEntries(
            Object.keys(localStorage)
                .filter((k) => /settings/i.test(k) && k.startsWith("home."))
                .sort()
                .map((k) => [k, /"appearance":"(\w+)"/.exec(localStorage.getItem(k) ?? "")?.[1] ?? null]),
        ),
    );
const openMe = async () => {
    if (!(await page.locator("#panel-me.open").isVisible().catch(() => false))) await press(page, "#me", "the bar's account button", "end");
    await page.locator("#panel-me.open").waitFor({ state: "visible", timeout: T });
};
const menuSettings = async () => {
    await openMe();
    await press(page, '#panel-me [data-do="me-settings"]', "the account's menu");
    await until("Settings on the stage", async () => (await shown()).up);
};
/**
 * AFTER A ROLE SWITCH THE PAGE BEHIND IS DRAWN AGAIN BEFORE THE WALK GOES ON. When the account in use changes, Home
 * takes the page of the app in front down and loads it afresh as that account, a moment later (once its frame knows
 * the role). The walk waits for that, as somebody does who sees the page go and come back: it does not open the menu
 * into the gap. (2026-12-20, WebKit, 3 runs of 8: "Settings" pressed in the gap was up for an instant, and the page
 * behind came back in front of it. That is Home's and is reported apart; this walk is of Settings in a role.)
 * `app`: what was in front before the switch; none: no page is loaded afresh, and nothing is waited for.
 */
const behindAgain = async (app, as) => {
    if (!app) return "";
    await until(`${app}'s page, in front when the role was entered, drawn again as ${as} (Home loads it afresh after a role switch; the menu is not opened before)`, async () => {
        const home = await page.evaluate(() => ({ active: window.__home?.active ?? null, frames: window.__home?.frames ?? [] }));
        if (home.active !== app || !home.frames.includes(app)) return false;
        const frame = page.frames().find((f) => hostOf(f) === `${app}.${root}`);
        return !!frame && (await frame.evaluate(() => document.readyState === "complete" && document.body.getClientRects().length > 0));
    });
    return `${app}'s page was in front and was drawn again as ${as} before the menu was opened; `;
};
const toSection = async (id) => {
    await press(page, `#settings [data-settings-go="${id}"]`, "the list of sections");
    return until(`the section ${id}`, async () => {
        const s = await shown();
        return s.section === id && s.hash === `/#settings/${id}` ? s : undefined;
    });
};
/** Home, loaded as the person, at `address`. */
const signedIn = () => until(`Home as ${NAME}`, async () => (await homeState()).account === NAME);

// ------------------------------------------------------------------ 1: a new person
await step(`1. ${NAME} signs up by the host's invitation and is in Home`, async () => {
    await page.goto(`${HOME}/`);
    await press(page, page.getByText("Sign in", { exact: true }).first(), "Home, signed out");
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
    // THE SHARED ACCOUNT of steps 7a and 7b, made now on the chain (its own socket lets a walk act as an account of the
    // walk's): MATE, an account of the walk's own, makes it and is its one member, and the person is INVITED. They are
    // no member until they accept, which only they can do: step 7a. Nothing of it is pressed here.
    // (Fuel: MATE pays for what it sends; the shared account is given it as it was before.)
    P(["create", "-i", MATE]);
    fuel(MATE);
    P(["push", "-"], JSON.stringify([{ sender: MATE, service: "auth-multi", method: "newAccount", data: { name: TEAM, needed: 1, control: 1, invited: [{ person: NAME, level: 3 }] } }]));
    fuel(TEAM);
    return `in Home: ${kindOf(NAME)}; ${MATE} made the shared account ${TEAM} on the chain and invited ${NAME}`;
});

// ------------------------------------------------------------------ 2: from the menu
await step(`2. "Settings" in the account's menu opens the frame at its own address; the menu holds ONE row for it and no setting`, async () => {
    await openMe();
    const inMenu = await page.evaluate(() => ({
        rows: document.querySelectorAll('#panel-me [data-do="me-settings"]').length,
        settings: [...document.querySelectorAll('#panel-me [data-do^="look-"], #panel-me #me-appearance, #panel-me [data-do="reach"], #panel-me [data-do="media"], #panel-me [data-do="forget-places"], #panel-me [data-key-row], #panel-me [data-do="me-main"]')].length,
    }));
    check(inMenu.rows === 1, `the menu has ${inMenu.rows} "Settings" rows`);
    check(inMenu.settings === 0, `the menu still holds ${inMenu.settings} setting(s) of its own`);
    await menuSettings();
    const s = await shown();
    await shot("opened");
    check(s.hash === "/#settings", `the address is ${s.hash}, not /#settings`);
    check(!s.desktop, "Home's own page is drawn under Settings");
    check(s.tab === "Settings", `the tab is titled "${s.tab}"`);
    check(!(await page.locator("#panel-me.open").isVisible().catch(() => false)), "the account's menu stayed open over Settings");
    check(s.list.join() === "general,apps,keys", `the list of sections is ${s.list.join()}`);
    if (NARROW) check(s.section === null && !s.back, `narrow: a section (${s.section}) is drawn with the list`);
    else check(s.section === "general" && s.title === "General", `wide: "${s.title}" (${s.section}) is open beside the list, not General`);
    return NARROW ? "the three sections as a list" : "General open beside the list of sections";
});

// ------------------------------------------------------------------ 3: each section
await step("3. each section by the list's own row: General, Apps, Published keys, each with its own rows", async () => {
    const out = [];
    const backToList = async () => {
        if (!NARROW) return;
        await press(page, "#settings .st-back", "the section's row back to the list");
        await until("the list again", async () => {
            const s = await shown();
            return s.section === null && s.list.length === 3;
        });
    };
    const g = NARROW ? await toSection("general") : await shown();
    check(g.title === "General", `General is titled "${g.title}"`);
    await shot("general");
    const general = await page.evaluate(() => {
        const r = document.querySelector('#settings .st-pane[data-section="general"]');
        const text = (sel) => (r?.querySelector(sel)?.textContent ?? "").replace(/\s+/g, " ").trim();
        return { looks: r?.querySelectorAll('#me-appearance [role="radio"]').length ?? 0, favourites: text('[data-do="net-all"]'), ways: text("#me-ways"), forget: text('[data-do="forget-places"]'), kept: text("#me-kept"), install: text("#pwa-install, #pwa-reload, .pwa-steps, [data-pwa]") };
    });
    check(general.looks === 3, `Appearance has ${general.looks} choices`);
    check(general.favourites === "", `General still has a row for favourite apps ("${general.favourites}")`);
    check(general.ways.startsWith("Ways to use"), `no "Ways to use the network" row ("${general.ways}")`);
    check(general.forget.startsWith("Forget where each app was"), `no "Forget where each app was" row ("${general.forget}")`);
    check(general.kept.startsWith("Kept "), `where the settings are kept is not said ("${general.kept}")`);
    out.push(`General: appearance, ways to use the network, forget, "${general.kept}"${general.install ? `, "${general.install.slice(0, 40)}"` : ""}`);
    await backToList();
    const a = await toSection("apps");
    check(a.title === "Apps", `Apps is titled "${a.title}"`);
    await shot("apps");
    const apps = await page.evaluate(() => {
        const r = document.querySelector('#settings .st-pane[data-section="apps"]');
        return { groups: [...(r?.querySelectorAll(".st-group") ?? [])].map((h) => h.textContent.trim()), rows: r?.querySelectorAll(".st-card .item, .st-card .choice").length ?? 0, none: (r?.querySelector("#settings-apps-none")?.textContent ?? "").trim() };
    });
    check(apps.rows > 0 || apps.none, "Apps shows neither a row nor that there is nothing to set");
    check(!(apps.rows > 0 && apps.none), "Apps says there is nothing to set beside its rows");
    out.push(apps.rows ? `Apps: ${apps.rows} row(s) under ${apps.groups.join(", ")}` : `Apps: "${apps.none.slice(0, 40)}…"`);
    await backToList();
    const k = await toSection("keys");
    check(k.title === "Published keys", `Published keys is titled "${k.title}"`);
    const keys = await until("the published keys, or that there are none", () =>
        page.evaluate(() => {
            const r = document.querySelector('#settings .st-pane[data-section="keys"]');
            const rows = r?.querySelectorAll("[data-key-row]").length ?? 0;
            const none = (r?.querySelector("#settings-keys-none")?.textContent ?? "").replace(/ /g, " ").trim();
            return rows || none ? { rows, none } : undefined;
        }),
    );
    await shot("keys");
    out.push(keys.rows ? `Published keys: ${keys.rows} row(s)` : `Published keys: "${keys.none}"`);
    return out.join("; ");
});

// ------------------------------------------------------------------ 4: a change holds, in the one store
await step("4. Appearance set to Dark in General: chosen at once, kept under the account's own name and NOWHERE ELSE, and still Dark after a reload", async () => {
    if (NARROW) {
        await press(page, "#settings .st-back", "the section's row back to the list");
        await until("the list again", async () => (await shown()).section === null);
    }
    await toSection("general");
    const before = await stored();
    await press(page, '#settings [data-do="look-dark"]', "General, Appearance");
    await until("Dark chosen", async () => (await shown()).look === "look-dark" && (await homeState()).appearance === "dark");
    // (The account's own name on this network: with the chain's id, as the dock files what it keeps. filed.mjs.)
    const key = await filed(page, `home.settings.v1.${NAME}`);
    const after = await until(`the choice kept under ${key}`, async () => {
        const s = await stored();
        return s[key] === "dark" ? s : undefined;
    });
    check(Object.keys(after).join() === key, `the settings are kept under ${Object.keys(after).join(", ")}: one store was expected, ${key} (before the press: ${Object.keys(before).join(", ") || "none"})`);
    await page.reload();
    await signedIn();
    const s = await until("Settings again after the reload, at General", async () => {
        const now = await shown();
        return now.up && now.section === "general" ? now : undefined;
    });
    check(s.hash === "/#settings/general", `after the reload the address is ${s.hash}`);
    await until("Dark still chosen after the reload", async () => (await shown()).look === "look-dark" && (await homeState()).appearance === "dark");
    return `kept as ${JSON.stringify(after)}`;
});

// ------------------------------------------------------------------ 5: addresses
await step("5. a reload on Published keys returns to Published keys; an address of a section that does not exist shows General, and nothing is asked", async () => {
    if (NARROW) {
        await press(page, "#settings .st-back", "the section's row back to the list");
        await until("the list again", async () => (await shown()).section === null);
    }
    await toSection("keys");
    await page.reload();
    await signedIn();
    const k = await until("Published keys after the reload", async () => {
        const now = await shown();
        return now.up && now.section === "keys" ? now : undefined;
    });
    check(k.title === "Published keys" && k.hash === "/#settings/keys", `after the reload: "${k.title}" at ${k.hash}`);
    const asked = soft.asked.length;
    await page.goto(`${HOME}/#settings/no-such-section`);
    await page.reload();
    await signedIn();
    const g = await until("General at an unknown section's address", async () => {
        const now = await shown();
        return now.up && now.section === "general" ? now : undefined;
    });
    check(g.title === "General", `an unknown section shows "${g.title}"`);
    check(soft.asked.length === asked, `opening Settings from an address asked for the passkey (${soft.asked.length - asked} time(s))`);
    check((await page.locator("dialog[open], #ask:not([hidden]), #confirm:not([hidden])").count()) === 0, "opening Settings from an address put a question to the person");
    return `"${k.title}" at ${k.hash}; /#settings/no-such-section shows General`;
});

// ------------------------------------------------------------------ 6: the way back
await step(NARROW ? "6. narrow: the list, a section, the row back; the browser's Back does the same; Back again leaves Settings" : "6. wide: another section is no step of the history; Back leaves Settings, Forward returns to it", async () => {
    // (From Home's own page, as a person comes to it: the menu's row is the one entry of the history.)
    await page.goto(`${HOME}/`);
    await signedIn();
    await menuSettings();
    if (NARROW) {
        check((await shown()).section === null, "narrow: Settings did not open at its list");
        await toSection("apps");
        check((await shown()).back, "narrow: the section shows no way back to the list");
        await press(page, "#settings .st-back", "the section's row back to the list");
        await until("the list, by the row", async () => {
            const s = await shown();
            return s.up && s.section === null && s.hash === "/#settings";
        });
        await toSection("keys");
        await page.goBack({ waitUntil: "commit" });
        await until("the list, by the browser's Back", async () => {
            const s = await shown();
            return s.up && s.section === null && s.hash === "/#settings";
        });
    } else {
        await toSection("apps");
        await toSection("keys");
    }
    await page.goBack({ waitUntil: "commit" });
    const out = await until("Settings left by the browser's Back", async () => {
        const s = await shown();
        return !s.up && !s.hash.includes("#settings") ? s : undefined;
    });
    check(out.desktop, "after Back, Home's own page is not drawn");
    check(out.tab !== "Settings", "after Back the tab is still titled Settings");
    await page.goForward({ waitUntil: "commit" });
    await until("Settings again by the browser's Forward", async () => (await shown()).up);
    await page.goBack({ waitUntil: "commit" });
    await until("Settings left again", async () => !(await shown()).up);
    return `left to ${out.hash}`;
});

// ------------------------------------------------------------------ 7a: the invitation, accepted as a person does
await step(`7a. ${NAME} was invited to ${TEAM} and accepts on the page the account's menu offers, "＋ New shared account": ONE press of "Accept", one transaction, no passkey prompt`, async () => {
    await openMe();
    const got = await acceptInvitation({ tag, presses: 0 }, page, TEAM, { prompts: async () => soft.asked.length });
    // (What the walks' library called a red at its presses is this walk's red; and a phone's finger, as at every press here.)
    reds.push(...got.reds);
    if (NARROW) for (const one of got.pressed) if (one.width < 43.5 || one.height < 43.5) red(`SMALLER THAN 44x44 at ${VIEW}: ${one.what}: "${one.label}" is ${Math.round(one.width)}x${Math.round(one.height)}`);
    await shot("accepted");
    return got.said;
});

// ------------------------------------------------------------------ 7b: in a role
await step(`7b. as a member of ${TEAM}: "Settings" is that role's own page, the person's sections are not there, and Light set there leaves the person's Dark as it was`, async () => {
    // (The page the invitation was accepted on is in front. Home loads it afresh as the role: `behindAgain`.)
    const front = (await homeState()).active;
    await openMe();
    await press(page, `#panel-me [data-role-enter="${TEAM}"]`, "the account's menu, the shared accounts");
    await until(`in the role ${TEAM}`, async () => (await homeState()).role.join() === TEAM);
    const waited = await behindAgain(front, TEAM);
    await menuSettings();
    const s = await until("the role's settings", async () => {
        const now = await shown();
        return now.section === "role" ? now : undefined;
    });
    check(s.list.length === 0 && !s.back, `in a role the person's sections are listed (${s.list.join()})`);
    check(s.title.startsWith("Settings for you in "), `the role's page is titled "${s.title}"`);
    const person = await page.evaluate(() => document.querySelectorAll('#settings [data-do="forget-places"], #settings #me-ways, #settings [data-key-row], #settings [data-do="reach"]').length);
    check(person === 0, `the role's page shows ${person} of the person's own settings`);
    check((await page.locator("#settings #role-copy").count()) === 1, 'the role\'s page has no "Copy settings from" row');
    await press(page, '#settings [data-do="look-light"]', "the role's settings, Appearance");
    await until("Light chosen in the role", async () => (await shown()).look === "look-light");
    await shot("role");
    const own = await filed(page, `home.settings.v1.${NAME}`), roles = await filed(page, `home.settings.v1.${NAME}/roles/${TEAM}`);
    const kept = await until("the role's choice kept under the role's own name", async () => {
        const all = await stored();
        return all[roles] === "light" ? all : undefined;
    });
    check(kept[own] === "dark", `the person's own appearance is now ${kept[own]}: the role's choice was written to it`);
    // (`stored` lists the names in order; with the chain's id at the end of each, the role's comes before the person's.)
    check(Object.keys(kept).join() === [own, roles].sort().join(), `the settings are kept under ${Object.keys(kept).join(", ")}`);
    // (Out of the role, by the menu's own row; the person's settings are their own again. Settings is in front at
    // this switch and no app is: Home loads no page afresh, so nothing is waited for but the person's own Settings.)
    await openMe();
    await press(page, "#panel-me #role-return", "the account's menu in a role");
    await until("out of the role", async () => (await homeState()).role.length === 0);
    const back = await until("the person's own Settings", async () => {
        const now = await shown();
        return now.up && now.section !== "role" && now.list.length === 3 ? now : undefined;
    });
    if (NARROW) await toSection("general");
    await until("Dark, as the person set it", async () => (await shown()).look === "look-dark" && (await homeState()).appearance === "dark");
    return `${waited}"${s.title}"; kept as ${JSON.stringify(kept)}; back as ${NAME}: ${back.list.join()} with Dark`;
});

await finish();
