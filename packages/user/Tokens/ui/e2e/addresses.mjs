// One token's addresses, end to end (gofractally/psibase#2404): in Chromium
// (THE ADDRESSES ARE ON THE TOKEN'S OWN SCREEN NOW, in three groups: yours,
// held for you, held by you for others. The page /token/<n>/addresses that
// this suite walked leads there; every step below that opened it reads the
// groups, through groups.mjs. The steps so changed are UNRUN: see the
// branch's report.)
// with virtual passkeys, against a running node. Two people sign up; A makes
// a token and is its issuer. Every step asserts what the PAGE shows and
// prints PASS or FAIL; console errors, page errors and HTTP >= 400 are
// listed at the end.
//
// What it walks:
//   1  a payment to an account that has not accepted the token is HELD
//      under its sender, and is listed so for both; the receiver is shown
//      the step of accepting the token first: who issues it, each right the
//      issuer holds or gave up, and the link to the issuer's own site;
//   2  the sender recalls it, with a memo;
//   3  the sender sends again; the receiver accepts the token and claims
//      the payment in one go, with a memo, and both memos show, side by
//      side, in the history of both;
//   4  the fuel line went down by what those transactions cost, and goes up
//      after "Add fuel" (only on a network that bills: one with a token of
//      its own);
//   5  a trustee sets an escrow up, with its standing order; funds it; its
//      beneficiary takes part of it out; the order's mark is there, goes
//      when the order is withdrawn and comes back when it is placed. (That
//      a transfer out of it emitted a provable event is not something a
//      page can see: the mark is what is asserted.)
//   6  the issuer freezes an account's balance, takes from it (a freeze does
//      not bind the issuer), and unfreezes it; of a token that was not
//      created to let its issuer see all, the issuer is not shown what the
//      account holds;
//   7  the issuer's say over who holds a token: A makes a second token,
//      which lets its issuer see all, and rejects B for it; B is shown the
//      refusal and no way to accept; A turns on choosing its holders and
//      approves B; B accepts the token with the payment; A lists the
//      token's holders and its transfers (the record of them is kept from
//      the token's creation); with the record turned off the page says
//      the token keeps none and offers to keep one, and lists the
//      transfers made after A does.
//   8  a FEE token, run by the contract of the example issuer `fee-issuer`
//      (it takes 1% on top of every transfer): accepted, claimed and sent
//      from the ORDINARY pages; the accept panel says what the contract
//      runs and that the network guarantees only the interface;
//   9  an OWN-BOOKS token (`bk-issuer` keeps the balances in its own
//      tables): its balance under "Balances kept by its issuer", accepted
//      behind the token's details, sent from the ordinary Send page, its
//      history "reported by the issuer's contract";
//  10  the issuer cancels a token; its rows show "cancelled, to be
//      removed"; a stranger and the issuer sweep it; the token is gone.
//
// 8 and 9 need the test package TestIssuers installed and its tokens made
// (issuers.mjs, beside this file, says how); without them they are
// reported NOT WALKED. FROM=<n> walks the sign-ups and the steps from n.
//
// The same arguments and environment as wallet.mjs:
//
//   PLAYWRIGHT_CORE=<dir holding node_modules/playwright-core> \
//   node addresses.mjs <port> [nameA] [nameB]
//
//   SHOTS     where screenshots go (default /tmp/tokens-shots)
//   CHROME    the browser to run (default: Chrome for Testing 1255)
//   PSIBASE_HOST, PSIBASE, CHAIN_DIR: as chain-cli.mjs reads them
import fs from "node:fs";
import { createRequire } from "node:module";
import os from "node:os";
import path from "node:path";

import { carryOn } from "../../../Supervisor/ui/e2e/signup-steps.mjs";
// THE WALLET IS WHEREVER THE NETWORK SHOWS IT (gofractally/psibase#2892): its own address typed into a tab ends in
// Home, with the wallet in Home's frame. A person's `page` here is their tab ANSWERING AS THE WALLET'S DOCUMENT
// (in-home.mjs `asPage`); `tab` is the tab itself.
import { appIn } from "../../../Home/ui/e2e/in-home.mjs";
import { findCli } from "./chain-cli.mjs";
import { giftIsOwn } from "./welcome.mjs";
import { kindOf, readableName } from "./names.mjs";
import { act, group as groupOf, hasMark as rowHasMark, heldBy, heldFor, marksOf, noMark as rowNoMark, openRow, rowButton, rowFigureIs } from "./groups.mjs";

const pwHome =
    process.env.PLAYWRIGHT_CORE ??
    path.join(os.homedir(), "psibase-page-load/tools/page-load");
const { chromium } = createRequire(path.join(pwHome, "package.json"))(
    "playwright-core",
);

const rand = () =>
    Array.from({ length: 6 }, () =>
        String.fromCharCode(97 + Math.floor(Math.random() * 26)),
    ).join("");
// The chain under test is named by whoever runs this: there is no default
// port, so that a script run without one never reaches a chain it was not
// meant for.
const port = process.argv[2];
if (!/^\d+$/.test(port ?? "")) {
    console.error("usage: the first argument is the port of the chain under test (there is no default)");
    process.exit(2);
}
// (Names made here are of the readable kind: names.mjs. A name given on the command line is taken as it is.)
const A = process.argv[3] ?? readableName("ada");
const B = process.argv[4] ?? readableName("adb");
console.log(`names: ${kindOf(A)}; ${kindOf(B)}`);
const VIEW = process.env.VIEW === "phone" ? { width: 390, height: 844 } : { width: 1280, height: 1000 };
const root = `${process.env.PSIBASE_HOST ?? "psibase.localhost"}:${port}`;
// The command line, for what no page does (fuel for the script's own
// transactions); `null` if it cannot be found.
const cli = findCli(port);
const APP = `https://tokens.${root}`;
const shots = process.env.SHOTS ?? "/tmp/tokens-shots";
fs.mkdirSync(shots, { recursive: true });
const exe =
    process.env.CHROME ??
    path.join(
        os.homedir(),
        "Library/Caches/ms-playwright/chromium-1255/chrome-mac-arm64",
        "Google Chrome for Testing.app/Contents/MacOS/Google Chrome for Testing",
    );
const browser = await chromium.launch({ executablePath: exe, headless: true });

// ---------------------------------------------------------------------
// People

const problems = [];
/** This script's ears on a page of a person (the page they start in, and the vault's window they go on in after a sign-up). */
const listen = (p, page) => {
    const label = p.label;
    page.on("console", (m) => {
        p.log.push(`console.${m.type()} ${m.text().slice(0, 300)}`);
        if (m.type() === "error") problems.push(`[${label}] console.error ${m.text().slice(0, 300)}`);
    });
    page.on("pageerror", (e) => problems.push(`[${label}] pageerror ${e.message.slice(0, 300)}`));
    page.on("response", (r) => {
        if (r.status() >= 400) problems.push(`[${label}] http ${r.status()} ${r.request().method()} ${r.url().slice(0, 160)}`);
    });
};
/** `tab` is this person's tab from here on. */
const seat = (p, tab) => {
    p.tab = tab;
    p.wallet = appIn(tab, "tokens", root);
    p.page = p.wallet.asPage();
};
const person = async (label) => {
    const context = await browser.newContext({ viewport: VIEW, colorScheme: "dark" });
    const page = await context.newPage();
    const p = { context, label, log: [] };
    seat(p, page);
    listen(p, page);
    const cdp = await context.newCDPSession(page);
    await cdp.send("WebAuthn.enable");
    const { authenticatorId } = await cdp.send("WebAuthn.addVirtualAuthenticator", {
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
    });
    // (The device: its passkeys are this page's. A sign-up ends in the vault's window, which is given its own.)
    p.device = { cdp, authenticatorId };
    return p;
};

// ---------------------------------------------------------------------
// Steps

let shotNo = 0;
const snap = async (p, name) => {
    await p.page.waitForTimeout(500);
    const file = `${shots}/addr-${String(++shotNo).padStart(2, "0")}-${p.label}-${name}.png`;
    await p.page.screenshot({ path: file, fullPage: true });
    return file;
};

