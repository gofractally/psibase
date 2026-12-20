// TONIGHT'S WALK OF MAIL: two new people write to each other, in Home, on a chain in Production mode.
//
// What it leans on that was read and never walked is marked "(READ, NOT TRIED)" below.
//
//   A and B (and C, who only reads) each sign up by the host's invite sign-up from Home, each in a browser profile
//   and with a passkey device of their own. MAIL IS OPENED AS A PERSON OPENS AN APP, by its icon on Home's home
//   screen. It is not one of a new account's apps, so it is added first where a person finds an app: the App
//   Store's icon on the home screen, the store's list, "Mail" in its search, the row's "Add", and "‹ Home".
//   1. A adds Mail, presses Compose, writes to B, presses Send. The first send asks ONCE, on Files' page in Home,
//      whether Mail may keep files for A: Allow. "Sent to B."
//   2. B adds Mail, sees A's letter in the inbox (who, subject, first line), opens it: the text is the text.
//   3. B presses Reply, writes, presses Send (B's own once-only question of Files). OPENING SIGNED NOTHING: from the
//      press on the letter to the reply's page no transaction is pushed and no passkey is asked for.
//      THE FILE OF THE LETTERS FOR AN ACCOUNT, IN THE WRITER'S FILES, IS NAMED BY THAT ACCOUNT'S OWN TEXT, the text of
//      its number (gofractally/psibase#2843): B's letters for A are in B's files at apps/mail/to/<A>, and in the
//      hashed run <A> is `#` and thirteen characters, not the name as it was typed (the readable run cannot tell the
//      two apart: there they are one text). Read from what B's browser asked the file store, which the walk keeps.
//   4. A sees the reply and opens it.
//   5. C, a third account, asks the file store for exactly what B's browser asked it for to read the letter: what
//      comes back does not hold the letter's words. And nothing any browser sent or was sent held them.
//
// A'S NAME IS DRAWN ON PURPOSE, AND BOTH RUNS ARE THE WALK (gofractally/psibase#2718; the names by
// packages/user/Tokens/ui/e2e/names.mjs, which asks the tree's own account coder). An account's number keeps its name
// readable only where the name fits it; any other name is HASHED: the chain's rows and the query service's answers
// say that account as `#` and thirteen letters, never as its name.
//   - by default A's name is READABLE;
//   - with HASHED_USER=1 it is HASHED: the same steps. Step 2 (B sees A's letter) is then the test that Mail takes a
//     sender the chain says by number: before the mend the receiver's whole inbox failed on one such notice ("from
//     is not an account's name"). Step 4 (A, hashed, sees B's reply) is the receiver's side.
// B and C are readable in both runs. The walk says the three names and their kinds before anything else.
// (A hashed A adds Mail through the App Store like anybody: that needs the App Store's own mend of the same fault,
// gofractally/psibase PR 2800, on the chain; without it the walk stops where A opens Mail.)
//
// Run for one engine; BOTH SIZES (1280x800, then 390x844) are walked, each in browsers of its own. A press is made
// on what is drawn in the window; one that needs scrolling to is a RED. The presses and the passkey prompts are
// counted and printed. WebKit is Playwright's WebKit with a software passkey (Vault e2e/soft-passkey.mjs): it is not
// Safari. Chromium takes the same software passkey. Three invitations of the host's sign-up service per size.
//
//   PSIBASE_HOST=<host> PSIBASE_CA=<the directory that holds ca.pem> [HASHED_USER=1] [WALK_BROWSER=webkit] [VIEW=1280x800]
//   [SHOTS=<dir>] [PLAYWRIGHT_CORE=<a directory that holds node_modules/playwright-core>]
//   [CHROME=<Chromium's executable>]
//       /opt/homebrew/opt/node@22/bin/node packages/user/Mail/e2e/tonight.mjs <https-port>
import { spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import fs from "node:fs";
import https from "node:https";
import path from "node:path";
import { createRequire } from "node:module";
import tls from "node:tls";
import { fileURLToPath } from "node:url";

import { atRest, press as pressByTheLibrary, reds } from "../../../system/MultiAuth/ui/e2e/press.mjs";
import { firstContact } from "../../Supervisor/ui/e2e/first-contact.mjs";
import { hashedName, kindOf, numberText, readableName } from "../../Tokens/ui/e2e/names.mjs";
import { softPasskeys } from "../../Vault/e2e/soft-passkey.mjs";

const port = process.argv[2];
if (!/^\d+$/.test(port ?? "") || !process.env.PSIBASE_HOST || !process.env.PSIBASE_CA || !fs.existsSync(path.join(process.env.PSIBASE_CA, "ca.pem"))) {
    console.log("PSIBASE_HOST=<host> PSIBASE_CA=<the directory that holds ca.pem> [HASHED_USER=1] node tonight.mjs <https-port>");
    process.exit(2);
}
// (No size named: each size is walked by a run of its own, one after the other, under the same options of node as this one.)
if (!process.env.VIEW) {
    let bad = 0;
    for (const VIEW of ["1280x800", "390x844"]) bad += spawnSync(process.execPath, [...process.execArgv, fileURLToPath(import.meta.url), port], { stdio: "inherit", env: { ...process.env, VIEW } }).status === 0 ? 0 : 1;
    process.exit(bad ? 1 : 0);
}
const pw = createRequire(process.env.PLAYWRIGHT_CORE ? path.join(process.env.PLAYWRIGHT_CORE, "/") : path.join(process.cwd(), "/"))("playwright-core");
const ENGINE = process.env.WALK_BROWSER === "webkit" ? "webkit" : "chromium";
const [W, H] = process.env.VIEW.split("x").map(Number);
const VIEW = `${W}x${H}`;
const NARROW = W <= 700;
const host = process.env.PSIBASE_HOST;
const caPem = fs.readFileSync(path.join(process.env.PSIBASE_CA, "ca.pem"));
const root = `${host}:${port}`;
const T = 60000;
const shots = process.env.SHOTS;
if (shots) fs.mkdirSync(shots, { recursive: true });
const originOf = (app) => `https://${app}.${root}`;
const HOME = originOf("home");
const words = (text) => (text ?? "").replace(/\s+/g, " ").trim();
const rand = () => Array.from({ length: 5 }, () => String.fromCharCode(97 + Math.floor(Math.random() * 26))).join("");
// THE THREE NAMES, EACH OF THE KIND IT IS DRAWN FOR (the header): a letter, this run's two digits (a free name has a
// digit in it) and six letters, drawn until the name is of the kind asked.
const HASHED_A = process.env.HASHED_USER === "1";
const digits = `${Math.floor(Math.random() * 90) + 10}`;
const NAMES = { A: (HASHED_A ? hashedName : readableName)(`a${digits}`), B: readableName(`b${digits}`), C: readableName(`c${digits}`) };
const tag = `[${ENGINE} ${VIEW}]`;
console.log(`${tag} A: ${kindOf(NAMES.A)}, drawn ${HASHED_A ? "hashed on purpose (HASHED_USER=1)" : "readable"}; B: ${kindOf(NAMES.B)}; C: ${kindOf(NAMES.C)}`);

// What is written: words nothing else on the network says, so that finding them anywhere is finding the letter.
const SUBJECT = `Lunch ${rand()}${rand()}`;
const BODY = `Shall we meet at noon ${rand()}${rand()}?\nBring the map <b>${rand()}</b>.`;
const REPLY = `Noon is good ${rand()}${rand()}.`;
const SECRETS = [SUBJECT, BODY.split("\n")[0], BODY.split("\n")[1], REPLY];

let failed = 0,
    passed = 0;
// (The reds are kept in the walks' library's list, `reds`: what its press says of a panel's row is among this walk's.)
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
    console.log(`${tag} ${passed} ok, ${failed} FAIL, ${reds.length} RED; invitations of the sign-up service used: ${people.filter((p) => p.invited).length}`);
    for (const p of people) console.log(`${tag} ${p.label} (${p.name}): presses ${p.presses}; passkey prompts ${promptsOf(p).length}: ${promptsOf(p).join(", ") || "none"}; transactions pushed: ${p.pushed.length}; questions answered in Home: ${p.questions.map((q) => `"${q}"`).join(" | ") || "none"}`);
    await browser?.close().catch(() => {});
    process.exit(failed || reds.length ? 1 : 0);
};
const step = async (label, fn) => {
    try {
        const said = await fn();
        passed += 1;
        console.log(`ok   ${tag} ${label}${said ? ` — ${said}` : ""}`);
    } catch (e) {
        failed += 1;
        console.log(`FAIL ${tag} ${label} — ${String(e?.message ?? e).slice(0, 3000)}`);
        let n = 0;
        for (const p of people)
            for (const page of p.context.pages()) {
                if (shots) await page.screenshot({ path: `${shots}/fail-${ENGINE}-${VIEW}-${p.label}-${n++}.png` }).catch(() => {});
                console.log(`     ${p.label} at ${page.url().replace(/#.*/, "#<fragment>").slice(0, 160)}: "${words(await page.locator("body").innerText().catch(() => "")).slice(0, 300)}"`);
                for (const f of page.frames()) if (f.parentFrame() === page.mainFrame()) console.log(`       frame ${f.url().slice(0, 120)}: "${words(await f.locator("body").innerText({ timeout: 2000 }).catch(() => "")).slice(0, 300)}"`);
                console.log(`       said: ${p.said.slice(-8).join(" || ")}`);
            }
        // (What Mail keeps under its Details, closed or open: the machinery's own words.)
        for (const p of people)
            for (const page of p.context.pages())
                for (const f of page.frames())
                    if (f.url().startsWith(originOf("mail"))) console.log(`     ${p.label}'s Mail, under Details: "${words((await f.locator("details").evaluateAll((all) => all.map((d) => d.textContent).join(" | ")).catch(() => "")).slice(0, 1500))}"`);
        for (const p of people) for (const line of (p.refused ?? []).slice(-12)) console.log(`     ${p.label} was refused: ${line}`);
        // (Every step stands on the one before: the walk ends at the first that fails.)
        await finish();
    }
};

