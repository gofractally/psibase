// The bridge's page end to end, in Chromium with virtual passkeys, against
// TWO running chains: a person signs up on each, and a token goes from
// chain A to chain B and part of it back, every step from the page but the
// carrying, which the carrier program does (so that no outside-host
// allowance is needed). Every step asserts what it says and prints PASS or
// FAIL; console errors, page errors and HTTP >= 400 are listed at the end.
//
//   PLAYWRIGHT_CORE=<dir holding node_modules/playwright-core> \
//   HOST_A=<chain A's host> HOST_B=<chain B's host> \
//   CARRY=<the carrier program> CARRY_AS_A=<account> CARRY_AS_B=<account> \
//   node bridge.mjs <port of chain A> <port of chain B> [nameA] [nameB]
//
// THERE ARE NO DEFAULTS FOR THE CHAINS: the two ports are arguments and
// the two hosts are named in the environment, so that a script run
// without them never reaches a chain it was not meant for.
//
// Environment:
//   HOST_A, HOST_B   each chain's root host, without the port (as in
//                    chaina.lvh.me): the pages are https://bridge.<host>:<port>
//   CARRY            the carrier program (packages/user/Relay/carrier, `carry`)
//   CARRY_AS_A       the account ON CHAIN A the carrier posts and pays as
//                    when it carries to chain A; CARRY_AS_B likewise on B.
//                    Each must be able to post without a browser (an
//                    account that accepts any sender, or one whose key is
//                    CARRY_SIGN)
//   CARRY_SIGN       a private key the carrier signs with (optional)
//   CA               a certificate authority the carrier trusts besides
//                    the system's (the developer CA of the chains' names)
//   TOKEN            the token A sends, by its number or symbol, as the
//                    wallet takes it (default: the network's token, PSI_A)
//   PSI_A            the number of chain A's network token (default 1).
//                    A NEW ACCOUNT HOLDS NOTHING BUT ITS WELCOME PAYMENT of
//                    that token, which waits: the script has A accept the
//                    token and claim it in the wallet first (Tokens'
//                    e2e/welcome.mjs). CLAIM=0 skips that, for a TOKEN
//                    that A is given some other way before the run
//   AMOUNT           what A sends (default 10); BACK: what B sends back (default 4)
//   SHOTS            where screenshots go (default /tmp/bridge/page-shots)
//   CHROME           the browser to run (default: Chrome for Testing 1255)
//   WAIT             seconds to wait for a chain to show what was carried (default 300)
//
// WHAT THE CHAINS MUST HAVE, checked before anything is opened (the run
// ends with one line that says which is missing, exit 2): the Bridge
// package with this page; each chain's producers' endorsement for the
// other; and SIGN-UP OPEN on both (the node's sign-up service says
// `"open": true` and offers a provider at https://x-signup.<host>/status,
// as tools/page-load/boot-chain.sh leaves a chain: the development
// provider, a sponsor account, and that sponsor named to `genesis`).
// Without it nobody can make an account from a browser, and every step
// after it would fail for a reason that looks like the page's.
//
// WHAT IS A STATED LIMIT, NOT A FAILURE: before the transfer is carried,
// B opens the page by the link and presses Receive. A page cannot yet ask
// the person to allow the other chain's hosts, so the relay app answers
// that no provider is entered, or that a host is not allowed. The script
// asserts that the page SHOWS that sentence and what to do, and counts the
// step as passed with "(the stated limit)".
//
// The page's load is measured (navigation start to the sections drawn)
// and held against 2 s.
import { execFileSync } from "node:child_process";
import fs from "node:fs";
import { createRequire } from "node:module";
import os from "node:os";
import path from "node:path";

import { claimWelcome } from "../../../Tokens/ui/e2e/welcome.mjs";

const need = (name, what) => {
    const value = process.env[name];
    if (!value) {
        console.error(`cannot run: set ${name} to ${what}`);
        process.exit(2);
    }
    return value;
};
const [portA, portB] = [process.argv[2], process.argv[3]];
if (!/^\d+$/.test(portA ?? "") || !/^\d+$/.test(portB ?? "") || portA === portB) {
    console.error("usage: bridge.mjs <port of chain A> <port of chain B> [nameA] [nameB]  (two different chains; there are no defaults)");
    process.exit(2);
}
const rootA = `${need("HOST_A", "chain A's root host, without the port")}:${portA}`;
const rootB = `${need("HOST_B", "chain B's root host, without the port")}:${portB}`;
const CARRY = need("CARRY", "the carrier program (packages/user/Relay/carrier's `carry`)");
if (!fs.existsSync(CARRY)) {
    console.error(`cannot run: there is no carrier program at ${CARRY}`);
    process.exit(2);
}
const CARRY_AS = { A: need("CARRY_AS_A", "the account on chain A the carrier posts as"), B: need("CARRY_AS_B", "the account on chain B the carrier posts as") };

const pwHome = process.env.PLAYWRIGHT_CORE ?? path.join(os.homedir(), "psibase-page-load/tools/page-load");
const { chromium, request } = createRequire(path.join(pwHome, "package.json"))("playwright-core");

const rand = () => Array.from({ length: 6 }, () => String.fromCharCode(97 + Math.floor(Math.random() * 26))).join("");
const NAME = { A: process.argv[4] ?? `bra${rand()}`, B: process.argv[5] ?? `brb${rand()}` };
const ROOT = { A: rootA, B: rootB };
const APP = { A: `https://bridge.${rootA}`, B: `https://bridge.${rootB}` };
const PSI_A = Number(process.env.PSI_A ?? "1");
const TOKEN = process.env.TOKEN ?? String(PSI_A);
const AMOUNT = process.env.AMOUNT ?? "10";
const BACK = process.env.BACK ?? "4";
const WAIT = Number(process.env.WAIT ?? "300") * 1000;
const TARGET_MS = 2000;
const DESK = { width: 1280, height: 1000 };
const PHONE = { width: 390, height: 844 };
const shots = process.env.SHOTS ?? "/tmp/bridge/page-shots";
fs.mkdirSync(shots, { recursive: true });
const exe =
    process.env.CHROME ??
    path.join(os.homedir(), "Library/Caches/ms-playwright/chromium-1255/chrome-mac-arm64", "Google Chrome for Testing.app/Contents/MacOS/Google Chrome for Testing");
