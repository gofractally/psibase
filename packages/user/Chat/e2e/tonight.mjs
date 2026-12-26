// tonight.mjs: TWO NEW PEOPLE EXCHANGE A MESSAGE IN CHAT, on a chain started as an operator starts one (Production:
// no test flag, no development secret), in Chromium or in Playwright's WebKit, at 1280x800 and at 390x844.
//
// Each person is a browser context of their own with a software passkey (Vault e2e/soft-passkey.mjs: it stands in
// for a device, in both engines, so that both are asked and counted the same way; WebKit here is Playwright's, NOT
// Safari). Each:
//   1. signs up from Home's "Sign up / Sign in" by the host's sign-up (an invite; the passkey is made in the
//      vault's window) and is in Home;
//   2. finds Chat in the App Store IN HOME, adds it there and opens it;
//   3. presses "Set up Chat" (nothing is made or signed before that press) and answers what is asked.
// Then A starts a conversation with B by B's account name and sends a message; B accepts the request and reads it
// (A'S MESSAGE IS NOT "READ" FOR THAT: reading sends nothing), B replies, A sees the reply, and A's message is
// then "read" (the receipt rode with B's reply).
//
// PRESSES are made where the thing is drawn, with the mouse, after looking: a control that is not in the window
// without scrolling, or that something else is drawn over, is a RED (a row of a list is scrolled to, as a person
// scrolls a list). EVERY QUESTION another app or Home puts to the person is printed with its words and the button
// pressed, and EVERY PASSKEY PROMPT is counted per person. What is expected of the prompts is one `create` at the
// vault for each sign-up; whatever else was asked is printed, and a refused one is a FAIL.
//
// NEEDS: the chain's HTTPS port; PSIBASE_HOST (the network's host name) and PSIBASE_CA (the directory that holds
// ca.pem, the CA that signed the node's certificate: Chromium pins the key the node presents, once it is checked
// against that CA; the node is reached at this machine); the Chat package INSTALLED and so listed in the App Store
// (where the set a chain was booted with lacks it: `psibase install Chat`); the host's sign-up open with TWO
// invitations for each size walked (four for a run of both sizes); names are new each run (a letter, five letters,
// two digits: a free name has a digit). In WebKit: a chain whose name is lvh.me-shaped, never *.localhost (Home
// ui/e2e/figures.mjs says why), and, where no name server is to be asked for that name, WALK_PROXY.
//
//   PSIBASE_HOST=<host> PSIBASE_CA=<the CA's directory> [WALK_BROWSER=webkit] [VIEW=1280x800] [SHOTS=<dir>]
//   [PLAYWRIGHT_CORE=<a directory that holds node_modules/playwright-core>] [CHROME=<Chromium's executable>]
//   [WALK_PROXY=http://127.0.0.1:<port>: in WebKit, a proxy that takes the chain's names to the node]
//       node packages/user/Chat/e2e/tonight.mjs <https-port>
//
// WHAT HAS BEEN RUN: in Chromium and in Playwright's WebKit (there on an lvh.me-shaped name, with WALK_PROXY), at
// both sizes, on a production-mode chain made for the run (11 steps at each size). NOT RUN: in Safari itself. It
// was written from the pages' sources and from the walks it is modelled on (Supervisor ui/e2e/two-accounts.mjs,
// Home ui/e2e/safari-walk.mjs): where a page of Home or of the App Store is not what those sources say, the step
// that meets it fails with what the page shows.
import { spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import fs from "node:fs";
import path from "node:path";
import { createRequire } from "node:module";
import tls from "node:tls";
import { fileURLToPath } from "node:url";

import { firstContact } from "../../Supervisor/ui/e2e/first-contact.mjs";
import { softPasskeys } from "../../Vault/e2e/soft-passkey.mjs";

const port = process.argv[2];
if (!port || !process.env.PSIBASE_HOST) {
    console.log("usage: PSIBASE_HOST=<host> PSIBASE_CA=<dir> [WALK_BROWSER=webkit] [VIEW=WxH] node tonight.mjs <https-port>");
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
const [W, H] = process.env.VIEW.split("x").map(Number);
const VIEW = `${W}x${H}`;
const host = process.env.PSIBASE_HOST;
const ca = process.env.PSIBASE_CA;
const root = `${host}:${port}`;
const T = 60000;
const APP = "chat";
const shots = process.env.SHOTS;
if (shots) fs.mkdirSync(shots, { recursive: true });
const origin = (app) => `https://${app}.${root}`;
const HOME = origin("home");
const words = (text) => (text ?? "").replace(/\s+/g, " ").trim();
const letters = (n) => Array.from({ length: n }, () => String.fromCharCode(97 + Math.floor(Math.random() * 26))).join("");
const tail = `${letters(5)}${Math.floor(Math.random() * 90) + 10}`;
const tag = `[${ENGINE} ${VIEW}]`;

let failed = 0;
let passed = 0;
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
const promptsOf = (p) => p.soft.asked.map((a) => `${a.op}@${a.rpId.split(".")[0]}${a.ok ? "" : "(refused)"}`);
const finish = async () => {
    for (const p of people) {
        console.log(`${tag} ${p.name}: ${p.soft.asked.length} passkey prompt(s): ${promptsOf(p).join(", ") || "none"}`);
        console.log(`${tag} ${p.name}: ${p.questions.length} question(s) answered: ${p.questions.map((q) => `${q.app}: "${q.words.slice(0, 160)}" [${q.pressed}] (during: ${q.during})`).join(" | ") || "none"}`);
        console.log(`${tag} ${p.name}: ${p.pushes.length} transaction(s) pushed: ${p.pushes.map((x) => `${x.status} during "${x.during}"`).join(", ") || "none"}`);
        // (A prompt the device refused is a page asking for the passkey where it may not.)
        if (p.soft.asked.some((a) => !a.ok)) {
            failed += 1;
            console.log(`FAIL ${tag} ${p.name}: a passkey prompt was refused`);
        }
    }
    console.log(`${tag} ${passed} ok, ${failed} FAIL, ${reds.length} RED`);
    await browser?.close().catch(() => {});
    process.exit(failed ? 1 : 0);
};
let doing = "";
const step = async (label, fn) => {
    doing = label.slice(0, 60);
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
                if (shots) await page.screenshot({ path: `${shots}/fail-${ENGINE}-${VIEW}-${p.label}-${n++}.png` }).catch(() => {});
                console.log(`     ${p.label} at ${page.url().replace(/#.*/, "#<fragment>").slice(0, 200)}: "${words(await page.locator("body").innerText().catch(() => "")).slice(0, 400)}"`);
                const chat = frameOf(page, APP);
                if (chat) console.log(`     ${p.label}'s Chat shows: "${words(await chat.locator("body").innerText().catch(() => "")).slice(0, 400)}"`);
            }
        }
        await finish();
    }
};
const shot = async (p, name) => {
    if (shots) await p.page.screenshot({ path: `${shots}/${ENGINE}-${VIEW}-${p.label}-${name}.png` }).catch(() => {});
};