// ------------------------------------------------------------------ the browser, and a person in it
// THE NODE IS THIS MACHINE, and no name is looked up (as Supervisor ui/e2e/sign-out-every-app.mjs has it). Chromium is
// told the public key of the node's own certificate, which is first CHECKED AGAINST THE CA here, and that the
// network's names are this machine and no other name is anywhere. WebKit cannot be told a key: its pages accept the
// node's certificate, and the names are looked up as the machine does.
if (ENGINE === "webkit") browser = await pw.webkit.launch({ headless: true });
else {
    const exe = process.env.CHROME ?? path.join(process.env.HOME, "Library/Caches/ms-playwright/chromium-1255/chrome-mac-arm64", "Google Chrome for Testing.app/Contents/MacOS/Google Chrome for Testing");
    const nodeKey = await new Promise((resolve, reject) => {
        const socket = tls.connect({ host: "127.0.0.1", port: Number(port), servername: `home.${host}`, ca: caPem }, () => {
            const key = socket.getPeerX509Certificate().publicKey.export({ type: "spki", format: "der" });
            socket.end();
            resolve(key);
        });
        socket.on("error", (e) => reject(new Error(`the node's certificate is not of the CA in ${process.env.PSIBASE_CA} for home.${host}: ${e.message}`)));
    });
    browser = await pw.chromium.launch({
        executablePath: exe,
        headless: true,
        args: [`--ignore-certificate-errors-spki-list=${createHash("sha256").update(nodeKey).digest("base64")}`, `--host-resolver-rules=MAP ${host} 127.0.0.1, MAP *.${host} 127.0.0.1, MAP * ~NOTFOUND, EXCLUDE 127.0.0.1`, "--disable-features=LocalNetworkAccessChecks"],
    });
}
/** A request of the walk's own, not a browser's, to a host of the network: sent to this machine, the node's certificate checked against the CA. */
const askNode = (method, url, headers, body) =>
    new Promise((resolve, reject) => {
        const u = new URL(url);
        const request = https.request({ host: "127.0.0.1", port: Number(port), servername: u.hostname, path: `${u.pathname}${u.search}`, method, ca: caPem, headers: { Host: u.host, ...headers, ...(body ? { "Content-Length": String(body.length) } : {}) } }, (reply) => {
            const got = [];
            reply.on("data", (piece) => got.push(piece));
            reply.on("end", () => resolve({ status: reply.statusCode ?? 0, body: Buffer.concat(got) }));
        });
        request.on("error", reject);
        request.setTimeout(T, () => request.destroy(new Error(`no answer in ${T / 1000} s: ${method} ${url.slice(0, 120)}`)));
        request.end(body ?? undefined);
    });

