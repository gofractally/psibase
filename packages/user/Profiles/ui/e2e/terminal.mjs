// terminal.mjs: THE PROFILES TERMINAL VIEW BESIDE THE PROFILE PAGE. `clpsi open profiles` (../../cli-view) and the
// page of the profiles service (../src) are two views of the same client plugin's live queries: what is saved in
// one shows in the other, open and only looked at, with nothing pressed there. One new account, one engine, one size:
//
//   1. a new person signs up by the host's invitation in a headless browser and is in Home;
//   2. the Profile page is opened from Home's account menu and a name is saved on it; from then on the page writes
//      down what it shows and when (it looks only);
//   3. the terminal: clpsi with A SCRATCH HOME OF ITS OWN, a new directory under /tmp (a short path: a UNIX socket's
//      path is at most 104 bytes on macOS), NEVER ~/.clpsi (the walk stops before clpsi is run if the directory is
//      under the home of whoever runs it); its vault's password is kept in a file there, never in a keychain. The
//      account's key is handed to the terminal by the Vault's cli-login page in the browser;
//   A. `clpsi open profiles --headless` is dumped: it shows the account and the name the page shows;
//   B. THE TERMINAL TO THE PAGE: the name is edited in the terminal view; the open page (nothing pressed in it, not
//      loaded again) is watched for it;
//   C. THE PAGE TO THE TERMINAL: with the view open (dumped each second, no key sent), a name is saved on the page;
//      the time until a dump has it is measured;
//   D. the passkey's prompts in the browser during A to C are counted: none is expected, the terminal's vault signs.
// Held to: B and C within 5 s of the other side's "Saved", the page not loaded again, its note "Not updating by
// itself" not shown, no prompt of the passkey. The two times are printed in the FELT line; the last line is
// "<n> ok, <m> FAIL" and the exit code is 0 only with no FAIL. The terminal's broker and vault are stopped by the
// walk at its end; its home is left for a look and named in the last lines.
// NOT WALKED HERE: the view while the node sends no
// changes, a picture set, chosen or removed from the terminal, the apps said no to.
// WebKit is Playwright's WebKit with a software passkey (Vault e2e/soft-passkey.mjs): NOT Safari.
//
//   PSIBASE_HOST=<host> PSIBASE_CA=<the CA's directory> CLPSI=<the clpsi built from this tree> [WALK_BROWSER=webkit]
//   [VIEW=1280x800] [PLAYWRIGHT_CORE=<a directory that holds node_modules/playwright-core>] [CHROME=<Chromium's executable>]
//       node terminal.mjs <https-port>
import { execFile, execFileSync, spawn } from "node:child_process";
import { createHash } from "node:crypto";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { createRequire } from "node:module";
import { softPasskeys } from "../../../Vault/e2e/soft-passkey.mjs";
import { firstContact } from "../../../Supervisor/ui/e2e/first-contact.mjs";

const lacking = ["PSIBASE_HOST", "PSIBASE_CA", "CLPSI"].filter((name) => !process.env[name]);
if (!/^\d+$/.test(process.argv[2] ?? "") || lacking.length) {
    console.error(`not started: ${lacking.length ? `not set: ${lacking.join(", ")}` : "the first argument is the chain's https port"} (see the top of this file)`);
    process.exit(2);
}
const ENGINE = process.env.WALK_BROWSER === "webkit" ? "webkit" : "chromium";
const [VW, VH] = (process.env.VIEW ?? "1280x800").split("x").map(Number);
const port = process.argv[2];
const host = process.env.PSIBASE_HOST, ca = process.env.PSIBASE_CA, root = `${host}:${port}`, T = 60000;
const pw = createRequire(process.env.PLAYWRIGHT_CORE ? path.join(process.env.PLAYWRIGHT_CORE, "/") : path.join(process.cwd(), "/"))("playwright-core");
const words = (t) => (t ?? "").replace(/\s+/g, " ").trim();
const letters = (n) => Array.from({ length: n }, () => String.fromCharCode(97 + Math.floor(Math.random() * 26))).join("");
const NAME = `t${letters(5)}${Math.floor(Math.random() * 90) + 10}`;
const HOME = `https://home.${root}`;
const say = (...a) => console.log(...a);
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
const soft = await softPasskeys(context, { prf: true });
const prompts = () => soft.asked.map((a) => `${a.op}@${a.rpId.split(".")[0]}`);
let page = await context.newPage();
let opened;
context.on("page", (p) => void (opened = p));
const hostOf = (p) => { try { return new URL(p.url()).host; } catch { return ""; } };
const stop = async (code) => { await browser.close().catch(() => {}); process.exit(code); };
const until = async (what, fn, ms = T, every = 150) => { for (const end = Date.now() + ms; ; ) { const got = await fn().catch(() => undefined); if (got) return got; if (Date.now() > end) { say(`WALK STOPPED: ${what}: not in ${ms / 1000} s`); await stop(1); } await new Promise((r) => setTimeout(r, every)); } };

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
const home = await until("Home as the new account", async () => {
    for (const p of context.pages()) if (!p.isClosed() && hostOf(p) === `home.${root}` && (await p.evaluate(() => window.__home?.account)) === NAME) return p;
    const v = opened && !opened.isClosed() && hostOf(opened) === `vault.${root}` ? opened : undefined;
    if (v && (await v.locator("#act:not([hidden])").isVisible().catch(() => false))) await v.click("#act").catch(() => {});
    else if (v && (await v.locator("#fb-keep:not([hidden]) #fb-kept").isVisible().catch(() => false))) await v.click("#fb-kept").catch(() => {});
}, 150000);
say(`1. ${NAME} signed up in the browser; prompts so far: ${prompts().join(", ")}`);