// ------------------------------------------------------------------ the browser, and a person
if (ENGINE === "webkit") browser = await pw.webkit.launch({ headless: true });
else {
    const exe = process.env.CHROME ?? path.join(process.env.HOME, "Library/Caches/ms-playwright/chromium-1255/chrome-mac-arm64", "Google Chrome for Testing.app/Contents/MacOS/Google Chrome for Testing");
    // (The node's own certificate is pinned: the key the node itself presents, first CHECKED AGAINST THE CA here, as
    // two-accounts.mjs has it. The CA's folder need not hold the host's certificate: a run that makes it elsewhere does.)
    const der = await new Promise((resolve, reject) => {
        const socket = tls.connect({ host: "127.0.0.1", port: Number(port), servername: `home.${host}`, ca: fs.readFileSync(path.join(ca, "ca.pem")) }, () => {
            const key = socket.getPeerX509Certificate().publicKey.export({ type: "spki", format: "der" });
            socket.end();
            resolve(key);
        });
        socket.on("error", (e) => reject(new Error(`the node's certificate is not of the CA in ${ca} for home.${host}: ${e.message}`)));
    });
    browser = await pw.chromium.launch({ executablePath: exe, headless: true, args: [`--ignore-certificate-errors-spki-list=${createHash("sha256").update(der).digest("base64")}`, "--disable-features=LocalNetworkAccessChecks"] });
}
// (WALK_PROXY, in WebKit: where no name server is to be asked for the chain's names, a proxy on this machine that
// takes the browser's connections to them to the node. The browser's own TLS goes through it untouched.)
const proxied = process.env.WALK_PROXY ? { proxy: { server: process.env.WALK_PROXY } } : {};
/** A person: a browser profile of their own, their own passkey device, one tab. */
const person = async (label, name) => {
    const context = await browser.newContext(ENGINE === "webkit" ? { ignoreHTTPSErrors: true, viewport: { width: W, height: H }, ...proxied } : { viewport: { width: W, height: H } });
    await firstContact(context, ENGINE);
    const soft = await softPasskeys(context, { prf: true });
    const p = { label, name, context, soft, opened: undefined, page: undefined, questions: [], pushes: [] };
    context.on("page", (page) => {
        if (p.page && page !== p.page) p.opened = page;
    });
    // (Every transaction this person's browser pushed, and what was being done then.)
    context.on("response", (response) => {
        try {
            if (response.request().method() === "POST" && new URL(response.url()).pathname.endsWith("/push_transaction")) p.pushes.push({ status: response.status(), during: doing });
        } catch {
            // (Not an address.)
        }
    });
    p.page = await context.newPage();
    people.push(p);
    return p;
};

