// A token's terms page end to end (TERMS-PAGE.md; gofractally/psibase#2404,
// decision 33), in Chromium with a virtual passkey, against a running
// node: every issuer serves its token's terms at
//
//   https://<issuer>.<network>/token/<name or number>/terms
//
// with the contract in words and Accept and Reject. One person signs up
// by way of the page itself and goes through it on the network token's
// issuer (`psi`), and, where the test package TestIssuers is installed
// and its tokens made (issuers.mjs, beside this file), on two example
// issuers with powers. Every step asserts what the page SHOWS and prints
// PASS or FAIL; console errors, page errors and HTTP >= 400 are listed at
// the end, and a content-policy violation fails the run.
//
//   PLAYWRIGHT_CORE=<dir holding node_modules/playwright-core> \
//   PSIBASE_HOST=<host> PSIBASE=<build>/rust/release/psibase CHAIN_DIR=<chain dir> \
//   node terms.mjs <port> [name]
//
// Environment:
//   SHOTS   where screenshots go (default /tmp/tokens-terms-shots)
//   CHROME  the browser to run (default: Chrome for Testing 1255)
//
// The steps:
//   T1  a visitor who is not signed in is sent through the normal sign-in;
//       the sign-up ends at Home, which does not open an issuer's page
//       (not an app) and links to it for a tab of its own
//   T2  the page shows the token's terms in words (the six rights, the
//       supply, the issuer's own text), and the token's number
//   T3  where the account stands: not known until the user lets the page
//       ask the wallet; then "has accepted" (the sign-up accepted the
//       network's token and took the gift: 100 of its own, as the wallet
//       shows, and nothing waits); after that the standing is read as the
//       page loads
//   T4  Reject (an account that has accepted): nobody can send it the
//       token; the wallet says the same; Accept takes it again
//   T5  a return address is shown as a link and never followed; one that
//       is not an app's https address on this network is not shown
//   T6  the wallet links to the terms address where it names the issuer
//   T7  (TestIssuers) an issuer with powers: the page says so; Reject by an
//       account that has not accepted sends nothing and says so; Accept
//       accepts the token, and the wallet has it
//   T8  (TestIssuers) another issuer's token: "not this issuer's token",
//       with a link that leads to the right issuer's page
import fs from "node:fs";
import { createRequire } from "node:module";
import os from "node:os";
import path from "node:path";

import { carryOn } from "../../../Supervisor/ui/e2e/signup-steps.mjs";
import { appIn } from "../../../Home/ui/e2e/in-home.mjs";
import { findCli } from "./chain-cli.mjs";
import { act, heldFor, rowFigureIs } from "./groups.mjs";
import { NETWORK_TOKEN, NETWORK_TOKEN_ISSUER, NETWORK_TOKEN_NAME, WELCOME } from "./welcome.mjs";

const pwHome = process.env.PLAYWRIGHT_CORE ?? path.join(os.homedir(), "psibase-page-load/tools/page-load");
const { chromium } = createRequire(path.join(pwHome, "package.json"))("playwright-core");

const rand = () => Array.from({ length: 6 }, () => String.fromCharCode(97 + Math.floor(Math.random() * 26))).join("");
// The chain under test is named by whoever runs this: there is no default
// port, so that a script run without one never reaches a chain it was not
// meant for.
const port = process.argv[2];
if (!/^\d+$/.test(port ?? "")) {
    console.error("usage: the first argument is the port of the chain under test (there is no default)");
    process.exit(2);
}
const A = process.argv[3] ?? `tta${rand()}`;
const root = `${process.env.PSIBASE_HOST ?? "psibase.localhost"}:${port}`;
const cli = findCli(port);
const site = (app) => `https://${app}.${root}`;
const GENESIS = NETWORK_TOKEN_ISSUER;
const termsOf = (issuer, token) => `${site(issuer)}/token/${token}/terms`;
const shots = process.env.SHOTS ?? "/tmp/tokens-terms-shots";
fs.mkdirSync(shots, { recursive: true });
const exe =
    process.env.CHROME ??
    path.join(os.homedir(), "Library/Caches/ms-playwright/chromium-1255/chrome-mac-arm64", "Google Chrome for Testing.app/Contents/MacOS/Google Chrome for Testing");
