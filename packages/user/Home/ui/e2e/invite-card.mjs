// invite-card.mjs: THE CARD OF AN INVITE'S LINK, on the Invite app's "Invite ready" (packages/user/Invite/ui). When a
// person has made an invite they are shown how its link will look where they paste it: the picture, the title and the
// description THE LINK'S OWN PAGE serves to whoever previews it (its `og:` words; Invite query-service page.rs).
//
//   1. the person signs up by the host's invitation and is in Home;
//   2. "＋ Create a new account" in the account's menu opens the dock's own page "New account" (on the stage, its
//      title and its way out in the window; left by that way out); the Invite app is opened from the network's menu;
//      "Create invite" (the wallet asks; they approve) ends on "Invite ready";
//   3. what is pressed on that screen is ALL IN THE WINDOW WITHOUT SCROLLING: Copy, Cancel invite, Share…, Use it on
//      this device, ‹ All invites;
//   4. the card is under them, reached by scrolling: its caption, its picture LOADED and of the shape it is served in,
//      and its title, description and picture's address ARE THE ONES THE LINK'S PAGE SERVES (the walk asks the link's
//      address itself, as a preview robot does, and compares); the small line is the link's host; nothing was asked
//      of any host but the network's own;
//   5. Light and Dark: the card is drawn in the page's own colours either way;
//   6. the picture does not load (a second invite, whose picture's address the walk refuses): the card is the words
//      alone, with no broken picture.
//
// One engine and ONE SIZE a run (VIEW); with no VIEW, both sizes one after the other. Presses are made where the
// thing is drawn: one that is not in the window, or that something is drawn over, or (narrow) that is smaller than
// 44 by 44, is a RED. WebKit is Playwright's WebKit with a software passkey (Vault e2e/soft-passkey.mjs): NOT Safari.
//
//   PSIBASE_HOST=<host> PSIBASE_CA=<the CA's directory> [WALK_BROWSER=webkit] [VIEW=1280x800] [SHOTS=<dir>]
//   [PLAYWRIGHT_CORE=<a directory that holds node_modules/playwright-core>] [CHROME=<Chromium's executable>]
//       node invite-card.mjs <https-port>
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
const words = (text) => (text ?? "").replace(/\s+/g, " ").trim();
const letters = (n) => Array.from({ length: n }, () => String.fromCharCode(97 + Math.floor(Math.random() * 26))).join("");
// (Free names: four characters or more, with a digit.)
const NAME = `c${letters(5)}${Math.floor(Math.random() * 90) + 10}`;
const tag = `[${ENGINE} ${VIEW}]`;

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
    if (shots) await page.screenshot({ path: `${shots}/invite-card-${ENGINE}-${VIEW}-${String(++shotN).padStart(2, "0")}-${name}.png` }).catch(() => {});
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
        if (shots) for (const p of context?.pages() ?? []) await p.screenshot({ path: `${shots}/invite-card-fail-${ENGINE}-${VIEW}-${failed}-${n++}.png` }).catch(() => {});
        for (const p of context?.pages() ?? []) console.log(`     at ${p.url().slice(0, 200)}: "${words(await p.locator("body").innerText().catch(() => "")).slice(0, 500)}"`);
        await finish();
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
    // (In its own document, where it is drawn there; and, for a thing in an app's frame, Home draws nothing over the frame at that place.)
    const covered = !(await loc.evaluate((el, end) => {
        const r = el.getBoundingClientRect();
        const at = document.elementFromPoint(end ? r.right - 12 : r.left + r.width / 2, r.top + r.height / 2);
        return !!at && (el === at || el.contains(at) || at.contains(el));
    }, at === "end").catch(() => true));
    const under = await p.evaluate(([x, y]) => document.elementFromPoint(x, y)?.tagName ?? "", [x, y]);
    const framed = (await loc.evaluate((el) => window.top !== window && !!el).catch(() => false)) && under !== "IFRAME";
    if (covered || framed) red(`SOMETHING ELSE IS DRAWN OVER IT: ${what}: "${label}"${framed ? ` (Home draws <${under.toLowerCase()}> there)` : ""}`);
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
    return `in Home as ${NAME}`;
});