const results = [];
// FROM=<n>: walk the sign-ups (0x) and then only the steps numbered n and
// up (8, 9 and 10 need nothing of 1 to 7). For working on one part; a run
// that counts is a whole one.
const FROM = Number(process.env.FROM ?? 0);
const step = async (id, label, p, fn) => {
    if (FROM && !id.startsWith("0") && parseFloat(id) < FROM) {
        console.log(`SKIPPED ${id} (FROM=${FROM})`);
        return false;
    }
    try {
        const out = await fn(p?.page);
        results.push({ id, ok: true });
        console.log(`PASS ${id} ${label}${out ? " — " + out : ""}`);
        return true;
    } catch (e) {
        const msg = e.message.split("\n")[0];
        results.push({ id, ok: false });
        console.log(`FAIL ${id} ${label} — ${msg}`);
        if (p) {
            const file = `${shots}/addr-fail-${id}-${p.label}.png`;
            await p.page.screenshot({ path: file, fullPage: true }).catch(() => {});
            console.log(`     at ${p.tab.url()}${p.wallet.where() === "home" ? `, the wallet in Home at ${p.page.url()}` : ""}  (${file})`);
            const text = await p.page.locator("body").innerText({ timeout: 3000 }).catch(() => "");
            console.log("     text: " + text.replace(/\s+/g, " ").slice(0, 700));
            for (const l of [...new Set(p.log)].slice(-8)) console.log("     " + l);
        }
        return false;
    }
};

const T = 30000;
const main = (page) => page.locator("main");
const see = (page, text, timeout = T) => main(page).getByText(text, { exact: false }).first().waitFor({ timeout });
const toast = (page, text, timeout = T) => page.locator("[data-sonner-toast]").filter({ hasText: text }).first().waitFor({ timeout });
const nav = async (page, label) => {
    const bar = page.locator('[data-testid="tabbar"]');
    if (["Wallet", "Activity", "Issue", "Settings"].includes(label)) return bar.getByRole("link", { name: label, exact: true }).click();
    await bar.getByRole("link", { name: "Wallet", exact: true }).click();
    await main(page).locator('[data-testid="actions"]').getByRole("link", { name: label, exact: true }).click();
};

const signUp = async (p, name) => {
    const page = p.page;
    await page.goto(`${APP}/`);
    await page.waitForSelector("#view-welcome:not([hidden])", { timeout: T });
    await page.waitForSelector("#start-providers button", { timeout: 60000 });
    await page.click("#start-providers button >> nth=0");
    // The sign-up service's first page, its provider, the invite's own page, where the name is chosen, the vault's
    // window, where the passkey is made, Home, and on to the wallet (signup-steps.mjs; gofractally/psibase#2532).
    const visitor = { context: p.context, page: p.tab, ...p.device, log: [], visited: [], hasPrf: true, handle: name };
    // (As far as Home, where a sign-up lands: signup-steps.mjs waits for a tab AT the host it is told, and the
    // wallet's own address is not where the tab ends on a network that shows the wallet in Home. The address is
    // typed below, and the wallet waited for where it is shown.)
    await carryOn(visitor, name, { host: `home.${root}` });
    await visitor.invitePage?.close().catch(() => {});
    // THE PERSON'S TAB IS THE VAULT'S WINDOW FROM HERE, and the passkey is on that window's device.
    seat(p, visitor.page);
    p.device = { cdp: visitor.cdp, authenticatorId: visitor.authenticatorId };
    listen(p, p.tab);
    await p.page.goto(`${APP}/`);
    await see(p.page, "Your tokens", 60000);
};

/** An amount of a token with 4 decimal places, as the wallet writes it. */
const amount = (units) => {
    const text = String(units).padStart(5, "0");
    return `${text.slice(0, -4).replace(/\B(?=(\d{3})+(?!\d))/g, ",")}.${text.slice(-4)}`;
};
/** What the wallet wrote, in the smallest unit. */
const units = (text) => Number(text.replace(/[^\d]/g, ""));

// ---- the token's screen: its three groups --------------------------------

let token = 0;
/**
 * Opens a token's addresses BY THE ADDRESS THE ADDRESSES PAGE HAD, which
 * leads to the token's own screen: its three groups are there.
 */
const openAddresses = async (page, id = token) => {
    await page.goto(`${APP}/token/${id}/addresses`);
    await page.waitForURL((url) => url.pathname === `/token/${id}`, { timeout: 60000 });
    await main(page).locator('[data-testid="balance-groups"]').waitFor({ timeout: 60000 });
};
/** What is the user's own to spend: the figure of YOURS. */
const ownBalance = (page) => main(page).locator('[data-testid="token-balance"]');
const ownBalanceIs = (page, text, timeout = T) => ownBalance(page).getByText(text, { exact: true }).waitFor({ timeout });
/** The group of what others hold for the user (`trustee`) or of what the user holds for others (`beneficiary`). */
const group = (page, side) => groupOf(main(page), side === "trustee" ? "held-for-you" : "held-by-you");
/** The row of what `account` holds for the user (`trustee`), or of what the user holds for `account` (`beneficiary`), of a kind. */
const rowOf = (page, side, account, kind) => (side === "trustee" ? heldFor(main(page), account, { kind }) : heldBy(main(page), account, { kind }));
const marks = marksOf;
const hasMark = rowHasMark;
const noMark = rowNoMark;
/** Answers the amount dialog of the Issue page (a mint, the issuer's take). */
const amountAnd = async (page, value, button, memo) => {
    const dialog = page.getByRole("dialog");
    await dialog.locator("#amount-dialog-amount").fill(value);
    if (memo !== undefined) await dialog.locator("#amount-dialog-memo").fill(memo);
    await dialog.getByRole("button", { name: button, exact: true }).click();
};

/** `seesAll`: the token is created letting its issuer see every balance and transfer of it. */
// `mayProxy`: the groups (1 transfers, 2 who may hold it, 4 set-up, 8
// balances) the issuer's contract may come to run; any of them turns
// "see all" on, which the form then holds on.
// WHAT A TOKEN IS CALLED: its issuer's name of it (`<issuer>.<name>`), as
// given when this script created it; a token it did not create and knows
// nothing of is "Token #n".
const called = new Map();
const tn = (id) => called.get(Number(id)) ?? `Token #${id}`;
const createToken = async (page, precision, max, { seesAll = false, mayProxy = [] } = {}) => {
    await nav(page, "Issue");
    await see(page, "Create a token");
    const known = new Set(await main(page).locator("[data-token]").evaluateAll((els) => els.map((e) => e.getAttribute("data-token"))));
    // What its issuer calls it: the token is then shown as "<issuer>.<name>".
    // (Small letters, as a name is stored; nothing is put in capitals.)
    const name = `t${String.fromCharCode(97 + called.size)}`;
    // (Typed with a capital: the field shows it as it will be stored. The
    // page says nothing of what is a name: the plugin refuses one that is not.)
    await page.fill("#create-name", name.charAt(0).toUpperCase() + name.slice(1));
    if ((await page.inputValue("#create-name")) !== name) throw new Error(`the name field shows ${await page.inputValue("#create-name")}, not ${name}`);
    await page.fill("#create-precision", precision);
    await page.fill("#create-max", max);
    const sees = page.locator("#create-sees-all");
    for (const bit of [1, 2, 4, 8]) {
        const group = page.locator(`#create-proxy-${bit}`);
        if (((await group.getAttribute("aria-checked")) === "true") !== mayProxy.includes(bit)) await group.click();
    }
    if (mayProxy.length) {
        // The combination rule, enforced in the form with its reason.
        if ((await sees.getAttribute("aria-checked")) !== "true" || !(await sees.isDisabled())) throw new Error("a token a contract may run does not hold 'see all' on");
        await main(page).locator('[data-testid="create-proxy-rule"]').getByText("this token is run by its issuer's contract; the network guarantees only its interface").waitFor({ timeout: T });
    } else if (((await sees.getAttribute("aria-checked")) === "true") !== seesAll) await sees.click();
    await page.getByRole("button", { name: "Create token" }).click();
    await toast(page, "Token created");
    let id = 0;
    const end = Date.now() + T;
    while (!id) {
        if (Date.now() > end) throw new Error("the new token is not listed");
        const all = await main(page).locator("[data-token]").evaluateAll((els) => els.map((e) => e.getAttribute("data-token")));
        id = Number(all.find((t) => !known.has(t)) ?? 0);
        if (!id) await page.waitForTimeout(250);
    }
    // Whoever creates a token is its issuer at once: nothing to accept.
    called.set(id, `${A}.${name}`);
    if (await main(page).getByRole("button", { name: "Accept ownership" }).count()) throw new Error("the page offers to accept an ownership");
    await main(page).locator(`[data-testid="owned-token"][data-token="${id}"]`).getByRole("button", { name: "Mint" }).waitFor({ timeout: T });
    return id;
};
const ownedCard = (page, id = token) => main(page).locator(`[data-testid="owned-token"][data-token="${id}"]`);
/** The step before a token can be held: who issues it, the issuer's rights, the way to accept it. */
const acceptPanel = (page, id = token) => main(page).locator(`[data-testid="accept-token"][data-token="${id}"]`);
/** One right of the issuer on that panel: held or given up, and in these words. */
const right = async (panel, key, held, text) => {
    const line = panel.locator(`[data-testid="issuer-right-${key}"]`);
    await line.getByText(text).waitFor({ timeout: T });
    if ((await line.getAttribute("data-held")) !== String(held)) throw new Error(`the issuer's right "${key}" is marked ${held ? "given up" : "held"}, and should be ${held ? "held" : "given up"}`);
};

