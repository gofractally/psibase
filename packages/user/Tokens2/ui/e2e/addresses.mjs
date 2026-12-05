// One token's addresses, end to end (gofractally/psibase#2404): in Chromium
// with virtual passkeys, against a running node. Two people sign up; A makes
// a token and is its issuer. Every step asserts what the PAGE shows and
// prints PASS or FAIL; console errors, page errors and HTTP >= 400 are
// listed at the end.
//
// What it walks:
//   1  a payment to an account that has no balance of the token is HELD
//      under its sender, and is listed so for both;
//   2  the sender recalls it, with a memo;
//   3  the sender sends again; the receiver claims it with a memo, and both
//      memos show, side by side, in the history of both;
//   4  the fuel line went down by what those transactions cost, and goes up
//      after "Add fuel" (only on a network that bills: one with a token of
//      its own);
//   5  a trustee sets an escrow up, with its standing order; funds it; its
//      beneficiary takes part of it out; the order's mark is there, goes
//      when the order is withdrawn and comes back when it is placed. (That
//      a transfer out of it emitted a provable event is not something a
//      page can see: the mark is what is asserted.)
//   6  the issuer freezes an account's balance, takes from it (a freeze does
//      not bind the issuer), and unfreezes it.
//
// The same arguments and environment as wallet.mjs:
//
//   PLAYWRIGHT_CORE=<dir holding node_modules/playwright-core> \
//   node addresses.mjs <port> [nameA] [nameB]
//
//   SHOTS     where screenshots go (default /tmp/tokens2-shots)
//   CHROME    the browser to run (default: Chrome for Testing 1255)
//   PSIBASE_HOST, PSIBASE, CHAIN_DIR: as chain-cli.mjs reads them
import fs from "node:fs";
import { createRequire } from "node:module";
import os from "node:os";
import path from "node:path";

