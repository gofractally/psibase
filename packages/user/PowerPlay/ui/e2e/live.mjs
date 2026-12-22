// live.mjs: POWER PLAY FROM THE STORE TO A PAID WIN, as a new person, in one browser engine.
//
//   1. a new person signs up by the host's invitation in a headless browser and is in Home;
//   2. THE STORE: a link to the app (`/@pwp/`) brings up the store's page of it: its name, its line and its
//      icon, drawn (the picture loaded). The store lists ONE app of this package. "Add app", and the page is in
//      Home's frame;
//   3. THE PAGE: its reels and lever are drawn; it says it is live, and Rewards says what a round shares and
//      how often, in the network's token;
//   4. MINING: Auto pull, every spin's line read as it ends, until twelve spins are made and three found a
//      proof. A PROOF IS AN OCCASIONAL FIND (some spins have one, not all); IT LANDS A MATCH ON THE
//      REELS AND PAYS POINTS (what the machine says it found and what the reels show are one thing), and says
//      its size (how many times it beats the round's target: its shares); POINTS ADD UP (the meter is the sum
//      of what the spins said). THE PAGE IS LOADED AGAIN with proofs found and not yet sent: they wait
//      again, the points are as they were. "Send now"; the page says they are taken, at
//      the sizes the spins said; Rewards says the person's shares of the round as the chain has them, the
//      round's target, and what they are worth as the round stands;
//   5. a phone's width: nothing of the page is wider than the window.
// WITH WALK_LATER=1 (a round takes wins through the window after its own, so up to fourteen minutes more):
//   6. the round closes (the chain's figure, which the page shows as a time): pressed then, what closed is
//      paid, and again when a second round closes (the walk's proofs can be in two rounds); then nothing is
//      left to collect, the lifetime earnings are what was collected, and what the Wallet's own page then
//      says of the account is printed and compared.
// WITH STORE_SHOTS=<dir> the store's three pictures of the app are taken on the way (the page as Home shows it,
// without Home's own bar, 1280 x 800, each at most 262,144 bytes): the machine at rest, a proof found,
// and Rewards. They go in `listing/appstore/img/screenshot-<n>.jpg`.
// A question of Home's (its sheet) is answered only once Home lets a press through to it (`#ask` without `hold`).
// The last line is "<n> ok, <m> FAIL"; the exit code is 0 only with no FAIL.
// NOT WALKED HERE: two people in one round (the share falling as another wins); the page while the node sends no
// changes; a win sent and not answered; WebKit's own passkey. WebKit is Playwright's WebKit: NOT Safari.
//
//   PSIBASE_HOST=<host> PSIBASE_CA=<the CA's directory>
//   [WALK_BROWSER=webkit] [SHOTS=<dir>] [STORE_SHOTS=<dir>] [WALK_LATER=1] [WALK_NAME=<a free account name>]
//   [PLAYWRIGHT_CORE=<a directory that holds node_modules/playwright-core>] [CHROME=<Chromium's executable>]
//       node live.mjs <https-port>
import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import fs from "node:fs";
import path from "node:path";
import zlib from "node:zlib";
import { createRequire } from "node:module";
import { softPasskeys } from "../../../Vault/e2e/soft-passkey.mjs";
import { firstContact } from "../../../Supervisor/ui/e2e/first-contact.mjs";