const browser = await chromium.launch({ executablePath: exe, headless: true });

// ---------------------------------------------------------------------
// The person

const problems = [];
const policy = [];
const context = await browser.newContext({ viewport: { width: 1280, height: 1000 }, colorScheme: "dark" });
// (The person's page and device. A sign-up ends in the vault's window, which is the person's page from then on and
// has the device: signUpToHome sets them anew.)
let page = await context.newPage();
const log = [];
const listen = (page) => {
    page.on("console", (m) => {
        const text = m.text();
        log.push(`console.${m.type()} ${text.slice(0, 300)}`);
        if (/Content Security Policy|Content-Security-Policy/i.test(text)) policy.push(text.slice(0, 300));
        if (m.type() === "error") problems.push(`console.error ${text.slice(0, 300)}`);
    });
    page.on("pageerror", (e) => problems.push(`pageerror ${e.message.slice(0, 300)}`));
    page.on("response", (r) => {
        if (r.status() >= 400) problems.push(`http ${r.status()} ${r.request().method()} ${r.url().slice(0, 160)}`);
    });
};
listen(page);
const cdp = await context.newCDPSession(page);
await cdp.send("WebAuthn.enable");
let device = { cdp, ...(await cdp.send("WebAuthn.addVirtualAuthenticator", {
    options: {
        protocol: "ctap2",
        ctap2Version: "ctap2_1",
        transport: "internal",
        hasResidentKey: true,
        hasUserVerification: true,
        isUserVerified: true,
        hasPrf: true,
        hasLargeBlob: true,
        automaticPresenceSimulation: true,
    },
})) };

// ---------------------------------------------------------------------
// Steps

let shotNo = 0;
const snap = async (name) => {
    await page.waitForTimeout(500);
    const file = `${shots}/${String(++shotNo).padStart(2, "0")}-${name}.png`;
    await page.screenshot({ path: file, fullPage: true });
    return file;
};
const results = [];
const step = async (id, label, fn) => {
    try {
        const out = await fn();
        results.push({ id, ok: true });
        console.log(`PASS ${id} ${label}${out ? " — " + out : ""}`);
        return true;
    } catch (e) {
        const msg = e.message.split("\n")[0];
        results.push({ id, ok: false });
        console.log(`FAIL ${id} ${label} — ${msg}`);
        const file = `${shots}/fail-${id}.png`;
        await page.screenshot({ path: file, fullPage: true }).catch(() => {});
        console.log(`     at ${page.url()}  (${file})`);
        const text = await page.locator("body").innerText().catch(() => "");
        console.log("     text: " + text.replace(/\s+/g, " ").slice(0, 600));
        for (const l of [...new Set(log)].slice(-8)) console.log("     " + l);
        return false;
    }
};
const skip = (id, label, why) => console.log(`SKIP ${id} ${label} — ${why}`);

const T = 30000;
/**
 * THE WALLET, WHERE THIS WALK LOOKS INTO IT (gofractally/psibase#2892: the wallet is shown in Home, so its own
 * address typed into the tab ends at Home with the wallet in Home's frame). The person's tab answering as the
 * wallet's document (in-home.mjs `asPage`): `goto` of the wallet's address, and what is read and pressed in the
 * wallet after it. The terms page itself is an issuer's own page, the tab's own document, and is read with `page`.
 */
const wallet = () => appIn(page, "tokens", root).asPage();
/**
 * THE WALLET'S SCREEN, WAITED FOR, WITH ONE FAULT OF THE HOST'S NAMED AND NOT HIDDEN. In Home the wallet comes up with
 * the dock's whole set of client plugins, and this walk reaches it straight after the terms page's own question,
 * which took the tab through three pages each with a host of its own. Chromium then sometimes has no room for one
 * more module ("WebAssembly.instantiate(): Out of memory: Cannot allocate Wasm memory for new instance"), and the
 * wallet says so with its "Try again". That is not what these steps are about, so the person's own remedy is
 * pressed, and EACH TIME IS COUNTED: the step's result says it and the walk's list of problems names it. Any other
 * reason the wallet gives for not loading fails the step in the wallet's words.
 */