// 2. the Profile page, opened from Home's account menu; a name saved on it
await home.bringToFront();
await home.locator("#me").click();
await home.locator('#panel-me.open [data-open="profiles"]').click();
const view = await until("the Profile page in Home's frame", async () => home.frames().find((f) => hostOf(f) === `profiles.${root}` && new URL(f.url()).pathname === "/"));
const one = (id) => view.locator(`[data-testid="${id}"]`);
await until("the page, drawn for the account", async () => (await view.locator("#who").innerText()) === `@${NAME}` && !(await one("display-name").isDisabled()));
const FIRST = `Walker ${letters(4)}`;
await one("display-name").fill(FIRST);
await one("save").click();
await until('"Saved" on the page', async () => (await one("save-status").innerText()) === "Saved");
// (What the page shows at each change of it and when: it looks only.)
await view.evaluate(() => {
    window.__probeMark = `${Date.now()}`;
    window.__probeLog = [];
    const note = () => window.__probeLog.push({ at: Date.now(), name: document.querySelector('[data-testid="shown-name"]').textContent, saving: !document.querySelector('[data-testid="pending"]').hidden });
    new MutationObserver(note).observe(document.querySelector("main"), { subtree: true, childList: true, attributes: true, characterData: true });
    note();
});
const pageShows = () => view.evaluate(() => ({ note: document.querySelector('[data-testid="not-followed"]').hidden ? "not shown" : "SHOWN", name: document.querySelector('[data-testid="shown-name"]').textContent, mark: window.__probeMark, banner: document.getElementById("banner").hidden ? "" : document.getElementById("banner").textContent, log: window.__probeLog }));
say(`2. THE PAGE (Home's account menu, "Profile"; ${ENGINE} ${VW}x${VH}): "${FIRST}" saved; it shows "${(await pageShows()).name}"; its note "Not updating by itself": ${(await pageShows()).note}`);

