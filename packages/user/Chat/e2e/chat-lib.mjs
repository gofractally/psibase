// chat-lib.mjs: WHAT THE OLDER WALKS OF THIS FOLDER SHARE (solo.mjs and the walks ported after it): a browser, a
// device, a new account, an app opened in Home, and the end of a run. Each walk keeps its own steps and its own holds.
//
// THE WAY IS THE NEWER WALKS' (two-accounts.mjs, tonight.mjs): the chain's HTTPS port, PSIBASE_HOST and PSIBASE_CA;
// Chromium or Playwright's WebKit (WALK_BROWSER=webkit: NOT Safari); a device is a browser context with a software
// passkey (Vault e2e/soft-passkey.mjs, a stand-in in both engines); an account is made from Home's "Sign up / Sign in"
// by the host's sign-up (an invitation, the passkey made at the vault); an app is added from the App Store's list on
// Home's home screen and opened at Home's own address for it (`/@<app><path>`).
//
// THE NAMES have a digit (a free name has one) and are drawn of a kind on purpose (Tokens ui/e2e/names.mjs): readable,
// or with HASHED_USER=1 hashed (the chain says such an account as `#` and thirteen characters). An account a page
// shows is compared under either of its texts (`textsOf`, `isAccount`, `byAccount`).
//
// A PRESS (`press`) is made on what is drawn: a control that is not in the window is a RED, unless it is in a pane
// that scrolls (a row of a list, which a person scrolls to). PASSKEY PROMPTS are counted for each device and printed
// at the end (`finish`); one the device refused fails the run.
//
// THE RUN FOLDER (`runFolder`: the walk's pictures) is made new under the system's temporary directory and removed
// when the walk ends: passed, failed, out of time (WALK_LIMIT_S, 1200 s) or stopped by a signal. KEEP=1 leaves it
// after a failure. SHOTS=<dir> names a folder of the caller's instead, which is left as it is.
//
//   PSIBASE_HOST=<host> PSIBASE_CA=<the directory that holds ca.pem> [HASHED_USER=1] [WALK_BROWSER=webkit] [KEEP=1]
//   [SHOTS=<dir>] [PLAYWRIGHT_CORE=<a directory that holds node_modules/playwright-core>] [CHROME=<Chromium's
//   executable>]     node packages/user/Chat/e2e/<walk>.mjs <https-port>
import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import fs from "node:fs";
import { createRequire } from "node:module";
import os from "node:os";
import path from "node:path";
import tls from "node:tls";

import { firstContact } from "../../Supervisor/ui/e2e/first-contact.mjs";
import { hashedName, kindOf, numberText, readableName } from "../../Tokens/ui/e2e/names.mjs";
import { softPasskeys } from "../../Vault/e2e/soft-passkey.mjs";

const port = process.argv[2];
if (!/^\d+$/.test(port ?? "") || !process.env.PSIBASE_HOST || !process.env.PSIBASE_CA || !fs.existsSync(path.join(process.env.PSIBASE_CA, "ca.pem"))) {
    console.log(`usage: PSIBASE_HOST=<host> PSIBASE_CA=<the directory that holds ca.pem> [HASHED_USER=1] [WALK_BROWSER=webkit] [KEEP=1] [SHOTS=<dir>] node ${path.basename(process.argv[1] ?? "<walk>.mjs")} <https-port>`);
    process.exit(2);
}
const pw = createRequire(process.env.PLAYWRIGHT_CORE ? path.join(process.env.PLAYWRIGHT_CORE, "/") : path.join(process.cwd(), "/"))("playwright-core");
export const ENGINE = process.env.WALK_BROWSER === "webkit" ? "webkit" : "chromium";
export const HASHED = process.env.HASHED_USER === "1";
const KEEP = process.env.KEEP === "1";
const LIMIT_S = Number(process.env.WALK_LIMIT_S) || 1200;
const host = process.env.PSIBASE_HOST;
const caPem = fs.readFileSync(path.join(process.env.PSIBASE_CA, "ca.pem"));
const root = `${host}:${port}`;
const HERE = path.dirname(new URL(import.meta.url).pathname);
const T = 60000;
export const TAG = `[${ENGINE} ${HASHED ? "hashed" : "readable"}]`;
export const originOf = (app) => `https://${app}.${root}`;
const HOME = originOf("home");
const words = (text) => (text ?? "").replace(/\s+/g, " ").trim();