const noRoom = [];
const walletShows = async (w, ready, ms = 60000) => {
    const end = Date.now() + ms;
    const failed = w.locator('[data-testid="wallet-failed"]');
    for (;;) {
        if (await ready.first().isVisible().catch(() => false)) return;
        if (await failed.isVisible().catch(() => false)) {
            const said = (await failed.innerText().catch(() => "")).replace(/\s+/g, " ");
            must(/Out of memory: Cannot allocate Wasm memory/.test(said), `the wallet says: ${said.slice(0, 300)}`);
            noRoom.push(`at ${w.url()}`);
            problems.push(`the host had no room for a module, and the wallet's "Try again" was pressed, at ${w.url()}`);
            await failed.getByRole("button", { name: "Try again", exact: true }).click();
            await page.waitForTimeout(2000);
            continue;
        }
        must(Date.now() < end, `the wallet did not show what was waited for in ${ms} ms; it is at ${w.url()}`);
        await page.waitForTimeout(250);
    }
};
/** What a step's result says of it: nothing when the host always had room. */
const roomNote = (since) => (noRoom.length > since ? `; THE HOST HAD NO ROOM FOR A MODULE ${noRoom.length - since} time(s), "Try again" pressed` : "");
const part = (name) => page.locator(`[data-testid="terms-${name}"]`);
const at = (url) => {
    const u = new URL(page.url());
    const want = new URL(url);
    return u.host === want.host && u.pathname === want.pathname;
};
/** The page's standing, as its script wrote it on the body: nobody, unknown, none, accepted, rejected. */
const standing = (value, timeout = T) => page.locator(`body[data-standing="${value}"]`).waitFor({ timeout });
const shown = async (name) => (await part(name).isVisible()) && !(await part(name).isDisabled().catch(() => false));
const text = async (name) => (await part(name).innerText()).replace(/\s+/g, " ").trim();
const must = (ok, why) => {
    if (!ok) throw new Error(why);
};

/**
 * Signs up through whatever the sign-in framework shows: the sign-up service's first page, its provider, the
 * invite's own page, where the name is chosen, the vault's window, where the passkey is made, and Home, where a
 * sign-up lands (signup-steps.mjs; gofractally/psibase#2532). NOTHING IS DONE AFTER HOME IS REACHED: where the new
 * person ends is the product's own doing, and the step says what it is.
 */
const signUpToHome = async (name) => {
    await page.waitForSelector("#view-welcome:not([hidden])", { timeout: T });
    await page.waitForSelector("#start-providers button", { timeout: 60000 });
    await page.click("#start-providers button >> nth=0");
    const visitor = { context, page, ...device, log: [], visited: [], hasPrf: true, handle: name };
    await carryOn(visitor, name, { host: `home.${root}` });
    // THE PERSON'S PAGE IS THE VAULT'S WINDOW FROM HERE, and the passkey is on that window's device.
    page = visitor.page;
    device = { cdp: visitor.cdp, authenticatorId: visitor.authenticatorId };
    listen(page);
    // (The invite's page, which says the account is made: the helper closes it only when it goes on to an app.)
    await visitor.invitePage?.close().catch(() => {});
};

/**
 * Answers what the sign-in framework puts in the way of a call that needs
 * the user's permission, until the browser is back at `url`. Returns what
 * it saw.
 */
const throughPrompts = async (url) => {
    const seen = [];
    const end = Date.now() + 60000;
    while (!at(url) || !seen.length) {
        if (Date.now() > end) throw new Error("the permission prompt did not lead back to " + url + "; saw: " + seen.join(", "));
        if (at(url)) {
            await page.waitForTimeout(250);
            continue;
        }
        answer: for (const frame of page.frames()) {
            for (const name of [/^Continue as /, /^Trust .* app$/]) {
                const button = frame.getByRole("button", { name }).first();
                if (await button.isVisible().catch(() => false)) {
                    const said = `"${(await button.innerText()).trim()}" on ${new URL(frame.url()).host.split(".")[0]}`;
                    if (!seen.includes(said)) await snap("prompt-" + new Set(seen).size);
                    seen.push(said);
                    await button.click().catch(() => {});
                    break answer;
                }
            }
        }
        await page.waitForTimeout(400);
    }
    await page.waitForLoadState("networkidle").catch(() => {});
    return [...new Set(seen)];
};