/** A person: a browser profile, a passkey device, and this walk's ears on everything it sends and is sent. */
const person = async (label, name) => {
    const context = await browser.newContext({ viewport: { width: W, height: H }, ignoreHTTPSErrors: ENGINE === "webkit" });
    // (B and C: the supervisor's host runs in its frame, the way it does in a browser with no SharedWorker. A walk
    // cannot hear what a shared worker asks of the network, and what B's browser asks the file store is asked again
    // as C below. A keeps the shared worker where the engine has one: A's requests are then not among those heard.)
    if (label !== "A")
        await context.addInitScript(() => {
            if (location.host.startsWith("supervisor.")) Object.defineProperty(window, "SharedWorker", { value: undefined, configurable: true });
        });
    await firstContact(context, ENGINE);
    const soft = await softPasskeys(context, { prf: true });
    const p = { label, name, context, soft, page: undefined, opened: undefined, token: undefined, said: [], pushed: [], questions: [], wire: [], fileAsks: [], refused: [], invited: false, presses: 0 };
    context.on("request", async (r) => {
        let u;
        try {
            u = new URL(r.url());
        } catch {
            return;
        }
        if (!u.host.endsWith(root)) return;
        const a = (await r.allHeaders().catch(() => ({})))["authorization"];
        if (a?.startsWith("Bearer ")) {
            try {
                if (JSON.parse(Buffer.from(a.slice(7).split(".")[1], "base64url").toString()).sub === name) p.token = a.slice(7);
            } catch {
                /* not an account's token */
            }
        }
        const sent = r.postDataBuffer();
        if (r.method() === "POST" && /push_transaction/.test(u.pathname)) p.pushed.push(`${u.host.split(".")[0]}${u.pathname}`);
        if (sent) p.wire.push({ way: "sent", at: `${r.method()} ${u.host.split(".")[0]}${u.pathname}`, bytes: sent });
        // What is asked of the file store (Files' own host), kept to be asked again as somebody else.
        if (u.host.startsWith("ipfs.") && !/\.(js|css|wasm|html|svg|png|woff2?)$/.test(u.pathname)) p.fileAsks.push({ method: r.method(), url: r.url(), body: sent, type: (await r.allHeaders().catch(() => ({})))["content-type"] });
    });
    context.on("response", async (r) => {
        let u;
        try {
            u = new URL(r.url());
        } catch {
            return;
        }
        if (!u.host.endsWith(root)) return;
        // (What the node refused, for a failure's report: the status, the address and how the answer begins.)
        if (r.status() >= 400 && r.status() !== 404)
            p.refused.push(`${r.status()} ${r.request().method()} ${u.host.split(".")[0]}${u.pathname}${u.search.slice(0, 80)}: ${words((await r.text().catch(() => "")).slice(0, 300))}`);
        const type = r.headers()["content-type"] ?? "";
        // (A page's own code and pictures are not what is stored: everything else that comes from the node is kept.)
        if (/javascript|css|html|wasm|image|font/.test(type)) return;
        const bytes = await r.body().catch(() => undefined);
        if (bytes?.length) p.wire.push({ way: "received", at: `${r.status()} ${u.host.split(".")[0]}${u.pathname}`, bytes });
    });
    context.on("page", (page) => {
        page.on("console", (m) => (m.type() === "error" || m.type() === "warning") && p.said.push(`${m.type()}: ${m.text().slice(0, 200)}`));
        page.on("pageerror", (e) => p.said.push(`pageerror: ${e.message.slice(0, 200)}`));
        if (p.page && page !== p.page) p.opened = page;
    });
    p.page = await context.newPage();
    people.push(p);
    return p;
};

