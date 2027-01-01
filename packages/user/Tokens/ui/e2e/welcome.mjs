// A NEW ACCOUNT'S WELCOME PAYMENT, for every browser suite that brings a
// new account to the wallet (gofractally/psibase#2404).
//
// Nothing is accepted for a new account. A welcome that the command line
// pays it (chain-cli.mjs `fund`: 100.0000 of the network's token out of the
// payer's own balance, sent to wait) WAITS, held by the payer for it; its
// own balance is 0.0000 and it has not accepted the token. (Its fuel is
// held by the service that bills, where one does, and needs no acceptance:
// it can act at once.) Before it can pay anybody, deposit with an exchange
// or open an escrow in that token, the person accepts the token and claims
// the payment, in the wallet.
//
// `welcomeWaits` asserts the first, as the wallet shows it; `claimWelcome`
// does the second THROUGH THE PAGE, as a person does: no command line.
// Both act in the page they are given, in which the person is signed in.
//
// The token's screen shows its balances in three groups (groups.mjs): the
// welcome is the row under HELD FOR YOU whose trustee is the payer
// (`from`: `prod` unless the walk had another account pay).
//
// `giftIsOwn`, at the end, is of another thing: the gift a sign-up through
// the pages takes by itself, which the invite app carried.
import { act, heldFor, rowButton, rowSays } from "./groups.mjs";

/**
 * THE NETWORK'S TOKEN AS EVERY PAGE CALLS IT (its label, shown exactly as
 * the wallet's plugin gives it), the account that issues it, and the name
 * that account gave it. THE ONE PLACE the walks of this folder name any of
 * them. The token is `psi`, issued by the account `psi`: a token whose
 * name is its issuer's account name is called by the name alone. (Who
 * PAYS a welcome is not its issuer: it is the account whose own balance
 * the payment comes out of, so the welcome waits "from @" that account.)
 */
export const NETWORK_TOKEN = "psi";
export const NETWORK_TOKEN_ISSUER = "psi";
export const NETWORK_TOKEN_NAME = "psi";
/** Whether `text` names the network's token: its label as a word of its own (`psi` is also inside `psicl` and `psibase`). */
export const namesNetworkToken = (text) => new RegExp(`(?<![A-Za-z0-9.#-])${NETWORK_TOKEN}(?![A-Za-z0-9.#-])`).test(text);

/** What a new account is sent, as the wallet writes it. */
export const WELCOME = "100.0000";
/** Who pays a welcome unless the walk names another account: chain-cli.mjs `fund`'s own default. */
export const WELCOME_FROM = "prod";
/** The line the wallet shows wherever the new account's balance of 0 is shown; `from`: who paid the welcome. */
export const waitingLine = (from = WELCOME_FROM) => `${WELCOME} waiting from @${from}: accept ${NETWORK_TOKEN}'s terms to claim it`;
/** What the welcome's row is called: what its payer wrote (chain-cli.mjs `fund`'s memo), and that it waits. */
export const WELCOME_ROW = "Welcome · waiting";
/** What the row's button says to an account that has not accepted the token. */
export const ACCEPT_TO_CLAIM = `Accept ${NETWORK_TOKEN}'s terms to claim`;

const T = 30000;

/**
 * Brings the page to the wallet's screen of the network's token. The
 * first visit of the wallet's host by a person who signed up on another
 * app's passes the sign-in page, which asks which account the wallet is
 * to see ("Continue as …"): answered. A page already on that screen is
 * left as it is (no load).
 */
const toToken = async (page, root, psi) => {
    const url = `https://tokens.${root}/token/${psi}`;
    const there = () => {
        const u = new URL(page.url());
        return u.host === `tokens.${root}` && u.pathname === `/token/${psi}`;
    };
    const balance = page.locator('main [data-testid="token-balance"]');
    if (!there()) await page.goto(url);
    const end = Date.now() + 90000;
    let again = false;
    while (!(there() && (await balance.isVisible().catch(() => false)))) {
        if (Date.now() > end) throw new Error(`the wallet's screen of token ${psi} was not reached; at ${page.url()}`);
        for (const frame of page.frames()) {
            const button = frame.getByRole("button", { name: /^Continue as / }).first();
            if (await button.isVisible().catch(() => false)) {
                await button.click().catch(() => {});
                break;
            }
        }
        // Back on the wallet's host, at another of its pages: asked for again, once.
        if (!again && !there() && new URL(page.url()).host === `tokens.${root}` && (await page.locator('[data-testid="tabbar"]').isVisible().catch(() => false))) {
            again = true;
            await page.goto(url);
        }
        await page.waitForTimeout(400);
    }
};