/**
 * Goes to a page of an app host the person has not been to: the first
 * visit of every app host passes the sign-in page, which asks which
 * account that app is to see ("Continue as …"). Answers it, and returns the
 * response of the page itself (asked for again once the host knows the
 * account, so that its status is the page's own and not a redirect's).
 */
const arrive = async (url) => {
    let response = await page.goto(url);
    if (at(url)) return response;
    const end = Date.now() + 60000;
    while (!at(url)) {
        if (Date.now() > end) throw new Error("the sign-in page did not lead to " + url + "; at " + page.url());
        for (const frame of page.frames()) {
            const button = frame.getByRole("button", { name: /^Continue as / }).first();
            if (await button.isVisible().catch(() => false)) {
                await button.click().catch(() => {});
                break;
            }
        }
        await page.waitForTimeout(400);
    }
    await page.waitForLoadState("networkidle").catch(() => {});
    return page.goto(url);
};

/**
 * Presses a button of the terms page until `done` is on the page. A call
 * that needs the user's permission first sends the page to be asked; it
 * comes back to the same address and the button is pressed again.
 * Returns what was asked.
 */
const press = async (url, button, done) => {
    const asked = [];
    for (let round = 0; round < 4; round++) {
        await part(button).waitFor({ state: "visible", timeout: T });
        await part(button).click();
        const never = new Promise(() => {});
        const outcome = await Promise.race([
            done().then(() => "done", () => never),
            page.waitForURL((u) => !(u.host === new URL(url).host && u.pathname === new URL(url).pathname), { timeout: 45000 }).then(() => "asked", () => never),
            new Promise((resolve) => setTimeout(() => resolve("nothing"), 46000)),
        ]);
        if (outcome === "done") return asked;
        if (outcome === "nothing") throw new Error(`"${button}" neither finished nor asked for permission; error: ${await text("error").catch(() => "")}`);
        asked.push(...(await throughPrompts(url)));
        // Back at the same address, with what it was given.
        must(page.url().startsWith(url), `came back to ${page.url()}, not ${url}`);
    }
    throw new Error("still being asked after four rounds: " + asked.join(", "));
};
const askedText = (asked) => (asked.length ? "asked: " + asked.join(", ") : "not asked for permission");

/** The six rights of the page, each held or given up, as it marks them. */
const rights = async () => {
    const out = {};
    for (const item of await part("rights").locator("li").all()) out[await item.getAttribute("data-right")] = (await item.getAttribute("data-held")) === "true";
    return out;
};

// ---------------------------------------------------------------------
// The network token, on its issuer's host

// A token's terms address names it by its own name where its issuer gave it one, else by its number. The network
// token's name: welcome.mjs. Its number (the page says it, and the wallet's address has it): as the chain says it (the
// command-line client), or NETWORK_TOKEN_ID, or #1 (the first token a chain booted with the Genesis package makes).
const psiId = Number(process.env.NETWORK_TOKEN_ID) || cli?.networkToken() || 1;
const PSI = termsOf(GENESIS, NETWORK_TOKEN_NAME);
// What the pages call it: its label (welcome.mjs, the one place).
const NAME = NETWORK_TOKEN;