// ------------------------------------------------------------------ looking, then pressing where it is drawn
const hostOf = (page) => {
    try {
        return new URL(page.url()).host;
    } catch {
        return "";
    }
};
/** An app's frame in Home's dock: a child of Home's page at the app's own host (not a sheet of its). */
const SHEETS = ["/approve.html", "/ask.html"];
const frameOf = (page, app) =>
    page.frames().find((f) => {
        try {
            const u = new URL(f.url() || "about:blank");
            return f.parentFrame() === page.mainFrame() && u.host === `${app}.${root}` && !SHEETS.includes(u.pathname);
        } catch {
            return false;
        }
    });
/**
 * Presses `loc` (of `page` or of a frame of it) at its middle, with the mouse, after looking at it.
 * `list`: it is a row of a list, which a person scrolls to: being below the fold is then no RED.
 */
const press = async (page, loc, what, { list = false } = {}) => {
    await loc.waitFor({ state: "visible", timeout: T });
    const label = words(await loc.innerText().catch(() => "")) || (await loc.getAttribute("aria-label").catch(() => "")) || "(no words)";
    const vp = page.viewportSize();
    const outside = (box) => !box || box.y < 0 || box.y + box.height > vp.height || box.x < 0 || box.x + box.width > vp.width;
    let box = await loc.boundingBox();
    if (outside(box)) {
        if (!list) red(`NOT IN THE WINDOW without scrolling: ${what}: "${label}" — ${VIEW}: at y ${Math.round(box?.y ?? -1)} to ${Math.round((box?.y ?? 0) + (box?.height ?? 0))} of ${vp.height}`);
        await loc.scrollIntoViewIfNeeded().catch(() => {});
        await page.waitForTimeout(250);
        box = await loc.boundingBox();
    }
    check(box && !outside(box), `${what}: "${label}" is not drawn in the window`);
    // (Whether a press at that place reaches it: the browser's own answer, which holds inside a frame too.)
    const reached = await loc.click({ trial: true, timeout: 5000 }).then(
        () => true,
        () => false,
    );
    if (!reached) red(`SOMETHING ELSE IS DRAWN OVER IT, or it takes no press: ${what}: "${label}"`);
    if (box.height < 44 && W <= 700) red(`SMALLER THAN 44 PX on a phone: ${what}: "${label}" is ${Math.round(box.width)}x${Math.round(box.height)}`);
    box = (await loc.boundingBox()) ?? box;
    await page.mouse.click(box.x + box.width / 2, box.y + box.height / 2);
    return label;
};
/** Writes `text` into a field as a person does: a press in it, then the keys. */
const write = async (page, loc, text, what) => {
    await press(page, loc, what);
    await page.keyboard.type(text, { delay: 15 });
};
const until = async (what, fn, ms = T, every = 300) => {
    const end = Date.now() + ms;
    for (;;) {
        const got = await fn();
        if (got) return got;
        check(Date.now() < end, `${what}: not in ${ms / 1000} s`);
        await new Promise((done) => setTimeout(done, every));
    }
};