const flat = async (locator) => (await locator.innerText()).replace(/\s+/g, " ").trim();

/**
 * BEFORE the person accepts: their own balance of the network's token is
 * 0.0000, they have not accepted it (the wallet offers the acceptance,
 * naming its issuer, with the link to its terms page), and
 * 100.0000 waits from whoever paid it (`from`) with the memo "Welcome", to
 * be taken only together with the acceptance. Returns the line the wallet
 * shows.
 *
 * `bills` MUST BE SAID: the account the chain names as billing, as the
 * caller's command line reads it (chain-cli.mjs `cli.billingService()`),
 * or `null` where the chain says that nobody bills. No account is named
 * here, and a caller that does not say is not taken to mean "nobody".
 */
export const welcomeWaits = async (page, { root, psi, from = WELCOME_FROM, bills }) => {
    if (bills === undefined) throw new Error("welcomeWaits is not told who bills: give `bills` (chain-cli.mjs cli.billingService()), or null where nobody does");
    const WAITING_LINE = waitingLine(from);
    await toToken(page, root, psi);
    const main = page.locator("main");
    await main.locator('[data-testid="token-balance"]').getByText("0.0000", { exact: true }).waitFor({ timeout: T });
    const line = main.locator('[data-testid="waiting-to-claim"]');
    await line.waitFor({ timeout: T });
    if ((await flat(line)) !== WAITING_LINE) throw new Error(`under the balance the wallet says "${await flat(line)}", not "${WAITING_LINE}"`);
    // Not accepted: the step is offered, with the issuer and its terms page.
    const panel = main.locator(`[data-testid="accept-token"][data-token="${psi}"]`);
    await panel.waitFor({ timeout: T });
    if ((await panel.getAttribute("data-refused")) !== "false") throw new Error("the wallet says the issuer rejected the new account");
    if ((await flat(panel.locator('[data-testid="token-issuer"]'))) !== NETWORK_TOKEN_ISSUER) throw new Error(`the accept step does not name ${NETWORK_TOKEN_ISSUER} as the issuer`);
    const terms = await panel.locator('[data-testid="issuer-terms-link"]').getAttribute("href");
    // (The terms address names a token by its own name where it has one.)
    if (terms !== `https://${NETWORK_TOKEN_ISSUER}.${root}/token/${NETWORK_TOKEN_NAME}/terms`) throw new Error(`the link to the token's terms is ${terms}`);
    await panel.getByRole("button", { name: "Accept this token", exact: true }).waitFor({ timeout: T });
    // What waits: ONE row under HELD FOR YOU, held by its payer, named by
    // what the payer wrote, the whole of it; its button accepts the token's
    // terms with the claim, and there is no plain Claim.
    const waiting = heldFor(main, from, { what: "waiting" });
    await waiting.first().waitFor({ timeout: T });
    if ((await waiting.count()) !== 1) throw new Error("more than the one payment waits for a new account");
    const says = await rowSays(waiting);
    if (says.party !== from || says.name !== WELCOME_ROW || says.figure !== WELCOME) throw new Error(`the welcome's row says ${JSON.stringify(says)}`);
    await rowButton(waiting, ACCEPT_TO_CLAIM).waitFor({ timeout: T });
    if (await rowButton(waiting, "Claim").count()) throw new Error("the payment is offered with a plain Claim to an account that has not accepted the token");
    // And the fuel it can act with, held by the service that bills (the account the chain names): not its to
    // move. Where nobody bills there is no fuel, and no such row is looked for.
    if (bills !== null) {
        const fuel = heldFor(main, bills, { what: "fuel" });
        await fuel.locator('[data-testid="row-note"]').getByText(`only @${bills} moves it`).waitFor({ timeout: T });
    }
    return WAITING_LINE;
};