// 3. the terminal, a home of its own
const clHome = fs.mkdtempSync("/tmp/plt-");
// (Never the home of whoever runs the walk, nor anything in it: not ~/.clpsi.)
if (fs.realpathSync(clHome).startsWith(fs.realpathSync(os.homedir()) + path.sep) || path.basename(clHome) === ".clpsi") { say(`WALK STOPPED: the terminal's home ${clHome} is under ${os.homedir()}`); await stop(1); }
const env = { PATH: process.env.PATH, HOME: clHome, CLPSI_HOME: clHome, CLPSI_NO_BROWSER: "1", CLPSI_PASSPHRASE_STORE: "file", CLPSI_LOG: path.join(clHome, "dev.log"), CLPSI_SIGNIN_LINK_FILE: path.join(clHome, "link.txt") };
const node = ["-a", `https://${root}`, "--ca", ca];
const CLPSI = process.env.CLPSI;
const clpsi = (args, input) => new Promise((resolve) => { const child = execFile(CLPSI, [...node, ...args], { env, timeout: 200000 }, (error, out, err) => resolve({ code: error ? (error.code ?? 1) : 0, out: String(out), err: String(err) })); child.stdin.end(input ?? ""); });
let signIn, watching;
process.on("exit", () => { signIn?.child.kill(); watching?.kill(); for (const which of ["broker", "vault"]) try { execFileSync(CLPSI, [...node, which, "stop"], { env, timeout: 15000, stdio: "ignore" }); } catch {} });
say(`3. the terminal's home: ${clHome}; whoami: "${words((await clpsi(["whoami"])).out + (await clpsi(["whoami"])).err)}"`);
const password = `walk ${Math.random().toString(36).slice(2)} ${Math.random().toString(36).slice(2)}`;
const set = await clpsi(["vault", "unlock", "--password-stdin"], password + "\n");
const locked = await clpsi(["vault", "lock"]);
say(`   vault: password chosen (exit ${set.code}), locked (exit ${locked.code}): ${words((await clpsi(["vault", "status"])).out).slice(0, 120)}`);
const keys = `until:Create_an_account Enter until:Sign_in_with_your_browser Enter until:Which_account text:${NAME} Enter until:Type_it_there dump until:taken_in dump`;
const child = spawn(CLPSI, [...node, "open", "--headless", "--size", "120x34", "--keys", keys], { env, stdio: ["ignore", "pipe", "pipe"] });
signIn = { child, out: "", err: "", done: new Promise((resolve) => child.on("exit", (code) => resolve(code))) };
child.stdout.on("data", (d) => (signIn.out += d));
child.stderr.on("data", (d) => (signIn.err += d));
await until("the terminal's sign-in screen", async () => signIn.out.includes("----\n") && fs.existsSync(env.CLPSI_SIGNIN_LINK_FILE) && fs.readFileSync(env.CLPSI_SIGNIN_LINK_FILE, "utf8").split("\n").length >= 2);
const [link, code] = fs.readFileSync(env.CLPSI_SIGNIN_LINK_FILE, "utf8").split("\n");
const before = soft.asked.length;
const cl = await context.newPage();
await cl.goto(link);
await cl.waitForSelector("#view-start:not([hidden]) #cl-name", { timeout: T });
await cl.fill("#cl-name", NAME);
await cl.fill("#cl-code", code);
await cl.waitForSelector("#cl-approve:not([disabled])", { timeout: T });
await cl.click("#cl-approve");
const said = await until("the Vault's page to finish", async () => {
    const s = words(await cl.locator("main").innerText().catch(() => ""));
    if (/signed in as|not signed in/i.test(s)) return s;
    if (await cl.locator("#act:not([hidden])").isVisible().catch(() => false)) await cl.click("#act").catch(() => {});
}, 90000);
say(`   the Vault's page: "${said.slice(0, 160)}"; prompts for it: ${prompts().slice(before).join(", ")}`);
const endCode = await Promise.race([signIn.done, new Promise((r) => setTimeout(() => r("still running"), 100000))]);
say(`   the terminal after the browser's answer (exit ${endCode}): "${words(signIn.out.split("----\n").slice(1).join(" ")).slice(-200)}"`);
const un = await clpsi(["vault", "unlock", "--password-stdin"], password + "\n");
const chosen = await clpsi(["open", "--headless", "--size", "120x34", "--keys", "until:Create_an_account Enter until:its_key_is_in_this_terminal Down Enter wait:6000 dump"]);
const who = await clpsi(["whoami"]);
say(`   vault unlocked (exit ${un.code}); whoami: "${words(who.out + who.err)}"`);
if (!words(who.out).includes(`${NAME} on`)) { say("WALK STOPPED: the terminal is not signed in as the account. The screen: " + words(chosen.out + chosen.err).slice(-700)); await stop(1); }
await cl.close();
const promptsBefore = soft.asked.length;

// A. the Profiles terminal view
const under = (s) => s.replaceAll(" ", "_");
const t0 = Date.now();
const shown = await clpsi(["open", "profiles", "--headless", "--size", "120x34", "--keys", `until:Your_profile until:${under(FIRST)} dump`]);
say(`A. clpsi open profiles (exit ${shown.code}, ${Date.now() - t0} ms):\n${shown.out.split("----\n")[0].split("\n").filter((l) => l.trim()).join("\n")}\n${shown.err.slice(-800)}`);
const screenA = words(shown.out.split("----\n")[0]);
const okA = screenA.includes(`Account ${NAME}`) && screenA.includes(`Display name ${FIRST}`) && screenA.includes("Your profile");
say(`   THE TERMINAL DRAWS THE PROFILE THE PAGE SHOWS: ${okA ? "yes" : "NO"}`);