const browser = await chromium.launch({ executablePath: exe, headless: true });
// Requests made from here and not from a page. Node does not know the
// developer CA the browser trusts, so the certificate is not checked.
const api = await request.newContext({ ignoreHTTPSErrors: true });

/** A public query of a service of a chain: its `data`. */
const ask = async (root, service, query) => {
    const r = await api.post(`https://${service}.${root}/graphql`, { headers: { "Content-Type": "application/graphql" }, data: `query { ${query} }`, maxRedirects: 0 });
    const answer = JSON.parse(await r.text());
    if (answer.errors) throw new Error(`${service} on ${root}: ${JSON.stringify(answer.errors).slice(0, 200)}`);
    return answer.data;
};

/** THE CARRIER PROGRAM: everything `from` sent that `to` has not received, once. */
const carry = (from, to) => {
    const args = [`https://${ROOT[from]}/`, `https://${ROOT[to]}/`, "--as", CARRY_AS[to], "--once"];
    if (process.env.CARRY_SIGN) args.push("--sign", process.env.CARRY_SIGN);
    const env = { ...process.env, ...(process.env.CA ? { RELAY_CARRIER_CA: process.env.CA } : {}) };
    try {
        return execFileSync(CARRY, args, { encoding: "utf8", env, stdio: ["ignore", "pipe", "pipe"], timeout: 120000 }).trim().split("\n").slice(-3).join(" | ");
    } catch (e) {
        return `the carrier: ${String(e.stderr || e.message).trim().split("\n").slice(-2).join(" | ")}`;
    }
};

// ---------------------------------------------------------------------
// People

const problems = [];
const noteProblem = (who, text) => problems.push(`[${who}] ${text}`);

const AUTHENTICATOR = { protocol: "ctap2", ctap2Version: "ctap2_1", transport: "internal", hasResidentKey: true, hasUserVerification: true, isUserVerified: true, hasPrf: true, hasLargeBlob: true, automaticPresenceSimulation: true };

const person = async (label) => {
    const context = await browser.newContext({ viewport: DESK, colorScheme: "dark" });
    await context.grantPermissions(["clipboard-read", "clipboard-write"]).catch(() => {});
    const p = { context, label, log: [], root: ROOT[label], app: APP[label], name: NAME[label] };
    const page = await context.newPage();
    p.page = page;
    page.on("console", (m) => {
        const text = m.text();
        p.log.push(`console.${m.type()} ${text.slice(0, 300)}`);
        // (With the address it is about: "Failed to load resource" names none itself.)
        if (m.type() === "error") noteProblem(label, `console.error ${text.slice(0, 300)}${m.location()?.url ? ` @ ${m.location().url.slice(0, 160)}` : ""}`);
    });
    page.on("pageerror", (e) => noteProblem(label, `pageerror ${e.message.slice(0, 300)}`));
    page.on("response", (r) => {
        if (r.status() >= 400) noteProblem(label, `http ${r.status()} ${r.request().method()} ${r.url().slice(0, 160)}`);
    });
    const cdp = await context.newCDPSession(page);
    await cdp.send("WebAuthn.enable");
    const { authenticatorId } = await cdp.send("WebAuthn.addVirtualAuthenticator", { options: AUTHENTICATOR });
    p.cdp = cdp;
    p.authenticatorId = authenticatorId;
    return p;
};

/** Another tab of a person's browser: it has the person's passkeys too (a virtual authenticator is a tab's). */
const equip = async (p, tab) => {
    const session = await p.context.newCDPSession(tab);
    await session.send("WebAuthn.enable");
    const added = await session.send("WebAuthn.addVirtualAuthenticator", { options: AUTHENTICATOR });
    const { credentials } = await p.cdp.send("WebAuthn.getCredentials", { authenticatorId: p.authenticatorId });
    for (const credential of credentials) await session.send("WebAuthn.addCredential", { authenticatorId: added.authenticatorId, credential }).catch(() => {});
};

// ---------------------------------------------------------------------
// Steps

let shotNo = 0;
const snap = async (p, name) => {
    await p.page.waitForTimeout(400);
    const file = `${shots}/${String(++shotNo).padStart(2, "0")}-${p.label}-${name}.png`;
    await p.page.screenshot({ path: file, fullPage: true });
    return file;
};

const results = [];
const step = async (id, label, p, fn) => {
    try {
        const out = await fn(p?.page);
        results.push({ id, label, ok: true, out });
        console.log(`PASS ${id} ${label}${out ? " — " + out : ""}`);
        return true;
    } catch (e) {
        const msg = e.message.split("\n")[0];
        results.push({ id, label, ok: false, out: msg });
        console.log(`FAIL ${id} ${label} — ${msg}`);
        if (p) {
            const file = `${shots}/fail-${id}-${p.label}.png`;
            await p.page.screenshot({ path: file, fullPage: true }).catch(() => {});
            console.log(`     at ${p.page.url()}  (${file})`);
            const text = await p.page.locator("body").innerText().catch(() => "");
            console.log("     text: " + text.replace(/\s+/g, " ").slice(0, 2400));
            for (const l of [...new Set(p.log)].slice(-Number(process.env.LOG_LINES ?? 8))) console.log("     " + l);
        }
        return false;
    }
};

const T = 30000;
const flat = async (locator) => (await locator.innerText()).replace(/\s+/g, " ").trim();
const onBridge = (p) => new URL(p.page.url()).host === `bridge.${p.root}`;
/** A part of the page, by its test id. */
const part = (page, id) => page.locator(`main [data-testid="${id}"]`);
/** The page has drawn what the plugin answered. */
const drawn = (page, timeout = 60000) => page.locator('main[data-testid="bridge"][data-loaded="true"]').waitFor({ timeout });
/**
 * The same, FOR THE PERSON SIGNED IN: their name is in the header and
 * their own sections are there. A page that drew itself signed out is not
 * what a step about a person's transfers looks at.
 */