const lacking = ["PSIBASE_HOST", "PSIBASE_CA"].filter((name) => !process.env[name]);
if (!/^\d+$/.test(process.argv[2] ?? "") || lacking.length) {
    console.error(`not started: ${lacking.length ? `not set: ${lacking.join(", ")}` : "the first argument is the chain's https port"} (see the top of this file)`);
    process.exit(2);
}
const APP = "pwp";
const ENGINE = process.env.WALK_BROWSER === "webkit" ? "webkit" : "chromium";
const VW = 1440, VH = 900;
const port = process.argv[2];
const host = process.env.PSIBASE_HOST, ca = process.env.PSIBASE_CA, root = `${host}:${port}`, T = 60000;
const shots = process.env.SHOTS, storeShots = process.env.STORE_SHOTS;
for (const dir of [shots, storeShots]) if (dir) fs.mkdirSync(dir, { recursive: true });
const pw = createRequire(process.env.PLAYWRIGHT_CORE ? path.join(process.env.PLAYWRIGHT_CORE, "/") : path.join(process.cwd(), "/"))("playwright-core");
const words = (t) => (t ?? "").replace(/\s+/g, " ").trim();
const letters = (n) => Array.from({ length: n }, () => String.fromCharCode(97 + Math.floor(Math.random() * 26))).join("");
const NAME = process.env.WALK_NAME || `l${letters(5)}${Math.floor(Math.random() * 90) + 10}`;
const HOME = `https://home.${root}`;
const say = (...a) => console.log(...a);
let ok = 0, failed = 0;
const check = (what, good, detail = "") => {
    if (good) ok += 1; else failed += 1;
    say(`   ${good ? "ok  " : "FAIL"} ${what}${detail ? `: ${detail}` : ""}`);
};
const exe = process.env.CHROME ?? path.join(process.env.HOME, "Library/Caches/ms-playwright/chromium-1255/chrome-mac-arm64", "Google Chrome for Testing.app/Contents/MacOS/Google Chrome for Testing");
const key = execFileSync("openssl", ["x509", "-in", path.join(ca, `${host}.pem`), "-pubkey", "-noout"]);
const der = execFileSync("openssl", ["pkey", "-pubin", "-outform", "der"], { input: key });
let browser, context;
if (ENGINE === "webkit") {
    browser = await pw.webkit.launch({ headless: true });
    context = await browser.newContext({ ignoreHTTPSErrors: true, viewport: { width: VW, height: VH } });
    await firstContact(context, "webkit");
} else {
    browser = await pw.chromium.launch({ executablePath: exe, headless: true, args: [`--ignore-certificate-errors-spki-list=${createHash("sha256").update(der).digest("base64")}`, "--disable-features=LocalNetworkAccessChecks", `--host-resolver-rules=MAP ${host} 127.0.0.1, MAP *.${host} 127.0.0.1, MAP * ~NOTFOUND, EXCLUDE 127.0.0.1`] });
    context = await browser.newContext({ viewport: { width: VW, height: VH } });
}
await softPasskeys(context, { prf: true });
let page = await context.newPage();
let opened;
context.on("page", (p) => void (opened = p));
const hostOf = (p) => { try { return new URL(p.url()).host; } catch { return ""; } };
const stop = async (code) => { await browser.close().catch(() => {}); process.exit(code); };
let home;
const until = async (what, fn, ms = T, every = 150) => { for (const end = Date.now() + ms; ; ) { const got = await fn().catch(() => undefined); if (got) return got; if (Date.now() > end) { say(`WALK STOPPED: ${what}: not in ${ms / 1000} s`); if (shots && home) await home.screenshot({ path: path.join(shots, "stopped.png") }).catch(() => {}); say(`${ok} ok, ${failed + 1} FAIL`); await stop(1); } await new Promise((r) => setTimeout(r, every)); } };

// 1. a new account, in the browser
await page.goto(`${HOME}/`);
await page.getByText("Sign up / Sign in", { exact: true }).first().click();
await page.waitForURL((u) => u.host === `supervisor.${root}`, { timeout: T });
await page.click("#view-welcome:not([hidden]) #start-providers button >> nth=0");
await page.waitForURL((u) => u.host === `x-signup.${root}`, { timeout: T });
await page.click("#providers button >> nth=0");
await page.waitForURL((u) => u.host === `invite.${root}` && u.pathname.startsWith("/i/"), { timeout: T });
await page.fill("form #handle", NAME);
await page.waitForFunction((want) => document.getElementById("handle-says")?.textContent?.includes(`${want} is free`), NAME, { timeout: T });
await page.click('form button[type="submit"]');
home = await until("Home as the new account", async () => {
    for (const p of context.pages()) if (!p.isClosed() && hostOf(p) === `home.${root}` && (await p.evaluate(() => window.__home?.account)) === NAME) return p;
    const v = opened && !opened.isClosed() && hostOf(opened) === `vault.${root}` ? opened : undefined;
    if (v && (await v.locator("#act:not([hidden])").isVisible().catch(() => false))) await v.click("#act").catch(() => {});
    else if (v && (await v.locator("#fb-keep:not([hidden]) #fb-kept").isVisible().catch(() => false))) await v.click("#fb-kept").catch(() => {});
}, 150000);
// (What the page's console and the browser say against it, from here on.)
const problems = [];
home.on("console", (m) => { if (m.type() === "error" && new RegExp(`${APP}\\.`).test(m.location()?.url ?? "")) problems.push(`console: ${m.text().slice(0, 300)}`); else if (/Content Security Policy/i.test(m.text()) && new RegExp(`${APP}\\.`).test(`${m.location()?.url} ${m.text()}`)) problems.push(`policy: ${m.text().slice(0, 300)}`); });
home.on("pageerror", (e) => problems.push(`pageerror: ${e.message.slice(0, 300)}`));
// (What the page asks for that is not of this network.)
const outside = [];
context.on("request", (r) => { try { const u = new URL(r.url()); if (/^https?:$/.test(u.protocol) && u.host !== root && !u.host.endsWith(`.${root}`)) outside.push(r.url().slice(0, 120)); } catch { /* not an address */ } });
say(`1. ${NAME} signed up in the browser (${ENGINE} ${VW}x${VH})`);