// ------------------------------------------------------------------ 2: an invite, from the account's menu
const INVITE = `https://invite.${root}`;
/** The Invite app's frame in Home's dock. */
const inviteFrame = () => page.frames().find((f) => f.parentFrame() === page.mainFrame() && f.url().startsWith(INVITE));
/** Every address the browser asked that is not of the network's own hosts. */
const outside = [];
context.on("request", (r) => {
    try {
        const u = new URL(r.url());
        if (/^https?:$/.test(u.protocol) && u.host !== root && !u.host.endsWith(`.${root}`)) outside.push(r.url().slice(0, 120));
    } catch {
        // (Not an address of a host.)
    }
});
let frame, link;
await step('2. "Create a new account" in the account\'s menu is the dock\'s own page; the Invite app, "Create invite", the wallet\'s question: "Invite ready"', async () => {
    if (!(await page.locator("#panel-me.open").isVisible().catch(() => false))) await press(page, "#me", "the bar's account button", "end");
    await page.locator("#panel-me.open").waitFor({ state: "visible", timeout: T });
    const row = await press(page, "#panel-me #me-new-account", "the account's menu");
    // THE DOCK'S OWN PAGE "New account" (new-account.ts): on the stage, not in the drop-down; its title and its way
    // out are in the window as it comes up. (Whether an account can be made is the chain's: not walked here.)
    const made = page.locator("#new-account");
    await until("the dock's New account page", async () => (await made.isVisible()) && words(await made.locator("#na-title").innerText()));
    check(!(await page.locator("#panel-me.open").isVisible().catch(() => false)), "the account's menu is still open over the New account page");
    check(!inviteFrame(), "the row opened the Invite app");
    const naTitle = words(await made.locator("#na-title").innerText());
    const vp = page.viewportSize();
    if (!inWindow(await made.locator("#na-title").boundingBox(), vp)) red(`NOT IN THE WINDOW without scrolling: the New account page's title "${naTitle}"`);
    await shot("new-account");
    const out = await press(page, made.locator("#na-cancel:visible, #na-done:visible").first(), "the New account page");
    await until("the New account page taken down", async () => !(await made.isVisible()));
    // THE INVITE APP, as a person opens any app: the network's button, and its row in what drops down.
    await press(page, "#net", "the bar's network button");
    await page.locator("#panel-net.open").waitFor({ state: "visible", timeout: T });
    const entry = page.locator('#panel-net.open [data-open="invite"]:visible').first();
    if (!(await entry.isVisible().catch(() => false))) await press(page, page.locator('#panel-net.open [data-do="net-all"]:visible').first(), "the network's menu");
    await press(page, entry, "the network's menu");
    frame = await until("the Invite app in Home", async () => inviteFrame());
    link = await makeInvite();
    const title = words(await frame.locator("#ready h1").innerText());
    check(title === "Invite ready", `the screen is titled "${title}"`);
    await shot("ready");
    return `"${row}" → the dock's page "${naTitle}", left by "${out}"; the Invite app from the network's menu → "${title}", ${link.replace(/#.*/, "#…")}`;
});
/** On the Invite app's first page: the sums typed, "Create invite", the wallet's question answered. The new invite's link, from "Invite ready". */
async function makeInvite() {
    await frame.locator("#new:not([hidden]) #create-invite").waitFor({ state: "visible", timeout: T });
    await until("the list of invites read", () => frame.evaluate(() => !/Reading/.test(document.getElementById("list")?.innerText ?? "Reading")));
    for (const [id, amount] of [["#fuel", "10"], ["#gift", "1"]]) {
        const field = frame.locator(id);
        const box = await field.boundingBox();
        await page.mouse.click(box.x + box.width / 2, box.y + box.height / 2);
        await field.press(ENGINE === "webkit" ? "Meta+a" : "ControlOrMeta+a");
        await page.keyboard.type(amount, { delay: 15 });
        check((await field.inputValue()) === amount, `${id} holds "${await field.inputValue()}"`);
    }
    await until("an invite can be made of the sums", async () => !(await frame.locator("#create-invite").isDisabled()));
    await press(page, frame.locator("#create-invite"), "the Invite app, New account");
    // (The wallet asks for what the invite gives, in Home's own sheet; it is pressed once it has come to rest.)
    const asked = await until("the wallet's question", async () => {
        if (await frame.locator("#ready:not([hidden]) #link").isVisible().catch(() => false)) return "none";
        if (!(await page.locator("#ask:not([hidden]):not(.hold)").isVisible().catch(() => false))) return undefined;
        return page.frames().find((f) => f.parentFrame() === page.mainFrame() && new URL(f.url()).host === `tokens.${root}` && new URL(f.url()).pathname === "/approve.html");
    });
    if (asked !== "none") await press(page, asked.getByTestId("approve-yes"), "the wallet's question");
    await frame.locator("#ready:not([hidden]) #link").waitFor({ state: "visible", timeout: T });
    const made = `https://${words(await frame.locator("#link").innerText())}`;
    check(new URL(made).host === `invite.${root}` && /^\/i\/[0-9a-z]+$/.test(new URL(made).pathname) && new URL(made).hash.length > 8, `the link is ${made.replace(/#.*/, "#…")}`);
    return made;
}