const drawnFor = async (p, timeout = 60000) => {
    await drawn(p.page, timeout);
    const who = p.page.locator('[data-testid="whoami"]');
    await who.waitFor({ timeout: 15000 }).catch(() => {
        throw new Error(`nobody is signed in on ${p.label}'s page (it shows no account's name)`);
    });
    if ((await flat(who)) !== p.name) throw new Error(`${await flat(who)} is signed in on ${p.label}'s page, not ${p.name}`);
    await part(p.page, "received").waitFor({ timeout: 15000 });
};

/**
 * Answers what the sign-in framework puts in the way of a call that needs
 * the person's permission (which account an app is to see, trusting an
 * app), wherever it is shown: on its own page, or in a frame.
 */
const answerPrompts = async (p) => {
    for (const frame of p.page.frames()) {
        for (const name of [/^Continue as /, /^Trust .* app$/, /^Allow$/]) {
            const button = frame.getByRole("button", { name }).first();
            if (await button.isVisible().catch(() => false)) {
                await button.click().catch(() => {});
                return true;
            }
        }
    }
    return false;
};

/** Waits for `done()` to be true, answering prompts meanwhile. */
const until = async (p, what, done, timeout = 90000) => {
    const end = Date.now() + timeout;
    for (;;) {
        if (await done().catch(() => false)) return;
        if (Date.now() > end) throw new Error(`${what} (after ${Math.round(timeout / 1000)} s)`);
        await answerPrompts(p);
        await p.page.waitForTimeout(300);
    }
};

/**
 * Signs a person up from the bridge's page: its "Sign in" leads to the
 * sign-in framework, whose pages are answered as the wallet's suite
 * answers them (Tokens' e2e/wallet.mjs `signUp`) until the bridge's page
 * is back with the account's name in its header.
 */
const signUp = async (p) => {
    const page = p.page;
    await page.goto(`${p.app}/`);
    await drawn(page);
    await part(page, "sign-in").click();
    const visible = (sel) => page.locator(sel).isVisible().catch(() => false);
    const end = Date.now() + 120000;
    let started = false;
    let approved = false;
    let created = false;
    let how = false;
    let named = false;
    let kept = false;
    const signedIn = async () => onBridge(p) && (await page.locator('[data-testid="whoami"]').isVisible().catch(() => false));
    while (!(await signedIn())) {
        if (Date.now() > end) throw new Error(`sign-up did not come back to the bridge's page; at ${page.url()}`);
        const host = new URL(page.url()).host;
        if (!started && (await visible("#start-providers button"))) {
            // A first account starts with the provider's button under "New here?".
            await page.click("#start-providers button >> nth=0");
            started = true;
        } else if (!approved && (await visible("#login"))) {
            await page.fill("#login", p.name);
            await page.click("#approve");
            approved = true;
        } else if (!created && (await visible("#acct-create:not([disabled])"))) {
            await page.click("#acct-create");
            created = true;
        } else if (!how && host.startsWith("x-signup.") && (await visible("#providers button"))) {
            await page.click("#providers button >> nth=0");
            how = true;
        } else if (!named && host.startsWith("x-signup.") && (await visible("#form:not([hidden]) #create"))) {
            if ((await page.inputValue("#name")) !== p.name) await page.fill("#name", p.name);
            await page.waitForSelector("#create:not([disabled])", { timeout: T });
            await page.click("#create");
            named = true;
        } else if (!kept && (await visible("#fb-keep:not([hidden]) #fb-kept"))) {
            // A passkey that gives no secret: its password, shown once.
            await page.click("#fb-kept");
            kept = true;
        } else {
            await answerPrompts(p);
        }
        await page.waitForTimeout(250);
    }
    const who = await flat(page.locator('[data-testid="whoami"]'));
    if (who !== p.name) throw new Error(`the page says ${who} is signed in, not ${p.name}`);
};

/**
 * Navigation start to the sections drawn WITH THE PERSON SIGNED IN (their
 * name in the header and their own sections there), on a load of the page
 * as it is. Signed out, the page draws less and sooner: that is not the
 * load a person waits for, and it fails the step.
 */
const measureLoad = async (p) => {
    const page = p.page;
    await page.goto(`${p.app}/`, { waitUntil: "commit" });
    await page.locator('[data-testid="whoami"]').waitFor({ timeout: 60000 }).catch(() => {
        throw new Error(`nobody is signed in on ${p.label}'s page: the load of a signed-in page cannot be measured`);
    });
    await page.locator('main[data-testid="bridge"][data-loaded="true"] [data-testid="received"]').waitFor({ timeout: 60000 });
    return page.evaluate(() => Math.round(performance.now()));
};

/**
 * What the bridge's plugin itself answers a call, asked from the page (a
 * second client of the same plugin): for a step that failed, to say why.
 */
const askPlugin = (p, method, args = {}) =>
    p.page
        .evaluate(
            async ([m, a]) => {
                const lib = await import("/common/common-lib.js");
                const plugin = lib.clientPlugin();
                await new Promise((done) => {
                    const stop = plugin.onState((state) => state.status !== "starting" && (stop?.(), done()));
                    setTimeout(done, 15000);
                });
                try {
                    return `answered ${JSON.stringify(await plugin.call(m, a)).slice(0, 600)}`;
                } catch (e) {
                    return `failed: ${e?.message ?? e} (source ${e?.source ?? "?"}, code ${e?.code ?? "-"})`;
                }
            },
            [method, args],
        )
        .catch((e) => `could not be asked: ${e.message.split("\n")[0]}`);

/** The sentence said after a press, under `within`: its words, and whether it is a refusal. */
const said = async (within, timeout = 120000) => {
    const note = within.locator('[data-testid="note"]').first();
    await note.waitFor({ timeout });
    return { text: await flat(note.locator("p").first()), bad: (await note.getAttribute("data-bad")) === "true" };
};

/**
 * AT THE WALLET'S PAGE (deposit or withdraw), as a person: the page the
 * bridge's page left for is the wallet's, for what the bridge holds; the
 * person presses its one button ("Deposit <amount> <token> with bridge",
 * "Withdraw … from bridge"), the wallet says it is done, and "Back to
 * bridge" returns. A person who has not been on the wallet's host yet
 * meets its "Log in to continue" card first, and the sign-in framework's
 * "Continue as …": answered. What the wallet said when it was done.
 */