export const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
/** Waits until `fn` gives something (what it gives); a look that throws is a look that saw nothing yet. */
export const until = async (what, fn, ms = T, every = 300) => {
    for (const end = Date.now() + ms; ; ) {
        const got = await Promise.resolve()
            .then(fn)
            .catch(() => undefined);
        if (got) return got;
        if (Date.now() > end) throw new Error(`waited ${ms / 1000} s for: ${what}`);
        await sleep(every);
    }
};

// ------------------------------------------------------------------ the names
const digits = `${Math.floor(Math.random() * 90) + 10}`;
/** A new account's name: `letter`, this run's two digits and six letters, of the kind the run is drawn for. */
export const testName = (letter) => (HASHED ? hashedName : readableName)(`${letter.slice(0, 1)}${digits}`);
export const kindWords = (...names) => names.map(kindOf).join("; ");
/** The two texts of an account: its name, and the text of its number (the same text for a readable account). */
export const textsOf = (name) => [...new Set([name, numberText(name)])];
/** Whether `shown` is the account `name`, under either of its texts. */
export const isAccount = (shown, name) => typeof shown === "string" && textsOf(name).includes(shown);
/** Whether `text` says the account as a page writes one (`@` and either of its texts). */
export const saysAccount = (text, name) => textsOf(name).some((one) => text.includes(`@${one}`));
/** The selector of what bears the account in `attribute`, under either of its texts. */
export const byAccount = (testid, attribute, name) => textsOf(name).map((one) => `[data-testid="${testid}"][${attribute}="${one}"]`).join(", ");

// ------------------------------------------------------------------ the run folder, the time limit, the end
const reds = [];
const devices = [];
const browsers = [];
let ended = false;
/** The folder of the walk's pictures (the head says where, and when it is removed). */
export const runFolder = (name) => {
    if (process.env.SHOTS) {
        fs.mkdirSync(process.env.SHOTS, { recursive: true });
        return process.env.SHOTS;
    }
    const made = fs.mkdtempSync(path.join(os.tmpdir(), `chat-${name}-`));
    process.on("exit", (code) => {
        if (KEEP && code !== 0) return void console.log(`${TAG} KEEP=1: the run folder is left: ${made}`);
        // (Only the folder this run made, under the system's temporary directory.)
        if (path.dirname(made) !== path.resolve(os.tmpdir()) || !path.basename(made).startsWith(`chat-${name}-`)) return;
        try {
            fs.rmSync(made, { recursive: true, force: true });
        } catch (e) {
            console.log(`${TAG} THE RUN FOLDER WAS NOT REMOVED: ${made}: ${e.message}`);
        }
    });
    return made;
};
setTimeout(() => {
    // (Nothing is asked of a browser that may be the one that hangs.)
    if (ended) return;
    console.log(`FAIL ${TAG} THE WALK'S TIME RAN OUT (${LIMIT_S} s)`);
    process.exit(1);
}, LIMIT_S * 1000);
for (const signal of ["SIGINT", "SIGTERM", "SIGHUP"])
    process.on(signal, () => {
        console.log(`FAIL ${TAG} the walk was stopped (${signal})`);
        process.exit(1);
    });
const promptsOf = (d) => d.soft.asked.map((a) => `${a.op}@${a.rpId.split(".")[0]}${a.ok ? "" : "(refused)"}`);
/** THE END OF A RUN: each device's passkey prompts, the REDs, the browsers closed; exit 1 on a failure, a RED or a refused prompt. */
export const finish = async (failed) => {
    for (const d of devices) {
        console.log(`${TAG} ${d.label}${d.account ? ` (${d.account})` : ""}: ${promptsOf(d).length} passkey prompt(s): ${promptsOf(d).join(", ") || "none"}`);
        // (A prompt the device refused is a page asking for the passkey where it may not.)
        if (promptsOf(d).some((x) => x.endsWith("(refused)"))) {
            failed += 1;
            console.log(`FAIL ${TAG} ${d.label}: a passkey prompt was refused`);
        }
    }
    console.log(`${TAG} ${failed} FAIL, ${reds.length} RED`);
    console.log(failed || reds.length ? "FAILED" : "ALL PASSED");
    ended = true;
    for (const browser of browsers) await Promise.race([browser.close().catch(() => {}), sleep(10000)]);
    process.exit(failed || reds.length ? 1 : 0);
};