// A NEW PERSON ARRIVING WITH A LINK ENDS WHERE THE LINK LED (0fc035a0ef) WHERE THE LINK LED TO AN APP: Home is told
// the place on arrival (`next=<issuer>/token/<name or number>/terms`) and opens it in the dock, or over the App Store's page. AN
// ISSUER'S TERMS PAGE IS ON THE ISSUER'S OWN HOST, AND AN ISSUER IS NOT AN APP: `psi` is not listed by the App
// Store, so the dock opens nothing. What the product does today, and all this step can hold it to: the tab stays at
// Home's own page, which says "You were sent a link to psi.<the network>." and gives ONE link, "Open it", to
// the address the person was sent, the terms page itself, in a tab of its own (Home/ui/src/arrive.ts, `strayWords`).
// The person presses it, and the terms open.
// (Before the dock, the tab itself came back to the terms address after the sign-up.)
await step("T1", `a visitor who is not signed in opens ${PSI}: they are sent through the normal sign-in and sign up as ${A}; the sign-up ends at Home, which does NOT open the terms (an issuer is not an app) and says they were sent a link to the issuer's host, with ONE link, "Open it", to that very address for a tab of its own; pressed, the terms open there`, async () => {
    await page.goto(PSI);
    // Nothing of the page is given to nobody: the node sends the visit to sign in.
    must(!at(PSI) || !(await part("title").count()), "the page was shown to a visitor who is not signed in");
    await signUpToHome(A);
    const link = page.locator("#stray-open");
    await link.waitFor({ timeout: T });
    // (The tab is Home's own page and its address keeps the place the person was sent, as Home writes a place:
    // `/@<issuer><path>`. Nothing of the issuer's is loaded for it: the checks below. Until Home kept the place in
    // its address this line asked for Home's bare `/`, and head's walk stopped here.)
    const kept = `${site("home")}/@${GENESIS}${new URL(PSI).pathname}`;
    must(page.url() === kept, `the tab is at ${page.url()}, not ${kept}`);
    const said = (await page.locator("body").innerText()).replace(/\s+/g, " ");
    must(said.includes(`You were sent a link to ${GENESIS}.${root.split(":")[0]}.`), said.slice(0, 300));
    must((await link.innerText()).trim() === "Open it", await link.innerText());
    must((await link.getAttribute("href")) === PSI, "the link leads to " + (await link.getAttribute("href")));
    must((await page.locator(`a[href^="${site(GENESIS)}"]`).count()) === 1, "more than one link to the issuer's host");
    // No frame of the dock's page is on the issuer's host: nothing of it was loaded.
    must(!page.frames().some((f) => new URL(f.url() || "about:blank").host === new URL(PSI).host), "a frame of Home's page is on the issuer's host");
    const home = await snap("home-not-an-app");
    // PRESSED: a tab of its own, which ends at the terms address, as the account (the sign-in page may ask which
    // account the issuer's site is to see: answered).
    const [tab] = await Promise.all([context.waitForEvent("page", { timeout: T }), link.click()]);
    const end = Date.now() + 60000;
    for (;;) {
        const u = new URL(tab.url() || "about:blank");
        if (u.host === new URL(PSI).host && u.pathname === new URL(PSI).pathname && (await tab.locator('[data-testid="terms-title"]').isVisible().catch(() => false))) break;
        must(Date.now() < end, "the tab the link opened is at " + tab.url());
        for (const frame of tab.frames()) {
            const button = frame.getByRole("button", { name: /^Continue as / }).first();
            if (await button.isVisible().catch(() => false)) {
                await button.click().catch(() => {});
                break;
            }
        }
        await tab.waitForTimeout(300);
    }
    await tab.close();
    // (The walk goes on in the person's own window, which has the passkey's device: the same address, there.)
    await page.goto(PSI);
    await part("title").waitFor({ timeout: T });
    must(new URL(page.url()).pathname === new URL(PSI).pathname, "at " + page.url());
    return `${home}; ${await snap("psi-terms")}`;
});

await step("T2", `the page shows ${NAME}'s terms in words: issued by ${GENESIS}, every right of the issuer given up, all of it minted, and the issuer's own text; and the token's number`, async () => {
    must((await text("title")) === NAME, "the title is " + (await text("title")));
    must((await text("issuer")).includes(`Token #${psiId}, issued by ${GENESIS}, the account that created it`), await text("issuer"));
    const held = await rights();
    for (const key of ["proxies", "take", "freeze", "cancel", "holders", "sees"]) must(held[key] === false, `the page says the issuer holds "${key}"`);
    const said = await text("rights");
    for (const words of ["its issuer's contract is never asked", "can never take this token", "can never freeze", "can never cancel", "anyone may accept this token", "cannot see your balance"])
        must(said.includes(words), `the rights do not say "${words}"`);
    const supply = await text("supply");
    must(supply.includes("Ever minted 1,000,000,000.0000") && supply.includes("Decimal places 4"), supply);
    await part("all-minted").waitFor({ timeout: T });
    must((await text("text")).includes("is the token of this network."), await text("text"));
    // The buttons are the page's own; nothing of another site is in it.
    must((await page.locator("iframe:visible, embed, object").count()) === 0, "the page shows a frame");
    const said_id = Number(await page.locator("body").getAttribute("data-token"));
    must(said_id === psiId, `the page says the token's number is ${said_id}, not ${psiId}`);
    return `token #${psiId}; ${(await page.locator("main").innerText()).length} characters`;
});