// 2. the store's page of the app, "Add app", the page in Home's frame
const appFrame = () => home.frames().find((f) => { try { const u = new URL(f.url()); return u.host === `${APP}.${root}` && u.pathname === "/"; } catch { return false; } });
await home.bringToFront();
await home.goto(`${HOME}/@${APP}/`);
const added = await until("PowerPlay's page in Home's frame, or the store's page of it", async () => {
    if (appFrame()) return { at: "Home opened the page at once" };
    const store = home.frames().find((f) => hostOf(f) === `appstore.${root}`);
    if (store && (await store.locator("button:has-text('Add app')").isVisible().catch(() => false))) {
        // (Its pictures are given a moment to load before they are looked at.)
        await home.waitForTimeout(2500);
        const card = words(await store.locator("main, body").first().innerText());
        // (The icon as the store draws it: a picture from the store's own host, loaded.)
        const icons = await store.evaluate((app) => [...document.querySelectorAll("img")].filter((img) => img.src.includes(`/listing/${app}/icon`)).map((img) => ({ src: img.src, drawn: img.complete && img.naturalWidth > 0 })), APP);
        const shot = await store.evaluate((app) => [...document.querySelectorAll("img")].some((img) => img.src.includes(`/listing/${app}/shot/`) && img.complete && img.naturalWidth > 0), APP);
        if (shots) await home.screenshot({ path: path.join(shots, "store.png") });
        await store.locator("button:has-text('Add app')").click();
        return { at: "the store's page", card, icons, shot };
    }
});
say(`2. THE STORE (${added.at})`);
if (added.card !== undefined) {
    check("the store's page names the app and says its line", added.card.includes("PoWer Play") && added.card.includes("Wasm mining that secures the network and rewards faster wasm compilers and runtimes."), added.card.slice(0, 140));
    check("its icon is drawn there", added.icons.length > 0 && added.icons.every((icon) => icon.drawn), JSON.stringify(added.icons).slice(0, 200));
    check("a screenshot of it is drawn there", added.shot);
}
for (const end = Date.now() + 15000; !appFrame() && Date.now() < end; ) await home.waitForTimeout(250);
if (!appFrame()) await home.goto(`${HOME}/@${APP}/`);
let view = await until("PowerPlay's page in Home's frame", async () => appFrame());
await until("the machine, ready", async () => view.locator("#start:not([disabled])").isVisible(), 90000);
// (The store's pictures: the app's frame alone, made 1280 x 800 by the window's size, as a JPEG that fits.)
const frameBox = async () => (await view.frameElement()).boundingBox();
if (storeShots) {
    await home.setViewportSize({ width: 1280, height: 800 + Math.round((await frameBox()).y) });
    await home.waitForTimeout(800);
}
const storeShot = async (n) => {
    if (!storeShots) return;
    const clip = await frameBox();
    let picture;
    for (const quality of [88, 82, 76, 70, 64]) {
        picture = await home.screenshot({ type: "jpeg", quality, clip });
        if (picture.length <= 262144) break;
    }
    fs.writeFileSync(path.join(storeShots, `screenshot-${n}.jpg`), picture);
    check(`the store's picture ${n} is 1280 x 800 and fits`, Math.round(clip.width) === 1280 && Math.round(clip.height) === 800 && picture.length <= 262144, `${Math.round(clip.width)} x ${Math.round(clip.height)}, ${picture.length.toLocaleString()} bytes`);
};
// (A screenshot's dots. Playwright writes 8-bit RGB or RGBA, not interlaced.)
const dots = (png) => {
    let width = 0, height = 0, channels = 0;
    const parts = [];
    for (let at = 8; at < png.length; ) {
        const size = png.readUInt32BE(at), kind = png.toString("latin1", at + 4, at + 8), body = png.subarray(at + 8, at + 8 + size);
        if (kind === "IHDR") { width = body.readUInt32BE(0); height = body.readUInt32BE(4); channels = body[9] === 6 ? 4 : 3; }
        if (kind === "IDAT") parts.push(body);
        at += 12 + size;
    }
    const raw = zlib.inflateSync(Buffer.concat(parts)), line = width * channels, out = Buffer.alloc(height * line);
    for (let y = 0; y < height; ++y) {
        const filter = raw[y * (line + 1)];
        for (let x = 0; x < line; ++x) {
            const a = x >= channels ? out[y * line + x - channels] : 0, b = y ? out[(y - 1) * line + x] : 0, c = x >= channels && y ? out[(y - 1) * line + x - channels] : 0;
            const p = a + b - c, pa = Math.abs(p - a), pb = Math.abs(p - b), pc = Math.abs(p - c);
            out[y * line + x] = raw[y * (line + 1) + 1 + x] + [0, a, b, (a + b) >> 1, pa <= pb && pa <= pc ? a : pb <= pc ? b : c][filter];
        }
    }
    return { out, channels, count: width * height };
};
// (How many dots in a hundred differ clearly between two screenshots of one place: by more than 24 of 255.)
const changed = (one, other) => {
    const a = dots(one), b = dots(other);
    let n = 0;
    for (let i = 0; i < a.count; ++i) for (let k = 0; k < 3; ++k) if (Math.abs(a.out[i * a.channels + k] - b.out[i * b.channels + k]) > 24) { n += 1; break; }
    return 100 * n / a.count;
};
// (The reels and the lever are drawn by the page on a canvas over the cabinet's picture. Where they stand, a
// good part of what is seen changes when the canvas is hidden, and comes back the same with it. The place is
// given in the cabinet's own 1672 x 941.)
const drawnAt = async ([x, y, w, h], least) => {
    const canvas = view.locator(".scene canvas");
    const box = await canvas.boundingBox();
    const clip = { x: box.x + x / 1672 * box.width, y: box.y + y / 941 * box.height, width: w / 1672 * box.width, height: h / 941 * box.height };
    const seen = await home.screenshot({ clip });
    await canvas.evaluate((c) => { c.style.visibility = "hidden"; });
    const bare = await home.screenshot({ clip });
    await canvas.evaluate((c) => { c.style.visibility = ""; });
    const again = await home.screenshot({ clip });
    const gone = changed(seen, bare), moved = changed(seen, again);
    return { drawn: gone >= least && moved < 1, detail: `${gone.toFixed(1)}% of the place is the canvas's (at least ${least}% wanted)${moved < 1 ? "" : `; ${moved.toFixed(1)}% of it changes by itself`}` };
};
const direct = await view.evaluate(() => !!document.createElement("canvas").getContext("webgl2"));
const reels = await drawnAt([540, 327, 583, 253], 30), lever = await drawnAt([1249, 230, 160, 470], 30);
check("the reels are drawn", reels.drawn, `${reels.detail}; ${direct ? "by WebGL2" : "by the 2D drawing (this browser has no WebGL2)"}`);
check("the lever is drawn", lever.drawn, lever.detail);