// ------------------------------------------------------------------ looking, then pressing where it is drawn
// (WHERE A THING IS ONCE IT HAS STOPPED MOVING, `atRest`, is the walks' library's (MultiAuth ui/e2e/press.mjs): a panel
// that drops down from under the bar is drawn at its closed place for its first frames, and two looks that agree
// there are not rest.)
/**
 * A ROW OF ONE OF HOME'S PANELS is pressed by the library's own press: once its panel is at rest, where the row is
 * drawn then, and a row the dock drew anew under the look is found again. What it says as a RED is among this
 * walk's, and the press is counted as the person's.
 */
const pressRow = async (p, loc, what) => {
    const counted = { tag: `${tag.slice(0, -1)} ${p.label}]`, presses: 0 };
    const label = await pressByTheLibrary(counted, p.page, p.page, loc.first(), what);
    p.presses += counted.presses;
    return label;
};
/** A press on what is drawn in the window (`loc`: of the page or of a frame of it). Not in the window without scrolling: a RED. */
const press = async (p, loc, what) => {
    loc = loc.first();
    await loc.waitFor({ state: "visible", timeout: T });
    const label = words(await loc.innerText().catch(() => "")) || "(no words)";
    // (A frame's element is measured in the page's window: Playwright gives the box so.)
    const box = await atRest(p.page, loc);
    const vp = p.page.viewportSize();
    if (!box || box.y < 0 || box.y + box.height > vp.height + 0.5 || box.x < 0 || box.x + box.width > vp.width + 0.5) red(`NOT IN THE WINDOW without scrolling: ${what}: "${label}" — ${VIEW}: at y ${Math.round(box?.y ?? -1)} to ${Math.round((box?.y ?? 0) + (box?.height ?? 0))} of ${vp.height}`);
    else if (box.height < 43.5 && /^(BUTTON|A)$/.test(await loc.evaluate((el) => el.tagName).catch(() => "")) && /mail\./.test(await loc.evaluate((el) => el.ownerDocument.location.host).catch(() => ""))) red(`SMALLER THAN 44 px: ${what}: "${label}" is ${Math.round(box.height)} px high`);
    // (The click is Playwright's own: it is refused where something else is drawn over the thing.)
    await loc.click({ timeout: T });
    p.presses += 1;
    return label;
};
const hostOf = (page) => {
    try {
        return new URL(page.url()).host;
    } catch {
        return "";
    }
};
const homeAccount = (page) => page.evaluate(() => window.__home?.account ?? null).catch(() => null);
/** The frame of `app` in Home's dock (a child of Home's own page, and of nothing else). */
const frameOf = (p, app, pathname) => p.page.frames().find((f) => !f.isDetached() && f.parentFrame() === p.page.mainFrame() && f.url().startsWith(originOf(app)) && (!pathname || new URL(f.url()).pathname === pathname));
const until = async (what, done, ms = T, between = async () => {}) => {
    for (const end = Date.now() + ms; ; ) {
        const got = await done();
        if (got) return got;
        check(Date.now() < end, `${what}: not in ${ms / 1000} s`);
        await between();
        await new Promise((r) => setTimeout(r, 300));
    }
};

/** The host's invite sign-up, from Home, as Supervisor ui/e2e/two-accounts.mjs walks it: ends in Home as `p.name`. */
const signUp = async (p) => {
    const { page } = p;
    await page.goto(`${HOME}/`);
    await press(p, page.getByText("Sign up / Sign in", { exact: true }), "Home, signed out");
    await page.waitForURL((u) => u.host === `supervisor.${root}`, { timeout: T });
    await press(p, page.locator("#view-welcome:not([hidden]) #start-providers button >> nth=0"), "the sign-in page, New here?");
    await page.waitForURL((u) => u.host === `x-signup.${root}`, { timeout: T });
    await press(p, page.locator("#providers button >> nth=0"), "the sign-up service's page");
    p.invited = true;
    await page.waitForURL((u) => u.host === `invite.${root}` && u.pathname.startsWith("/i/"), { timeout: T });
    await press(p, page.locator("form #handle:not([disabled])"), "the invite's page: the name");
    await page.keyboard.type(p.name, { delay: 15 });
    await page.waitForFunction((want) => document.getElementById("handle-says")?.textContent?.includes(`${want} is free`), p.name, { timeout: T });
    await press(p, page.locator('form button[type="submit"]'), "the invite's page");
    // The vault's window, from "Create passkey" to Home.
    let acted = "";
    const home = await until(
        `did not end in Home as ${p.name}`,
        async () => {
            for (const q of p.context.pages()) if (!q.isClosed() && hostOf(q) === `home.${root}` && !new URL(q.url()).pathname.startsWith("/common/enter") && (await homeAccount(q)) === p.name) return q;
            return undefined;
        },
        150000,
        async () => {
            const v = p.opened && !p.opened.isClosed() ? p.opened : undefined;
            if (!v || hostOf(v) !== `vault.${root}`) return;
            const title = words(await v.locator("#title").innerText().catch(() => ""));
            const was = p.page;
            p.page = v;
            try {
                if (title !== "The account was not created" && (await v.locator("#act:not([hidden])").isVisible().catch(() => false))) {
                    const label = words(await v.locator("#act").innerText().catch(() => ""));
                    if (`${title}/${label}` !== acted) {
                        acted = `${title}/${label}`;
                        await press(p, v.locator("#act"), `the vault's window, "${title}"`);
                    }
                } else if (await v.locator("#fb-keep:not([hidden]) #fb-kept").isVisible().catch(() => false)) await press(p, v.locator("#fb-kept"), "the vault's window: the passkey is kept");
            } finally {
                p.page = was;
            }
        },
    );
    if (page !== home) await page.close().catch(() => {});
    p.page = home;
    p.opened = undefined;
    const prompts = promptsOf(p).join(", ");
    check(prompts === "create@vault", `signing up asked for the passkey: ${prompts || "never"} (looked for: once, to make it)`);
    return `in Home as ${p.name}; the passkey was asked for once, to make it`;
};