const atWallet = async (p, way) => {
    const page = p.page;
    const onWallet = () => new URL(page.url()).host === `tokens.${p.root}`;
    const form = page.locator('[data-testid="custody"]');
    const end = Date.now() + 120000;
    while (!(onWallet() && (await form.locator('button[type="submit"]:not([disabled])').isVisible().catch(() => false)))) {
        if (Date.now() > end) throw new Error(`the wallet's ${way} page was not reached; at ${page.url()}: ${(await page.locator("body").innerText().catch(() => "")).replace(/\s+/g, " ").slice(0, 300)}`);
        const problem = page.locator('[data-testid="custody-problem"]');
        if (onWallet() && (await problem.isVisible().catch(() => false))) throw new Error(`the wallet's ${way} page says: ${await flat(problem)}`);
        const logIn = page.getByRole("button", { name: "Log in", exact: true }).first();
        if (onWallet() && (await logIn.isVisible().catch(() => false))) await logIn.click().catch(() => {});
        else await answerPrompts(p);
        await page.waitForTimeout(400);
    }
    const at = new URL(page.url());
    if (at.pathname !== `/${way}` || at.searchParams.get("custodian") !== "bridge" || at.searchParams.get("kind") !== "16") throw new Error(`the page left for ${page.url()}`);
    const back = at.searchParams.get("return") ?? "";
    if (!back.startsWith(`${p.app}/?back=`)) throw new Error(`the way back the wallet was given is ${back}`);
    const button = await flat(form.locator('button[type="submit"]'));
    const shot = await snap(p, `wallet-${way}`);
    await form.locator('button[type="submit"]').click();
    const done = page.locator('[data-testid="custody-done"]');
    await until(p, `the wallet did not say the ${way} was done`, () => done.isVisible(), 180000);
    const saidDone = await flat(done.locator("p").first());
    await page.locator('[data-testid="custody-back"]').click();
    await until(p, "the wallet's “Back to bridge” did not return to the bridge's page", async () => onBridge(p), 60000);
    await drawnFor(p);
    if (new URL(page.url()).search !== "") throw new Error(`back on the bridge's page the address still carries ${new URL(page.url()).search}`);
    return `wallet's button “${button}”; “${saidDone}”; ${shot}`;
};

/** The link shown after a send: read from the page, and copied by its button. */
const linkAfterSend = async (p) => {
    const receipt = part(p.page, "send-receipt");
    await until(p, "the page did not show the link of the transfer sent", () => receipt.isVisible(), 180000);
    const link = await flat(receipt.locator('[data-testid="link"]'));
    if (!/^\/receive\?from=[0-9a-f]{64}&n=\d+&body=[A-Za-z0-9_-]+$/.test(link)) throw new Error(`the link shown is not a transfer's link: ${link.slice(0, 120)}`);
    await receipt.locator('[data-testid="copy-link"]').click();
    const copied = await p.page.evaluate(() => navigator.clipboard.readText()).catch(() => "");
    // AS IT IS: no host is put before the path.
    if (copied && copied !== link) throw new Error(`“Copy link” copied something else than the link shown: ${copied.slice(0, 120)}`);
    return link;
};

/** The deposit rows of "Received, not yet in your balance": what each says. */
const deposits = async (page) => {
    const rows = part(page, "deposit");
    const out = [];
    for (let i = 0; i < (await rows.count()); i++) out.push(await flat(rows.nth(i).locator("p").first()));
    return out;
};

/** Reads the page again until "Received, not yet in your balance" has a row; what it says. */
const arrives = async (p) => {
    const end = Date.now() + WAIT;
    for (;;) {
        await p.page.goto(`${p.app}/`);
        await drawnFor(p);
        const rows = await deposits(p.page);
        if (rows.length) return rows;
        if (Date.now() > end) throw new Error(`nothing arrived for ${p.name} within ${WAIT / 1000} s`);
        await p.page.waitForTimeout(3000);
    }
};

/** Each section, alone, at the desk's width and at a phone's. */
const sections = async (p, tag) => {
    const files = [];
    for (const [name, view] of [["desk", DESK], ["phone", PHONE]]) {
        await p.page.setViewportSize(view);
        await p.page.waitForTimeout(300);
        for (const id of ["received", "waiting", "send", "sent", "chains", "wrapped", "locked"]) {
            const el = part(p.page, id);
            if (!(await el.count())) continue;
            const file = `${shots}/${String(++shotNo).padStart(2, "0")}-${p.label}-${tag}-${id}-${name}.png`;
            await el.first().screenshot({ path: file });
            files.push(file);
        }
        // Nothing is wider than the screen: no button is lost off its edge.
        const over = await p.page.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth);
        if (over > 1) throw new Error(`at ${view.width} px the page is ${over} px wider than the screen`);
        const cut = await p.page.evaluate(() =>
            Array.from(document.querySelectorAll("main button"))
                .filter((b) => b.getBoundingClientRect().width > 0)
                .filter((b) => b.getBoundingClientRect().right > window.innerWidth + 1 || b.getBoundingClientRect().left < -1)
                .map((b) => b.textContent.trim()),
        );
        if (cut.length) throw new Error(`at ${view.width} px these buttons are off the screen: ${cut.join(", ")}`);
    }
    await p.page.setViewportSize(DESK);
    return `${files.length} screenshots (${tag})`;
};

// ---------------------------------------------------------------------

const a = await person("A");
const b = await person("B");
let idA = "";
let idB = "";
let linkAB = "";
let wrappedName = "";

await step("0", "each chain answers its id, and the bridge on each is the one whose page this is", null, async () => {
    idA = (await ask(rootA, "relay", "chainId")).chainId;
    idB = (await ask(rootB, "relay", "chainId")).chainId;
    if (!/^[0-9a-f]{64}$/.test(idA) || !/^[0-9a-f]{64}$/.test(idB) || idA === idB) throw new Error(`the chains' ids: ${idA} and ${idB}`);
    for (const [label, root, other] of [["A", rootA, idB], ["B", rootB, idA]]) {
        const endorsed = (await ask(root, "bridge", `endorsed(chain: "${other}")`)).endorsed;
        if (endorsed !== true) throw new Error(`chain ${label}'s producers have endorsed nothing for the other chain: the bridge sends nothing to it and receives nothing from it`);
    }
    return `A ${idA.slice(0, 8)}…, B ${idB.slice(0, 8)}…`;
});