// 3. the page says it is live, and what a round shares
const mode = async () => words(await view.locator(".mode").innerText()).toLowerCase();
for (const end = Date.now() + 30000; (await mode()) !== "live" && Date.now() < end; ) await home.waitForTimeout(250);
check("the page says it is live", (await mode()) === "live", await mode());
await storeShot(1);
const panel = async (name) => {
    await view.getByRole("button", { name }).first().click();
    await view.locator("dialog[open] article").waitFor({ timeout: T });
};
const closePanel = async () => { await view.locator("dialog[open] .close").click(); await view.locator("dialog[open]").waitFor({ state: "detached", timeout: 5000 }).catch(() => {}); };
const figures = async () => Object.fromEntries(await view.locator("dialog[open] dl.proof").evaluate((list) => { const out = []; for (const dt of list.querySelectorAll("dt")) out.push([dt.textContent.trim(), dt.nextElementSibling?.textContent.trim() ?? ""]); return out; }).catch(() => []));
const amountOf = (text) => Number((/([\d,]+(?:\.\d+)?)/.exec(text ?? "")?.[1] ?? "NaN").replaceAll(",", ""));
await panel("Rewards");
const first = await until("Rewards, with what a round shares", async () => { const f = await figures(); return f["Each round"] && f["Ready now"] !== "…" ? f : undefined; }, 30000);
const coin = (/[\d.,]+\s+(\S+)/.exec(first["Each round"]) ?? [])[1] ?? "";
check("Rewards says what a round shares, how often, in the network's token", amountOf(first["Each round"]) > 0 && /every 7 minutes/.test(first["Each round"]) && coin !== "" && coin !== "tokens", first["Each round"]);
check("nothing is earned yet", amountOf(first["Ready now"]) === 0 && amountOf(first["Not yet collected"]) === 0, `Ready now ${first["Ready now"]}; Not yet collected ${first["Not yet collected"]}`);
if (shots) await home.screenshot({ path: path.join(shots, "rewards-before.png") });
await closePanel();
say(`3. THE PAGE under Home: ${await mode()}; a round shares ${first["Each round"]}`);