// ------------------------------------------------------------------ the browser
// THE NODE IS THIS MACHINE, and no name is looked up (as two-accounts.mjs has it). Chromium is told the public key of
// the node's own certificate, which is first CHECKED AGAINST THE CA here, and that the network's names are this
// machine. WebKit cannot be told a key: its pages accept the node's certificate, and the names are looked up as the
// machine does.
const WEBKIT = { headless: true };
export const launch = async ({ args = [] } = {}) => {
    let browser;
    if (ENGINE === "webkit") browser = await pw.webkit.launch(WEBKIT);
    else {
        const nodeKey = await new Promise((resolve, reject) => {
            const socket = tls.connect({ host: "127.0.0.1", port: Number(port), servername: `home.${host}`, ca: caPem }, () => {
                const key = socket.getPeerX509Certificate().publicKey.export({ type: "spki", format: "der" });
                socket.end();
                resolve(key);
            });
            socket.on("error", (e) => reject(new Error(`the node's certificate is not of the CA in ${process.env.PSIBASE_CA} for home.${host}: ${e.message}`)));
        });
        const exe = process.env.CHROME ?? path.join(process.env.HOME, "Library/Caches/ms-playwright/chromium-1255/chrome-mac-arm64", "Google Chrome for Testing.app/Contents/MacOS/Google Chrome for Testing");
        browser = await pw.chromium.launch({
            executablePath: exe,
            headless: true,
            args: [`--ignore-certificate-errors-spki-list=${createHash("sha256").update(nodeKey).digest("base64")}`, `--host-resolver-rules=MAP ${host} 127.0.0.1, MAP *.${host} 127.0.0.1, MAP * ~NOTFOUND, EXCLUDE 127.0.0.1`, "--disable-features=LocalNetworkAccessChecks", ...args],
        });
    }
    browsers.push(browser);
    return browser;
};

/**
 * A DEVICE: a browser context of its own with a passkey device of its own and one tab. `d.log`: what its pages'
 * consoles said, their uncaught errors and the requests answered 400 or more. `carries`: another device whose
 * passkeys this one has too (a second device of the same person: the same stand-in answers both contexts).
 */
export const newDevice = async (browser, { width = 1280, height = 800, label = `device ${devices.length + 1}`, carries } = {}) => {
    const context = await browser.newContext({ viewport: { width, height }, ...(ENGINE === "webkit" ? { ignoreHTTPSErrors: true } : {}) });
    await firstContact(context, ENGINE);
    const d = { label, context, log: [], account: undefined, added: new Set(), setUp: new WeakSet(), close: () => context.close() };
    if (carries) {
        await context.exposeBinding(carries.passkeys.name, carries.passkeys.answer);
        await context.addInitScript(carries.passkeys.script);
        d.passkeys = carries.passkeys;
        d.soft = carries.soft;
    } else {
        // (What the stand-in puts into its context is kept, so that a second device can be given the same.)
        d.passkeys = {};
        d.soft = await softPasskeys(
            {
                exposeBinding: (name, answer) => (Object.assign(d.passkeys, { name, answer }), context.exposeBinding(name, answer)),
                addInitScript: (script) => ((d.passkeys.script = script), context.addInitScript(script)),
            },
            { prf: true },
        );
        devices.push(d);
    }
    const listen = (page) => {
        page.on("console", (m) => d.log.push(`[console.${m.type()}] ${m.text().slice(0, 400)}`));
        page.on("pageerror", (e) => d.log.push(`[pageerror] ${e.message.slice(0, 400)}`));
        page.on("response", (r) => r.status() >= 400 && d.log.push(`[http ${r.status()}] ${r.request().method()} ${r.url().slice(0, 200)}`));
    };
    context.on("page", listen);
    d.page = await context.newPage();
    return d;
};

// ------------------------------------------------------------------ looking, then pressing what is drawn
/**
 * A press on what is drawn. Not in the window: a RED, unless it is in a pane that scrolls (a row of a list, which a
 * person scrolls to). The click is Playwright's own: it is refused where something else is drawn over the thing.
 */