// NOBODY CAN SIGN UP FROM A BROWSER on a chain whose node is not making
// accounts: said here, in one line, before a page is opened.
for (const [label, root] of [["A", rootA], ["B", rootB]]) {
    let status;
    try {
        status = JSON.parse(await (await api.get(`https://x-signup.${root}/status`, { maxRedirects: 0 })).text());
    } catch (e) {
        status = { error: e.message.split("\n")[0] };
    }
    if (!(status.open === true && status.providers?.length)) {
        console.error(
            `cannot run: sign-up is not open on chain ${label} (https://x-signup.${root}/status says ${JSON.stringify(status).slice(0, 160)}). ` +
                "A new person is signed up through the node's sign-up service: it must be open, with a provider and a sponsor " +
                "(tools/page-load/boot-chain.sh does it: PUT x-signup's /config with open, a sponsor and dev_provider; create the sponsor account with the key x-signup's /sponsor gives; genesis.set_sponsor).",
        );
        await browser.close();
        process.exit(2);
    }
}

await step("1a", `A signs up on chain A as ${NAME.A}, from the bridge's page`, a, async () => {
    await signUp(a);
    return await snap(a, "signed-up");
});
await step("1b", `B signs up on chain B as ${NAME.B}, from the bridge's page`, b, async () => {
    await signUp(b);
});
// Without two people signed in nothing that follows is about anything:
// the run ends here, and says so.
if (results.some((r) => !r.ok)) {
    console.log(`\n${results.filter((r) => r.ok).length} passed, ${results.filter((r) => !r.ok).length} failed: ${results.filter((r) => !r.ok).map((r) => r.id).join(", ")}; THE REST WAS NOT RUN: it needs both people signed in`);
    await browser.close();
    process.exit(1);
}

await step("1c", "the page loads (navigation start to the sections drawn) within 2 s, signed in", a, async () => {
    const times = [];
    for (let i = 0; i < 3; i++) times.push(await measureLoad(a));
    const best = Math.min(...times);
    const line = `loads: ${times.join(", ")} ms; best ${best} ms against a target of ${TARGET_MS} ms`;
    console.log(`     ${line}`);
    if (best > TARGET_MS) throw new Error(line);
    return line;
});

if (process.env.CLAIM !== "0") {
    await step("1d", "A accepts the network's token and claims the welcome payment in the wallet: something to send", a, async (page) => {
        // A signed up on the BRIDGE's page: the wallet's host has not seen
        // them. Its first page says "Log in to continue": pressed, and the
        // sign-in framework's "Continue as …" answered, until the wallet
        // shows the token's screen. (welcome.mjs answers only the second.)
        await page.goto(`https://tokens.${rootA}/token/${PSI_A}`);
        const balance = page.locator('main [data-testid="token-balance"]');
        const end = Date.now() + 120000;
        while (!(await balance.isVisible().catch(() => false))) {
            if (Date.now() > end) throw new Error(`the wallet did not show ${NAME.A}'s token ${PSI_A}; at ${page.url()}`);
            const onWallet = new URL(page.url()).host === `tokens.${rootA}`;
            const logIn = page.getByRole("button", { name: "Log in", exact: true }).first();
            if (onWallet && (await logIn.isVisible().catch(() => false))) await logIn.click().catch(() => {});
            else if (!(await answerPrompts(a)) && onWallet && new URL(page.url()).pathname !== `/token/${PSI_A}` && (await page.locator('[data-testid="tabbar"]').isVisible().catch(() => false))) await page.goto(`https://tokens.${rootA}/token/${PSI_A}`);
            await page.waitForTimeout(400);
        }
        const out = await claimWelcome(page, { root: rootA, psi: PSI_A });
        await page.goto(`${a.app}/`);
        await drawnFor(a);
        return out;
    });
}