/** Sends from the Send form; afterwards the page is on that token's screen. */
const send = async (page, to, value, memo, id = token) => {
    await nav(page, "Send");
    await see(page, "They may need to accept it");
    if (!(await page.locator("#send-token").innerText()).includes(`${tn(id)}`)) {
        await page.locator("#send-token").click();
        await page.getByRole("option", { name: new RegExp(`${tn(id)}`) }).click();
    }
    await page.fill("#send-to", to);
    await page.fill("#send-amount", value);
    await page.fill("#send-memo", memo);
    await main(page).getByRole("button", { name: "Send", exact: true }).click();
    await toast(page, "Sent");
    await main(page).locator('[data-testid="token-balance"]').waitFor({ timeout: T });
};

// ---------------------------------------------------------------------

const a = await person("A");
const b = await person("B");

await step("0a", `A signs up as ${A} and lands on the wallet`, a, async () => signUp(a, A));
await step("0b", `B signs up as ${B} and lands on the wallet`, b, async () => signUp(b, B));
if (results.some((r) => !r.ok)) {
    console.log("Nobody can go on without a wallet: stopping.");
    await browser.close();
    process.exit(1);
}

// The network's token, where it has one: fuel is bought in it, and every
// account that signs up has a fuel line.
const PSI = cli?.networkToken() || 0;
let fuelAtStart = 0;
if (PSI) {
    // THE SIGN-UP TAKES THE GIFT (gofractally/psibase#2532): the account's first transaction, signed in the vault's
    // window, accepts the network's token and takes the invite's 100.0000, so they are its own when it first sees
    // the wallet and nothing waits. (Before, the 100.0000 waited, held by genesis, and each of the two accepted the token
    // and claimed them here through welcome.mjs's claimWelcome, which has nothing left to claim.) The steps below
    // add fuel from the balance: this says each has it.
    await step("0b.1", "A and B each have the invite's gift as their own on the network token's screen of the wallet, accepted and taken by the sign-up: 100.0000, and nothing waits to be claimed; each chooses to take it in automatically", null, async () => {
        const out = [];
        // (The sign-up does not choose that later payments land: the person does, as "Always accept <the token>" did before.)
        for (const p of [a, b]) out.push(`${p.label}: ${await giftIsOwn(p.page, { root, psi: PSI, always: true })}`);
        return out.join("; ");
    });
    await step("0c", "A's fuel is a row of its own under HELD FOR YOU on the network's token (its trustee is vserver), apart from the balance to spend", a, async (page) => {
        // This script sends a dozen transactions from each of the two: they
        // are given fuel from the treasury first (5,000.0000 each), so that
        // what follows tests the pages and not what fuel costs.
        cli.fuel(A);
        cli.fuel(B);
        await openAddresses(page, PSI);
        // Fuel is ONE row under HELD FOR YOU: its trustee is vserver, its
        // name is Fuel, and it says who moves it.
        const line = heldFor(main(page), "vserver", { what: "fuel" });
        await line.locator('[data-testid="row-name"]').getByText("Fuel", { exact: true }).waitFor({ timeout: T });
        if ((await line.count()) !== 1) throw new Error("fuel is listed more than once");
        // (Read once the treasury's gift shows: the line is kept current.)
        const end = Date.now() + T;
        for (;;) {
            fuelAtStart = units(await line.locator('[data-testid="address-amount"]').innerText());
            if (fuelAtStart >= 50_000_000) break;
            if (Date.now() > end) throw new Error(`the fuel line says ${amount(fuelAtStart)}: the 5,000.0000 it was given does not show`);
            await page.waitForTimeout(250);
        }
        // It is not the account's to take back: it says who moves it, says
        // what is credit and what waits in the escrow, and has no withdraw.
        await line.locator('[data-testid="row-note"]').getByText("only @vserver moves it").waitFor({ timeout: T });
        await line.locator('[data-testid="row-detail"]').getByText(/credit with @vserver/).waitFor({ timeout: T });
        if (await line.getByRole("button", { name: /Withdraw|Take back/ }).count()) throw new Error("the fuel line offers a withdrawal");
        await rowButton(line, "Add fuel").waitFor({ timeout: T });
        return `fuel ${amount(fuelAtStart)}; ${await snap(a, "fuel-line")}`;
    });
} else {
    console.log("SKIP 0c, 4.1, 4.2 the fuel line: the chain has no token of its own, or no psibase client was found (set PSIBASE and CHAIN_DIR)");
}

await step("0d", "A creates a token with 4 decimal places, is its issuer at once, and mints 1000", a, async (page) => {
    token = await createToken(page, "4", "1000000");
    await ownedCard(page).getByRole("button", { name: "Mint" }).click();
    await amountAnd(page, "1000", "Mint");
    await toast(page, "Minted into your balance");
    await openAddresses(page);
    await ownBalanceIs(page, "1,000.0000");
    // Nothing is held either way yet.
    await main(page).locator('[data-testid="none-held-for-me"]').waitFor({ timeout: T });
    await main(page).locator('[data-testid="none-held-for-others"]').waitFor({ timeout: T });
    return `${tn(token)}; ${await snap(a, "addresses-empty")}`;
});

// ---- 1: held under the sender ------------------------------------------

await step("1.1", "A sends B 25.5: B has not accepted the token, so it is HELD under A, as a payment waiting, with its memo", a, async (page) => {
    await send(page, B, "25.5", "first try");
    await openAddresses(page);
    await ownBalanceIs(page, "974.5000");
    // Under HELD BY YOU FOR OTHERS: the beneficiary, the name (what A
    // wrote, and that it waits), the amount.
    const row = rowOf(page, "beneficiary", B, 1);
    await row.locator('[data-testid="row-party"]').getByText(B, { exact: true }).waitFor({ timeout: T });
    await row.locator('[data-testid="row-name"]').getByText("first try · waiting", { exact: true }).waitFor({ timeout: T });
    await rowFigureIs(row, "25.5000");
    await group(page, "beneficiary").locator('[data-testid="group-total"]').getByText("25.5000", { exact: true }).waitFor({ timeout: T });
    // Either of the two takes it, whole; the sender's button is Take back.
    await hasMark(row, `You and @${B} may withdraw`);
    await hasMark(row, "All or nothing");
    await row.locator('[data-testid="waiting-memo"]').getByText("first try").waitFor({ timeout: T });
    await rowButton(row, "Take back").waitFor({ timeout: T });
    if (await row.getByRole("button", { name: /Claim/ }).count()) throw new Error("the sender is offered to claim its own payment");
    return await snap(a, "held-under-sender");
});

await step("1.2", "B sees it under A's name: it is not in B's balance, and it is offered together with accepting the token, not as a plain claim", b, async (page) => {
    await openAddresses(page);
    await ownBalanceIs(page, "0.0000");
    // Under HELD FOR YOU, with A as its trustee.
    const row = rowOf(page, "trustee", A, 1);
    await rowFigureIs(row, "25.5000");
    await row.locator('[data-testid="row-party"]').getByText(A, { exact: true }).waitFor({ timeout: T });
    await row.locator('[data-testid="row-name"]').getByText("first try · waiting", { exact: true }).waitFor({ timeout: T });
    await main(page).locator('[data-testid="waiting-to-claim"]').getByText(`25.5000 waiting from @${A}: accept ${tn(token)}'s terms to claim it`).waitFor({ timeout: T });
    await rowButton(row, `Accept ${tn(token)}'s terms to claim`).waitFor({ timeout: T });
    if (await rowButton(row, "Claim").count()) throw new Error("a payment of a token B has not accepted is offered as a plain claim");
    return await snap(b, "waiting-to-claim");
});