/**
 * A QUESTION PUT TO THE PERSON over the app (Home's sheet, with the asking app's own page in it): answered as a
 * person who agrees answers it, with the sheet's own button, once; written down with its words. Whether one was up.
 */
const AGREE = /^(Allow|Approve|Continue|Yes|OK)/;
const answer = async (p) => {
    const page = p.page;
    for (const frame of page.frames()) {
        let u;
        try {
            u = new URL(frame.url() || "about:blank");
        } catch {
            continue;
        }
        if (frame.parentFrame() !== page.mainFrame() || !SHEETS.includes(u.pathname) || frame.isDetached()) continue;
        const buttons = frame.locator("button:visible");
        const count = await buttons.count().catch(() => 0);
        for (let i = 0; i < count; i++) {
            const button = buttons.nth(i);
            const says = words(await button.innerText().catch(() => ""));
            if (!AGREE.test(says)) continue;
            const key = `${u.host}${u.pathname}${u.search}`;
            if (p.questions.some((q) => q.key === key)) return true;
            const asked = { key, app: u.host.split(".")[0], words: words(await frame.locator("body").innerText().catch(() => "")), pressed: says, during: doing, bar: words(await page.locator("#ask-app").innerText().catch(() => "")) };
            p.questions.push(asked);
            await shot(p, `question-${p.questions.length}-${asked.app}`);
            await press(page, button, `${asked.app}'s question ("${asked.bar}")`);
            return true;
        }
    }
    return false;
};
/** Waits for `fn`, answering what the person is asked meanwhile. */
const through = (p, what, fn, ms = 90000) =>
    until(
        what,
        async () => {
            const got = await fn();
            if (got) return got;
            await answer(p).catch(() => false);
            return undefined;
        },
        ms,
    );

// ------------------------------------------------------------------ the sign-up (as two-accounts.mjs walks it)
const homeState = (page) => page.evaluate(() => ({ account: window.__home?.account ?? null, device: window.__home?.device ?? null })).catch(() => ({}));
/** The vault's window, from the press of "Create passkey" to its end. */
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
                    await press(v, v.locator("#act"), `the vault's window, "${title}"`);
                }
            } else if (await v.locator("#fb-keep:not([hidden]) #fb-kept").isVisible().catch(() => false)) await press(v, v.locator("#fb-kept"), "the vault's window: the passkey is kept");
        }
        await p.page.waitForTimeout(300);
    }
};
const signUp = async (p) => {
    let page = p.page;
    await page.goto(`${HOME}/`);
    await press(page, page.getByText("Sign up / Sign in", { exact: true }).first(), "Home, signed out");
    await page.waitForURL((u) => u.host === `supervisor.${root}`, { timeout: T });
    await press(page, page.locator("#view-welcome:not([hidden]) #start-providers button").first(), "the sign-in page, New here?");
    await page.waitForURL((u) => u.host === `x-signup.${root}`, { timeout: T });
    await press(page, page.locator("#providers button").first(), "the sign-up service's page");
    await page.waitForURL((u) => u.host === `invite.${root}` && u.pathname.startsWith("/i/"), { timeout: T });
    await write(page, page.locator("form #handle:not([disabled])").first(), p.name, "the invite's page: the name");
    await page.waitForFunction((want) => document.getElementById("handle-says")?.textContent?.includes(`${want} is free`), p.name, { timeout: T });
    await press(page, page.locator('form button[type="submit"]').first(), "the invite's page");
    let home;
    await throughVault(
        p,
        async () => {
            for (const one of p.context.pages()) if (!one.isClosed() && hostOf(one) === `home.${root}` && (await homeState(one)).account === p.name) return (home = one), true;
            return false;
        },
        `did not end in Home as ${p.name}`,
    );
    const invite = page;
    p.page = page = home;
    if (invite !== home) await invite.close().catch(() => {});
    p.opened = undefined;
    // (Home settles: its lists are read.)
    await page.waitForTimeout(3000);
    const prompts = promptsOf(p).join(", ");
    check(prompts === "create@vault", `the passkey was asked: ${prompts || "never"} (one create at the vault makes an account)`);
    return `Home: ${JSON.stringify(await homeState(page))}; the passkey was asked once, to make it`;
};