// THE SIGN-UP ACCEPTS THE NETWORK'S TOKEN AND TAKES THE GIFT (gofractally/psibase#2532): the account's first
// transaction, signed in the vault's window. So a new account HAS accepted the network token when it first sees this page, and its
// 100.0000 are its own. (Before, a sign-up accepted nothing, gofractally/psibase#2404, and this step walked "has NOT
// accepted", Accept pressed here, and the welcome payment claimed in the wallet with a plain Claim: there is no
// account in that state after a sign-up now. Accept on this page is still walked: after Reject in T4, and for a
// token nobody accepted for the account in T7, where TestIssuers is installed.)
await step("T3", `where ${A} stands is not known until ${A} lets the page ask the wallet; then the page says ${A} HAS accepted ${NAME} (the sign-up accepted it) and offers Reject only; the wallet shows 100.0000 of ${A}'s own and nothing waiting; after that the standing is read as the page loads`, async () => {
    await standing("unknown");
    must((await text("standing")).includes(`Signed in as ${A}`) && (await text("standing")).includes("has not asked your wallet"), await text("standing"));
    must((await shown("accept")) && (await shown("reject")) && (await shown("check")), "Accept, Reject and Show where I stand are not all offered");
    const asked = await press(PSI, "check", () => standing("accepted", 45000));
    must((await text("standing")) === `${A} has accepted ${NAME}.`, await text("standing"));
    must(!(await part("accept").isVisible()), "Accept is offered to an account that has accepted");
    must(await shown("reject"), "the other choice, Reject, is not offered");
    must(!(await part("check").isVisible()), "the page still offers to ask");
    const before = await snap("psi-accepted-by-sign-up");
    // The wallet says the same: the gift is the account's own, and nothing waits or is asked.
    const w = wallet();
    const room = noRoom.length;
    await w.goto(`${site("tokens")}/token/${psiId}`);
    const main = w.locator("main");
    await walletShows(w, main.locator('[data-testid="token-balance"]').getByText(WELCOME, { exact: true }));
    must((await w.locator(`[data-testid="accept-token"][data-token="${psiId}"]`).count()) === 0, `the wallet asks the user to accept ${NAME}`);
    must((await main.locator('[data-testid="waiting-to-claim"]').count()) === 0, `the wallet says ${NAME}'s terms must be accepted to claim`);
    must((await heldFor(main, "genesis", { what: "waiting" }).count()) === 0, "a payment from genesis waits");
    const after = await snap("psi-wallet");
    await page.goto(PSI);
    await standing("accepted");
    await page.reload();
    await standing("accepted");
    return `${askedText(asked)}; ${before}; ${after}; ${await snap("psi-accepted")}${roomNote(room)}`;
});

await step("T4", `${A} presses Reject: the page says ${A} refuses ${NAME} from now on and keeps what it holds, and offers Accept only; the wallet's Settings lists ${NAME} under "Nobody can send you these"; Accept takes it again`, async () => {
    must((await text("says")).includes(`from now on nobody can send you ${NAME}`), await text("says"));
    const asked = await press(PSI, "reject", () => standing("rejected", 45000));
    must((await text("note")) === `You refuse ${NAME} from now on.`, await text("note"));
    must((await text("standing")).includes("now refuses it") && (await text("standing")).includes("You keep what you hold"), await text("standing"));
    must((await shown("accept")) && !(await part("reject").isVisible()), "the other choice is not the only one offered");
    const file = await snap("psi-rejected");
    // The wallet reads the same from the chain.
    const w = wallet();
    const room = noRoom.length;
    await w.goto(`${site("tokens")}/settings`);
    await walletShows(w, w.locator('[data-testid="rejected-tokens"]').getByText(NAME, { exact: true }));
    await page.goto(PSI);
    await standing("rejected");
    await press(PSI, "accept", () => standing("accepted", 45000));
    must((await text("note")) === `${NAME} can be sent to you again.`, await text("note"));
    await w.goto(`${site("tokens")}/settings`);
    await walletShows(w, w.locator('[data-testid="automatic-tokens"]'));
    await w.locator('[data-testid="rejected-tokens"]').waitFor({ state: "detached", timeout: 60000 });
    return `${askedText(asked)}; ${file}${roomNote(room)}`;
});