await step("1.3", "the accept panel names the issuer, says each right the issuer holds or gave up, and links to the issuer's own site without loading it", b, async (page) => {
    const panel = acceptPanel(page);
    await panel.waitFor({ timeout: T });
    if ((await panel.getAttribute("data-refused")) !== "false") throw new Error("the panel says the issuer rejected B");
    if ((await panel.locator('[data-testid="token-issuer"]').innerText()).trim() !== A) throw new Error("the panel does not name A as the issuer");
    await right(panel, "take", true, "The issuer can take funds from any address of this token");
    await right(panel, "freeze", true, "The issuer can freeze any address of this token");
    // A token made with nothing its issuer's contract may run: open to
    // all for good, and said so; the issuer can still cancel it.
    await right(panel, "holders", false, "The issuer has no say over who may hold it, for good");
    await right(panel, "proxies", false, "The network's own rules run this token, for good");
    await right(panel, "cancel", true, "The issuer can cancel this token; balances are then gone.");
    await right(panel, "sees", false, "The issuer cannot see your balance and transfers of this token");
    const link = panel.locator('[data-testid="issuer-terms-link"]');
    const href = await link.getAttribute("href");
    // The token's terms address on its issuer's host (TERMS-PAGE.md): the token by its own name (this script named
    // it when it created it), else by its number.
    const termsId = Number(await panel.getAttribute("data-token"));
    const termsOf = called.has(termsId) ? called.get(termsId).slice(A.length + 1) : termsId;
    if (href !== `https://${A}.${root}/token/${termsOf}/terms`) throw new Error(`the link to the token's terms is ${href}`);
    if ((await link.getAttribute("target")) !== "_blank") throw new Error("the issuer's site would replace the wallet");
    if (await panel.locator("iframe, embed, object").count()) throw new Error("the panel embeds the issuer's page");
    await panel.getByRole("button", { name: "Accept this token", exact: true }).waitFor({ timeout: T });
    return `${href}; ${await snap(b, "accept-token-panel")}`;
});

// ---- 2: the sender recalls ---------------------------------------------

await step("2.1", "A takes it back with a memo: it is back in A's balance and A holds nothing for B", a, async (page) => {
    await act(page, rowOf(page, "beneficiary", B, 1), "Take back", { memo: "changed my mind", submit: "Take back", says: [`@${B} has not claimed it`] });
    await toast(page, "It is back in your balance");
    await ownBalanceIs(page, "1,000.0000");
    await rowOf(page, "beneficiary", B, 1).waitFor({ state: "detached", timeout: T });
    await main(page).locator('[data-testid="none-held-for-others"]').waitFor({ timeout: T });
    return await snap(a, "recalled");
});

await step("2.2", "B is shown nothing to claim any more", b, async (page) => {
    await openAddresses(page);
    await main(page).locator('[data-testid="none-held-for-me"]').waitFor({ timeout: T });
    await ownBalanceIs(page, "0.0000");
});

// ---- 3: sent again, claimed with a memo --------------------------------

await step("3.1", "A sends again; the waiting row's history has the sending entry with what A said", a, async (page) => {
    await send(page, B, "25.5", "second try");
    await openAddresses(page);
    const row = rowOf(page, "beneficiary", B, 1);
    await row.locator('[data-testid="row-name"]').getByText("second try · waiting", { exact: true }).waitFor({ timeout: T });
    await openRow(row);
    await row.locator('[data-testid="waiting-memo"]').getByText("second try").waitFor({ timeout: T });
    await row.locator('[data-testid="row-history"]').click();
    const entry = row.locator('[data-testid="address-history-entry"]').first();
    await entry.getByText("second try").waitFor({ timeout: T });
    await entry.getByText("By you").waitFor({ timeout: T });
    return await snap(a, "waiting-history");
});

await step("3.2", "B accepts the token and claims the payment in one go, with a memo (the first payment of a token): it is in B's balance, nothing waits, and the accept panel is gone", b, async (page) => {
    await openAddresses(page);
    await acceptPanel(page).waitFor({ timeout: T });
    // The form says that this accepts the token, and whose terms.
    await act(page, rowOf(page, "trustee", A, 1), `Accept ${tn(token)}'s terms to claim`, {
        memo: "got it, thanks",
        submit: "Accept token and claim",
        says: [`You have not accepted ${tn(token)}`, `its issuer, @${A}`],
    });
    await toast(page, "It is in your balance");
    await ownBalanceIs(page, "25.5000");
    await main(page).locator('[data-testid="none-held-for-me"]').waitFor({ timeout: T });
    await acceptPanel(page).waitFor({ state: "detached", timeout: T });
    return await snap(b, "claimed");
});

for (const [id, p, who] of [["3.3", b, "B"], ["3.4", a, "A"]]) {
    await step(id, `${who}'s history of the token shows the claim with BOTH memos: what A said sending it, and what B said claiming it`, p, async (page) => {
        await page.goto(`${APP}/token/${token}`);
        const history = main(page).locator('[data-testid="history"]');
        await history.waitFor({ timeout: 60000 });
        // The entry that ended the payment that waited carries both.
        const entry = history.locator("li", { has: page.locator('[data-testid="sent-memo"]') }).first();
        await entry.locator('[data-testid="sent-memo"]').getByText("second try").waitFor({ timeout: T });
        await entry.locator('[data-testid="memo"]').getByText("got it, thanks").waitFor({ timeout: T });
        // And the recall of the first one has its own two.
        const recalled = history.locator("li", { has: page.locator('[data-testid="sent-memo"]', { hasText: "first try" }) }).first();
        if (who === "A") await recalled.locator('[data-testid="memo"]').getByText("changed my mind").waitFor({ timeout: T });
        return await snap(p, "both-memos");
    });
}

// ---- 4: fuel -------------------------------------------------------------

if (PSI) {
    let fuelBefore = 0;
    await step("4.1", "the fuel row shows what waits in the escrow and says the credit that pays for A's transactions is not in the figure", a, async (page) => {
        await openAddresses(page, PSI);
        const shown = heldFor(main(page), "vserver", { what: "fuel" }).locator('[data-testid="address-amount"]');
        await shown.waitFor({ timeout: T });
        fuelBefore = units(await shown.innerText());
        // THE PAGE SHOWS WHAT THE TOKEN SERVICE HOLDS (the escrow): the
        // account's credit with the billing service, which is what its
        // transactions are charged to, is that service's to say, and the
        // wallet's page asks no other app's plugin. So the figure does
        // not go down with each transaction; the row says where the
        // credit is.
        if (fuelBefore > fuelAtStart) throw new Error(`fuel was ${amount(fuelAtStart)} and is ${amount(fuelBefore)} after A's transactions`);
        await heldFor(main(page), "vserver", { what: "fuel" }).locator('[data-testid="row-detail"]').getByText(/credit with @vserver.*is not in this figure/).waitFor({ timeout: T });
        return `the fuel row shows the escrow, ${amount(fuelBefore)}, and says the credit is not in it`;
    });
    await step("4.2", "Add fuel: 5 of the network's token leave A's balance and the fuel line goes up, without a reload", a, async (page) => {
        const balanceBefore = units(await ownBalance(page).innerText());
        const line = heldFor(main(page), "vserver", { what: "fuel" });
        await act(page, line, "Add fuel", { amount: "5", submit: "Add fuel", says: ["It is spent on this account's transactions"] });
        await toast(page, "Fuel added");
        const shown = line.locator('[data-testid="address-amount"]');
        const end = Date.now() + T;
        let fuelAfter = 0;
        for (;;) {
            fuelAfter = units(await shown.innerText());
            if (fuelAfter > fuelBefore) break;
            if (Date.now() > end) throw new Error(`the fuel line still says ${amount(fuelAfter)} (it was ${amount(fuelBefore)})`);
            await page.waitForTimeout(250);
        }
        // What was added, less what adding it cost.
        if (fuelAfter > fuelBefore + 50000) throw new Error(`fuel rose by more than was added: ${amount(fuelBefore)} -> ${amount(fuelAfter)}`);
        await ownBalanceIs(page, amount(balanceBefore - 50000));
        return `fuel ${amount(fuelBefore)} -> ${amount(fuelAfter)}; ${await snap(a, "fuel-added")}`;
    });
}