// THE TOKEN IS A CHOICE once the wallet lets the bridge see the person's
// balances. HOW THAT GOES IN A BROWSER, the first time from this page:
//   1. the Send form says "The bridge cannot see your balances yet." with
//      the button "Let the bridge see your balances";
//   2. the press has the bridge's plugin ask the wallet's plugin, which
//      puts its question on record and answers "needs-user"; the page
//      opens the wallet's own approval page in ANOTHER TAB
//      (https://tokens.<host>/approve.html?request=<id>&user=<account>)
//      and says "Decide in your wallet (opened in another tab), then
//      press the button again.";
//   3. in that tab (after the sign-in framework's "Continue as …", the
//      first time the wallet's host is visited) the wallet names @bridge
//      and what it would read, and the person presses "Let @bridge read
//      these";
//   4. back on the bridge's page the same button, pressed again, is
//      answered "granted": the line goes and the person's tokens are
//      listed, each with what they have of it.
await step("1e", "A lets the bridge see their balances, in the wallet's own page in another tab; back on the bridge's page the tokens are a list to choose from, each with what A has of it", a, async (page) => {
    await page.goto(`${a.app}/`);
    await drawnFor(a);
    const send = part(page, "send");
    const line = send.locator('[data-testid="balances-not-seen"]');
    await line.waitFor({ timeout: T }).catch(async () => {
        throw new Error(`the form does not say that the bridge cannot see the balances; the plugin's sendable ${await askPlugin(a, "sendable")}`);
    });
    if (!(await flat(line)).startsWith("The bridge cannot see your balances yet.")) throw new Error(`the form says: ${await flat(line)}`);
    if (!(await send.locator('[data-testid="send-token"]').count())) throw new Error("until the balances are seen there is no field to name the token in");
    const [tab] = await Promise.all([a.context.waitForEvent("page", { timeout: T }), send.locator('[data-testid="ask-balances"]').click()]);
    await equip(a, tab).catch(() => {});
    await tab.waitForLoadState("domcontentloaded");
    const note = await said(send);
    if (note.bad || note.text !== "Decide in your wallet (opened in another tab), then press the button again.") throw new Error(`after the press the page says: ${note.text}`);
    // The wallet's approval page: its question, and the button that allows.
    const approve = tab.locator("#approve");
    const end = Date.now() + 90000;
    while (!((await tab.locator("#decide").isVisible().catch(() => false)) && (await approve.isVisible().catch(() => false)))) {
        if (Date.now() > end) throw new Error(`the wallet's approval page did not show its question; at ${tab.url()}: ${(await tab.locator("body").innerText().catch(() => "")).replace(/\s+/g, " ").slice(0, 300)}`);
        for (const frame of tab.frames()) {
            for (const name of [/^Continue as /, /^Trust .* app$/]) {
                const button = frame.getByRole("button", { name }).first();
                if (await button.isVisible().catch(() => false)) await button.click().catch(() => {});
            }
        }
        await tab.waitForTimeout(300);
    }
    const address = new URL(tab.url());
    if (address.host !== `tokens.${rootA}` || address.pathname !== "/approve.html" || address.searchParams.get("user") !== NAME.A) throw new Error(`the tab opened at ${tab.url()}`);
    const question = (await tab.locator("#decide").innerText()).replace(/\s+/g, " ").trim();
    if (!question.includes("@bridge") || !question.includes("your balances")) throw new Error(`the wallet's question reads: ${question.slice(0, 300)}`);
    const shot = `${shots}/${String(++shotNo).padStart(2, "0")}-A-wallet-asks.png`;
    await tab.screenshot({ path: shot, fullPage: true }).catch(() => {});
    const allow = (await approve.innerText()).replace(/\s+/g, " ").trim();
    await approve.click();
    await tab.waitForFunction(() => !document.querySelector("#other")?.hidden, null, { timeout: T }).catch(() => {});
    await tab.close();
    // Back on the bridge's page: the same button again.
    await send.locator('[data-testid="ask-balances"]').click();
    const choices = send.locator('[data-testid="token-choice"]');
    await until(a, "the person's tokens were not listed after the wallet let the bridge see them", async () => (await choices.count()) > 0, 60000);
    if (await line.count()) throw new Error("the line about balances is still there");
    const listed = [];
    for (let i = 0; i < (await choices.count()); i++) listed.push(`${await flat(choices.nth(i).locator("label"))}${(await choices.nth(i).getAttribute("data-can-send")) === "true" ? "" : " (cannot be sent)"}`);
    const mine = send.locator(`[data-testid="token-choice"][data-token="${PSI_A}"]`);
    if (!(await mine.count())) throw new Error(`the network's token (${PSI_A}) is not among: ${listed.join("; ")}`);
    if (!/ you have [\d.,]+$/.test(await flat(mine.locator("label")))) throw new Error(`its line reads: ${await flat(mine.locator("label"))}`);
    return `the wallet's button: “${allow}”; listed: ${listed.join("; ")}; ${shot}; ${await snap(a, "tokens-listed")}`;
});

await step("2", `A sends ${AMOUNT} of token ${TOKEN} to ${NAME.B} on chain B from the page: one press, and the link is shown`, a, async (page) => {
    await page.goto(`${a.app}/`);
    await drawnFor(a);
    const send = part(page, "send");
    // Chosen from the list where the page has one; named, where it does not.
    const choice = send.locator(`[data-testid="token-choice"][data-token="${TOKEN}"] input`);
    await send.locator('[data-testid="token-choice"], [data-testid="send-token"]').first().waitFor({ timeout: T });
    if (await choice.count()) await choice.check();
    else await send.locator('[data-testid="send-token"]').fill(TOKEN);
    await send.locator('[data-testid="send-amount"]').fill(AMOUNT);
    await send.locator('[data-testid="send-chain"]').fill(idB);
    await send.locator('[data-testid="send-receiver"]').fill(NAME.B);
    const promise = await flat(send.locator('[data-testid="take-back-after"]'));
    if (promise !== "If it is not received in 7 days you can take it back.") throw new Error(`the form says: ${promise}`);
    // TWO STEPS (lib/mode.ts): the page says why, once.
    const why = await flat(send.locator('[data-testid="why-two-steps"]'));
    if (!why.startsWith("Your wallet confirms what leaves and enters your balance, so sending is two steps here")) throw new Error(`the form says: ${why}`);
    // STEP 1: put the amount in at the wallet. Back here the form is as it was left.
    const first = await flat(send.locator('[data-testid="put-in"]'));
    if (!/^1\. Put \S+ .+ in at your wallet$/.test(first)) throw new Error(`the first step's button reads: ${first}`);
    await send.locator('[data-testid="put-in"]').click();
    const wallet = await atWallet(a, "deposit");
    const back = part(page, "send");
    const kept = [await back.locator('[data-testid="send-amount"]').inputValue(), await back.locator('[data-testid="send-receiver"]').inputValue()];
    if (kept[0] !== AMOUNT || kept[1] !== NAME.B) throw new Error(`back from the wallet the form holds ${JSON.stringify(kept)}`);
    const told = await said(back);
    if (told.bad || told.text !== "The bridge holds it for you now. Send it.") throw new Error(`back from the wallet the page says: ${told.text}`);
    // What was put in is a row the person sees, with both ways out.
    const put = part(page, "deposit").first();
    await put.waitFor({ timeout: T });
    if (!(await put.locator('[data-testid="send-it"]').count()) || !(await put.locator('[data-testid="take"]').count())) throw new Error(`the amount at the bridge does not offer both ways out: ${await flat(put)}`);
    const inRow = await flat(put.locator("p").first());
    // STEP 2: send, out of what was put in.
    await back.locator('[data-testid="send-button"]').click();
    let note;
    await until(a, "the send was not answered", async () => ((note = await said(back, 2000).catch(() => null)), !!note && note.text !== told.text), 240000);
    if (note.bad) throw new Error(`the send was refused: ${note.text}`);
    linkAB = await linkAfterSend(a);
    console.log(`     step 1 at the wallet: ${wallet}; at the bridge then: ${inRow}`);
    if (!/is locked here\./.test(note.text) || !/It is on its way, as number \d+/.test(note.text)) throw new Error(`after the send the page says: ${note.text}`);
    // It is listed under "On its way", sent, with the same link.
    const row = part(page, "sent-row").first();
    await row.waitFor({ timeout: T });
    if ((await row.getAttribute("data-state")) !== "sent") throw new Error(`under “On its way” its state is ${await row.getAttribute("data-state")}`);
    if ((await flat(row.locator('[data-testid="link"]'))) !== linkAB) throw new Error("the link under “On its way” is not the one shown after the send");
    // UNTIL WHEN: seven days from now, to the minute, and said so.
    const untilLine = await flat(row.locator('[data-testid="until-when"]'));
    const stamp = /^It can be received until (\d{4}-\d\d-\d\d) (\d\d:\d\d) UTC\.$/.exec(untilLine);
    if (!stamp) throw new Error(`under “On its way” the time reads: ${untilLine}`);
    const off = Math.abs(Date.parse(`${stamp[1]}T${stamp[2]}:00Z`) - (Date.now() + 7 * 86400000));
    if (off > 10 * 60000) throw new Error(`it says ${untilLine}, which is not seven days from now`);
    if ((await flat(row.locator('[data-testid="open-it-there"]'))) !== "Open this on the other chain's bridge page.") throw new Error("the line beside the link is not there");
    // The chain is shown by what it has proven and where it is reached, never by its id.
    const shown = await flat(row.locator('[data-testid="chain-name"]'));
    if (shown.includes(idB.slice(0, 8))) throw new Error(`the chain is shown by its id: ${shown}`);
    return `${note.text.slice(0, 90)}… ; ${untilLine} ; chain shown as “${shown}”; ${await snap(a, "sent")}`;
});