// ------------------------------------------------------------------ Chat's page, in Home's dock
const chatOf = (p) => frameOf(p.page, APP);
const at = (p, id) => chatOf(p).locator(`[data-testid="${id}"]:visible`).first();
const bubble = (p, text) => chatOf(p).locator('[data-testid="message"]', { hasText: text }).first();
const stateOf = (p, text) =>
    bubble(p, text)
        .getAttribute("data-state")
        .catch(() => null);
/** Writes `text` in the open conversation and presses Send; waits until its bubble says it was sent. Its state. */
const send = async (p, text) => {
    await write(p.page, at(p, "composer-text"), text, "the message field");
    // (The button sends at every width; on a phone Enter makes a line.)
    await press(p.page, at(p, "send"), "Send");
    return through(p, `${p.name}'s "${text}" to be sent`, async () => (["sent", "delivered", "read"].includes(await stateOf(p, text)) ? stateOf(p, text) : undefined), 60000);
};

const A = await person("A", `a${tail}`);
const B = await person("B", `b${tail}`);
console.log(`${tag} accounts: ${A.name} writes to ${B.name}; the network: ${HOME}`);

for (const p of [A, B]) await step(`${p.name} signs up from Home by the host's sign-up, with a passkey: in Home as ${p.name}`, () => signUp(p));