/** Whether Home's home screen is what the window shows: Home's own page in front, with the person's icons (not an app's page, not the store's list). */
const homeScreenUp = (page) =>
    page
        .evaluate(() => {
            const track = document.querySelector("#launcher-root:not([hidden]) #track");
            return !!track && track.getClientRects().length > 0 && !!track.querySelector(".slot");
        })
        .catch(() => false);
/**
 * HOME'S HOME SCREEN IN FRONT, as a person gets there: from the store's list by its "‹ Home"; with an app's page in
 * front (a new account arrives at the first page of its welcome) by the network's button, the bar's first, and its
 * row "Home". Where it is in front already nothing is pressed.
 */
const homeScreen = async (p) => {
    const { page } = p;
    if (await homeScreenUp(page)) return;
    if (await page.locator("#store-screen:not([hidden]) #store-back").isVisible().catch(() => false)) await press(p, page.locator("#store-back"), 'the store\'s list: "‹ Home"');
    else {
        if (!(await page.locator("#panel-net.open").count())) await press(p, page.locator("#net"), "Home's bar: the network's button");
        await pressRow(p, page.locator('#panel-net.open [data-do="desktop"]:visible'), 'the network\'s panel: "Home"');
    }
    await until("Home's home screen did not come to the front", () => homeScreenUp(page));
};
/**
 * MAIL, ADDED AND OPENED AS A PERSON DOES IT, every press on what Home draws (the form is the one Mining
 * ui/e2e/production-faucet.mjs walks for its own app). Mail is not one of a new account's
 * apps: the App Store's icon on the home screen, the store's list behind it, "Mail" typed in its search, the row's
 * "Add" (the store's own action, sent as the person: their first transaction; nothing is asked), "‹ Home", and
 * Mail's icon, which stands on the home screen by then. Gives Mail's frame, with the mailbox drawn.
 */
const openMail = async (p) => {
    const { page } = p;
    // (What Home shows a new account has settled: the store said the account's apps, and the first page of the
    // welcome is in front or there is none. Nothing is pressed while Home may still put a page in front by itself.)
    await until(`Home did not settle as ${p.name} (the store's word of the account's apps, and whether a welcome applies)`, () =>
        page.evaluate((name) => window.__home?.account === name && window.__home?.store?.read === true && window.__home?.welcomeKnown === "decided", p.name).catch(() => false),
    );
    await homeScreen(p);
    await press(p, page.locator('#track .slot[data-key="appstore"] .launch'), "the home screen: the App Store's icon");
    await page.locator("#store-screen:not([hidden])").waitFor({ state: "visible", timeout: T });
    await press(p, page.locator("#store-find"), "the store's list: Search apps");
    await page.keyboard.type("Mail", { delay: 15 });
    // (The list has narrowed to what was typed: a row is not pressed while the list it stands in is about to be put anew.)
    await until(`the store's list did not narrow to "Mail" with Mail's row in it`, () =>
        page.evaluate(() => {
            const names = [...document.querySelectorAll("#store-list .store-row .app-words b")].map((b) => (b.textContent ?? "").toLowerCase().replace(/\s+/g, ""));
            return names.length > 0 && names.every((name) => name.startsWith("mail")) && !!document.querySelector('#store-list [data-store-app="mail"]');
        }),
    );
    const row = page.locator('#store-list [data-store-app="mail"]');
    // (Said in the step's line, not held: what the store's row says of Mail.)
    const said = words(await row.first().innerText());
    await press(p, row.locator('[data-add="mail"]'), "the store's row of Mail: Add");
    // (Added: the row offers "Open" in the place of "Add". The store's word of the account's apps is what puts it there.)
    await until(`the store's row of Mail did not come to offer "Open" after "Add"`, () => row.locator('a.app-open[data-open="mail"]').first().isVisible().catch(() => false), 90000).catch(async (e) => {
        throw new Error(`${e.message}; the row reads "${words(await row.first().innerText().catch(() => ""))}", and Home has ${await page.evaluate(() => window.__home?.active ?? "its own page").catch(() => "?")} in front`);
    });
    await homeScreen(p);
    await press(p, page.locator('#track .slot[data-key="mail"] .launch'), "the home screen: Mail's icon");
    const frame = await until(
        `Mail did not come up in Home for ${p.name}`,
        async () => {
            const f = frameOf(p, "mail");
            return f && (await page.evaluate(() => window.__home?.active).catch(() => null)) === "mail" && (await f.locator(".mail").first().isVisible().catch(() => false)) ? f : undefined;
        },
        90000,
    );
    check(new URL(page.url()).host === `home.${root}`, `Mail is shown at ${page.url()}, not in Home`);
    check(!(await frame.getByText("Sign in", { exact: true }).count()), "Mail's own page offers a sign-in: signing in is Home's");
    return { frame, row: said };
};