// ---- 5: an escrow set up by its trustee, with a standing order ----------

const KIND = 20;
// The escrow's tag: a number. (A word typed there is refused.)
const DEMO_TAG = "42";
// The number the word "demo" is the code of
// (`psio::compress_name::name_to_number`): what a word typed as a tag
// used to be turned into, and must never be shown now.
const DEMO_CODE = "8422771";
await step("5.1", "A sets an escrow up for B before funding it: it is listed, empty, with its terms in plain words and A's standing order", a, async (page) => {
    await openAddresses(page);
    await main(page).getByRole("button", { name: "Set up an escrow" }).click();
    const form = main(page).locator('[data-testid="set-up-escrow"]');
    await form.locator("#set-up-beneficiary").fill(B);
    await form.locator("#set-up-kind").fill(String(KIND));
    // THE TAG IS A NUMBER, and the form says so. A WORD TYPED IS REFUSED
    // in one plain sentence and the form cannot be sent: it is not
    // turned into the number it is the code of (a word is a tag only at
    // a person's own sub-accounts).
    const label = (await form.locator('label[for="set-up-tag"]').innerText()).trim();
    if (label !== "Tag (optional: a number)") throw new Error(`the tag's field is labelled "${label}"`);
    const note = form.locator('[data-testid="set-up-tag-note"]');
    if ((await note.innerText()).trim() !== "A tag is a number.") throw new Error(`the note under the tag's field says "${await note.innerText()}"`);
    const send = form.getByRole("button", { name: "Set it up" });
    const problem = form.locator('[data-testid="set-up-problem"]');
    await form.locator("#set-up-tag").fill("demo");
    await problem.getByText("A tag here is a number. A word is only the name of one of your own sub-accounts.", { exact: true }).waitFor({ timeout: T });
    if (!(await send.isDisabled())) throw new Error("the form can be sent with a word as its tag");
    if ((await form.innerText()).includes(DEMO_CODE)) throw new Error("the form names a number for the word that was typed");
    await snap(a, "set-up-word-refused");
    // A number is taken.
    await form.locator("#set-up-tag").fill(DEMO_TAG);
    await problem.waitFor({ state: "detached", timeout: T });
    if (await send.isDisabled()) throw new Error("the form cannot be sent with a number as its tag");
    // "I may withdraw" and the standing order are on to begin with.
    await form.locator("#set-up-beneficiaryWithdraws").click();
    await snap(a, "set-up-form");
    await send.click();
    await toast(page, "The escrow is set up");
    const row = rowOf(page, "beneficiary", B, KIND);
    // The row is listed by the number that was typed.
    // (The type's number is not in the name: it is the row's last mark,
    // gofractally/psibase#2848.)
    await row.locator('[data-testid="row-name"]').getByText(`Holding ${DEMO_TAG}`, { exact: true }).waitFor({ timeout: T });
    await rowFigureIs(row, "0.0000");
    await hasMark(row, `You and @${B} may withdraw`);
    await hasMark(row, "Your standing order");
    await hasMark(row, `Account type ${KIND}`);
    const shown = (await marks(row)).filter((m) => m !== `Account type ${KIND}`);
    if (shown.some((m) => /\d/.test(m))) throw new Error("a mark shows a number: " + shown.join(" | "));
    if (shown.includes("Anyone may deposit") || shown.includes("All or nothing")) throw new Error("terms that were not chosen are shown: " + shown.join(" | "));
    return `${shown.join(" | ")}; ${await snap(a, "escrow-set-up")}`;
});

await step("5.2", "A deposits 10 into it: the row and A's balance say so", a, async (page) => {
    const row = rowOf(page, "beneficiary", B, KIND);
    await act(page, row, "Deposit more", { amount: "10", memo: "for the demo", submit: "Deposit", says: [`From your balance into what you hold for @${B}.`] });
    await toast(page, "Deposited");
    await rowFigureIs(row, "10.0000");
    await ownBalanceIs(page, "964.5000");
    await group(page, "beneficiary").locator('[data-testid="group-total"]').getByText("10.0000", { exact: true }).waitFor({ timeout: T });
});

await step("5.3", "B sees it under A's name with A's standing order on it, and withdraws 4: a transfer out of an address that has a standing order", b, async (page) => {
    await openAddresses(page);
    const row = rowOf(page, "trustee", A, KIND);
    await rowFigureIs(row, "10.0000");
    await hasMark(row, `You and @${A} may withdraw`);
    await hasMark(row, `@${A}'s standing order`);
    // ("Withdraw" takes all of it at once; a part is asked for in a form.)
    await rowButton(row, "Withdraw").waitFor({ timeout: T });
    await act(page, row, "Withdraw part", { amount: "4", memo: "part of it", submit: "Withdraw", says: [`Into your balance, out of what @${A} holds for you.`] });
    await toast(page, "It is in your balance");
    await rowFigureIs(row, "6.0000");
    await ownBalanceIs(page, "29.5000");
    // The order stays on the row: it covers every transfer out of it.
    await hasMark(row, `@${A}'s standing order`);
    return await snap(b, "withdrew-from-escrow");
});

await step("5.4", "A withdraws its standing order and places it again: the mark goes and comes back", a, async (page) => {
    await openAddresses(page);
    const row = rowOf(page, "beneficiary", B, KIND);
    await rowFigureIs(row, "6.0000");
    // (A step away: behind the row's Details. It asks nothing.)
    await act(page, row, "Withdraw my standing order", { asks: false, more: true });
    await toast(page, "Saved");
    await noMark(row, "Your standing order");
    await act(page, row, "Place a standing order", { asks: false, more: true });
    await hasMark(row, "Your standing order");
    return await snap(a, "standing-order");
});

// ---- 6: the issuer freezes, takes, unfreezes -----------------------------

await step("6.1", "A, the issuer, freezes B's balance from the Issue page; the token was not created to let its issuer see all, so the page shows A neither what B holds nor whether it is frozen, and says so", a, async (page) => {
    await nav(page, "Issue");
    const part = ownedCard(page).locator('[data-testid="freeze-balance"]');
    await part.locator("input").fill(B);
    await part.locator('[data-testid="freeze-state"]').getByText(`You cannot see what ${B} holds or whether it is frozen`).waitFor({ timeout: T });
    if (/29\.5/.test(await part.innerText())) throw new Error("the issuer is shown B's balance of a token it cannot see");
    await part.getByRole("button", { name: "Freeze", exact: true }).click();
    await toast(page, "Saved");
    await part.getByRole("button", { name: "Unfreeze", exact: true }).waitFor({ timeout: T });
    return await snap(a, "frozen-by-issuer");
});

await step("6.2", "B's balance is marked Frozen, and a transfer out of it is refused", b, async (page) => {
    await openAddresses(page);
    const own = main(page).locator('[data-testid="own-balance"]');
    await own.locator('[data-testid="mark"][data-tone="frozen"]').getByText("Frozen").waitFor({ timeout: T });
    // B tries to send 1 back to A: the chain refuses, and the page says why.
    await nav(page, "Send");
    await see(page, "They may need to accept it");
    if (!(await page.locator("#send-token").innerText()).includes(`${tn(token)}`)) {
        await page.locator("#send-token").click();
        await page.getByRole("option", { name: new RegExp(`${tn(token)}`) }).click();
    }
    await page.fill("#send-to", A);
    await page.fill("#send-amount", "1");
    await main(page).getByRole("button", { name: "Send", exact: true }).click();
    const refused = page.locator("[data-sonner-toast]").filter({ hasText: "Could not send" }).first();
    await refused.waitFor({ timeout: T });
    const said = (await refused.innerText()).replace(/\s+/g, " ");
    if (!/frozen/.test(said)) throw new Error("the refusal does not say that the balance is frozen: " + said);
    return `"${said}"; ${await snap(b, "frozen")}`;
});

await step("6.3", "the issuer takes 2 from B's frozen balance into its own: a freeze does not bind the issuer", a, async (page) => {
    await ownedCard(page).getByRole("button", { name: "Take back", exact: true }).click();
    const dialog = page.getByRole("dialog");
    await dialog.locator("#amount-dialog-account").fill(B);
    await amountAnd(page, "2", "Take back", "issuer's right");
    await toast(page, "Taken");
    await openAddresses(page);
    await ownBalanceIs(page, "966.5000");
});