export const press = async (loc) => {
    await loc.waitFor({ state: "visible", timeout: T });
    const page = loc.page();
    const vp = page.viewportSize();
    // (Where it is once it has stopped moving: the same box on two pictures in a row, 3 s at the most.)
    let box = await loc.boundingBox();
    for (const end = Date.now() + 3000; Date.now() < end; ) {
        await page.evaluate(() => new Promise((shown) => requestAnimationFrame(() => requestAnimationFrame(shown)))).catch(() => {});
        const next = await loc.boundingBox();
        const still = !!box && !!next && box.x === next.x && box.y === next.y && box.width === next.width && box.height === next.height;
        box = next;
        if (still) break;
    }
    if (!box || box.y < 0 || box.y + box.height > vp.height + 0.5 || box.x < 0 || box.x + box.width > vp.width + 0.5) {
        const inList = await loc
            .evaluate((el) => {
                for (let p = el.parentElement; p && p !== document.body && p !== document.documentElement; p = p.parentElement) if (/auto|scroll/.test(getComputedStyle(p).overflowY) && p.scrollHeight > p.clientHeight + 1) return true;
                return false;
            })
            .catch(() => false);
        if (!inList) {
            const label = words(await loc.innerText().catch(() => "")) || words(await loc.getAttribute("aria-label").catch(() => "")) || "(no words)";
            reds.push(label);
            console.log(`     RED  NOT IN THE WINDOW without scrolling: "${label}": at y ${Math.round(box?.y ?? -1)} to ${Math.round((box?.y ?? 0) + (box?.height ?? 0))} of ${vp.height}`);
        }
    }
    await loc.click({ timeout: T });
};

// ------------------------------------------------------------------ Home: who it is, a new account, an app
const SHEETS = ["/approve.html", "/ask.html"];
const hostOf = (pageOrFrame) => {
    try {
        return new URL(pageOrFrame.url()).host;
    } catch {
        return "";
    }
};
/** A question another app puts to the person over the app in front (Home's sheet, with the asking app's own page in it), if one is up. */
export const sheetOf = (d) =>
    d.page.frames().find((f) => {
        try {
            return !f.isDetached() && f.parentFrame() === d.page.mainFrame() && SHEETS.includes(new URL(f.url() || "about:blank").pathname);
        } catch {
            return false;
        }
    });
/** An app's page in Home's dock: a child of Home's page at the app's own host (not a sheet of its). */
export const appFrame = (d, app) =>
    d.page.frames().find((f) => {
        try {
            const u = new URL(f.url() || "about:blank");
            return !f.isDetached() && f.parentFrame() === d.page.mainFrame() && u.host === `${app}.${root}` && !SHEETS.includes(u.pathname);
        } catch {
            return false;
        }
    });