for (const p of [A, B]) {
    await step(`${p.name} finds Chat in the App Store, in Home, and adds it`, async () => {
        const page = p.page;
        const storeFrame = () => frameOf(page, "appstore");
        // HOME'S OWN LIST OF THE STORE has a row for each app; "See all" opens the store itself. Whichever shows Chat.
        const row = page.locator(`#store:not([hidden]) [data-store-app="${APP}"] a.store-about`).first();
        const all = page.locator("#store:not([hidden]) #store-all").first();
        // (That list is behind the App Store's icon on Home's home screen.)
        const icon = page.locator('#track .slot[data-key="appstore"] .launch').first();
        // A NEW ACCOUNT'S FIRST SCREEN IS A WELCOME PAGE (Profile's: a name and a picture, or "Not now"). The person
        // answers it as it offers, "Not now", and each one after it the same way, until Home shows its own screen.
        const welcomes = [];
        await until(
            "Home's App Store list",
            async () => {
                if ((await row.isVisible().catch(() => false)) || (await all.isVisible().catch(() => false))) return true;
                if (await icon.isVisible().catch(() => false)) {
                    await press(page, icon, "Home, the App Store's icon").catch(() => "?");
                    return false;
                }
                const welcome = page.frames().find((f) => f.parentFrame() === page.mainFrame() && f.url().includes(`.${root}/welcome.html`));
                if (welcome && (await welcome.locator("#skip").isVisible().catch(() => false))) {
                    welcomes.push(await press(page, welcome.locator("#skip"), "the welcome page").catch(() => "?"));
                    await page.waitForTimeout(500);
                }
                return false;
            },
            45000,
        );
        if (welcomes.length) console.log(`     note ${p.name} answered the welcome: ${welcomes.map((w) => `"${w}"`).join(", ")}`);
        let way;
        if (await row.isVisible().catch(() => false)) {
            way = `Home's list has it: "${await press(page, row, "Chat's row in Home's App Store list", { list: true })}"`;
        } else {
            await press(page, all, "Home's App Store list: See all", { list: true });
            const card = () => storeFrame()?.locator(`[data-testid="app-card"][data-app="${APP}"]`).first();
            await until("Chat's card in the App Store", async () => (await card()?.isVisible().catch(() => false)) ?? false, T).catch(async () => check(false, `CHAT IS NOT LISTED in the App Store: its page shows "${words(await storeFrame()?.locator("body").innerText().catch(() => "")).slice(0, 300)}"`));
            way = `the store's own page has it: "${await press(page, card(), "Chat's card in the App Store", { list: true })}"`;
        }
        // Chat's page in the store: the listing's own words, and the one button.
        const appPage = () => storeFrame()?.locator(`[data-testid="app-page"][data-app="${APP}"]`).first();
        await until("Chat's page in the App Store", async () => (await appPage()?.isVisible().catch(() => false)) ?? false, T);
        const listing = words(await appPage().innerText());
        check(/Chat/.test(listing) && /end-to-end encrypted/.test(listing), `Chat's page in the store does not say its listing's words: "${listing.slice(0, 300)}"`);
        await shot(p, "store-chat");
        const add = storeFrame().locator('[data-testid="add-app"]').first();
        check((await add.innerText().catch(() => "")).trim().length > 0, "Chat's page in the store has no button that adds it");
        await press(page, add, "the App Store's page for Chat");
        // (Added AS THEM: a transaction of the store's, in Home. What Home asks for it is answered.)
        await through(p, "the App Store to say Chat is in the dock", async () => (await storeFrame()?.locator('[data-testid="in-dock"]').first().isVisible().catch(() => false)) || !!chatOf(p), 90000);
        return `${way}; its page says "${listing.slice(0, 120)}"`;
    });

    await step(`${p.name} opens Chat from there: "Set up Chat" is the first screen, and nothing was made before the press`, async () => {
        const page = p.page;
        if (!chatOf(p)) await press(page, frameOf(page, "appstore").locator('[data-testid="open-app"]').first(), "the App Store's page for Chat: Open");
        await until("Chat's frame in Home", () => !!chatOf(p), T);
        const pushed = p.pushes.length;
        const asked = p.questions.length;
        const setup = chatOf(p).locator('[data-testid="gate-setup"]');
        await until("Chat's first screen", async () => (await setup.isVisible().catch(() => false)) || undefined, T);
        // (A moment in which a page that acted by itself would have: no question, no transaction.)
        await page.waitForTimeout(2500);
        check(p.pushes.length === pushed, `opening Chat pushed ${p.pushes.length - pushed} transaction(s) before anything was pressed`);
        check(p.questions.length === asked && !page.frames().some((f) => SHEETS.some((s) => f.url().includes(s))), "opening Chat raised a question before anything was pressed");
        const buttons = await setup.locator("button:visible").allInnerTexts();
        check(buttons.length === 1, `the first screen has ${buttons.length} buttons: ${buttons.join(" / ")}`);
        await shot(p, "setup");
        await press(page, setup.locator("button").first(), "Chat's first screen");
        // What that press needs is asked now (Files: may Chat keep its file), and answered.
        await through(p, `${p.name}'s Chat to show its list`, async () => (await chatOf(p)?.locator('[data-testid="list"]').first().isVisible().catch(() => false)) || undefined, 120000);
        await shot(p, "list");
        return `one button ("${buttons[0]}"); then ${p.questions.length - asked} question(s) and ${p.pushes.length - pushed} transaction(s) to the list`;
    });
}