// ------------------------------------------------------------------ 3: what is pressed stays in the window
const ACTIONS = [["#copy", "Copy"], ["#cancel", "Cancel invite"], ["#share", "Share…"], ["#open-here", "Use it on this device"], ["#back", "‹ All invites"]];
/** Each of the screen's presses: where it is drawn, and whether that is in the window and (narrow) a finger's size. */
const actionsInView = async () => {
    const vp = page.viewportSize(), out = [];
    for (const [id, says] of ACTIONS) {
        const loc = frame.locator(`#ready ${id}`);
        const box = await loc.boundingBox();
        const label = words(await loc.innerText().catch(() => ""));
        check(label === says, `${id} says "${label}", not "${says}"`);
        if (!inWindow(box, vp)) red(`NOT IN THE WINDOW without scrolling: "${says}" — ${VIEW}: at y ${Math.round(box?.y ?? -1)} to ${Math.round((box?.y ?? 0) + (box?.height ?? 0))} of ${vp.height}`);
        else if (NARROW && (box.width < 43.5 || box.height < 43.5)) red(`SMALLER THAN 44x44 at ${VIEW}: "${says}" is ${Math.round(box.width)}x${Math.round(box.height)}`);
        out.push(`${says} ${Math.round(box?.y ?? -1)}–${Math.round((box?.y ?? 0) + (box?.height ?? 0))}`);
    }
    return out;
};
await step(`3. everything pressed on "Invite ready" is in the window without scrolling at ${VIEW}`, async () => {
    // (With the card drawn: it is under them, and must not have moved them.)
    await frame.locator("#preview:not([hidden]) #card-title").waitFor({ state: "attached", timeout: T });
    check((await frame.evaluate(() => document.scrollingElement.scrollTop)) === 0, "the page was scrolled before anything was pressed");
    const primaries = await frame.locator("#ready .primary:visible").count();
    check(primaries === 1, `"Invite ready" has ${primaries} primary actions`);
    return (await actionsInView()).join("; ");
});