// 4. mining: Auto pull, every spin read as it ends, until twelve spins are made, three of them found a
// proof, and the last one did with nothing waiting before it (sixty at most): its proof then waits up to
// a minute to be sent, which is when the page is loaded again below
// (Home's question, where it asks one: answered only once it lets a press through.)
const answerHome = async () => {
    const ask = home.locator("#ask:not(.hold)");
    if (!(await ask.isVisible().catch(() => false))) return false;
    const yes = ask.locator("button").filter({ hasText: /approve|allow|yes|continue|confirm/i }).first();
    if (await yes.isVisible().catch(() => false)) { await yes.click().catch(() => {}); return true; }
    return false;
};
const line = async () => words(await view.locator(".batch-line:not(.purse)").first().innerText().catch(() => ""));
// (A figure with at most four decimal places, as a whole number of ten-thousandths: points and shares are both.)
const units = (text) => { const [whole, part = ""] = (text ?? "").replaceAll(",", "").split("."); return /^\d+$/.test(whole) && /^\d{0,4}$/.test(part) ? Number(whole) * 10000 + Number(part.padEnd(4, "0")) : NaN; };
const figure = (n) => `${Math.floor(n / 10000).toLocaleString("en-US")}${n % 10000 ? "." + String(n % 10000).padStart(4, "0").replace(/0+$/, "") : ""}`;
// (The points meter's settled figure: its label, not the digits that roll.)
const meter = async () => units((/([\d,.]+)\s*$/.exec((await view.locator(".meter .counter").getAttribute("aria-label")) ?? "") ?? [])[1]);
// (What a spin's line says it won.)
const read = (message) => {
    const points = /(?:^|· )\+([\d,.]+) points/.exec(message), proofs = /(?:(\d+) proofs of work|Proof of work)\s+·\s+([\d,.]+) shares?/.exec(message);
    return { message, points: points ? units(points[1]) : 0, proofs: proofs ? Number(proofs[1] ?? 1) : 0, shares: proofs ? units(proofs[2]) : 0 };
};
const began = Date.now();
await view.locator(".switch").click();
await view.locator("#start").click();
let asked = 0, between = true, overlay = "", foundAfter = 0, waited = false;
const spins = [];
const enough = () => spins.length >= 12 && spins.filter((spin) => spin.proofs).length >= 3 && spins.at(-1).first;
await until("twelve spins, three with a proof, the last with the first proof of those that wait (sixty spins at most)", async () => {
    if (await answerHome()) asked += 1;
    const message = words(await view.locator(".message span").innerText());
    if (/…$|^Spin |^Pull /.test(message)) { between = true; return false; }
    if (!between) return false;
    between = false;
    const spin = read(message);
    // (The first of those that wait: nothing waited when the spin before it ended.)
    spin.first = spin.proofs > 0 && !waited;
    waited = /waiting/.test(await line());
    spins.push(spin);
    if (spin.proofs && !overlay) {
        // (The first proof: what the machine says over the reels, and the store's picture of it.)
        await home.waitForTimeout(450);
        overlay = words(await view.locator(".award").innerText().catch(() => ""));
        foundAfter = spins.length;
        if (shots) await home.screenshot({ path: path.join(shots, "proof.png") });
        await storeShot(2);
    }
    if (spins.length >= 60 && !enough()) { say(`   the spins: ${spins.map((s) => s.message).join(" | ")}`); return false; }
    return enough();
}, 9 * 60000, 100);
// (Auto pull off: the spin under way ends and is read too.)
await view.locator(".switch").click();
await until("the spin to end", async () => view.locator("#start").isVisible(), 20000);
const last = words(await view.locator(".message span").innerText());
if (!/…$|^Spin |^Pull /.test(last) && last !== spins.at(-1).message) spins.push(read(last));
const tries = words(await view.locator(".readout strong").nth(0).innerText());
const rate = words(await view.locator(".readout strong").nth(1).innerText());
const proven = spins.filter((spin) => spin.proofs), paying = spins.filter((spin) => spin.points);
const found = proven.reduce((sum, spin) => sum + spin.proofs, 0), sharesFound = proven.reduce((sum, spin) => sum + spin.shares, 0), pointsWon = paying.reduce((sum, spin) => sum + spin.points, 0);
say(`   ${spins.length} spins in ${((Date.now() - began) / 1000).toFixed(0)} s (last ${tries} tries at ${rate}): ${proven.length} with a proof, ${paying.length} paid points`);
for (const spin of proven) say(`      "${spin.message}"`);
check("a paying spin's line names what it landed", paying.every((spin) => /^[23] × \w+ · \+/.test(spin.message)), paying.map((spin) => /^[^+]*/.exec(spin.message)[0].trim()).join(" | "));
check("a proof is an occasional find, not every spin's", proven.length >= 3 && proven.length < spins.length, `${proven.length} of ${spins.length} spins; the first at spin ${foundAfter}`);
check("a proof says its size: how many times it beats the target", proven.every((spin) => spin.shares >= 10000 * spin.proofs) && /PROOF OF WORK [\d,.]+× \+[\d,.]+ pts/.test(overlay), `over the reels: "${overlay}"; sizes ${proven.map((spin) => figure(spin.shares)).join(", ")}`);
// (The last spin found one. What it landed on the reels is in Spin details.)
const hitRate = words(await view.locator(".readout strong").nth(2).innerText());
await panel("Spin details");
const spun = await figures();
const head = words(await view.locator("dialog[open] .notice").first().innerText());
const landed = (/points · (\w+) · (\w+) · (\w+)/.exec(head) ?? []).slice(1);
const lastRound = Number((/Round ([\d,]+)/.exec(head) ?? [])[1]?.replaceAll(",", ""));
const sizes = (await view.locator("dialog[open] .winners div strong").allTextContents()).map(words);
await closePanel();
check("every proof landed a match on the reels and paid points", proven.every((spin) => spin.points > 0) && landed.length === 3 && new Set(landed).size < 3 && amountOf(spun["Award"]) > 0, `the last: ${landed.join(" · ")}, ${spun["Award"]}; "${head}"; each find: ${sizes.join(", ")}`);
const lastTries = amountOf(spun["Tries"]), lastBits = amountOf(spun["Round’s target"]);
const likely = Math.max(44964 / 373248, 1 - (1 - 2 ** -lastBits) ** lastTries);
check("the hit rate shown counts proofs", hitRate === (likely * 100).toFixed(2) + "%" && likely > 0.1205, `${hitRate} for ${lastTries.toLocaleString("en-US")} tries at ${lastBits} bits`);
await home.waitForTimeout(500);
const metered = await meter();
check("points add up on the meter", pointsWon > 0 && metered === pointsWon, `the meter says ${figure(metered)}; the ${paying.length} paying spins said ${paying.map((spin) => figure(spin.points)).join(" + ")} = ${figure(pointsWon)} (${paying.filter((spin) => spin.proofs).length} of them with a proof)`);
// (THE PAGE IS LOADED AGAIN, with proofs found and not yet sent where there are any: none is lost. The
// plugin kept them on the device, the page asks it for them, and they wait again. The points, the counts
// of what the network took and the choice of a silent machine go on from where they were, kept by the
// plugin too: the check of what the network took, below, counts on it. NOTHING of it is in the page's own
// storage.)
const waits = (said) => (/([\d,.]+) shares? waiting\s*([\d,]+) proofs?/.exec(said) ?? []).slice(1, 3).join(" shares, ");
const sound = () => view.locator("button.sound").getAttribute("data-muted").catch(() => null);
await view.click("button.sound");
await until("the machine to say it is silent", async () => (await sound()) === "true", 10000);
// (The choice shows at once; the plugin is told a moment later, after what it was told before.)
await home.waitForTimeout(500);
const beforeReload = await line();
await home.reload();
view = await until("PoWer Play's page in Home's frame, loaded again", async () => appFrame());
await until("the machine, ready again", async () => view.locator("#start:not([disabled])").isVisible(), 90000);
for (const end = Date.now() + 30000; (await mode()) !== "live" && Date.now() < end; ) await home.waitForTimeout(250);
if (waits(beforeReload)) {
    // (They wait again, the same count and shares; or, a minute after the first was found, the page has
    // sent them by itself and the count taken has grown to all the spins found. What the page says it
    // took before is not enough: that line is the plugin's count and says nothing of what waited.)
    let again = "", back = false;
    for (const end = Date.now() + 60000; Date.now() < end && !back; ) {
        if (await answerHome()) asked += 1;
        again = await line();
        const took = /([\d,.]+) shares? taken · ([\d,]+) proofs?/.exec(again);
        back = waits(again) === waits(beforeReload) || (!!took && !/waiting/.test(again) && Number(took[2]) === found);
        if (!back) await home.waitForTimeout(200);
    }
    check("loaded again with proofs found and not yet sent: they wait again, none lost", back, `before: "${beforeReload}"; loaded again: "${again}"`);
} else check("a proof waited to be sent when the page was loaded again (the walk's own timing: walk again if not)", false, `"${beforeReload}"`);
// (The plugin is asked what it kept: the meter says it a moment after the page is up.)
let meteredAgain = NaN;
for (const end = Date.now() + 20000; Date.now() < end; await home.waitForTimeout(200)) if ((meteredAgain = await meter()) === pointsWon) break;
check("loaded again: the points are as they were", meteredAgain === pointsWon, `the meter says ${figure(meteredAgain)}`);
let silent = null;
for (const end = Date.now() + 10000; Date.now() < end; await home.waitForTimeout(200)) if ((silent = await sound()) === "true") break;
check("loaded again: the machine is still silent, as the person chose", silent === "true", `the sound button says muted: ${silent}`);
await view.click("button.sound");
await until("the machine to have sound again", async () => (await sound()) === "false", 10000);
// (What the page keeps of its own in the browser's storage for its address: nothing. An app's address is
// its own code's, and Safari keeps such storage apart by the page it is under.)
const stored = await view.evaluate(() => [...Object.keys(localStorage).map((key) => "local:" + key), ...Object.keys(sessionStorage).map((key) => "session:" + key)]);
check("the page keeps nothing of PoWer Play's in its own storage", stored.every((key) => !/powerplay/i.test(key)), `keys at the app's address: ${stored.length ? stored.join(", ") : "none"}`);
// (What waits is sent by a press; what was a minute old went by itself.)
let pressed = false;
if (/waiting/.test(await line()) && !/Sending/.test(await line())) {
    if (shots) await home.screenshot({ path: path.join(shots, "waiting.png") });
    const send = view.locator(".batch-line button", { hasText: /Send now|Send again/ });
    await until("Send now, able to be pressed", async () => send.isEnabled(), 20000);
    await send.click();
    pressed = true;
}
const sent = Date.now();
const taken = await until("the page to say the proofs are taken", async () => { if (await answerHome()) asked += 1; const said = await line(); if (/taken/.test(said) && !/waiting/.test(said)) return said; }, 60000, 200);
const took = /([\d,.]+) shares? taken · ([\d,]+) proofs?/.exec(taken) ?? [];
check("the network took them, at the sizes the spins said", units(took[1]) === sharesFound && Number(took[2]) === found, `"${taken}" ${pressed ? `${((Date.now() - sent) / 1000).toFixed(1)} s after the press` : "sent by the page itself, nothing pressed"}; the spins said ${found} proof(s), ${figure(sharesFound)} shares; Home asked ${asked} time(s)`);
// (THE MACHINE'S FACE says what the person's proofs are worth and when the round closes, and has Collect:
// nothing needs opening to see it or to collect.)
const purse = await until("the machine's face to say the person's share", async () => { const said = words(await view.locator(".purse").innerText().catch(() => "")); return amountOf((/≈ ([\d,.]+)/.exec(said) ?? [])[1]) > 0 ? said : undefined; }, 30000, 250);
// (How long to the next proof, from the tries a second the page shows and the round's target: 2^bits tries.)
const pace = /next proof ≈ (\d+) (s|min)/.exec(purse) ?? [];
const expected = 2 ** lastBits / amountOf(rate);
check("the machine's face says how long a proof takes at this rate and target", pace[2] === "s" && Math.abs(Number(pace[1]) - Math.max(1, Math.round(expected))) <= 1, `"next proof ≈ ${pace[1] ?? "-"} ${pace[2] ?? ""}"; ${rate} at ${lastBits} bits is one every ${expected.toFixed(1)} s`);
check("the machine's face says what is not yet collected and when the round closes, with Collect beside it", /Not yet collected: ≈/.test(purse) && purse.includes(coin) && /round closes \d{1,2}:\d{2}/.test(purse) && await view.locator(".purse .claim").isEnabled(), `"${purse}"`);
await panel("Rewards");
const after = await until("Rewards, with a share of the open round", async () => { const f = await figures(); return amountOf(f["Not yet collected"]) > 0 ? f : undefined; }, 30000);
check("Rewards says what they are worth as the round stands", amountOf(after["Not yet collected"]) > 0 && after["Not yet collected"].includes(coin), `Not yet collected ${after["Not yet collected"]}`);
// (LIFETIME EARNINGS: what Collect has paid so far, which the chain keeps, plus what is not yet collected.)
check("Rewards says the lifetime earnings: nothing collected yet, so what is not yet collected", amountOf(after["Collected so far"]) === 0 && amountOf(after["Lifetime earnings"]) === amountOf(after["Not yet collected"]) && /lifetime ≈ [\d,.]+/.test(purse), `Collected so far ${after["Collected so far"]}; Lifetime earnings ${after["Lifetime earnings"]}`);
// (The chain's own figure of the person's shares in the round shown. Where every proof of this walk is
// in that round, it is the sum of the sizes the spins said: the chain weighs a find as the page does.)
const [, mine, all] = /([\d,.]+) of ([\d,.]+) this round/.exec(after["Your shares"] ?? "") ?? [];
const inRound = Number((/([\d,]+) proofs?/.exec(after["This round"] ?? "") ?? [])[1]);
const bits = Number((/target (\d+) bits/.exec(after["This round"] ?? "") ?? [])[1]);
check("Rewards says the person's shares of the round, and the round's target", units(mine) > 0 && units(mine) <= units(all) && bits >= 14 && (inRound !== found || units(mine) === sharesFound), `Your shares ${after["Your shares"] ?? "-"}; This round: ${after["This round"] ?? "-"}${inRound === found ? "; all of this walk's are in it, and the chain's figure is the spins' sum" : "; this walk's are in two rounds"}`);
// (WHEN A ROUND CLOSES IS THE CHAIN'S TO SAY. A round takes wins through the window after its own; the
// page shows the chain's figure for it as a time of day and reads no clock of its own. The first of this
// walk's rounds to close: the last find's round, or the one before where the finds are in two rounds.)
const WINDOW = 420000;
const hm = (text) => (/(\d{1,2}):(\d{2})/.exec(text ?? "") ?? []).slice(1, 3).map(Number).join(":");
const clock = (ms) => { const d = new Date(ms); return `${d.getHours() % 12 || 12}:${d.getMinutes()}`; };
const shownClose = [1, 2].map((k) => (lastRound + k) * WINDOW).find((ms) => clock(ms) === hm(after["Next round closes"]));
check("Rewards says when the person's first round closes: the chain's figure", lastRound > 0 && shownClose > 0, `Next round closes ${after["Next round closes"] ?? "-"}; the last find was in round ${lastRound}, which closes at ${clock((lastRound + 2) * WINDOW)}`);
const closesMs = shownClose ?? (lastRound + 2) * WINDOW, closesAt = new Date(closesMs);
// (Collect can be pressed whenever a share is held: the chain judges. Pressed before the close it is
// refused in words that say when, and nothing changes.)
const claimNow = view.locator("dialog[open] .claim");
check("Collect can be pressed while a share is held", await claimNow.isEnabled());
let early = "";
if (Date.now() < closesMs - 30000) {
    await claimNow.click();
    early = await until("the page to say it is too early", async () => { if (await answerHome()) asked += 1; return words(await view.locator("dialog[open] .early").innerText().catch(() => "")) || undefined; }, 60000, 250);
    const still = await figures();
    check("pressed before the round closed: refused in words that say when, and nothing is taken", /Not yet/.test(early) && hm(early) === hm(after["Next round closes"]) && still["Ready now"] === after["Ready now"] && still["Not yet collected"] === after["Not yet collected"], `"${early}"; Ready now ${still["Ready now"]}, Not yet collected ${still["Not yet collected"]}`);
} else say("   (the round closes in under half a minute: the early press is not made in this walk)");
if (shots) await home.screenshot({ path: path.join(shots, "rewards-after.png") });
await storeShot(3);
await closePanel();
say(`4. MINING: ${taken}; not yet collected ${after["Not yet collected"]}`);