const first = `hello ${B.name} ${letters(4)}`;
const reply = `hello back ${letters(4)}`;

await step(`${A.name} starts a conversation with ${B.name} by the account's name and sends "${first}"`, async () => {
    await press(A.page, at(A, "nav-new"), "Chat: New message");
    await write(A.page, at(A, "people-filter"), B.name, "New message: the search");
    const found = chatOf(A).locator(`[data-testid="person"][data-person="${B.name}"]`).first();
    await through(A, `${B.name} to be found`, async () => (await found.isVisible().catch(() => false)) || undefined, T);
    await press(A.page, found, `New message: ${B.name}`, { list: true });
    await until("the conversation", async () => (await chatOf(A).locator('[data-testid="conversation"]').first().isVisible().catch(() => false)) || undefined, T);
    const state = await send(A, first);
    await shot(A, "sent");
    return `its bubble says "${state}"`;
});

await step(`${B.name} sees the request, accepts it and reads "${first}"; ${A.name}'s message is NOT "read" for that`, async () => {
    const request = chatOf(B).locator('[data-testid="request-row"]').first();
    await through(B, `the request from ${A.name} in ${B.name}'s list`, async () => (await request.isVisible().catch(() => false)) || undefined, 90000);
    check(words(await request.innerText()).includes(first), `the request does not show the message: "${words(await request.innerText()).slice(0, 200)}"`);
    await shot(B, "request");
    await press(B.page, request.locator("button", { hasText: "Accept" }).first(), "the request: Accept", { list: true });
    await through(B, `${B.name}'s conversation with the message`, async () => (await chatOf(B).locator('[data-testid="message"]', { hasText: first }).first().isVisible().catch(() => false)) || undefined, T);
    // READING SENDS NOTHING: the conversation is open on B's screen, and A's bubble does not come to say "read".
    await B.page.waitForTimeout(6000);
    const state = await stateOf(A, first);
    check(state !== "read", `${A.name}'s message says "read" though ${B.name} has only opened the conversation`);
    await shot(B, "read");
    return `${A.name}'s bubble says "${state}" while ${B.name} has it open`;
});

await step(`${B.name} replies "${reply}"`, async () => {
    const state = await send(B, reply);
    await shot(B, "replied");
    return `its bubble says "${state}"`;
});

await step(`${A.name} sees the reply, and the first message is now "read"`, async () => {
    await through(A, `the reply on ${A.name}'s screen`, async () => (await chatOf(A).locator('[data-testid="message"]', { hasText: reply }).first().isVisible().catch(() => false)) || undefined, 90000);
    await through(A, `${A.name}'s first message to say "read"`, async () => ((await stateOf(A, first)) === "read" ? true : undefined), 90000);
    await shot(A, "reply");
    return `"${reply}" is shown; "${first}" says "read"`;
});

// AN APP IS USED IN HOME, NEVER AT ITS OWN ADDRESS: the one visit of this walk that does not enter by www or Home.
// In a tab of its own, so that the person's Home is left as it is. What is true today and must stay true: the visit
// LEAVES THE APP'S HOST, and nothing of the app is drawn there on the way: not its content, and no sign-in of its
// own. (Where the node has no session for the app's host it sends the visit on before the app's page is loaded;
// where it has one the page hands the tab to Home itself, common-lib `onlyInHome`.)
await step(`${A.name} opens Chat's own address in a tab of its own: the visit leaves Chat's host, and Chat's page draws nothing of its own there, no content and no sign-in`, async () => {
    const tab = await A.context.newPage();
    const here = `chat.${root}`;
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
    check(said.length === 0, `Chat's page drew something at its own address: ${said.join(" | ")}`);
    check(supervisorFramed.length === 0, `Chat's page framed the supervisor at its own address: ${supervisorFramed.slice(0, 2).join(" | ")}`);
    const ended = new URL(tab.url());
    await tab.close();
    return `${by.join(" > ")}; ended at ${ended.host.split(".")[0]}${ended.pathname}`;
});
await finish();
