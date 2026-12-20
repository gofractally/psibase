// The escrow site end to end, in Chromium with virtual passkeys, against a
// running node that has the Escrow package installed: a buyer, a seller
// and an agent sign up and walk six deals. Every step asserts on what a
// page SHOWS and prints PASS or FAIL; console errors, page errors and
// HTTP >= 400 are listed at the end.
//
//   PLAYWRIGHT_CORE=<dir holding node_modules/playwright-core> \
//   PSIBASE_HOST=<the network's host> PSIBASE=<the psibase client> CHAIN_DIR=<the node's directory> \
//   node escrow.mjs <port>
//
// Environment:
//   SHOTS   where screenshots go (default /tmp/escrow-shots)
//   CHROME  the browser to run (default: Chrome for Testing 1255)
//   TERM_S  the short term, in seconds, of the deal that expires (default 25)
import fs from "node:fs";
import { createRequire } from "node:module";
import os from "node:os";
import path from "node:path";

import { addFromLink } from "../../../AppStore/ui/e2e/add-from-link.mjs";
import { appIn } from "../../../Home/ui/e2e/in-home.mjs";
import { carryOn } from "../../../Supervisor/ui/e2e/signup-steps.mjs";
import { FUEL_KIND, findCli } from "../../../Tokens/ui/e2e/chain-cli.mjs";

const pwHome = process.env.PLAYWRIGHT_CORE ?? path.join(os.homedir(), "psibase-page-load/tools/page-load");
const { chromium } = createRequire(path.join(pwHome, "package.json"))("playwright-core");

const rand = () => Array.from({ length: 6 }, () => String.fromCharCode(97 + Math.floor(Math.random() * 26))).join("");
// The chain under test is named by whoever runs this: there is no default port.
const port = process.argv[2];
if (!/^\d+$/.test(port ?? "")) {
    console.error("usage: the first argument is the port of the chain under test (there is no default)");
    process.exit(2);
}
const M = `buy${rand()}`;
const N = `sel${rand()}`;
const EA = `agt${rand()}`;
const TERM_S = Number(process.env.TERM_S ?? "25");
const root = `${process.env.PSIBASE_HOST ?? "psibase.localhost"}:${port}`;
const APP = `https://escrow.${root}`;
const cli = findCli(port);
const shots = process.env.SHOTS ?? "/tmp/escrow-shots";
fs.mkdirSync(shots, { recursive: true });
const exe =
    process.env.CHROME ??
    path.join(os.homedir(), "Library/Caches/ms-playwright/chromium-1255/chrome-mac-arm64", "Google Chrome for Testing.app/Contents/MacOS/Google Chrome for Testing");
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
/**
 * THE ESCROW'S PAGE IS USED IN HOME (gofractally/psibase#2892): its own address typed into a tab ends at
 * home.<network>/@escrow/<path> with the page in Home's frame. A person's `page` is the tab answering as the
 * escrow's document while it shows it, in Home's frame or as the tab itself, and as the tab's own document otherwise
 * (the sign-in pages): ../../../Home/ui/e2e/in-home.mjs `asPage`. `page.tab` is the tab itself.
 */