// B. the terminal to the browser
const SECOND = `${FIRST} two`;
const markB = (await pageShows()).mark;
const startB = Date.now();
const edit = await clpsi(["open", "profiles", "--headless", "--size", "120x34", "--keys", `until:${under(FIRST)} e text:_two Enter dump until:Saved dump`]);
const endB = Date.now();
const dumpsB = edit.out.split("----\n");
say(`B. the name edited in the terminal (e, " two", Enter; exit ${edit.code}): the command took ${endB - startB} ms; right after Enter the heading was "${words(dumpsB[0]).match(/Your profile( \(saving…\))?/)?.[0] ?? "?"}"; at its end: "${words(dumpsB[1] ?? "").match(/Display name .*? About/)?.[0] ?? words(dumpsB[1] ?? "").slice(0, 200)}" … "${/Saved/.test(dumpsB[1] ?? "") ? "Saved" : "no Saved"}"\n${edit.err.slice(-600)}`);
const seenB = await until("the open page to show the terminal's change", async () => { const s = await pageShows(); return s.name === SECOND ? s : undefined; }, 150000, 100);
const atB = seenB.log.find((d) => d.name === SECOND)?.at;
say(`   THE OPEN PAGE shows "${seenB.name}" with nothing pressed (loaded again: ${seenB.mark === markB ? "no" : "YES"}; its banner: "${seenB.banner}"; its note "Not updating by itself": ${seenB.note}; the terminal's screen had those words: ${/Not updating by itself/.test(edit.out) ? "YES" : "no"}): ${atB - startB} ms after the terminal's command began, ${atB - endB} ms after it ended (the terminal said "Saved")`);

// C. the browser to the terminal
const THIRD = `${FIRST} three`;
const waits = Array.from({ length: 150 }, () => "wait:1000 dump").join(" ");
watching = spawn(CLPSI, [...node, "open", "profiles", "--headless", "--size", "120x34", "--keys", `until:${under(SECOND)} dump ${waits}`], { env, stdio: ["ignore", "pipe", "pipe"] });
let outC = "", firstDumpAt = 0, seenAtC = 0;
watching.stdout.on("data", (d) => { outC += d; if (!firstDumpAt && outC.includes("----\n")) firstDumpAt = Date.now(); if (!seenAtC && outC.includes(`Display name   ${THIRD}`)) seenAtC = Date.now(); });
await until("the terminal view, open on the saved name", async () => firstDumpAt, 60000);
await one("display-name").fill(THIRD);
const pressC = Date.now();
await one("save").click();
await until('"Saved" on the page', async () => (await one("save-status").innerText()) === "Saved");
const savedC = Date.now();
await until("the open terminal view to show the page's change", async () => seenAtC, 150000, 100);
watching.kill();
const dumpsC = outC.split("----\n");
const savingC = dumpsC.some((d) => d.includes("(saving…)"));
say(`C. the name saved on the page ("${THIRD}"; "Saved" there after ${savedC - pressC} ms): THE OPEN TERMINAL VIEW, no key sent, had it in a dump ${seenAtC - pressC} ms after the press (${seenAtC - savedC} ms after the page said "Saved"; the view is dumped once a second, so within 1 s of that); dumps: ${dumpsC.length - 1}; a dump marked "(saving…)": ${savingC ? "yes" : "no"}`);
say(`   the last dump:\n${(dumpsC.at(-2) ?? "").split("\n").filter((l) => l.trim()).slice(0, 8).join("\n")}`);
const promptsABC = soft.asked.length - promptsBefore;
say(`D. prompts of the passkey during A to C: ${promptsABC} (${prompts().slice(promptsBefore).join(", ")})`);
// (What is held to: B and C within 5 s of the other side's "Saved", the page not loaded again, its note not shown, no prompt.)
const checks = [
    ["A the terminal draws the profile the page shows", okA],
    [`B the terminal's change is on the open page within 5 s of the terminal's "Saved" (${atB - endB} ms)`, atB - endB <= 5000],
    ["B the page was not loaded again", seenB.mark === markB],
    ['B the page\'s note "Not updating by itself" is not shown', seenB.note === "not shown"],
    [`C the page's change is in the open terminal view within 5 s of the page's "Saved" (${seenAtC - savedC} ms)`, seenAtC - savedC <= 5000],
    ["D the passkey is not asked for during A to C", promptsABC === 0],
];
for (const [what, ok] of checks) say(`${ok ? "ok  " : "FAIL"} ${what}`);
const bad = checks.filter(([, ok]) => !ok).length;
say(`FELT terminal to page: ${atB - endB} ms after the terminal said "Saved" (${atB - startB} ms after its command began); page to terminal: ${seenAtC - savedC} ms after the page said "Saved"`);
say(`${checks.length - bad} ok, ${bad} FAIL`);
say(`home kept for a look: ${clHome}`);
await stop(bad ? 1 : 0);