// 5. a phone's width
await home.setViewportSize({ width: 390, height: 844 });
await home.waitForTimeout(600);
const wide = await view.evaluate(() => ({ over: document.documentElement.scrollWidth - document.documentElement.clientWidth, width: document.documentElement.clientWidth }));
check("at a phone's width nothing is wider than the window", wide.over <= 0, `${wide.width} wide, ${wide.over} over`);
if (shots) await home.screenshot({ path: path.join(shots, "phone.png") });
await home.setViewportSize({ width: VW, height: VH });
say(`5. a phone's width: the page is ${wide.width} wide`);

// 6. the rounds close; Collect. (This walk's proofs can be in two rounds: the one it began in and the next.
// Collect pays what the chain says has closed; what is in a round still open is paid by a later press.
// Nobody else mines on this chain, so nothing tells the page that a round closed: the person, here the
// walk with its own watch, presses once the time the page showed has come, and the chain judges.)
if (process.env.WALK_LATER === "1") {
    await panel("Rewards");
    const claim = view.locator("dialog[open] .claim");
    say(`6. waiting for the round to close at ${closesAt.toTimeString().slice(0, 8)}, and seven minutes more for a second round (nothing is loaded again)...`);
    const presses = [];
    let left = NaN, late = NaN;
    for (let press = 0; press < 3 && left !== 0; ++press) {
        const closed = closesMs + press * WINDOW;
        await home.waitForTimeout(Math.max(0, closed + 2000 - Date.now()));
        const before = await figures();
        await claim.click();
        const paid = await until("what the closed round paid to be collected", async () => { if (await answerHome()) asked += 1; const f = await figures(); return amountOf(f["Ready now"]) === 0 && amountOf(f["Not yet collected"]) < amountOf(before["Ready now"]) + amountOf(before["Not yet collected"]) ? f : undefined; }, 60000, 250);
        if (press === 0) late = Date.now() - closed;
        left = amountOf(paid["Not yet collected"]);
        presses.push(`${((Date.now() - closed) / 1000).toFixed(1)} s after the close: Ready now ${before["Ready now"]}, Not yet collected ${before["Not yet collected"]}; pressed: Ready now ${paid["Ready now"]}, Not yet collected ${paid["Not yet collected"]}`);
    }
    check("pressed once the round had closed by the chain's figure, Collect paid", presses.length > 0 && late < 30000, presses[0]);
    check("collected: nothing is left to collect", left === 0, `${presses.length} press(es): ${presses.join(" | ")}`);
    const ever = await figures();
    const alert = words(await view.locator("dialog[open] [role=alert]").innerText().catch(() => ""));
    check("no refusal is said", alert === "", alert);
    if (shots) await home.screenshot({ path: path.join(shots, "collected.png") });
    await closePanel();
    const faceAfter = words(await view.locator(".purse").innerText().catch(() => ""));
    check("the machine's face says where the amount went", /Paid to your Wallet/.test(faceAfter), `"${faceAfter}"`);
    // (All of it is collected: the lifetime earnings are what the chain says it has paid, to the unit.)
    const collectedEver = amountOf(ever["Collected so far"]), lifetimeOnFace = amountOf((/lifetime ([\d,.]+)/.exec(faceAfter) ?? [])[1]);
    check("the lifetime earnings are what was collected, in Rewards and on the machine's face", collectedEver > 0 && ever["Lifetime earnings"] === ever["Collected so far"] && lifetimeOnFace === collectedEver, `Collected so far ${ever["Collected so far"]}; Lifetime earnings ${ever["Lifetime earnings"]}; the face: lifetime ${lifetimeOnFace}`);
    if (shots) await home.screenshot({ path: path.join(shots, "face-after.png") });
    // (What the Wallet's own page then says of the account: printed, for a person to read.)
    await home.goto(`${HOME}/@tokens/`);
    const wallet = await until("the Wallet's page in Home", async () => home.frames().find((f) => hostOf(f) === `tokens.${root}`), 30000);
    await home.waitForTimeout(4000);
    const walletSays = words(await wallet.locator("body").innerText().catch(() => ""));
    say(`   the Wallet's page says: "${walletSays.slice(0, 400)}"`);
    // (A new account's balance is the 100 it was given: mining, the refused press and collecting took none of it.)
    check("nothing was taken from the person's balance", /Yours 100\.0000/i.test(walletSays), (/Yours [\d,.]+/i.exec(walletSays) ?? ["-"])[0]);
    // (A new account's only income is this: what the Wallet holds for it is what the page says was collected.)
    const heldFor = amountOf((/Held for you ([\d,.]+)/i.exec(walletSays) ?? [])[1]);
    check("the Wallet holds what the page says was collected", heldFor === collectedEver, `Held for you ${heldFor}; Collected so far ${collectedEver}`);
    if (shots) await home.screenshot({ path: path.join(shots, "wallet.png") });
}

check("the page asked for nothing outside the network", outside.length === 0, [...new Set(outside)].join(" "));
check("nothing failed on the page's console", problems.length === 0, problems.join(" | "));
say(`${ok} ok, ${failed} FAIL`);
await stop(failed ? 1 : 0);