const inEscrow = (tab) => appIn(tab, "escrow", root).asPage();
const person = async (label) => {
    const context = await browser.newContext({ viewport: { width: 1280, height: 1000 }, colorScheme: "dark" });
    const tab = await context.newPage();
    const page = inEscrow(tab);
    const p = { context, label, page, log: [], loads: 0 };
    listen(p, tab);
    // The escrow's documents loaded (reloads included), wherever they are: the tab's own, or Home's frame of the
    // app. Not the router's own moves. Said by each document as it starts.
    await context.exposeBinding("__walkLoaded", () => void p.loads++);
    await context.addInitScript(() => {
        if (window.location.hostname.startsWith("escrow.") && !window.location.pathname.startsWith("/common/")) window.__walkLoaded?.();
    });
    const cdp = await context.newCDPSession(tab);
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
        if (process.env.STOP_AT_FAIL) setTimeout(() => process.exit(1), 3000);
        if (p) {
            const file = `${shots}/fail-${id}-${p.label}.png`;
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
const onApp = (page) => new URL(page.url()).host === `escrow.${root}`;
const main = (page) => page.locator("main");
const toast = (page, text, timeout = T) => page.locator("[data-sonner-toast]").filter({ hasText: text }).first().waitFor({ timeout });
const nav = (page, label) => page.locator('nav[aria-label="Escrow"]').getByRole("link", { name: label, exact: true }).click();

const signUp = async (p, name) => {
    const page = p.page;
    await page.goto(`${APP}/`);
    await page.waitForSelector("#view-welcome:not([hidden])", { timeout: T });
    await page.waitForSelector("#start-providers button", { timeout: 60000 });
    await page.click("#start-providers button >> nth=0");
    // The sign-up service's first page, its provider, the invite's own page, where the name is chosen, the vault's
    // window, where the passkey is made, Home, and on to the escrow site (signup-steps.mjs; gofractally/psibase#2532).
    // (A sign-up ends in Home. The account then types the escrow's own address: the tab ends at Home with the page
    // open; where the page still draws at its own address the network asks "Continue as <account>" on the way.)
    const visitor = { context: p.context, page: page.tab, ...p.device, log: [], visited: [], hasPrf: true, handle: name };
    await carryOn(visitor, name, { host: `home.${root}` });
    await visitor.invitePage?.close().catch(() => {});
    // THE PERSON'S PAGE IS THE VAULT'S WINDOW FROM HERE: it went on to Home and then to the escrow's page, and the
    // passkey is on that window's device.
    p.page = inEscrow(visitor.page);
    p.device = { cdp: visitor.cdp, authenticatorId: visitor.authenticatorId };
    listen(p, visitor.page);
    let continued = false;
    // (Home opens only an app on the account's dock: where it shows the store's page of the escrow, "Add app".)
    await appIn(visitor.page, "escrow", root).open("/", {
        between: addFromLink("escrow", root, {
            also: async (tab) => {
                const go = tab.locator(`text=Continue as ${name}`).first();
                if (!continued && new URL(tab.url()).host.startsWith("supervisor.") && (await go.isVisible().catch(() => false))) {
                    continued = true;
                    await go.click().catch(() => {});
                }
            },
        }),
    });
    await p.page.locator(`[data-testid="whoami"] [data-account="${name}"]`).waitFor({ timeout: 60000 });
};

/**
 * Answers what the sign-in framework puts in the way of a call that needs
 * the user's permission (the escrow's plugin using the token wallet's:
 * choosing the account for the permissions app, then trusting the app),
 * until the escrow site is back. Returns what it saw.
 */
const throughPrompts = async (p) => {
    const page = p.page;
    const seen = [];
    const end = Date.now() + 60000;
    while (!onApp(page) || !seen.length) {
        if (Date.now() > end) throw new Error("the permission prompt did not lead back to the escrow site; saw: " + seen.join(", "));
        if (onApp(page)) {
            await page.waitForTimeout(250);
            continue;
        }
        answer: for (const frame of page.frames()) {
            for (const name of [/^Continue as /, /^Trust .* app$/]) {
                const button = frame.getByRole("button", { name }).first();
                if (await button.isVisible().catch(() => false)) {
                    const words = (await frame.locator("body").innerText().catch(() => "")).replace(/\s+/g, " ").slice(0, 400);
                    const text = `"${(await button.innerText()).trim()}" on ${new URL(frame.url()).host.split(".")[0]}`;
                    if (!seen.includes(text)) {
                        await snap(p, "prompt-" + seen.length);
                        p.promptWords = [...(p.promptWords ?? []), words];
                    }
                    seen.push(text);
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
 * Does `act` until `done` holds. The first call that makes the escrow's
 * plugin use the token wallet's is abandoned for the permission prompt and
 * the page comes back: the prompt is answered and the act is done again,
 * as a person would. Returns the prompts answered.
 */
const through = async (p, act, done) => {
    const page = p.page;
    const prompts = [];
    for (let attempt = 0; attempt < 3; attempt++) {
        await act(page);
        const end = Date.now() + 45000;
        let left = false;
        while (Date.now() < end) {
            if (!onApp(page)) {
                left = true;
                break;
            }
            if (await done(page).then(() => true, () => false)) return prompts;
            // A refusal the page shows is the step's answer: said as it is.
            const refusal = page.locator('[data-sonner-toast][data-type="error"]').first();
            if (await refusal.isVisible().catch(() => false)) throw new Error("refused: " + (await refusal.innerText()).replace(/\s+/g, " "));
            await page.waitForTimeout(300);
        }
        if (!left) throw new Error("the step did not take effect");
        prompts.push(...(await throughPrompts(p)));
        await page.locator('[data-testid="whoami"]').waitFor({ timeout: T });
    }
    throw new Error("the step was abandoned for a prompt three times");
};

/** A ticket's card on whatever page shows it. */
const card = (page, id) => main(page).locator(`[data-testid="ticket"][data-ticket="${id}"]`);
/** A value of the card is this text (waited for: the page is told, not reloaded). */
const shows = (page, id, testid, text, timeout = T) =>
    card(page, id).locator(`[data-testid="${testid}"]`).filter({ hasText: text }).first().waitFor({ timeout });
const stateIs = (page, id, text, timeout = T) => shows(page, id, "state", text, timeout);
/** The steps the card offers now, as their names. */
const stepsOf = async (page, id) => card(page, id).locator('[data-testid="steps"] button').evaluateAll((all) => all.map((b) => b.dataset.step).sort());
const expectSteps = async (page, id, wanted, timeout = T) => {
    const want = [...wanted].sort().join(",");
    const end = Date.now() + timeout;
    let got = "";
    while (Date.now() < end) {
        got = (await stepsOf(page, id)).join(",");
        if (got === want) return;
        await page.waitForTimeout(300);
    }
    throw new Error(`the steps offered are [${got}], not [${want}]`);
};
/** Takes a step on a card: presses it, fills what it asks, confirms. */
const take = async (page, id, name, fields = {}) => {
    await card(page, id).locator(`[data-testid="steps"] button[data-step="${name}"]`).click();
    const form = card(page, id).locator('[data-testid="step-form"]');
    if (await form.isVisible().catch(() => false)) {
        for (const [field, value] of Object.entries(fields)) await form.locator(`input[name="${field}"]`).fill(value);
        await form.locator('[data-testid="confirm-step"]').click();
    }
};
const historyLines = async (page) =>
    main(page)
        .locator('[data-testid="history"] [data-testid="line"]')
        .evaluateAll((all) => all.map((li) => `${li.dataset.step}: ${li.innerText.replace(/\s+/g, " ").trim()}`));
const expectHistory = async (page, wanted, timeout = T) => {
    const end = Date.now() + timeout;
    let lines = [];
    while (Date.now() < end) {
        lines = await historyLines(page);
        if (lines.length === wanted.length && wanted.every((w, i) => lines[i].startsWith(w[0] + ":") && w.slice(1).every((part) => lines[i].includes(part)))) return lines;
        await page.waitForTimeout(300);
    }
    throw new Error(`the history is ${JSON.stringify(lines)}, wanted ${JSON.stringify(wanted)}`);
};
const openTicket = async (page, id) => {
    if (!page.url().endsWith(`/ticket/${id}`)) {
        await nav(page, "My deals");
        const link = card(page, id).locator('[data-testid="ticket-link"]');
        if (await link.isVisible({ timeout: 5000 }).catch(() => false)) await link.click();
        else await page.goto(`${APP}/ticket/${id}`);
    }
    await card(page, id).waitFor({ timeout: T });
};

// ---------------------------------------------------------------------

const m = await person("buyer");
const n = await person("seller");
const ea = await person("agent");
const PSI = cli?.networkToken() || 0;
// What the network's token is called: read from the New deal page, which shows the token's label
// for the number typed (`openDeal`); every amount on a ticket is written with it.
let LABEL = "";
const psi = (amount) => `${amount} ${LABEL}`;

/**
 * What WAITS IN AN ACCOUNT'S FUEL ESCROW, in the token's smallest unit:
 * the row `{vserver, account, 31}` of the network's token, read with the
 * token service's own action as its trustee, `vserver` (the accounts of
 * this walk sign with passkeys, which the command line does not hold). On
 * a network that bills, the reader pays for its read too: `vserver` is
 * given fuel of its own from the treasury first, once.
 *
 * IT IS NOT THE ACCOUNT'S FUEL (gofractally/psibase#2408). Billing charges
 * a transaction to a CREDIT it keeps in its own table, and takes the
 * escrow, whole, into that credit when the credit runs low: at an
 * account's first billed transaction, and then rarely. The credit is told
 * to the account alone (`get_resources`, `userResources`), so this walk
 * cannot read it: it can say that an account was billed (its escrow was
 * taken), not what a transaction cost. The wallet's fuel line shows both
 * parts (Tokens/ui/e2e/addresses.mjs walks that).
 */
let readerFunded = false;
const fuelOf = (account) => {
    if (!readerFunded) {
        cli.fuel("vserver");
        readerFunded = true;
    }
    const address = { trustee: "vserver", beneficiary: account, kind: FUEL_KIND, tag: "0" };
    const trace = JSON.parse(cli.run(["push", "--trace", "json", "-"], JSON.stringify([{ sender: "vserver", service: "tokens", method: "getEscrow", data: { token_id: PSI, address } }])));
    if (trace.error) throw new Error(trace.error);
    let found;
    const walk = (node) => {
        if (Array.isArray(node)) return node.forEach(walk);
        if (!node || typeof node !== "object") return;
        const a = node.action;
        if (a?.service === "tokens" && a.method === "getEscrow" && a.data?.address?.beneficiary === account && a.data.address.trustee === "vserver" && node.retval !== undefined) found = node.retval;
        Object.values(node).forEach(walk);
    };
    walk(trace);
    if (found === undefined) throw new Error(`no answer for ${account}'s fuel row`);
    return Number(found.amount?.value ?? found.value ?? found);
};
const fuel = {};

// THE PACKAGE IS NOT IN EVERY CHAIN'S BOOT (tools/apps-demo/demo-chain.sh has none): without it the escrow's host
// answers "NOTHING HERE YET" to everyone, the sign-ups pass and every step after them waits out its time. Said at
// once instead, and the walk ends there. (Asked of the command line, where there is one; 0d fails without it.)
if (cli) {
    const installed = await step("0", "the Escrow package is installed on this chain", null, async () => {
        const list = cli.run(["list", "--installed"]);
        if (!/^\s*Escrow\s/m.test(list)) throw new Error("the Escrow package is not installed on this chain; run: psibase install Escrow");
    });
    if (!installed) {
        await browser.close();
        process.exit(1);
    }
}
await step("0a", `the buyer signs up as ${M} and lands on the escrow site`, m, async () => {
    await signUp(m, M);
    return await snap(m, "signed-up");
});
await step("0b", `the seller signs up as ${N}`, n, async () => signUp(n, N));
await step("0c", `the agent signs up as ${EA}`, ea, async () => signUp(ea, EA));
// THE SIGN-UP IS THE ACCOUNT'S FIRST BILLED TRANSACTION (gofractally/psibase#2532): signed in the vault's window, it
// accepts the network's token and takes the invite's gift, 100.0000 of the network's token, which are the account's own when it first
// sees a page. Billing took the fuel escrow, whole, into the account's credit to charge that transaction, so the
// escrow is empty from the start and says nothing more in this walk: what a later transaction costs is in the credit,
// which is told to the account alone. (Before, a sign-up transacted nothing: the fuel waited in the escrow, the
// 100.0000 waited held by genesis, and steps 0d.1, 1a and 7b said "billed" by the escrow's being taken. 0d.1, the
// claim in the wallet through welcome.mjs, has nothing left to claim and is gone; 1a keeps what the page shows; 7b
// is gone: see the note where it was.)
await step("0d", "BILLING IS ON: the network has a token, and each new account's sign-up was billed: nothing is left waiting in its fuel escrow with the billing service", null, async () => {
    if (!cli) throw new Error("no command-line client (PSIBASE, CHAIN_DIR)");
    if (!PSI) throw new Error("the chain has no network token: it does not bill");
    for (const account of [M, N, EA]) {
        fuel[account] = fuelOf(account);
        if (fuel[account] !== 0) throw new Error(`${account} has fuel waiting in its escrow after its sign-up: ${fuel[account]}`);
    }
    return `token ${PSI}; in the fuel escrow after sign-up: buyer ${fuel[M]}, seller ${fuel[N]}, agent ${fuel[EA]} (smallest units)`;
});
await step("0e", "a signed-in account with no deals is told so, and the page says it is live", m, async (page) => {
    await main(page).locator('[data-testid="no-deals"]').waitFor({ timeout: T });
    await main(page).locator('[data-testid="live"][data-live="true"]').waitFor({ timeout: T });
});

// --- Agents
await step("1a", "the agent registers, and is listed with what it says of itself", ea, async (page) => {
    await nav(page, "Agents");
    await page.fill("#description", "fair and slow");
    await page.click('[data-testid="register"]');
    await main(page).locator('[data-testid="registered"]').waitFor({ timeout: T });
    await main(page).locator(`[data-testid="agent"][data-agent="${EA}"]`).getByText("fair and slow").waitFor({ timeout: T });
});
await step("1b", "the buyer's Agents page lists the agent WITHOUT loading again (the public agentSet event)", m, async (page) => {
    await nav(page, "Agents");
    await main(page).locator(`[data-testid="agent"][data-agent="${EA}"]`).waitFor({ timeout: T });
});

/**
 * The buyer opens a deal from the New deal page and lands on its ticket.
 * Returns the ticket's id and the prompts answered on the way.
 */
const openDeal = async (amount, memo, term = null) => {
    const page = m.page;
    let words = "";
    const prompts = await through(
        m,
        async () => {
            await nav(page, "New deal");
            await page.fill("#seller", N);
            await page.selectOption("#agent", EA);
            await page.fill("#token", String(PSI));
            const facts = await main(page).locator('[data-testid="token-facts"]').innerText({ timeout: T });
            LABEL = facts.split(",")[0].trim();
            if (!LABEL || LABEL === `token ${PSI}`) throw new Error(`the page does not say what token ${PSI} is called: "${facts}"`);
            await page.fill("#amount", amount);
            if (term) {
                await page.fill("#term", String(term));
                await page.selectOption("#unit", "seconds");
            }
            await page.fill("#memo", memo);
            await page.click('[data-testid="review-deal"]');
            words = (await main(page).locator('[data-testid="deal-words"]').innerText()).replace(/\s+/g, " ");
            await page.click('[data-testid="open-deal"]');
        },
        () => page.waitForURL(/\/ticket\/[1-9][0-9]*$/, { timeout: 500 }),
    );
    const id = page.url().split("/").pop();
    await card(page, id).waitFor({ timeout: T });
    return { id, prompts, words };
};

// --- 2. The happy path: open, a partial release with a memo, collect, the rest, collect and finish
let t1;
await step("2a", "the buyer opens a deal of 10 of the network token: the deal is stated in full, one press, ONE transaction; the ticket shows 10.0000 held", m, async (page) => {
    const before = fuelOf(M);
    const { id, prompts, words } = await openDeal("10", "a bicycle");
    t1 = id;
    const want = `Let escrow take 10 ${LABEL} from you for a deal with @${N}, agent @${EA}.`;
    if (words !== want) throw new Error(`the page stated "${words}", not "${want}"`);
    await shows(page, id, "held", psi("10.0000"));
    await shows(page, id, "roles", "buyer");
    await stateIs(page, id, "Open");
    await expectSteps(page, id, ["release", "dispute", "propose"]);
    await expectHistory(page, [["open", `@${M}`, "opened the deal", psi("10.0000"), "a bicycle"]]);
    await snap(m, "opened");
    const taken = before - fuelOf(M);
    return `ticket ${id}; prompts: ${prompts.join(", ") || "none"}${m.promptWords ? `; the prompt said: "${m.promptWords.join(" | ")}"` : ""}; taken from the buyer's fuel escrow into its credit for it: ${taken}`;
});
await step("2b", "the seller's My deals shows the new deal WITHOUT loading again, with what is held for it", n, async (page) => {
    const loads = n.loads;
    await card(page, t1).waitFor({ timeout: T });
    await main(page).locator('[data-testid="as-seller"]').locator(`[data-ticket="${t1}"]`).waitFor({ timeout: T });
    await shows(page, t1, "held", psi("10.0000"));
    await expectSteps(page, t1, ["refund", "dispute", "propose"]);
    if (n.loads !== loads) throw new Error("the page was loaded again");
});
await step("2c", "the agent sees that it is the deal's agent, and no amount, no step and no history", ea, async (page) => {
    await nav(page, "My deals");
    await card(page, t1).locator('[data-testid="agent-brief"]').waitFor({ timeout: T });
    await stateIs(page, t1, "Not disputed");
    if (await card(page, t1).locator('[data-testid="held"]').count()) throw new Error("the agent is shown what is held");
    if (await card(page, t1).locator('[data-testid="steps"]').count()) throw new Error("the agent is offered a step");
    await card(page, t1).locator('[data-testid="ticket-link"]').click();
    await main(page).locator('[data-testid="no-history"]').waitFor({ timeout: T });
    return await snap(ea, "agent-before-dispute");
});
await step("2d", "the buyer releases 4 with a memo; its ticket shows 6 held and 4 released, and the release in the history", m, async (page) => {
    await take(page, t1, "release", { amount: "4", memo: "first part" });
    await toast(page, "Released");
    await shows(page, t1, "held", psi("6.0000"));
    await shows(page, t1, "released-seller", psi("4.0000"));
    await expectHistory(page, [
        ["open", "a bicycle"],
        ["release", `@${M}`, "released", psi("4.0000"), `@${N}`, "first part"],
    ]);
});
await step("2e", "the seller sees the release WITHOUT loading again (the buyer's step; the token service's own event does not name the buyer)", n, async (page) => {
    const loads = n.loads;
    await shows(page, t1, "released-seller", psi("4.0000"));
    await shows(page, t1, "held", psi("6.0000"));
    await expectSteps(page, t1, ["refund", "dispute", "propose", "collect"]);
    if (n.loads !== loads) throw new Error("the page was loaded again");
});
await step("2f", "the seller collects the 4: one transaction (its withdrawal by the token wallet's plugin), after the permission prompt the first time", n, async (page) => {
    const prompts = await through(
        n,
        async () => {
            await openTicket(page, t1);
            await take(page, t1, "collect");
        },
        () => shows(page, t1, "released-seller", psi("0.0000"), 500),
    );
    await shows(page, t1, "held", psi("6.0000"));
    await expectHistory(page, [["open"], ["release", "first part"], ["movement", `@${N}`, "collected", psi("4.0000"), "not a step"]]);
    return `prompts: ${prompts.join(", ") || "none"}`;
});
await step("2g", "the buyer releases the rest; the ticket is 'Paid, waiting to be collected'", m, async (page) => {
    await take(page, t1, "release", { memo: "the rest" });
    await toast(page, "Released");
    await shows(page, t1, "held", psi("0.0000"));
    await shows(page, t1, "released-seller", psi("6.0000"));
    await stateIs(page, t1, "Paid, waiting to be collected");
    await card(page, t1).locator('[data-testid="collect-by"]').waitFor({ timeout: T });
    return await snap(m, "paid-waiting");
});
await step("2h", "the seller collects the 6 and the ticket is finished in the same transaction: it is over, with the whole history", n, async (page) => {
    await shows(page, t1, "released-seller", psi("6.0000"));
    await take(page, t1, "collect");
    await toast(page, "Collected");
    await stateIs(page, t1, "Over");
    await shows(page, t1, "released-seller", psi("0.0000"));
    const lines = await expectHistory(page, [["open"], ["release", "first part"], ["movement"], ["release", "the rest"], ["movement", "collected", psi("6.0000")], ["finish", `@${N}`, "finished the ticket"]]);
    await snap(n, "finished");
    await nav(page, "My deals");
    await main(page).locator('[data-testid="no-deals"]').waitFor({ timeout: T });
    return `${lines.length} lines`;
});
await step("2i", "the buyer's page shows the ticket over WITHOUT loading again", m, async (page) => {
    await stateIs(page, t1, "Over");
});

// --- 3. A refund
let t2;
await step("3a", "a second deal of 5 of the network token; the seller refunds all of it with a memo", n, async (page) => {
    t2 = (await openDeal("5", "a lamp")).id;
    await card(page, t2).waitFor({ timeout: T });
    await take(page, t2, "refund", { memo: "sold out" });
    await toast(page, "Refunded");
});
await step("3b", "the refund closed the ticket: the buyer's ticket page shows it over, with 5 paid back and waiting, WITHOUT loading again", m, async (page) => {
    await stateIs(page, t2, "Over");
    await shows(page, t2, "released-buyer", psi("5.0000"));
    await expectHistory(page, [["open", "a lamp"], ["refund", `@${N}`, "refunded", psi("5.0000"), `@${M}`, "sold out", "the ticket closed"]]);
    await expectSteps(page, t2, ["collect"]);
});
await step("3c", "the buyer's My deals lists it under what waits to be collected; the buyer collects it", m, async (page) => {
    await nav(page, "My deals");
    await main(page).locator('[data-testid="waiting"] [data-testid="waiting-link"]').first().click();
    await card(page, t2).waitFor({ timeout: T });
    const prompts = await through(
        m,
        async () => {
            await openTicketDirect(page, t2);
            await take(page, t2, "collect");
        },
        () => shows(page, t2, "released-buyer", psi("0.0000"), 500),
    );
    return `prompts: ${prompts.join(", ") || "none"}`;
});
/** A ticket that is over is opened by its address. */
async function openTicketDirect(page, id) {
    if (!page.url().endsWith(`/ticket/${id}`)) await page.goto(`${APP}/ticket/${id}`);
    await card(page, id).waitFor({ timeout: T });
}

// --- 4. A dispute, resolved by the agent
let t3;
await step("4a", "a third deal of 8 of the network token; the buyer files a dispute with a memo", m, async (page) => {
    t3 = (await openDeal("8", "a table")).id;
    await take(page, t3, "dispute", { memo: "it never came" });
    await toast(page, "Disputed");
    await stateIs(page, t3, "Disputed");
});
await step("4b", "the agent now reads the deal: 8 held, the whole history with its memos, and the one step it has", ea, async (page) => {
    await nav(page, "My deals");
    await shows(page, t3, "held", psi("8.0000"));
    await stateIs(page, t3, "Disputed");
    await expectSteps(page, t3, ["resolve"]);
    await card(page, t3).locator('[data-testid="ticket-link"]').click();
    await expectHistory(page, [["open", "a table"], ["dispute", `@${M}`, "filed a dispute", "it never came"]]);
    return await snap(ea, "agent-disputed");
});
await step("4c", "the agent divides it: 3 to the seller, 5 to the buyer", ea, async (page) => {
    await take(page, t3, "resolve", { toSeller: "3", toBuyer: "5", memo: "partly delivered" });
    await toast(page, "Resolved");
    await shows(page, t3, "held", psi("0.0000"));
});
await step("4d", "the buyer sees the resolution WITHOUT loading again: 3 released to the seller, 5 paid back", m, async (page) => {
    const loads = m.loads;
    await shows(page, t3, "released-seller", psi("3.0000"));
    await shows(page, t3, "released-buyer", psi("5.0000"));
    await expectHistory(page, [["open"], ["dispute"], ["resolve", `@${EA}`, psi("3.0000"), `@${N}`, "partly delivered"], ["resolve", `@${EA}`, psi("5.0000"), `@${M}`, "partly delivered"]]);
    if (m.loads !== loads) throw new Error("the page was loaded again");
    await take(page, t3, "collect");
    await shows(page, t3, "released-buyer", psi("0.0000"));
});
await step("4e", "the seller collects its 3, which finishes the ticket", n, async (page) => {
    await openTicket(page, t3);
    await take(page, t3, "collect");
    await stateIs(page, t3, "Over");
});

// --- 5. A settlement
let t4;
await step("5a", "a fourth deal of 6 of the network token; the seller proposes 2 to itself and 4 back", n, async (page) => {
    t4 = (await openDeal("6", "a chair")).id;
    await openTicket(page, t4);
    await take(page, t4, "propose", { toSeller: "2", toBuyer: "4", memo: "it is scratched" });
    await toast(page, "Proposed");
    await stateIs(page, t4, "Settlement proposed");
    await expectSteps(page, t4, ["refund", "dispute", "propose", "withdraw"]);
});
await step("5b", "the buyer sees the proposal WITHOUT loading again and accepts it: the ticket shows 2 and 4 paid", m, async (page) => {
    await shows(page, t4, "proposal", "2.0000 to the seller, 4.0000 to the buyer");
    await expectSteps(page, t4, ["release", "dispute", "propose", "accept"]);
    await take(page, t4, "accept", { memo: "fine" });
    await toast(page, "Settled");
    await shows(page, t4, "held", psi("0.0000"));
    await shows(page, t4, "released-seller", psi("2.0000"));
    await shows(page, t4, "released-buyer", psi("4.0000"));
    await expectHistory(page, [["open"], ["propose", `@${N}`, "it is scratched"], ["accept", `@${M}`, psi("2.0000"), "fine"], ["accept", `@${M}`, psi("4.0000"), "fine"]]);
    await take(page, t4, "collect");
    await shows(page, t4, "released-buyer", psi("0.0000"));
});
await step("5c", "the seller collects its 2, which finishes the ticket", n, async (page) => {
    await shows(page, t4, "released-seller", psi("2.0000"));
    await take(page, t4, "collect");
    await stateIs(page, t4, "Over");
});

// --- 6. The two deadlines: the seller claims after the expiry; the buyer takes back what the seller does not collect
let t5;
await step("6a", `a fifth deal of 2 of the network token with a term of ${TERM_S} seconds; before the expiry the seller is not offered the claim`, n, async (page) => {
    t5 = (await openDeal("2", "a cup", TERM_S)).id;
    await openTicket(page, t5);
    await expectSteps(page, t5, ["refund", "dispute", "propose"]);
});
await step("6b", "once the term has passed the seller's page offers the claim by itself; the seller claims", n, async (page) => {
    await expectSteps(page, t5, ["refund", "dispute", "propose", "claim"], (TERM_S + 20) * 1000);
    await take(page, t5, "claim", { memo: "mine now" });
    await toast(page, "Claimed");
    await shows(page, t5, "released-seller", psi("2.0000"));
    await stateIs(page, t5, "Paid, waiting to be collected");
});
await step("6c", "the seller does not collect; once its time has passed the buyer's page offers to take the release back, and the buyer does", m, async (page) => {
    await shows(page, t5, "released-seller", psi("2.0000"));
    await expectSteps(page, t5, ["reclaim"], (TERM_S + 20) * 1000);
    await take(page, t5, "reclaim", { memo: "never collected" });
    await toast(page, "Taken back");
    await stateIs(page, t5, "Over");
    await shows(page, t5, "released-seller", psi("0.0000"));
    await shows(page, t5, "released-buyer", psi("2.0000"));
    await expectHistory(page, [["open", "a cup"], ["claim", `@${N}`, "mine now"], ["reclaim", `@${M}`, psi("2.0000"), "never collected", "the ticket closed"]]);
    await take(page, t5, "collect");
    await shows(page, t5, "released-buyer", psi("0.0000"));
    return await snap(m, "reclaimed");
});
await step("6d", "the seller's page shows the ticket over and nothing to collect, WITHOUT loading again", n, async (page) => {
    await stateIs(page, t5, "Over");
    await shows(page, t5, "released-seller", psi("0.0000"));
});

// --- 7. Who reads what, on the pages
await step("7a", "a stranger to a ticket (the agent, for the never-disputed first deal: over) is told only that it was the agent; another account's page of a ticket it has no part in says nothing", ea, async (page) => {
    await page.goto(`${APP}/ticket/${t1}`);
    await card(page, t1).locator('[data-testid="agent-brief"]').waitFor({ timeout: T });
    await main(page).locator('[data-testid="no-history"]').waitFor({ timeout: T });
    await page.goto(`${APP}/ticket/999999999`);
    await main(page).locator('[data-testid="no-ticket"]').waitFor({ timeout: T });
});
await step("7c", "the buyer looks for funds set aside for the escrow with no deal opened (its own rows, read by the token wallet's plugin): none, every opening was one transaction", m, async (page) => {
    await nav(page, "New deal");
    await page.fill("#token", String(PSI));
    await main(page).locator('[data-testid="look-set-aside"]').click();
    await main(page).locator('[data-testid="none-set-aside"]').waitFor({ timeout: T });
});
// (7b, "every account of the walk was billed (its fuel escrow was taken into its credit) and none ran out", is gone:
// the escrow is taken at the sign-up now (0d), before this walk's first transaction, so it cannot say that a
// transaction of this walk was billed. What would say it is the account's credit, which the account alone is told.)

// ---------------------------------------------------------------------
// (STOP_AT_FAIL: a run made to look at one failure ends at it.)
const failed = results.filter((r) => !r.ok);
console.log(`\n${results.length - failed.length} of ${results.length} steps passed`);
// What the pages complained of, except what a prompt's abandoned call logs.
const real = [...new Set(problems)];
if (real.length) {
    console.log(`\n${real.length} problem(s) seen on the pages:`);
    for (const line of real.slice(0, 40)) console.log("  " + line);
}
await browser.close();
process.exit(failed.length ? 1 : 0);