await step("T5", "an app's return address is shown as a link the visitor may press and is never followed by the page; an address that is not an app's https address on this network is not shown", async () => {
    const back = `${site("tokens")}/settings?from=terms`;
    const withBack = `${PSI}?return=${encodeURIComponent(back)}`;
    await page.goto(withBack);
    await part("back").waitFor({ state: "visible", timeout: T });
    const link = part("back-link");
    must((await link.getAttribute("href")) === back, "the link is " + (await link.getAttribute("href")));
    must((await link.innerText()).trim() === back, "the link does not show where it leads: " + (await link.innerText()));
    must((await text("back")).includes(`tokens.${root}`), await text("back"));
    await standing("accepted");
    // Not followed by itself, and nothing is added to it.
    await page.waitForTimeout(3000);
    must(page.url() === withBack, "the page left by itself, to " + page.url());
    const file = await snap("psi-return");
    for (const bad of ["https://example.org/", `http://tokens.${root}/`, `https://tokens.${root.replace(/:\d+$/, "")}.example.org/`, "javascript:alert(1)", `https://x-admin.${root}/`, "/settings"]) {
        await page.goto(`${PSI}?return=${encodeURIComponent(bad)}`);
        await standing("accepted");
        must(!(await part("back").isVisible()), `a return address that is not an app's on this network is shown: ${bad}`);
    }
    // The way back, pressed: the app's own page, with nothing of the choice in the address. (The wallet's own
    // address is where the link leads; the wallet's page is then at that address wherever the network shows it.)
    await page.goto(withBack);
    await part("back-link").click();
    await wallet().waitForURL((u) => u.href === back, { timeout: T });
    return file;
});

await step("T6", "the wallet names the network token's issuer with a link to the token's terms address", async () => {
    const w = wallet();
    await w.goto(`${site("tokens")}/token/${psiId}`);
    const details = w.getByRole("button", { name: "Details and settings" });
    const room = noRoom.length;
    await walletShows(w, details);
    if (!(await w.locator('[data-testid="token-details"]').count())) await details.click();
    const link = w.locator('[data-testid="token-terms-link"], [data-testid="issuer-terms-link"]').first();
    await link.waitFor({ timeout: T });
    const href = await link.getAttribute("href");
    must(href === PSI, "the wallet's link to the network token's terms is " + href);
    must((await link.getAttribute("target")) === "_blank", "the terms page would replace the wallet");
    return `${href}${roomNote(room)}`;
});

// ---------------------------------------------------------------------
// Issuers with powers (the test package TestIssuers)