await step("6.4", "B's balance is 27.5000, still frozen, and its history says the issuer took it, with the issuer's memo", b, async (page) => {
    await openAddresses(page);
    await ownBalanceIs(page, "27.5000");
    await main(page).locator('[data-testid="own-balance"] [data-testid="mark"][data-tone="frozen"]').waitFor({ timeout: T });
    await page.goto(`${APP}/token/${token}`);
    const history = main(page).locator('[data-testid="history"]');
    const entry = history.locator("li", { hasText: "Taken by the issuer" }).first();
    await entry.waitFor({ timeout: 60000 });
    await entry.locator('[data-testid="memo"]').getByText("issuer's right").waitFor({ timeout: T });
    return await snap(b, "taken-by-issuer");
});

await step("6.5", "the issuer unfreezes it: the mark is gone from B's balance", a, async (page) => {
    await nav(page, "Issue");
    const part = ownedCard(page).locator('[data-testid="freeze-balance"]');
    await part.locator("input").fill(B);
    await part.getByRole("button", { name: "Unfreeze", exact: true }).click();
    await toast(page, "Saved");
    await openAddresses(b.page);
    await ownBalanceIs(b.page, "27.5000");
    if (await main(b.page).locator('[data-testid="own-balance"] [data-testid="mark"][data-tone="frozen"]').count()) throw new Error("B's balance is still marked Frozen");
    return await snap(b, "unfrozen");
});

// ---- 7: the issuer's say over who holds a token --------------------------

let seen = 0;
const openToken = async (page, id) => {
    await page.goto(`${APP}/token/${id}`);
    await main(page).locator('[data-testid="token-balance"]').waitFor({ timeout: 60000 });
};
const holdersSay = (page) => ownedCard(page, seen).locator('[data-testid="holders-say"]');

await step("7.1", "A creates a second token over whose holders it keeps its say (which makes it let its issuer see all), mints 100, rejects B for it in advance, and sends B 5 all the same: it waits", a, async (page) => {
    seen = await createToken(page, "2", "1000", { seesAll: true, mayProxy: [2] });
    const card = ownedCard(page, seen);
    if (await card.locator('[data-testid="not-seen"]').count()) throw new Error("a token created to let its issuer see all says it does not");
    await card.getByText("The issuer can see your balance and transfers of this token.").first().waitFor({ timeout: T });
    await card.getByRole("button", { name: "Mint" }).click();
    await amountAnd(page, "100", "Mint");
    await toast(page, "Minted into your balance");
    const say = holdersSay(page);
    await say.locator(`#holder-${seen}`).fill(B);
    await say.locator('[data-testid="holder-state"]').getByText(`${B}: Nothing is recorded for it.`).waitFor({ timeout: T });
    await say.getByRole("button", { name: "Reject", exact: true }).click();
    await toast(page, "Saved");
    await say.locator('[data-testid="holder-state"]').getByText(`${B}: You rejected it.`).waitFor({ timeout: T });
    const file = await snap(a, "holder-rejected");
    await send(page, B, "5", "for a rejected account", seen);
    return `${tn(seen)}; ${file}`;
});

await step("7.2", "B, whom the issuer rejected, is told so on the token's screen: there is no way to accept the token, and the payment can only be sent back", b, async (page) => {
    await openToken(page, seen);
    const panel = acceptPanel(page, seen);
    await panel.waitFor({ timeout: T });
    await panel.locator('[data-testid="accept-refused"]').getByText(`${A}, the issuer, has rejected this account`).waitFor({ timeout: T });
    if ((await panel.getAttribute("data-refused")) !== "true") throw new Error("the panel is not marked as a refusal");
    if (await panel.getByRole("button", { name: "Accept this token" }).count()) throw new Error("a rejected account is offered to accept the token");
    // What the issuer may do is said all the same: this token lets it see
    // all, and its issuer's contract may come to choose its holders.
    await right(panel, "sees", true, "The issuer can see your balance and transfers of this token.");
    await right(panel, "proxies", true, "this token is run by its issuer's contract; the network guarantees only its interface");
    await right(panel, "proxies", true, "May come to be asked about: who may hold it.");
    // The payment's row under HELD FOR YOU says so, and offers only to send it back.
    const waiting = heldFor(main(page), A, { what: "waiting" });
    await rowFigureIs(waiting, "5.00");
    await waiting.locator('[data-testid="row-note"]').getByText("The issuer has rejected this account").waitFor({ timeout: T });
    if (await waiting.getByRole("button", { name: /Accept|Claim/ }).count()) throw new Error("a rejected account is offered to take the payment");
    await rowButton(waiting, "Send back").waitFor({ timeout: T });
    return await snap(b, "rejected-by-issuer");
});

await step("7.3", "A, the issuer, turns on choosing its holders and approves B: the page says what is recorded for B", a, async (page) => {
    await nav(page, "Issue");
    const say = holdersSay(page);
    const chooses = say.locator(`#approves-${seen}`);
    if ((await chooses.getAttribute("aria-checked")) !== "false") throw new Error("the issuer chooses its holders before it said so");
    await chooses.click();
    await toast(page, "Saved");
    await say.locator(`#approves-${seen}[aria-checked="true"]`).waitFor({ timeout: T });
    await say.getByText("An account can accept this token only if you approved it").waitFor({ timeout: T });
    await say.locator(`#holder-${seen}`).fill(B);
    await say.locator('[data-testid="holder-state"]').getByText(`${B}: You rejected it.`).waitFor({ timeout: T });
    await say.getByRole("button", { name: "Approve", exact: true }).click();
    await say.locator('[data-testid="holder-state"]').getByText(`${B}: You approved it.`).waitFor({ timeout: T });
    // Opening the token to all is offered, and is not done here: it is for good.
    await say.getByRole("button", { name: "Open to all, for good" }).click();
    const sure = page.getByRole("alertdialog");
    await sure.getByText("This is irreversible").waitFor({ timeout: T });
    await sure.getByRole("button", { name: "Not now" }).click();
    return await snap(a, "holder-approved");
});

await step("7.4", "B, now approved, is offered the token: the panel says the issuer chooses its holders and has approved this account; B accepts the token with the payment, and holds 5.00", b, async (page) => {
    await openToken(page, seen);
    const panel = acceptPanel(page, seen);
    await panel.waitFor({ timeout: T });
    if ((await panel.getAttribute("data-refused")) !== "false") throw new Error("B is still shown as rejected");
    await right(panel, "holders", true, "The issuer chooses who may hold it");
    await panel.locator('[data-testid="accept-approval"]').getByText(`${A} has approved this account.`).waitFor({ timeout: T });
    await act(page, heldFor(main(page), A, { what: "waiting" }), `Accept ${tn(seen)}'s terms to claim`, { submit: "Accept token and claim" });
    await toast(page, "It is in your balance");
    await main(page).locator('[data-testid="token-balance"]').getByText("5.00", { exact: true }).waitFor({ timeout: T });
    await panel.waitFor({ state: "detached", timeout: T });
    return await snap(b, "approved-and-accepted");
});

await step("7.5", "A, who issues a token that lets its issuer see all, lists its holders with what each holds, and every transfer of it", a, async (page) => {
    await nav(page, "Issue");
    const part = ownedCard(page, seen).locator('[data-testid="seen-by-issuer"]');
    await part.getByRole("button", { name: "Show holders" }).click();
    const holders = part.locator('[data-testid="holder-list"]');
    await holders.locator(`[data-testid="holder-row"][data-account="${B}"]`).getByText("5.00", { exact: true }).waitFor({ timeout: T });
    await holders.locator(`[data-testid="holder-row"][data-account="${A}"]`).getByText("95.00", { exact: true }).waitFor({ timeout: T });
    // The token was created letting its issuer see all in the wallet,
    // which made it keep a record of its transfers in the same action:
    // the record is there, and turning it on is not offered.
    if (await part.locator('[data-testid="no-record"]').count()) throw new Error("a token created in the wallet to let its issuer see all says it keeps no record of its transfers");
    if (await part.locator('[data-testid="keep-record"]').count()) throw new Error("turning the record on is offered for a token that keeps one");
    await part.getByRole("button", { name: "Show transfers" }).click();
    const entries = part.locator('[data-testid="token-history-entry"]');
    await entries.first().waitFor({ timeout: T });
    // The mint, the payment that waited, and B's claim of it.
    const end = Date.now() + T;
    while ((await entries.count()) < 3) {
        if (Date.now() > end) throw new Error(`the token's history lists ${await entries.count()} transfers, not the three made`);
        await part.getByRole("button", { name: "Read again" }).last().click();
        await page.waitForTimeout(500);
    }
    // Of the first token, which was not created so, neither is offered.
    if (await ownedCard(page).locator('[data-testid="seen-by-issuer"]').count()) throw new Error("the holders of a token its issuer cannot see are offered");
    await ownedCard(page).locator('[data-testid="not-seen"]').waitFor({ timeout: T });
    return await snap(a, "holders-and-history");
});