/** Home's question, in front: answered Allow where it is Files' (may Mail keep files for you?). Whether one was answered. */
const answerQuestion = async (p) => {
    if (!(await p.page.locator("#ask:not([hidden])").first().isVisible().catch(() => false))) return false;
    const asked = frameOf(p, "ipfs", "/approve.html");
    const yes = asked?.getByTestId("approve-yes");
    if (!yes || !(await yes.isVisible().catch(() => false))) return false;
    const said = words(await asked.getByTestId("approve-asks").innerText().catch(() => ""));
    await press(p, yes, `Files' question in Home: "${said}"`);
    p.questions.push(said);
    await p.page.locator("#ask:not([hidden])").first().waitFor({ state: "hidden", timeout: T }).catch(() => {});
    return true;
};

/** The view Mail shows: list, letter or compose. */
const viewOf = (frame) => frame.locator(".mail").first().getAttribute("data-view");
const field = async (p, frame, selector, text, what) => {
    await press(p, frame.locator(selector), what);
    await p.page.keyboard.type(text, { delay: 5 });
};
/** Writing (To is filled already in a reply) and ONE press on Send; the once-only question of Files is answered. */
const writeAndSend = async (p, frame, { to, typedTo, subject, body }) => {
    check((await viewOf(frame)) === "compose", `the writing page is not shown: ${await viewOf(frame)}`);
    if (typedTo) await field(p, frame, "input.to", typedTo, "Mail: To");
    check((await frame.locator("input.to").inputValue()) === to, `To reads "${await frame.locator("input.to").inputValue()}" after "${typedTo ?? "(a reply)"}": looked for ${to}`);
    if (subject) await field(p, frame, "input.subject", subject, "Mail: Subject");
    await press(p, frame.locator("textarea.text"), "Mail: the letter's text");
    for (const [i, line] of body.split("\n").entries()) {
        if (i) await p.page.keyboard.press("Enter");
        await p.page.keyboard.type(line, { delay: 5 });
    }
    const before = { prompts: promptsOf(p).length, pushed: p.pushed.length, questions: p.questions.length };
    await press(p, frame.getByRole("button", { name: "Send", exact: true }), "Mail: Send");
    await until(
        `"Sent to ${to}." was not said; Mail says "${words(await frame.locator("body").innerText().catch(() => "")).slice(0, 300)}"`,
        async () => words(await frame.locator(".said").first().innerText().catch(() => "")) === `Sent to ${to}.`,
        120000,
        async () => {
            const trouble = words(await frame.locator(".compose .trouble").first().innerText().catch(() => ""));
            check(!trouble, `Mail says: "${trouble}"`);
            await answerQuestion(p);
        },
    );
    // (After a new letter the list is shown; after a reply, the letter that was answered, where the person was.)
    const after = await viewOf(frame);
    check(after === "list" || (!typedTo && after === "letter"), `after the send Mail shows ${after}`);
    return `transactions pushed by this send: ${p.pushed.length - before.pushed}; questions: ${p.questions.length - before.questions}; passkey prompts: ${promptsOf(p).length - before.prompts}`;
};
/**
 * The row of the inbox that is from `from` with `subject`. THE PERSON LOOKS ONCE: where the letter is not there yet,
 * ONE press on Mail's own "Check" (the page also reads again by itself, a minute apart), and then the row is waited
 * for. WHERE MAIL SAYS IT COULD NOT READ THE LETTERS the step ends there, with Mail's own words and what it keeps
 * under Details: that is what the person is shown instead of the letter.
 */
const rowOf = async (p, frame, from, subject) => {
    const row = frame.locator(".row").filter({ has: frame.locator(".who", { hasText: from }) }).filter({ has: frame.locator(".subject", { hasText: subject }) });
    const there = () => row.first().isVisible().catch(() => false);
    const listed = async () => words(await frame.locator(".list").first().innerText().catch(() => "")).slice(0, 300);
    const troubled = async () => {
        const trouble = frame.locator(".list .trouble").first();
        if (!(await trouble.isVisible().catch(() => false))) return;
        const said = words(await trouble.locator("p").first().innerText().catch(() => ""));
        const details = words(await trouble.locator("details").first().evaluate((d) => d.lastElementChild?.textContent ?? "").catch(() => ""));
        check(false, `${p.name}'s inbox does not show the letter of ${from}: Mail says "${said}"${details ? ` (under Details: "${details.slice(0, 600)}")` : ""}`);
    };
    if (!(await there())) {
        await troubled();
        await press(p, frame.getByRole("button", { name: "Check", exact: true }), "Mail: Check");
    }
    for (const end = Date.now() + 90000; !(await there()); ) {
        await troubled();
        check(Date.now() < end, `no letter of ${from} "${subject}" in ${p.name}'s inbox in 90 s; the list reads "${await listed()}"`);
        await new Promise((r) => setTimeout(r, 300));
    }
    return row.first();
};
const shot = async (p, name) => shots && (await p.page.screenshot({ path: `${shots}/${ENGINE}-${VIEW}-${name}.png` }).catch(() => {}));