const tokenOf = (service) => {
    try {
        return Number(cli.pushed([{ sender: "prod", service, method: "getToken", data: {} }], service, "getToken")) || 0;
    } catch {
        return 0;
    }
};
const FEE = "fee-issuer";
const BOOKS = "bk-issuer";
const fee = cli ? tokenOf(FEE) : 0;
const books = cli ? tokenOf(BOOKS) : 0;
const T7 = "an issuer with powers: the page says each right the issuer holds; Reject by an account that has not accepted sends nothing and says so; Accept accepts the token, and the wallet has it";
const T8 = "another issuer's token is answered \"not this issuer's token\", with a link that leads to its terms on the right issuer's host";
if (!fee || !books) {
    const why = cli ? "TestIssuers is not installed, or its tokens are not made (issuers.mjs)" : "no command-line client (PSIBASE, CHAIN_DIR)";
    skip("T7", T7, why);
    skip("T8", T8, why);
} else {
    const FEE_TERMS = termsOf(FEE, fee);
    await step("T7", T7, async () => {
        await arrive(FEE_TERMS);
        await part("title").waitFor({ timeout: T });
        must((await text("title")) === `${FEE}.#${fee}`, await text("title"));
        const held = await rights();
        for (const key of ["proxies", "take", "freeze", "cancel", "sees"]) must(held[key] === true, `the page says the issuer gave up "${key}"`);
        const said = await text("rights");
        must(said.includes("this token is run by its issuer's contract; the network guarantees only its interface") && said.includes("Asked now about: transfers."), said);
        must(said.includes("The issuer can take funds from any address of this token, yours included.") && said.includes("The issuer can see your balance and transfers of this token."), said);
        must((await text("text")).includes("pays a fee of 1%"), await text("text"));
        const file = await snap("fee-terms");
        // This is another app's origin: it has not been let ask yet.
        await standing("unknown");
        // REJECT, by an account that has not accepted: nothing is sent.
        let asked = await press(FEE_TERMS, "reject", () => part("note").waitFor({ state: "visible", timeout: 45000 }));
        await standing("none");
        must((await text("note")).startsWith("Nothing was sent, and nothing needs to be"), await text("note"));
        must((await text("note")).includes("keeps no record of a refusal"), await text("note"));
        must((await text("standing")) === `${A} has not accepted ${FEE}.#${fee}.`, await text("standing"));
        must((await shown("accept")) && (await shown("reject")), "an account that has not accepted is not offered both");
        // ACCEPT.
        asked = asked.concat(await press(FEE_TERMS, "accept", () => standing("accepted", 45000)));
        must((await text("note")) === `You accepted ${FEE}.#${fee}.`, await text("note"));
        must(!(await part("accept").isVisible()) && (await shown("reject")), "after accepting, the other choice is not the only one offered");
        // The wallet has it: the token's own screen shows a balance of nothing, and no step to accept.
        const w = wallet();
        await w.goto(`${site("tokens")}/token/${fee}`);
        await walletShows(w, w.locator('[data-testid="token-balance"]'));
        must((await w.locator(`[data-testid="accept-token"][data-token="${fee}"]`).count()) === 0, "the wallet still asks the user to accept the token");
        return `${askedText(asked)}; ${file}`;
    });

    await step("T8", T8, async () => {
        const wrong = termsOf(FEE, psiId);
        const response = await arrive(wrong);
        must(response.status() === 404, "the answer's status is " + response.status());
        must((await text("title")) === "Not this issuer's token", await text("title"));
        must((await text("not-ours")).includes(`${NAME} (token #${psiId}) is issued by ${GENESIS}, not by ${FEE}.`), await text("not-ours"));
        must((await page.locator("button").count()) === 0, "a page that is not the token's offers a button");
        const file = await snap("not-this-issuer");
        await part("right-issuer").click();
        await page.waitForURL((u) => u.href === PSI, { timeout: T });
        must((await text("title")) === NAME, await text("title"));
        // And an issuer's token that keeps its own books, on its own host: all four groups asked.
        await arrive(termsOf(BOOKS, books));
        must((await text("rights")).includes("Asked now about: transfers, who may hold it, setting up escrows and offers, balances."), await text("rights"));
        return file;
    });
}

// ---------------------------------------------------------------------

await browser.close();
const failed = results.filter((r) => !r.ok);
console.log(`\n${results.length - failed.length} of ${results.length} steps passed`);
// (The 404 of T8 is the answer under test; a 404 of the page that is not this issuer's is expected.)
const unexpected = problems.filter((p) => !p.startsWith(`http 404 GET ${termsOf(FEE, psiId)}`));
if (unexpected.length) {
    console.log(`\n${unexpected.length} problem(s) seen on the pages:`);
    for (const p of [...new Set(unexpected)]) console.log("  " + p);
}
if (policy.length) {
    console.log(`\nFAIL the content policy refused something:`);
    for (const p of [...new Set(policy)]) console.log("  " + p);
}
process.exit(failed.length || policy.length ? 1 : 0);