// ------------------------------------------------------------------ 4: the card is what the link's page serves
/** The words the link's own page gives a preview robot: asked of the link's address itself, with no session. */
const served = async () => {
    const reply = await context.request.get(link.replace(/#.*/, ""), { headers: { Accept: "text/html" } });
    check(reply.ok(), `the link's page answered ${reply.status()}`);
    const html = await reply.text();
    const unescape = (t) => t.replace(/&lt;/g, "<").replace(/&gt;/g, ">").replace(/&quot;/g, '"').replace(/&#39;/g, "'").replace(/&amp;/g, "&");
    const of = (property) => {
        const found = new RegExp(`<meta property="${property}" content="([^"]*)">`).exec(html);
        return found ? unescape(found[1]) : undefined;
    };
    return { title: of("og:title"), description: of("og:description"), image: of("og:image"), width: Number(of("og:image:width")), height: Number(of("og:image:height")) };
};
/** The card as it is drawn. */
const card = () =>
    frame.evaluate(() => {
        const text = (id) => document.getElementById(id)?.textContent ?? "";
        const seen = (node) => !!node && node.getClientRects().length > 0;
        const img = document.getElementById("card-picture");
        const box = img.getBoundingClientRect();
        return {
            up: seen(document.getElementById("card")),
            caption: text("card-caption"),
            title: text("card-title"),
            description: text("card-description"),
            host: text("card-host"),
            picture: { seen: seen(img), src: img.currentSrc || img.getAttribute("src") || "", complete: img.complete, natural: [img.naturalWidth, img.naturalHeight], drawn: [box.width, box.height] },
            lines: Math.round(document.getElementById("card-description").getBoundingClientRect().height / parseFloat(getComputedStyle(document.getElementById("card-description")).lineHeight)),
            background: getComputedStyle(document.getElementById("card")).backgroundColor,
            ink: getComputedStyle(document.getElementById("card-title")).color,
        };
    });
await step("4. the card under them: its picture loaded, and its title, description and picture are the ones the link's own page serves", async () => {
    const page_ = await served();
    check(page_.title && page_.description && page_.image, `the link's page serves ${JSON.stringify(page_)}`);
    await frame.locator("#card").scrollIntoViewIfNeeded();
    const c = await until("the card with its picture loaded", async () => {
        const now = await card();
        return now.up && now.picture.seen && now.picture.complete && now.picture.natural[0] > 0 ? now : undefined;
    });
    const vp = page.viewportSize();
    check(inWindow(await frame.locator("#card").boundingBox(), vp) || (await frame.locator("#card-title").boundingBox()).y < vp.height, "the card cannot be brought into the window");
    await shot("card");
    check(c.caption === "How your link looks when you share it", `the caption is "${c.caption}"`);
    check(c.title === page_.title, `the card's title is "${c.title}"; the link's page serves "${page_.title}"`);
    check(c.description === page_.description, `the card's description is "${c.description}"; the link's page serves "${page_.description}"`);
    check(c.picture.src === page_.image, `the card's picture is ${c.picture.src}; the link's page names ${page_.image}`);
    check(new URL(c.picture.src).origin === new URL(link).origin, `the picture is asked of ${new URL(c.picture.src).origin}`);
    check(c.picture.natural[0] === page_.width && c.picture.natural[1] === page_.height, `the picture is ${c.picture.natural.join("x")}; the link's page says ${page_.width}x${page_.height}`);
    const shape = c.picture.drawn[0] / c.picture.drawn[1], want = page_.width / page_.height;
    check(Math.abs(shape - want) < 0.02, `the picture is drawn ${c.picture.drawn.map(Math.round).join("x")} (${shape.toFixed(3)}), not in its own shape ${want.toFixed(3)}`);
    check(c.host === new URL(link).host, `the small line says "${c.host}"`);
    check(c.lines >= 1 && c.lines <= 2, `the description takes ${c.lines} lines`);
    check(!/[#]/.test(c.picture.src) && !c.picture.src.includes(new URL(link).hash.slice(1)), "the link's secret is in the picture's address");
    check(outside.length === 0, `asked outside the network's own hosts: ${outside.join(" ")}`);
    return `"${c.title}" / "${c.description.slice(0, 60)}…" / ${c.host}; picture ${c.picture.natural.join("x")} drawn ${c.picture.drawn.map(Math.round).join("x")}; description in ${c.lines} line(s)`;
});

// ------------------------------------------------------------------ 5: Light and Dark
await step("5. Light and Dark: the card is drawn in the page's own colours either way", async () => {
    const seen = {};
    for (const scheme of ["light", "dark"]) {
        await page.emulateMedia({ colorScheme: scheme });
        seen[scheme] = await until(`the card in ${scheme}`, async () => {
            const [c, body] = [await card(), await frame.evaluate(() => getComputedStyle(document.body).color)];
            return c.ink === body ? c : undefined;
        });
        await shot(`card-${scheme}`);
    }
    check(seen.light.background !== seen.dark.background && seen.light.ink !== seen.dark.ink, `the card is the same in both: ${seen.light.background} ${seen.light.ink}`);
    return `light ${seen.light.background} / ${seen.light.ink}; dark ${seen.dark.background} / ${seen.dark.ink}`;
});

// ------------------------------------------------------------------ 6: no picture
await step("6. the picture does not load: the card is the words alone, and what is pressed is still in the window", async () => {
    // (A SECOND invite, whose picture this browser has never had: the walk refuses that address. The first one's is
    // kept by the browser, which then asks nobody for it.)
    const refused = [];
    await context.route((u) => u.host === `invite.${root}` && /^\/i\/[0-9a-z]+\.png$/.test(u.pathname), (route) => {
        refused.push(route.request().url());
        return route.abort();
    });
    await frame.locator("#back").scrollIntoViewIfNeeded();
    await press(page, frame.locator("#ready #back"), "Invite ready");
    const first = link;
    link = await makeInvite();
    check(link !== first, "the second invite has the first one's link");
    const c = await until("the card without its picture", async () => {
        const now = await card();
        return now.up && now.title && !now.picture.seen ? now : undefined;
    });
    const page_ = await served();
    check(c.title === page_.title && c.description === page_.description, `without the picture the card says "${c.title}" / "${c.description}"`);
    const drawn = await frame.evaluate(() => [...document.querySelectorAll("#card img")].filter((i) => i.getClientRects().length > 0).length);
    check(drawn === 0, `${drawn} picture(s) are drawn in the card`);
    check(refused.length > 0 && refused.every((u) => u.startsWith(link.replace(/#.*/, ""))), `the picture's address was not the one refused: ${refused.join(" ")}`);
    await frame.evaluate(() => document.scrollingElement.scrollTo(0, 0));
    await actionsInView();
    await frame.locator("#card").scrollIntoViewIfNeeded();
    await shot("card-no-picture");
    return `"${c.title}", ${c.host}, no picture drawn`;
});

await finish();