// =====================================================================
// NEW ON THIS BRANCH (proxied tokens and cancelling; written, not yet run)
//
// 8 and 9 use two issuer SERVICES that the chain under test must have
// installed (the test package of example issuers), through the STANDARD
// wallet pages: that is what a proxied token is for. What the script
// expects of each (override the account names with FEE_ISSUER and
// BOOKS_ISSUER):
//
//   fee-issuer    issues a token with 4 decimal places that proxies
//                 transfers: on every transfer its contract takes 1% of
//                 the amount from the sender into its own balance, on top
//                 (baseTransfer), then lets the built-in transfer run.
//                 Actions: `getToken() -> u32` (its token's number),
//                 `fund(account, amount)` (anyone, on a test chain: mints
//                 and sends `amount` to the account).
//   bk-issuer  issues a token with 4 decimal places that proxies
//                 transfers, accept, set-up and reads, and keeps the
//                 balances in its own tables (every proxied call is
//                 "handled"; each movement is reported with issuerEvent).
//                 Actions: `getToken() -> u32`, `fund(account, amount)`
//                 (credits the account in its books).
//
// Where either is not installed the steps are reported as not walked.
// 10 needs neither: A cancels a token of its own and it is swept.
// ---------------------------------------------------------------------
const FEE_ISSUER = process.env.FEE_ISSUER ?? "fee-issuer";
const BOOKS_ISSUER = process.env.BOOKS_ISSUER ?? "bk-issuer";
const tokenOfIssuer = (service) => {
    if (!cli) return 0;
    try {
        // (As `prod`: the people of this script sign with passkeys, which
        // the command line does not hold.)
        return Number(cli.pushed([{ sender: "prod", service, method: "getToken", data: {} }], service, "getToken")) || 0;
    } catch {
        return 0;
    }
};
const fundBy = (service, account, value) => cli.push([{ sender: "prod", service, method: "fund", data: { account, amount: { value } } }]);
const tokenBalanceIs = (page, text, timeout = T) => main(page).locator('[data-testid="token-balance"]').getByText(text, { exact: true }).waitFor({ timeout });
const RUN_BY_ISSUER = "this token is run by its issuer's contract; the network guarantees only its interface";
/** The button of a waiting payment's row for an account that has not accepted the token (whatever the token is called). */
const ACCEPT_TERMS = /^Accept .+'s terms to claim$/;
/** Sends a token chosen on its own screen (its Send button), as a person would. */
const sendFromToken = async (page, id, to, value, memo) => {
    await openToken(page, id);
    await main(page).locator('[data-testid="actions"]').getByRole("link", { name: "Send" }).click();
    await see(page, "They may need to accept it");
    await page.fill("#send-to", to);
    await page.fill("#send-amount", value);
    await page.fill("#send-memo", memo);
    await main(page).getByRole("button", { name: "Send", exact: true }).click();
    await toast(page, "Sent");
    await main(page).locator('[data-testid="token-balance"]').waitFor({ timeout: T });
};

// (Of section 7, here because it sends from the token's own screen.)
await step("7.6", "a token that lets its issuer see all and keeps no record of its transfers: A's page says so in one sentence and offers one button; a transfer made before A presses it is not listed, one made after is", a, async (page) => {
    await nav(page, "Issue");
    const part = ownedCard(page, seen).locator('[data-testid="seen-by-issuer"]');
    await part.waitFor({ timeout: T });
    // The wallet's pages only ever turn the record on (creation does, and
    // the button below): it is turned off here through the wallet's
    // plugin, as the wallet's own page would ask, which leaves the token
    // as one created outside the wallet with settings 16 alone.
    const refused = await page.evaluate(
        async ([user, tokenId]) => {
            const lib = await import("/common/common-lib.js");
            return lib.account.callAs(user, "tokens", "set_history", { token: tokenId, on: false }).then(() => "", (e) => String(e?.message ?? e));
        },
        [A, seen],
    );
    if (refused) throw new Error(`the record could not be turned off: ${refused}`);
    // The page hears it from the plugin, with no reload.
    await part.locator('[data-testid="no-record"]').getByText("This token keeps no record of its transfers yet.", { exact: true }).waitFor({ timeout: 60000 });
    const keep = part.getByRole("button", { name: "Keep a record from now on", exact: true });
    await keep.waitFor({ timeout: T });
    if (await part.getByRole("button", { name: "Show transfers" }).count()) throw new Error("reading the transfers is offered for a token that keeps no record of them");
    if (await part.locator('[data-testid="token-history"]').count()) throw new Error("transfers are listed for a token that keeps no record of them");
    if (await part.getByText("could not be read").count()) throw new Error("the page reports a failure where the token keeps no record: " + (await part.innerText()));
    const without = await snap(a, "no-record");
    await sendFromToken(page, seen, B, "1", "before the record");
    await nav(page, "Issue");
    await keep.click();
    await toast(page, "A record is kept from now on");
    await part.locator('[data-testid="no-record"]').waitFor({ state: "detached", timeout: 60000 });
    await sendFromToken(page, seen, B, "2", "after the record");
    await nav(page, "Issue");
    if (await part.locator('[data-testid="no-record"]').count()) throw new Error("the token says again that it keeps no record");
    await part.getByRole("button", { name: "Show transfers" }).click();
    const entries = part.locator('[data-testid="token-history-entry"]');
    await entries.filter({ hasText: "after the record" }).first().waitFor({ timeout: 60000 });
    if (await entries.filter({ hasText: "before the record" }).count()) throw new Error("a transfer made while no record was kept is listed");
    return `${without}; ${await snap(a, "record-kept")}`;
});

const fee = tokenOfIssuer(FEE_ISSUER);
if (!fee) {
    console.log(`NOT WALKED 8.x: no service ${FEE_ISSUER} with a token on this chain`);
} else {
    await step("8.1", `[NEW] a FEE token, run by ${FEE_ISSUER}'s contract: A is sent 100; the accept panel says what the contract runs and that only the interface is guaranteed; A accepts and claims it on the ordinary page`, a, async (page) => {
        fundBy(FEE_ISSUER, A, 1000000);
        await openToken(page, fee);
        const panel = acceptPanel(page, fee);
        await panel.waitFor({ timeout: T });
        if ((await panel.locator('[data-testid="token-issuer"]').innerText()).trim() !== FEE_ISSUER) throw new Error("the panel does not name the fee token's issuer");
        await right(panel, "proxies", true, RUN_BY_ISSUER);
        await right(panel, "proxies", true, "Asked now about: transfers.");
        // A token a contract may run keeps the issuer's rights, and says so.
        await right(panel, "take", true, "The issuer can take funds from any address of this token");
        await right(panel, "freeze", true, "The issuer can freeze any address of this token");
        await right(panel, "cancel", true, "The issuer can cancel this token; balances are then gone.");
        await right(panel, "sees", true, "The issuer can see your balance and transfers of this token.");
        await act(page, heldFor(main(page), FEE_ISSUER, { what: "waiting" }), ACCEPT_TERMS, { submit: "Accept token and claim" });
        await toast(page, "It is in your balance");
        await tokenBalanceIs(page, "100.0000");
        await main(page).locator('[data-testid="run-by-issuer"]').getByText(RUN_BY_ISSUER).waitFor({ timeout: T });
        return await snap(a, "fee-token-accepted");
    });
    await step("8.2", "[NEW] A sends B 10 of it from the ordinary Send page: 10 leaves for B and the contract takes its 1% on top, so A has 89.9000; A's history shows the issuer's taking beside the payment", a, async (page) => {
        await sendFromToken(page, fee, B, "10", "with a fee");
        await tokenBalanceIs(page, "89.9000");
        const history = main(page);
        await history.getByText("Taken by the issuer").first().waitFor({ timeout: T });
        return await snap(a, "fee-token-sent");
    });
    await step("8.3", "[NEW] B accepts the fee token and claims the 10: B has 10.0000, not less", b, async (page) => {
        await openToken(page, fee);
        await act(page, heldFor(main(page), A, { what: "waiting" }), ACCEPT_TERMS, { submit: "Accept token and claim" });
        await toast(page, "It is in your balance");
        await tokenBalanceIs(page, "10.0000");
        return await snap(b, "fee-token-received");
    });
}