import { findCli } from "./chain-cli.mjs";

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
const A = process.argv[3] ?? `ada${rand()}`;
const B = process.argv[4] ?? `adb${rand()}`;
const VIEW = process.env.VIEW === "phone" ? { width: 390, height: 844 } : { width: 1280, height: 1000 };
const root = `${process.env.PSIBASE_HOST ?? "psibase.localhost"}:${port}`;
// The command line, for what no page does (fuel for the script's own
// transactions); `null` if it cannot be found.
const cli = findCli(port);
const APP = `https://tokens2.${root}`;
const shots = process.env.SHOTS ?? "/tmp/tokens2-shots";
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
const person = async (label) => {
    const context = await browser.newContext({ viewport: VIEW, colorScheme: "dark" });
    const page = await context.newPage();
    const p = { context, page, label, log: [] };
    page.on("console", (m) => {
        p.log.push(`console.${m.type()} ${m.text().slice(0, 300)}`);
        if (m.type() === "error") problems.push(`[${label}] console.error ${m.text().slice(0, 300)}`);
    });
    page.on("pageerror", (e) => problems.push(`[${label}] pageerror ${e.message.slice(0, 300)}`));
    page.on("response", (r) => {
        if (r.status() >= 400) problems.push(`[${label}] http ${r.status()} ${r.request().method()} ${r.url().slice(0, 160)}`);
    });
    const cdp = await context.newCDPSession(page);
    await cdp.send("WebAuthn.enable");
    await cdp.send("WebAuthn.addVirtualAuthenticator", {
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
const step = async (id, label, p, fn) => {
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
            console.log(`     at ${p.page.url()}  (${file})`);
            const text = await p.page.locator("body").innerText().catch(() => "");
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
    const onApp = () => new URL(page.url()).host === `tokens2.${root}`;
    const visible = (sel) => page.locator(sel).isVisible().catch(() => false);
    const end = Date.now() + 90000;
    let approved = false;
    let created = false;
    let how = false;
    let named = false;
    let kept = false;
    while (!onApp()) {
        if (Date.now() > end) throw new Error("sign-up did not reach the wallet");
        if (!approved && (await visible("#login"))) {
            await page.fill("#login", name);
            await page.click("#approve");
            approved = true;
        } else if (!created && (await visible("#acct-create:not([disabled])"))) {
            await page.click("#acct-create");
            created = true;
        } else if (!how && new URL(page.url()).host.startsWith("x-signup.") && (await visible("#providers button"))) {
            // The sign-up service's own first page: the ways it offers
            // (gofractally/psibase#2390). The first is taken.
            await page.click("#providers button >> nth=0");
            how = true;
        } else if (!named && new URL(page.url()).host.startsWith("x-signup.") && (await visible("#form:not([hidden]) #create"))) {
            // Its second: the username, and the button that goes on to
            // the passkey.
            if ((await page.inputValue("#name")) !== name) await page.fill("#name", name);
            await page.waitForSelector("#create:not([disabled])", { timeout: T });
            await page.click("#create");
            named = true;
        } else if (!kept && (await visible("#fb-keep:not([hidden]) #fb-kept"))) {
            // A passkey that gives no secret: its password, shown once.
            await page.click("#fb-kept");
            kept = true;
        }
        await page.waitForTimeout(250);
    }
    await see(page, "Your tokens", 60000);
};

/** An amount of a token with 4 decimal places, as the wallet writes it. */
const amount = (units) => {
    const text = String(units).padStart(5, "0");
    return `${text.slice(0, -4).replace(/\B(?=(\d{3})+(?!\d))/g, ",")}.${text.slice(-4)}`;
};
/** What the wallet wrote, in the smallest unit. */
const units = (text) => Number(text.replace(/[^\d]/g, ""));

// ---- the Addresses page -------------------------------------------------

let token = 0;
const openAddresses = async (page, id = token) => {
    await page.goto(`${APP}/token/${id}/addresses`);
    await main(page).locator('[data-testid="addresses"]').waitFor({ timeout: 60000 });
    // The rows are in (or there are none): one of the two headings' parts.
    await main(page).locator('[data-testid="address-group"], [data-testid="none-held-for-me"]').first().waitFor({ timeout: T });
};
const ownBalance = (page) => main(page).locator('[data-testid="own-balance-amount"]');
const ownBalanceIs = (page, text, timeout = T) => ownBalance(page).getByText(text, { exact: true }).waitFor({ timeout });
/** The group of what `account` holds for the user (`trustee`) or of what the user holds for `account` (`beneficiary`). */
const group = (page, side, account) => main(page).locator(`[data-testid="address-group"][data-side="${side}"][data-account="${account}"]`);
const rowOf = (page, side, account, kind) => group(page, side, account).locator(`[data-testid="address-row"][data-kind="${kind}"]`);
const marks = async (row) => (await row.locator('[data-testid="mark"]').allInnerTexts()).map((t) => t.trim());
const hasMark = (row, text, timeout = T) => row.locator('[data-testid="mark"]', { hasText: text }).first().waitFor({ timeout });
const noMark = (row, text, timeout = T) => row.locator('[data-testid="mark"]', { hasText: text }).first().waitFor({ state: "detached", timeout });
/** Answers the memo dialog that a claim, a recall or a send-back opens. */
const sayAnd = async (page, memo, button) => {
    const dialog = page.getByRole("dialog");
    await dialog.locator("#memo-dialog-memo").fill(memo);
    await dialog.getByRole("button", { name: button, exact: true }).click();
};
/** Answers the amount dialog (a deposit, a withdrawal, a take, fuel). */
const amountAnd = async (page, value, button, memo) => {
    const dialog = page.getByRole("dialog");
    await dialog.locator("#amount-dialog-amount").fill(value);
    if (memo !== undefined) await dialog.locator("#amount-dialog-memo").fill(memo);
    await dialog.getByRole("button", { name: button, exact: true }).click();
};

const createToken = async (page, precision, max) => {
    await nav(page, "Issue");
    await see(page, "Create a token");
    const known = new Set(await main(page).locator("[data-token]").evaluateAll((els) => els.map((e) => e.getAttribute("data-token"))));
    await page.fill("#create-precision", precision);
    await page.fill("#create-max", max);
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
    const waiting = main(page).locator(`[data-testid="pending-ownership"][data-token="${id}"]`);
    if (await waiting.count()) {
        await waiting.getByRole("button", { name: "Accept ownership" }).click();
        await toast(page, "You own the token");
    }
    await main(page).locator(`[data-testid="owned-token"][data-token="${id}"]`).getByRole("button", { name: "Mint" }).waitFor({ timeout: T });
    return id;
};
const ownedCard = (page) => main(page).locator(`[data-testid="owned-token"][data-token="${token}"]`);

/** Sends from the Send form; afterwards the page is on that token's screen. */
const send = async (page, to, value, memo) => {
    await nav(page, "Send");
    await see(page, "They may need to accept it");
    if (!(await page.locator("#send-token").innerText()).includes(`Token #${token}`)) {
        await page.locator("#send-token").click();
        await page.getByRole("option", { name: new RegExp(`Token #${token}\\b`) }).click();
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
    await step("0c", "A's fuel is a line of its own on the addresses of the network's token, apart from the balance to spend", a, async (page) => {
        // This script sends a dozen transactions from each of the two: they
        // are given fuel from the treasury first (5,000.0000 each), so that
        // what follows tests the pages and not what fuel costs.
        cli.fuel(A);
        cli.fuel(B);
        await openAddresses(page, PSI);
        const line = main(page).locator('[data-testid="fuel-line"]');
        await line.getByText("Fuel, held by vserver").waitFor({ timeout: T });
        // (Read once the treasury's gift shows: the line is kept current.)
        const end = Date.now() + T;
        for (;;) {
            fuelAtStart = units(await line.locator('[data-testid="fuel-amount"]').innerText());
            if (fuelAtStart >= 50_000_000) break;
            if (Date.now() > end) throw new Error(`the fuel line says ${amount(fuelAtStart)}: the 5,000.0000 it was given does not show`);
            await page.waitForTimeout(250);
        }
        // It is not among what is held to take back, and has no withdraw.
        if (await group(page, "trustee", "vserver").count()) throw new Error("fuel is also listed among what is held for the account");
        if (await line.getByRole("button", { name: /Withdraw/ }).count()) throw new Error("the fuel line offers a withdrawal");
        await line.getByRole("button", { name: "Add fuel" }).waitFor({ timeout: T });
        return `fuel ${amount(fuelAtStart)}; ${await snap(a, "fuel-line")}`;
    });
} else {
    console.log("SKIP 0c, 4.1, 4.2 the fuel line: the chain has no token of its own, or no psibase client was found (set PSIBASE and CHAIN_DIR)");
}

await step("0d", "A creates a token with 4 decimal places, owns it, and mints 1000", a, async (page) => {
    token = await createToken(page, "4", "1000000");
    await ownedCard(page).getByRole("button", { name: "Mint" }).click();
    await amountAnd(page, "1000", "Mint");
    await toast(page, "Minted into your balance");
    await openAddresses(page);
    await ownBalanceIs(page, "1,000.0000");
    // Nothing is held either way yet.
    await main(page).locator('[data-testid="none-held-for-me"]').waitFor({ timeout: T });
    await main(page).locator('[data-testid="none-held-for-others"]').waitFor({ timeout: T });
    return `Token #${token}; ${await snap(a, "addresses-empty")}`;
});

// ---- 1: held under the sender ------------------------------------------

await step("1.1", "A sends B 25.5: B has no balance of the token, so it is HELD under A, as a payment waiting, with its memo", a, async (page) => {
    await send(page, B, "25.5", "first try");
    await openAddresses(page);
    await ownBalanceIs(page, "974.5000");
    const row = rowOf(page, "beneficiary", B, 1);
    await row.getByText("Payment waiting").waitFor({ timeout: T });
    await row.locator('[data-testid="address-amount"]').getByText("25.5000", { exact: true }).waitFor({ timeout: T });
    await row.locator('[data-testid="waiting-memo"]').getByText("first try").waitFor({ timeout: T });
    await group(page, "beneficiary", B).locator('[data-testid="group-total"]').getByText("25.5000").waitFor({ timeout: T });
    // Either of the two takes it, whole; the sender's button is Recall.
    await hasMark(row, `You and ${B} may withdraw`);
    await hasMark(row, "All or nothing");
    await row.getByRole("button", { name: "Recall", exact: true }).waitFor({ timeout: T });
    if (await row.getByRole("button", { name: "Claim" }).count()) throw new Error("the sender is offered to claim its own payment");
    return await snap(a, "held-under-sender");
});

await step("1.2", "B sees it under A's name, to claim: it is not in B's balance", b, async (page) => {
    await openAddresses(page);
    await ownBalanceIs(page, "0.0000");
    const row = rowOf(page, "trustee", A, 1);
    await row.locator('[data-testid="address-amount"]').getByText("25.5000", { exact: true }).waitFor({ timeout: T });
    await row.locator('[data-testid="waiting-memo"]').getByText("first try").waitFor({ timeout: T });
    await see(page, `${A} holds for you`);
    await row.getByRole("button", { name: "Claim", exact: true }).waitFor({ timeout: T });
    return await snap(b, "waiting-to-claim");
});

// ---- 2: the sender recalls ---------------------------------------------

await step("2.1", "A recalls it with a memo: it is back in A's balance and A holds nothing for B", a, async (page) => {
    await rowOf(page, "beneficiary", B, 1).getByRole("button", { name: "Recall", exact: true }).click();
    await sayAnd(page, "changed my mind", "Recall");
    await toast(page, "Recalled; it is back in your balance");
    await ownBalanceIs(page, "1,000.0000");
    await group(page, "beneficiary", B).waitFor({ state: "detached", timeout: T });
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
    await row.locator('[data-testid="waiting-memo"]').getByText("second try").waitFor({ timeout: T });
    await row.getByRole("button", { name: "History", exact: true }).click();
    const entry = row.locator('[data-testid="address-history-entry"]').first();
    await entry.getByText("second try").waitFor({ timeout: T });
    await entry.getByText("By you").waitFor({ timeout: T });
    return await snap(a, "waiting-history");
});

await step("3.2", "B claims it with a memo: it is in B's balance, and nothing waits", b, async (page) => {
    await openAddresses(page);
    await rowOf(page, "trustee", A, 1).getByRole("button", { name: "Claim", exact: true }).click();
    await sayAnd(page, "got it, thanks", "Claim");
    await toast(page, "It is in your balance");
    await ownBalanceIs(page, "25.5000");
    await main(page).locator('[data-testid="none-held-for-me"]').waitFor({ timeout: T });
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
    await step("4.1", "A's fuel went down by what its transactions cost; the balance of the network's token did not pay for them", a, async (page) => {
        await openAddresses(page, PSI);
        const shown = main(page).locator('[data-testid="fuel-amount"]');
        await shown.waitFor({ timeout: T });
        fuelBefore = units(await shown.innerText());
        if (!(fuelBefore < fuelAtStart)) throw new Error(`fuel was ${amount(fuelAtStart)} and is ${amount(fuelBefore)} after A's transactions`);
        return `fuel ${amount(fuelAtStart)} -> ${amount(fuelBefore)}`;
    });
    await step("4.2", "Add fuel: 5 of the network's token leave A's balance and the fuel line goes up, without a reload", a, async (page) => {
        const balanceBefore = units(await ownBalance(page).innerText());
        await main(page).locator('[data-testid="fuel-line"]').getByRole("button", { name: "Add fuel" }).click();
        await amountAnd(page, "5", "Add fuel");
        await toast(page, "Fuel added");
        const shown = main(page).locator('[data-testid="fuel-amount"]');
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
await step("5.1", "A sets an escrow up for B before funding it: it is listed, empty, with its terms in plain words and A's standing order", a, async (page) => {
    await openAddresses(page);
    await main(page).getByRole("button", { name: "Set up an escrow" }).click();
    const form = main(page).locator('[data-testid="set-up-escrow"]');
    await form.locator("#set-up-beneficiary").fill(B);
    await form.locator("#set-up-kind").fill(String(KIND));
    await form.locator("#set-up-tag").fill("demo");
    // "I may withdraw" and the standing order are on to begin with.
    await form.locator("#set-up-beneficiaryWithdraws").click();
    await snap(a, "set-up-form");
    await form.getByRole("button", { name: "Set it up" }).click();
    await toast(page, "The escrow is set up");
    const row = rowOf(page, "beneficiary", B, KIND);
    await row.getByText("Kind 20 “demo”").waitFor({ timeout: T });
    await row.locator('[data-testid="address-amount"]').getByText("0.0000", { exact: true }).waitFor({ timeout: T });
    await hasMark(row, `You and ${B} may withdraw`);
    await hasMark(row, "Your standing order");
    const shown = await marks(row);
    if (shown.some((m) => /\d/.test(m))) throw new Error("a mark shows a number: " + shown.join(" | "));
    if (shown.includes("Anyone may deposit") || shown.includes("All or nothing")) throw new Error("terms that were not chosen are shown: " + shown.join(" | "));
    return `${shown.join(" | ")}; ${await snap(a, "escrow-set-up")}`;
});

await step("5.2", "A deposits 10 into it: the row and A's balance say so", a, async (page) => {
    const row = rowOf(page, "beneficiary", B, KIND);
    await row.getByRole("button", { name: "Deposit", exact: true }).click();
    await amountAnd(page, "10", "Deposit", "for the demo");
    await toast(page, "Moved");
    await row.locator('[data-testid="address-amount"]').getByText("10.0000", { exact: true }).waitFor({ timeout: T });
    await ownBalanceIs(page, "964.5000");
    await group(page, "beneficiary", B).locator('[data-testid="group-total"]').getByText("10.0000").waitFor({ timeout: T });
});

await step("5.3", "B sees it under A's name with A's standing order on it, and withdraws 4: a transfer out of an address that has a standing order", b, async (page) => {
    await openAddresses(page);
    const row = rowOf(page, "trustee", A, KIND);
    await row.locator('[data-testid="address-amount"]').getByText("10.0000", { exact: true }).waitFor({ timeout: T });
    await hasMark(row, `You and ${A} may withdraw`);
    await hasMark(row, `${A}'s standing order`);
    await row.getByRole("button", { name: "Withdraw", exact: true }).click();
    await amountAnd(page, "4", "Withdraw", "part of it");
    await toast(page, "Moved");
    await row.locator('[data-testid="address-amount"]').getByText("6.0000", { exact: true }).waitFor({ timeout: T });
    await ownBalanceIs(page, "29.5000");
    // The order stays on the row: it covers every transfer out of it.
    await hasMark(row, `${A}'s standing order`);
    return await snap(b, "withdrew-from-escrow");
});

await step("5.4", "A withdraws its standing order and places it again: the mark goes and comes back", a, async (page) => {
    await openAddresses(page);
    const row = rowOf(page, "beneficiary", B, KIND);
    await row.locator('[data-testid="address-amount"]').getByText("6.0000", { exact: true }).waitFor({ timeout: T });
    await row.getByRole("button", { name: "Withdraw my standing order" }).click();
    await toast(page, "Saved");
    await noMark(row, "Your standing order");
    await row.getByRole("button", { name: "Place a standing order" }).click();
    await hasMark(row, "Your standing order");
    return await snap(a, "standing-order");
});

// ---- 6: the issuer freezes, takes, unfreezes -----------------------------

await step("6.1", "A, the issuer, freezes B's balance from the Issue page, which says so", a, async (page) => {
    await nav(page, "Issue");
    const part = ownedCard(page).locator('[data-testid="freeze-balance"]');
    await part.locator("input").fill(B);
    await part.locator('[data-testid="freeze-state"]').getByText(`${B} holds 29.5000. Its balance is not frozen.`).waitFor({ timeout: T });
    await part.getByRole("button", { name: "Freeze", exact: true }).click();
    await toast(page, "Saved");
    await part.locator('[data-testid="freeze-state"]').getByText("Its balance is frozen.").waitFor({ timeout: T });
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
    if (!(await page.locator("#send-token").innerText()).includes(`Token #${token}`)) {
        await page.locator("#send-token").click();
        await page.getByRole("option", { name: new RegExp(`Token #${token}\\b`) }).click();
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
    await part.locator('[data-testid="freeze-state"]').getByText("Its balance is not frozen.").waitFor({ timeout: T });
    await openAddresses(b.page);
    await ownBalanceIs(b.page, "27.5000");
    if (await main(b.page).locator('[data-testid="own-balance"] [data-testid="mark"][data-tone="frozen"]').count()) throw new Error("B's balance is still marked Frozen");
    return await snap(b, "unfrozen");
});

console.log("\n== Problems seen on the pages (console errors, page errors, HTTP >= 400) ==");
const counted = new Map();
for (const l of problems) counted.set(l, (counted.get(l) ?? 0) + 1);
if (!counted.size) console.log("none");
for (const [l, n] of counted) console.log(`${n > 1 ? n + "x " : ""}${l}`);

const failed = results.filter((r) => !r.ok);
console.log(`\n${results.length - failed.length} passed, ${failed.length} failed${failed.length ? ": " + failed.map((r) => r.id).join(", ") : ""}`);
console.log(`accounts: ${A}, ${B}; token #${token}; screenshots in ${shots}`);
await browser.close();
process.exit(failed.length ? 1 : 0);