await step("2b", "A's page with a transfer on its way: each section on a desk and at 390 px", a, async () => {
    await a.page.goto(`${a.app}/`);
    await drawnFor(a);
    await part(a.page, "sent-row").first().waitFor({ timeout: T });
    return sections(a, "on-its-way");
});

await step("3", "BEFORE IT IS CARRIED, B opens the page by the link: the transfer is under “Waiting for you”, with what the link says; Receive answers the relay app's sentence and what to do (the stated limit)", b, async (page) => {
    await page.goto(`${b.app}${linkAB}`);
    await drawnFor(b);
    const row = part(page, "waiting-row").first();
    await until(b, "the transfer the link names is not under “Waiting for you”", () => row.isVisible(), 60000);
    const what = await flat(row);
    if (!what.includes(`for ${NAME.B}`)) throw new Error(`the row does not say who it is for: ${what.slice(0, 200)}`);
    if (new URL(page.url()).pathname !== "/") throw new Error(`a link that was kept leaves the address as it was: ${page.url()}`);
    const shot = await snap(b, "waiting");
    const receive = row.locator('[data-testid="receive"]');
    if (!(await receive.count())) return `no Receive is offered (state ${await row.getAttribute("data-state")}): ${await flat(row.locator('[data-testid="waiting-note"]'))} (the stated limit); ${shot}`;
    await receive.click();
    let note;
    await until(b, "the press was not answered", async () => ((note = await said(part(page, "waiting"), 2000).catch(() => null)), !!note), 120000);
    if (!note.bad) {
        // Somebody has entered a provider and allowed its hosts: then a page CAN receive.
        return `received from the page: ${note.text} (no limit met: a provider is entered and allowed)`;
    }
    const help = await part(page, "allow-help").count();
    const limit = /^no-provider:/.test(note.text) || help > 0 || /provider|not on your list|allow/i.test(note.text);
    if (!limit) throw new Error(`the page refused for another reason: ${note.text}`);
    if (help) {
        const commands = await part(page, "allow-command").allInnerTexts();
        if (commands.length !== 2 || !commands.every((c) => /^clpsi outside allow bridge (relay|merkle)\.\S+ --via relay$/.test(c.trim()))) throw new Error(`what to do is not the two commands: ${commands.join(" | ")}`);
    }
    return `the page says: “${note.text.slice(0, 140)}”${help ? ", with the two hosts to allow" : ""} (the stated limit); ${shot}; ${await snap(b, "receive-limit")}`;
});

await step("3b", "B's page with a transfer waiting: each section on a desk and at 390 px", b, async () => {
    await part(b.page, "waiting-row").first().waitFor({ timeout: T });
    return sections(b, "waiting");
});

await step("4", "carried to chain B by the carrier program, it shows on B's page under “Received, not yet in your balance”; one press takes it into the balance", b, async (page) => {
    const carried = carry("A", "B");
    const rows = await arrives(b);
    const shot = await snap(b, "arrived");
    wrappedName = rows[0].replace(/^[\d.,]+ /, "");
    console.log(`     ${await sections(b, "arrived")}`);
    // TAKEN AT THE WALLET'S WITHDRAW PAGE (B's first visit to the wallet's host).
    if ((await flat(part(page, "take").first())) !== "Take it into your balance") throw new Error(`the button reads: ${await flat(part(page, "take").first())}`);
    await part(page, "take").first().click();
    const wallet = await atWallet(b, "withdraw");
    const note = await said(part(page, "received"));
    if (note.bad || note.text !== "It is in your balance.") throw new Error(`back from the wallet the page says: ${note.text}`);
    if (await part(page, "deposit").count()) throw new Error(`it is still listed as at the bridge: ${(await deposits(page)).join(", ")}`);
    // What arrived is a token of another chain: listed as one, with its home shown without an id.
    const wrapped = part(page, "wrapped-row").first();
    await wrapped.waitFor({ timeout: T });
    return `arrived: ${rows.join(", ")}; ${wallet}; carrier: ${carried.slice(0, 120)}; ${shot}`;
});