const homeAccount = (page) => page.evaluate(() => window.__home?.account ?? null).catch(() => undefined);
/** The tab of the device in which Home is `name`'s, if any. */
const homeAs = async (d, name) => {
    for (const page of d.context.pages()) {
        if (page.isClosed() || hostOf(page) !== `home.${root}` || new URL(page.url()).pathname.startsWith("/common/enter")) continue;
        if (isAccount(await homeAccount(page), name)) return page;
    }
    return undefined;
};
/** The vault's page, wherever it is (a window of its own, or the tab), from the press that opens it until `done()`. */
const throughVault = async (d, done, what) => {
    let acted = "";
    for (const end = Date.now() + 150000; ; ) {
        const got = await done();
        if (got) return got;
        if (Date.now() > end) throw new Error(what);
        for (const v of d.context.pages()) {
            if (v.isClosed() || hostOf(v) !== `vault.${root}`) continue;
            try {
                const title = words(await v.locator("#title").innerText().catch(() => ""));
                if (title !== "The account was not created" && (await v.locator("#act:not([hidden])").isVisible().catch(() => false))) {
                    const label = words(await v.locator("#act").innerText().catch(() => ""));
                    if (`${title}/${label}` !== acted) {
                        acted = `${title}/${label}`;
                        await press(v.locator("#act"));
                    }
                } else if (await v.locator("#fb-keep:not([hidden]) #fb-kept").isVisible().catch(() => false)) await press(v.locator("#fb-kept"));
            } catch {
                // (The vault's page went on meanwhile: looked at again.)
            }
        }
        await sleep(250);
    }
};
/** A NEW ACCOUNT by the host's sign-up, from Home's "Sign up / Sign in" (as two-accounts.mjs walks it): ends in Home as `name`. */
export const signUp = async (d, name) => {
    const page = d.page;
    await page.goto(`${HOME}/`);
    await press(page.getByText("Sign up / Sign in", { exact: true }).first());
    await page.waitForURL((u) => u.host === `supervisor.${root}`, { timeout: T });
    await press(page.locator('#view-welcome:not([hidden]) #start-providers button, #acct-list:not([hidden]) [data-signup="provider"]').first());
    await page.waitForURL((u) => u.host === `x-signup.${root}`, { timeout: T });
    await press(page.locator("#providers button >> nth=0"));
    await page.waitForURL((u) => u.host === `invite.${root}` && u.pathname.startsWith("/i/"), { timeout: T });
    await press(page.locator("form #handle:not([disabled])").first());
    await page.keyboard.type(name, { delay: 15 });
    await page.waitForFunction((want) => document.getElementById("handle-says")?.textContent?.includes(`${want} is free`), name, { timeout: T });
    await press(page.locator('form button[type="submit"]').first());
    const home = await throughVault(d, () => homeAs(d, name), `the sign-up did not end in Home as ${name}`);
    if (page !== home) await page.close().catch(() => {});
    await settledAs(d, home, name);
};
/** Home settles as the account: the store said its apps, and whether a welcome applies is decided. */
const settledAs = async (d, home, name) => {
    d.page = home;
    d.account = name;
    await until(
        `Home to settle as ${name}`,
        () => home.evaluate((texts) => texts.includes(window.__home?.account) && window.__home?.store?.read === true && window.__home?.welcomeKnown === "decided", textsOf(name)),
        T,
    );
};
/**
 * AN ACCOUNT THAT EXISTS, ON ANOTHER DEVICE OF THE SAME PERSON (a device made with `carries`: it has the first
 * device's passkey, as a synced passkey is on a person's second device): Home's "Sign up / Sign in", the sign-in
 * page's "Username", its "Log in". Ends in Home as `name`. What the page's button said is returned.
 */
export const signIn = async (d, name) => {
    const page = d.page;
    await page.goto(`${HOME}/`);
    await press(page.getByText("Sign up / Sign in", { exact: true }).first());
    await page.waitForURL((u) => u.host === `supervisor.${root}`, { timeout: T });
    await press(page.locator("#start-name"));
    await page.keyboard.type(name, { delay: 15 });
    const button = page.locator("#btn-create");
    await until("the sign-in page to offer its button for the name", () => button.isEnabled(), T);
    const said = words(await button.innerText());
    await press(button);
    const home = await throughVault(d, () => homeAs(d, name), `the sign-in did not end in Home as ${name}`);
    if (page !== home) await page.close().catch(() => {});
    await settledAs(d, home, name);
    return said;
};
/**
 * WHAT THE CHAIN SAYS TO THE ACCOUNT ITSELF: one query of an app's query service (pql only), asked BY THE DEVICE'S OWN
 * PAGE of that app in Home (the node answers only somebody who is signed in, and the page is where this account is):
 * the page fetches its service's schema and posts the request, pql-cli.mjs makes and reads the bytes. The answer's
 * data; a refusal is thrown with the node's own line.
 */
export const chainSays = async (d, app, query) => {
    const frame = appFrame(d, app);
    if (!frame) throw new Error(`${d.account ?? d.label} has no page of ${app} open to ask from`);
    const pql = (input) => execFileSync(process.execPath, ["--experimental-transform-types", "--no-warnings", path.join(HERE, "pql-cli.mjs")], { input: JSON.stringify(input), encoding: "utf8", maxBuffer: 1 << 26 });
    const fetched = (address, request) =>
        frame.evaluate(
            async ([address, request]) => {
                const answer = await fetch(address, request ? { method: "POST", headers: { "Content-Type": "application/octet-stream" }, body: Uint8Array.from(atob(request), (c) => c.charCodeAt(0)) } : {});
                if (!answer.ok) return { refused: `${address}: ${answer.status} ${(await answer.text()).replace(/\s+/g, " ").slice(0, 200)}` };
                let text = "";
                for (const byte of new Uint8Array(await answer.arrayBuffer())) text += String.fromCharCode(byte);
                return { bytes: btoa(text) };
            },
            [address, request],
        );
    const schema = await fetched("/pql-schema");
    if (schema.refused) throw new Error(schema.refused);
    const answer = await fetched("/pql", JSON.parse(pql({ schema: schema.bytes, query })).request);
    if (answer.refused) throw new Error(answer.refused);
    const said = JSON.parse(pql({ schema: schema.bytes, query, answer: answer.bytes }));
    if (said.errors?.length) throw new Error(`${app}'s query service: ${said.errors[0].message}`);
    return said.data;
};
const homeScreenUp = (page) =>
    page
        .evaluate(() => {
            const track = document.querySelector("#launcher-root:not([hidden]) #track");
            return !!track && track.getClientRects().length > 0 && !!track.querySelector(".slot");
        })
        .catch(() => false);