/**
 * THE PERSON ACCEPTS THE NETWORK'S TOKEN AND CLAIMS THE WELCOME PAYMENT,
 * on the token's screen of the wallet: the row's button ("Accept <the token>'s
 * terms to claim"), then the form that says whose terms those are, with
 * its button "Accept token and claim" (the acceptance and the claim, one
 * transaction), after which their balance is 100.0000 and nothing waits. The wallet then asks
 * whether to take the token in automatically from now on: `always`
 * answers yes (what the suites written before this assumed of the
 * network's token: a payment of it lands), otherwise "Just this once".
 * `from`: who paid the welcome (the row's trustee).
 */
export const claimWelcome = async (page, { root, psi, always = true, from = WELCOME_FROM }) => {
    await toToken(page, root, psi);
    const main = page.locator("main");
    const waiting = heldFor(main, from, { what: "waiting" });
    await waiting.first().waitFor({ timeout: T });
    await act(page, waiting, ACCEPT_TO_CLAIM, {
        submit: "Accept token and claim",
        says: [`Accept ${NETWORK_TOKEN} and claim ${WELCOME}`, `agreeing to the terms of its issuer, @${NETWORK_TOKEN_ISSUER}`],
    });
    await main.locator('[data-testid="token-balance"]').getByText(WELCOME, { exact: true }).waitFor({ timeout: 60000 });
    await main.locator(`[data-testid="accept-token"][data-token="${psi}"]`).waitFor({ state: "detached", timeout: T });
    await waiting.waitFor({ state: "detached", timeout: T });
    await main.locator('[data-testid="waiting-to-claim"]').waitFor({ state: "detached", timeout: T });
    const offer = main.locator(`[data-testid="always-accept-offer"][data-token="${psi}"]`);
    await offer.waitFor({ timeout: T });
    await offer.getByRole("button", { name: always ? `Always accept ${NETWORK_TOKEN}` : "Just this once", exact: true }).click();
    await offer.waitFor({ state: "detached", timeout: T });
    return `${WELCOME} ${NETWORK_TOKEN} claimed; payments of it ${always ? "land from now on" : "wait to be accepted"}`;
};

/**
 * SINCE THE SIGN-UP TAKES THE GIFT (gofractally/psibase#2532): the account's first transaction, signed in the
 * vault's window, accepts the network's token and takes the invite's 100.0000. What is above (`welcomeWaits`,
 * `claimWelcome`) is of an account for which nothing was accepted, which a sign-up through the pages no longer
 * leaves.
 *
 * `giftIsOwn` asserts what the wallet shows of the new account on the token's screen: 100.0000 of its own, no
 * acceptance asked, nothing waiting from genesis. The sign-up does NOT choose that later payments of the token land
 * ("What others send waits for you"): with `always`, the person turns on "Take payments of this token in
 * automatically" under the token's details, as `claimWelcome`'s "Always accept <the token>" did for the suites that send
 * the account more of the token and expect it in the balance.
 */
export const giftIsOwn = async (page, { root, psi, always = false }) => {
    await toToken(page, root, psi);
    const main = page.locator("main");
    await main.locator('[data-testid="token-balance"]').getByText(WELCOME, { exact: true }).waitFor({ timeout: 60000 });
    if (await main.locator(`[data-testid="accept-token"][data-token="${psi}"]`).count()) throw new Error("the wallet asks the new account to accept the network's token");
    if (await main.locator('[data-testid="waiting-to-claim"]').count()) throw new Error("the wallet says something waits to be claimed");
    if (await heldFor(main, "genesis", { what: "waiting" }).count()) throw new Error("a payment from genesis waits for the new account");
    if (!always) return `${WELCOME} ${NETWORK_TOKEN} of its own; nothing waits`;
    if (!(await main.locator('[data-testid="token-details"]').count())) await main.getByRole("button", { name: "Details and settings" }).click();
    const takeIn = page.locator("#token-auto-accept");
    await takeIn.waitFor({ timeout: T });
    if ((await takeIn.getAttribute("aria-checked")) !== "true") await takeIn.click();
    await page.locator('#token-auto-accept[aria-checked="true"]').waitFor({ timeout: 60000 });
    return `${WELCOME} ${NETWORK_TOKEN} of its own; nothing waits; payments of it land from now on`;
};