const books = tokenOfIssuer(BOOKS_ISSUER);
if (!books) {
    console.log(`NOT WALKED 9.x: no service ${BOOKS_ISSUER} with a token on this chain`);
} else {
    await step("9.1", `[NEW] an OWN-BOOKS token: ${BOOKS_ISSUER}'s contract keeps the balances. A is credited 50 there; the token's ordinary screen shows 50.0000 under "balances kept by its issuer", with no rows of the network's ledger, and says only the interface is guaranteed`, a, async (page) => {
        fundBy(BOOKS_ISSUER, A, 500000);
        await openToken(page, books);
        await main(page).locator('[data-testid="balance-note"]').getByText("Balances kept by its issuer").waitFor({ timeout: T });
        await tokenBalanceIs(page, "50.0000");
        await main(page).locator('[data-testid="run-by-issuer"]').getByText(RUN_BY_ISSUER).waitFor({ timeout: T });
        // No row of the network's ledger: both groups say they are empty.
        if (await main(page).locator('[data-testid="address-row"]').count()) throw new Error("a token whose issuer keeps its balances shows rows of the network's ledger");
        await main(page).locator('[data-testid="none-held-for-me"]').waitFor({ timeout: T });
        await main(page).locator('[data-testid="none-held-for-others"]').waitFor({ timeout: T });
        // Its terms, behind the details: what the contract answers for.
        await main(page).getByRole("button", { name: "Details and settings" }).click();
        // (The issuer's terms as the details list them: the same words
        // as the accept panel's.)
        await main(page).locator('[data-testid="issuer-terms"]').first().waitFor({ timeout: T });
        await main(page).getByText("Asked now about: transfers, who may hold it, setting up escrows and offers, balances.").first().waitFor({ timeout: T });
        await main(page).getByText("The issuer can cancel this token; balances are then gone.").first().waitFor({ timeout: T });
        return await snap(a, "books-token");
    });
    await step("9.2a", "[NEW] B accepts the own-books token on the ordinary page (this issuer's contract pays only accounts that accepted): the acceptance is offered behind the token's details, with the issuer's terms, and the contract records it (the network's ledger opens no balance for it)", b, async (page) => {
        await openToken(page, books);
        await main(page).getByRole("button", { name: "Details and settings" }).click();
        const panel = acceptPanel(page, books);
        await panel.waitFor({ timeout: T });
        await right(panel, "proxies", true, RUN_BY_ISSUER);
        await panel.getByRole("button", { name: "Accept this token", exact: true }).click();
        await toast(page, "Accepted");
        return await snap(b, "books-token-accepted");
    });
    await step("9.2", "[NEW] A sends B 5 of it from the ordinary Send page (the form says the balance is the issuer's answer): A's screen then shows 45.0000 and the movement in its history, marked as reported by the issuer's contract", a, async (page) => {
        await openToken(page, books);
        await main(page).locator('[data-testid="actions"]').getByRole("link", { name: "Send" }).click();
        await main(page).locator('[data-testid="send-issuer-kept"]').getByText("balances kept by its issuer").waitFor({ timeout: T });
        await page.fill("#send-to", B);
        await page.fill("#send-amount", "5");
        await page.fill("#send-memo", "from the books");
        await main(page).getByRole("button", { name: "Send", exact: true }).click();
        await toast(page, "Sent");
        await tokenBalanceIs(page, "45.0000");
        await main(page).getByText("reported by the issuer's contract").first().waitFor({ timeout: T });
        return await snap(a, "books-token-sent");
    });
    await step("9.3", "[NEW] B opens the same token on the ordinary page: 5.0000, kept by its issuer; and it is on B's home screen under that heading from then on", b, async (page) => {
        await openToken(page, books);
        await tokenBalanceIs(page, "5.0000");
        await main(page).getByText(`Received from ${A}, reported by the issuer's contract`).first().waitFor({ timeout: T });
        if (VIEW.width < 1000) {
            await nav(page, "Wallet");
            const kept = main(page).locator('[data-testid="issuer-kept"]');
            await kept.getByText("Balances kept by its issuer").waitFor({ timeout: T });
            await kept.locator(`[data-testid="issuer-kept-row"][data-token="${books}"]`).getByText("5.0000").waitFor({ timeout: T });
        }
        return await snap(b, "books-token-received");
    });
}

let gone = 0;
await step("10.1", "[NEW] A creates a third token, mints 10 and sends B 2, which waits; then cancels the token with no days of grace, behind a confirmation that says holders lose their balances", a, async (page) => {
    gone = await createToken(page, "2", "1000");
    const card = ownedCard(page, gone);
    await card.getByRole("button", { name: "Mint" }).click();
    await amountAnd(page, "10", "Mint");
    await toast(page, "Minted into your balance");
    await send(page, B, "2", "before it is cancelled", gone);
    await nav(page, "Issue");
    const cancel = ownedCard(page, gone).locator('[data-testid="cancel-issuance"]');
    await cancel.locator(`#cancel-days-${gone}`).fill("0");
    await cancel.getByRole("button", { name: "Cancel this token, for good" }).click();
    const sure = page.getByRole("alertdialog");
    await sure.getByText("loses their balance").waitFor({ timeout: T });
    await sure.getByText("This is irreversible").waitFor({ timeout: T });
    await sure.getByRole("button", { name: "Holders lose their balances: cancel it" }).click();
    await toast(page, "Cancelled, for good");
    await ownedCard(page, gone).locator('[data-testid="sweep-issuance"]').getByText("cancelled, to be removed").waitFor({ timeout: T });
    return `${tn(gone)}; ${await snap(a, "token-cancelled-issuer")}`;
});
await step("10.2", "[NEW] B's screen of the token says it is cancelled, to be removed: nothing to accept, send or claim; the deadline has passed, so B, a stranger, removes the row that waited for it", b, async (page) => {
    await openToken(page, gone);
    const gonePanel = main(page).locator('[data-testid="token-cancelled"]');
    await gonePanel.getByText("cancelled, to be removed").waitFor({ timeout: T });
    if (await main(page).locator('[data-testid="actions"]').count()) throw new Error("a cancelled token offers Send, Receive and Request");
    if (await acceptPanel(page, gone).count()) throw new Error("a cancelled token is offered for acceptance");
    if ((await gonePanel.getAttribute("data-can-remove")) !== "true") throw new Error("after the deadline B is not offered the removal");
    await gonePanel.locator('[data-testid="remove-cancelled"]').click();
    await toast(page, "Removed");
    await heldFor(main(page), A, { what: "waiting" }).waitFor({ state: "detached", timeout: T });
    return await snap(b, "token-cancelled-holder");
});
await step("10.3", "[NEW] A removes its own balance of the cancelled token and then the token itself: it is gone from the tokens A issues", a, async (page) => {
    await nav(page, "Issue");
    const sweep = ownedCard(page, gone).locator('[data-testid="sweep-issuance"]');
    await sweep.locator(`#sweep-account-${gone}`).fill(A);
    await sweep.getByRole("button", { name: "Remove", exact: true }).click();
    await toast(page, "Removed");
    await sweep.locator('[data-testid="sweep-record"]').click();
    await toast(page, "Removed");
    await ownedCard(page, gone).waitFor({ state: "detached", timeout: T });
    return await snap(a, "token-removed");
});

console.log("\n== Problems seen on the pages (console errors, page errors, HTTP >= 400) ==");
const counted = new Map();
for (const l of problems) counted.set(l, (counted.get(l) ?? 0) + 1);
if (!counted.size) console.log("none");
for (const [l, n] of counted) console.log(`${n > 1 ? n + "x " : ""}${l}`);

const failed = results.filter((r) => !r.ok);
console.log(`\n${results.length - failed.length} passed, ${failed.length} failed${failed.length ? ": " + failed.map((r) => r.id).join(", ") : ""}`);
console.log(`accounts: ${A}, ${B}; tokens #${token} and #${seen}; screenshots in ${shots}`);
await browser.close();
process.exit(failed.length ? 1 : 0);