// ------------------------------------------------------------------ the walk
const A = await person("A", NAMES.A);
const B = await person("B", NAMES.B);
const C = await person("C", NAMES.C);
for (const p of [A, B, C]) await step(`${p.label} signs up by the host's sign-up, from Home`, () => signUp(p));

let mailA, mailB;
/** What B's browser had pushed and been asked when B pressed on the letter: held to again where the next page is drawn. */
let atOpening;
await step("B adds Mail from the App Store's list on Home's home screen and opens it by its icon: an empty inbox, in plain words", async () => {
    // (B first: an account takes letters once it has made a transaction of its own, which publishes its keys; the App Store's add is B's.)
    const got = await openMail(B);
    mailB = got.frame;
    // (Waited for, as a person waits: while the letters are being opened the same place says "Opening your letters…".)
    let empty = "";
    await until("the empty inbox", async () => /No letters yet\./.test((empty = words(await mailB.locator(".list .empty").first().innerText({ timeout: T })))), T).catch(() => check(false, `the empty inbox says "${empty}"`));
    await shot(B, "b-empty");
    return `the store's row: "${got.row.slice(0, 120)}"; "${empty}"`;
});
await step(`A adds Mail and opens it by its icon, presses Compose, writes to ${B.name} and presses Send: "Sent to ${B.name}."`, async () => {
    const got = await openMail(A);
    mailA = got.frame;
    await press(A, mailA.getByRole("button", { name: "Compose", exact: true }), "Mail: Compose");
    await shot(A, "a-compose");
    // (Typed with capitals and a space: nobody is told to fix it.)
    const said = await writeAndSend(A, mailA, { to: B.name, typedTo: ` ${B.name.toUpperCase()}`, subject: SUBJECT, body: BODY });
    await shot(A, "a-sent");
    return said;
});
await step("B sees the letter in the inbox (who, subject, how it begins), opens it and reads it AS TEXT", async () => {
    const row = await rowOf(B, mailB, A.name, SUBJECT);
    check(words(await row.locator(".first").innerText()) === BODY.split("\n")[0], `the row begins "${await row.locator(".first").innerText()}"`);
    check(/\d/.test(await row.locator(".when").innerText()), "the row has no time");
    await shot(B, "b-inbox");
    atOpening = { prompts: promptsOf(B).length, pushed: B.pushed.length, questions: B.questions.length };
    await press(B, row, "Mail: the letter in the list");
    await mailB.locator(".letter .body").first().waitFor({ state: "visible", timeout: T });
    check((await viewOf(mailB)) === "letter", `Mail shows ${await viewOf(mailB)}`);
    if (NARROW) check(!(await mailB.locator(".list").first().isVisible().catch(() => false)), "on a narrow window the list is still drawn beside the letter");
    const text = await mailB.locator(".letter .body").first().evaluate((el) => ({ text: el.textContent, elements: el.children.length }));
    check(text.text === BODY && text.elements === 0, `the letter reads ${JSON.stringify(text)}: looked for exactly what was written, as text`);
    check(words(await mailB.locator(".letter h1").first().innerText()) === SUBJECT, "the subject is not the one written");
    await shot(B, "b-letter");
    return "exactly what was written, as text";
});
await step(`B presses Reply (OPENING THE LETTER SIGNED NOTHING: from the press on it to the reply's page, no transaction, no passkey, no question), writes and presses Send: "Sent to ${A.name}."`, async () => {
    await press(B, mailB.getByRole("button", { name: "Reply", exact: true }), "Mail: Reply");
    check((await mailB.locator("input.subject").inputValue()) === `Re: ${SUBJECT}`, `the reply's subject reads "${await mailB.locator("input.subject").inputValue()}"`);
    // (Held to here, where the next page the person asked for is drawn, and not after a wait of a fixed length.)
    check(B.pushed.length === atOpening.pushed && promptsOf(B).length === atOpening.prompts && B.questions.length === atOpening.questions && !(await B.page.locator("#ask:not([hidden])").first().isVisible().catch(() => false)), `opening a letter pushed ${B.pushed.length - atOpening.pushed} transaction(s), asked for the passkey ${promptsOf(B).length - atOpening.prompts} time(s), or raised a question`);
    return writeAndSend(B, mailB, { to: A.name, body: REPLY });
});
await step(`the file that holds B's letters FOR ${A.name}, in B's own files, is named by A's own text: apps/mail/to/${numberText(A.name)}`, async () => {
    // WHAT B'S BROWSER ASKED THE FILE STORE (already kept, for step 5): every place under Mail's folder `to/` that a
    // request names, in its address or in what it sends, with the account whose files the request says it is in.
    const places = new Map();
    for (const ask of B.fileAsks) {
        let address = ask.url;
        try {
            address = decodeURIComponent(ask.url);
        } catch {
            // As it is.
        }
        const text = `${address}\n${ask.body?.toString("latin1") ?? ""}`;
        const accounts = [...text.matchAll(/account:\s*\\?"([^"\\]*)/g)];
        for (const m of text.matchAll(/apps\/mail\/to\/([^"\\/\s?&]+)/g)) {
            const of = accounts.findLast((a) => a.index < m.index)?.[1] ?? "(no account said)";
            places.set(`${of} ${m[1]}`, { of, name: m[1] });
        }
    }
    const all = [...places.values()];
    const seen = all.map((x) => `to/${x.name} in ${x.of}'s files`).join("; ") || "none";
    // (B is readable: the store is asked for B's files by B's name.)
    const own = all.filter((x) => x.of === B.name).map((x) => x.name);
    check(own.length > 0, `B's browser asked the file store for no file under apps/mail/to/ in B's own files; it asked for: ${seen}`);
    const want = numberText(A.name);
    check(own.every((name) => name === want), `THE FILE OF B'S LETTERS FOR ${A.name} IS NAMED ${[...new Set(own)].map((name) => `to/${name}`).join(" and ")}: looked for to/${want}, the text of the account's number (${kindOf(A.name)}); B's browser asked for: ${seen}`);
    return `to/${want}${want === A.name ? " (a readable account: the text of its number is its name, so this run cannot tell the two apart)" : ` (${A.name} is hashed: the text of its number, not the name as typed)`}; B's browser asked the file store for: ${seen}`;
});
await step("A sees the reply in the inbox and reads it", async () => {
    if ((await viewOf(mailA)) !== "list") await press(A, mailA.getByRole("button", { name: "Back", exact: true }), "Mail: Back");
    const row = await rowOf(A, mailA, B.name, `Re: ${SUBJECT}`);
    await press(A, row, "Mail: the reply in the list");
    await mailA.locator(".letter .body").first().waitFor({ state: "visible", timeout: T });
    check((await mailA.locator(".letter .body").first().evaluate((el) => el.textContent)) === REPLY, "the reply does not read as it was written");
    await shot(A, "a-reply");
    return `"${REPLY}"`;
});
await step("C, a third account, asks the file store for what B's browser asked for: no word of the letter comes back; and no word of either letter was sent or received by anybody unsealed", async () => {
    // (C's token: a page's request carries it once Home's account panel has read the account's rows; READ, NOT TRIED.)
    if (!C.token) {
        await press(C, C.page.locator("#me"), "Home: the account's button");
        await until("no request of C's pages carried C's token", () => C.token, 20000);
        await C.page.keyboard.press("Escape");
    }
    check(B.fileAsks.length > 0, "B's browser asked the file store nothing: there is nothing to ask again (is the store's host still ipfs.<root>?)");
    let answered = 0,
        refused = 0,
        bytes = 0;
    const seen = new Set();
    for (const ask of B.fileAsks) {
        const key = `${ask.method} ${ask.url} ${ask.body?.toString("base64") ?? ""}`;
        if (seen.has(key)) continue;
        seen.add(key);
        const r = await askNode(ask.method, ask.url, { Authorization: `Bearer ${C.token}`, ...(ask.type ? { "Content-Type": ask.type } : {}) }, ask.body);
        const got = r.body;
        if (r.status < 300) (answered += 1), (bytes += got.length);
        else refused += 1;
        for (const secret of SECRETS) check(!got.includes(Buffer.from(secret)), `AS C, ${ask.method} ${ask.url.slice(0, 120)} answered the letter's own words: "${secret}"`);
    }
    check(answered > 0, `as C every one of the ${refused} requests was refused: the stored letter was not reached at all, so nothing is shown about what it holds`);
    // Everything every browser of this walk sent to the node or was sent by it.
    let looked = 0;
    for (const p of people)
        for (const piece of p.wire) {
            looked += 1;
            for (const secret of SECRETS) check(!piece.bytes.includes(Buffer.from(secret)), `${p.label}'s browser ${piece.way} the letter's own words unsealed (${piece.at}): "${secret}"`);
        }
    check(looked > 20, `only ${looked} pieces of what the browsers sent and received were kept: the walk's ears are not on`);
    return `as C: ${answered} answered (${bytes} bytes), ${refused} refused, none with a word of the letters; ${looked} requests and answers of A, B and C looked through, none with a word of the letters (B and C with the supervisor\'s host in its frame so that every request is heard; A\'s host is a shared worker where the engine has one, and what that asks is not heard)`;
});

// AN APP IS USED IN HOME, NEVER AT ITS OWN ADDRESS: the one visit of this walk that does not enter by www or Home.
// In a tab of its own, so that the person's Home is left as it is. What is true today and must stay true: the visit
// LEAVES THE APP'S HOST, and nothing of the app is drawn there on the way: not its content, and no sign-in of its
// own. (Where the node has no session for the app's host it sends the visit on before the app's page is loaded;
// where it has one the page hands the tab to Home itself, common-lib `onlyInHome`.)
await step(`${A.name} opens Mail's own address in a tab of its own: the visit leaves Mail's host, and Mail's page draws nothing of its own there, no content and no sign-in`, async () => {
    const tab = await A.context.newPage();
    const here = `mail.${root}`;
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
    check(said.length === 0, `Mail's page drew something at its own address: ${said.join(" | ")}`);
    check(supervisorFramed.length === 0, `Mail's page framed the supervisor at its own address: ${supervisorFramed.slice(0, 2).join(" | ")}`);
    const ended = new URL(tab.url());
    await tab.close();
    return `${by.join(" > ")}; ended at ${ended.host.split(".")[0]}${ended.pathname}`;
});
await finish();