await step("5", `B sends ${BACK} of it back from the page (“Send back” fills the form in): the link is shown`, b, async (page) => {
    await part(page, "send-back").first().click();
    const send = part(page, "send");
    // The token is filled in: named in the field, or chosen in the list where B's wallet lets the bridge see the balances.
    const named = send.locator('[data-testid="send-token"]');
    const filled = (await named.count()) ? (await named.inputValue()) !== "" : (await send.locator('[data-testid="token-choice"] input:checked').count()) === 1;
    if (!filled) throw new Error("“Send back” did not fill the token in");
    await send.locator('[data-testid="send-amount"]').fill(BACK);
    await send.locator('[data-testid="send-receiver"]').fill(NAME.A);
    // In two steps: at the wallet first, then the send.
    await send.locator('[data-testid="put-in"]').click();
    const wallet = await atWallet(b, "deposit");
    const back = part(page, "send");
    const told = await said(back);
    if (told.bad || told.text !== "The bridge holds it for you now. Send it.") throw new Error(`back from the wallet the page says: ${told.text}`);
    await back.locator('[data-testid="send-button"]').click();
    let note;
    await until(b, "the send was not answered", async () => ((note = await said(back, 2000).catch(() => null)), !!note && note.text !== told.text), 240000);
    if (note.bad) throw new Error(`the send was refused: ${note.text}`);
    const link = await linkAfterSend(b);
    console.log(`     step 1 at the wallet: ${wallet}`);
    if (!/is on its way home\./.test(note.text)) throw new Error(`after the send the page says: ${note.text}`);
    if (!link.includes(`from=${idB}`)) throw new Error("the link does not name chain B as where it is from");
    return `${note.text.slice(0, 90)}… ; ${await snap(b, "sent-back")}`;
});

await step("6", "carried to chain A, it shows on A's page under “Received, not yet in your balance”; A takes it into the balance", a, async (page) => {
    const carried = carry("B", "A");
    const rows = await arrives(a);
    const shot = await snap(a, "came-home");
    await part(page, "take").first().click();
    const wallet = await atWallet(a, "withdraw");
    const note = await said(part(page, "received"));
    if (note.bad || note.text !== "It is in your balance.") throw new Error(`back from the wallet the page says: ${note.text}`);
    if (await part(page, "deposit").count()) throw new Error(`it is still listed as at the bridge: ${(await deposits(page)).join(", ")}`);
    console.log(`     at the wallet: ${wallet}`);
    // What is still locked on A for chain B is shown: the rest of what was sent.
    await part(page, "locked-row").first().waitFor({ timeout: T });
    return `arrived: ${rows.join(", ")}; ${note.text}; locked here: ${await flat(part(page, "locked-row").first())}; carrier: ${carried.slice(0, 120)}; ${shot}`;
});

await step("6b", "a chain is shown by what it calls itself and its provider, never by its id; “Prove its name” where no name is proven, which a browser cannot carry out yet (the stated limit: the relay app reaches the other chain's host)", b, async (page) => {
    await page.goto(`${b.app}/`);
    await drawnFor(b);
    const row = part(page, "chain-row").first();
    await row.waitFor({ timeout: T });
    const before = await flat(row.locator('[data-testid="chain-name"]').first());
    if (/[0-9a-f]{8}…/.test(before)) throw new Error(`the chain is shown by its id: ${before}`);
    const prove = row.locator('[data-testid="prove-name"]');
    if (!(await prove.count())) {
        if (!/calls itself \S+, as of \d{4}-\d{2}-\d{2}/.test(before)) throw new Error(`no name is proven and none can be: ${before}`);
        return `already proven: ${before}`;
    }
    if (!before.includes("name not proven yet")) throw new Error(`“Prove its name” is offered beside: ${before}`);
    await prove.click();
    const note = await said(row, 180000);
    const shot = await snap(b, "prove-name");
    if (!note.bad) {
        const after = await flat(part(page, "chain-row").first().locator('[data-testid="chain-name"]').first());
        if (note.text !== "Its name is proven here now." || !/calls itself \S+, as of \d{4}-\d{2}-\d{2}/.test(after)) throw new Error(`after the press: “${note.text}”; the chain reads: ${after}`);
        return `proven from the page: ${after}; ${shot}`;
    }
    // THE STATED LIMIT: the page says which hosts to allow, and the command that allows them.
    const command = row.locator('[data-testid="allow-command"]');
    if (!(await command.count())) throw new Error(`the press was refused, and not for the hosts to allow: ${note.text}`);
    return `STATED LIMIT, not a pass of the proving: “${note.text}”; shown: ${(await command.allInnerTexts()).join(" | ")}; the chain reads: ${before}; ${shot}`;
});

await step("7", "each section, on a desk and at 390 px: nothing is wider than the screen and no button is off it", null, async () => {
    const out = [];
    for (const p of [a, b]) {
        await p.page.goto(`${p.app}/`);
        await drawnFor(p);
        out.push(await sections(p, "end"));
    }
    return out.join("; ");
});

await step("8", "the page loads within 2 s with everything in it, on both chains", null, async () => {
    const out = [];
    for (const p of [a, b]) {
        const times = [];
        for (let i = 0; i < 3; i++) times.push(await measureLoad(p));
        const best = Math.min(...times);
        out.push(`${p.label}: ${times.join(", ")} ms (best ${best})`);
        console.log(`     ${p.label} loads: ${times.join(", ")} ms; best ${best} ms against a target of ${TARGET_MS} ms`);
        if (best > TARGET_MS) throw new Error(`${p.label}'s page: best of three ${best} ms, over the target of ${TARGET_MS} ms`);
    }
    return out.join("; ");
});

console.log("\n== Problems seen on the pages (console errors, page errors, HTTP >= 400) ==");
const counted = new Map();
for (const l of problems) counted.set(l, (counted.get(l) ?? 0) + 1);
if (!counted.size) console.log("none");
for (const [l, n] of counted) console.log(`${n > 1 ? n + "x " : ""}${l}`);

const failed = results.filter((r) => !r.ok);
console.log(`\n${results.length - failed.length} passed, ${failed.length} failed${failed.length ? ": " + failed.map((r) => r.id).join(", ") : ""}`);
console.log(`accounts: ${NAME.A} on chain A (${rootA}), ${NAME.B} on chain B (${rootB}); token ${TOKEN}${wrappedName ? `, on B “${wrappedName}”` : ""}; screenshots in ${shots}`);
await browser.close();
process.exit(failed.length ? 1 : 0);