/** A new account's welcome page (another app's: a name and a picture, or "Not now"), where one is up: answered as it offers, "Not now". */
const pastWelcome = async (d) => {
    const welcome = d.page.frames().find((f) => f.parentFrame() === d.page.mainFrame() && f.url().includes(`.${root}/welcome.html`));
    if (welcome && (await welcome.locator("#skip").isVisible().catch(() => false))) await press(welcome.locator("#skip"));
};
/** Home's home screen in front, as a person gets there: from the store's list by its "‹ Home"; else by the network's button and its row "Home". */
const homeScreen = async (d) => {
    const page = d.page;
    await pastWelcome(d);
    if (await homeScreenUp(page)) return;
    if (await page.locator("#store-screen:not([hidden]) #store-back").isVisible().catch(() => false)) await press(page.locator("#store-back"));
    else {
        if (!(await page.locator("#panel-net.open").count())) await press(page.locator("#net"));
        await press(page.locator('#panel-net.open [data-do="desktop"]:visible'));
    }
    await until("Home's home screen to come to the front", () => homeScreenUp(page));
};
/** AN APP ADDED AS A PERSON ADDS ONE: the App Store's icon on the home screen, the app's name in the list's search, the row's "Add". */
const addApp = async (d, app) => {
    const page = d.page;
    await homeScreen(d);
    if (await page.locator(`#track .slot[data-key="${app}"] .launch`).count()) return;
    await press(page.locator('#track .slot[data-key="appstore"] .launch'));
    await page.locator("#store-screen:not([hidden])").waitFor({ state: "visible", timeout: T });
    await press(page.locator("#store-find"));
    await page.keyboard.type(app, { delay: 15 });
    const row = page.locator(`#store-list [data-store-app="${app}"]`);
    await row.first().waitFor({ state: "visible", timeout: T });
    const open = row.locator(`a.app-open[data-open="${app}"]`).first();
    if (!(await open.isVisible().catch(() => false))) await press(row.locator(`[data-add="${app}"]`).first());
    // (What Home or another app asks for it is answered by the walk's own answerer.)
    await until(`the store's row of ${app} to offer "Open"`, () => open.isVisible(), 90000);
};
/**
 * THE APP IN HOME, at `path` of its own: added first where the account has not got it, then opened at Home's
 * address for it (a load of the tab, so this is also what a reload is). Its frame.
 */
export const openApp = async (d, app, { path: at = "/" } = {}) => {
    if (!d.account) throw new Error("nobody is signed in on this device (signUp first)");
    if (!d.added.has(app)) {
        await addApp(d, app);
        d.added.add(app);
    }
    await d.page.goto(`${HOME}/@${app}${at}`);
    return until(`${app}'s page in ${d.account}'s Home`, () => appFrame(d, app), 90000);
};
/**
 * CHAT IN HOME, at its own screens: the first time the one screen "Set up Chat" stands before them, and its one
 * button is pressed (what that press asks is answered by the walk's own answerer). Its frame.
 */
export const openChat = async (d, at = "/") => {
    await openApp(d, "chat", { path: at });
    await until(
        `${d.account}'s Chat to show its own screens`,
        async () => {
            const frame = appFrame(d, "chat");
            if (!frame) return undefined;
            if (await frame.locator('[data-testid="shell"]').count()) return true;
            const setUp = frame.locator('[data-testid="gate-setup"] button');
            if (!d.setUp.has(frame) && (await setUp.isVisible())) {
                d.setUp.add(frame);
                await press(setUp);
            }
            return undefined;
        },
        150000,
        250,
    );
    return appFrame(d, "chat");
};
