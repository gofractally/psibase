// `carryOn` (./signup-steps.mjs) AGAINST A REAL SCREEN OF THE VAULT THAT HAS A BUTTON: the vault's question on the way
// into an app, answered by `carryOn`, its button pressed ONCE (gofractally/psibase#3202). On a chain, in Chromium with
// a virtual passkey, IN THE WALKS' SAFARI STORAGE MODE (the loader, Vault e2e/partitioned.mjs, without VAULT_APPROVE:
// with it the loader answers the question, and `carryOn` is not what is walked).
//
// Why this walk: carry-on.selftest.mjs holds the rule over stand-in pages, and none of the sign-in walks that are
// carried by `carryOn` meets a button of the vault's page on a chain (sign-in-flow.mjs, passkey-no-prf.mjs and
// import-key.mjs were looked at: no showing of it, no press). Here it does: someone signed in goes to the wallet BY
// ITS ADDRESS, nobody pressing. Where a browser keeps the vault's storage apart under each site, the wallet's pages
// have to be given the account's keys, and since the sign-in page went on by itself the vault's own page asks first
// ("Let <the wallet> use <the account>?").
//
//   VAULT_PARTITIONED=1 FRAMES_PARTITIONED=1 PSIBASE_HOST=<host> NODE_EXTRA_CA_CERTS=<the chain's CA> \
//   node --import <a folder that holds partitioned.mjs beside playwright-core>/partitioned.mjs \
//        carry-on-vault-question.mjs <port>
//
// Without the two switches, or with VAULT_APPROVE, it does not start: it ends with 2 and says why, before a browser
// is started. (As any browser, where the vault's storage is shared, the wallet is entered with no question: there is
// no button to press, and nothing of this to hold.)
//
// THE NAME IS DRAWN OF THE READABLE KIND (Tokens ui/e2e/names.mjs `readableName`); the first step says so.
//
// WHAT IT HOLDS:
//   - `carryOn` brings the visitor from the vault's question to the wallet (it throws where it does not);
//   - it says that it pressed the vault page's button ONCE (`did.pressed`), and of that press: the vault's page that
//     gives an app its keys (`/grant.html`), under the question as the page words it, on the button as the page
//     words it.
// What it says and does not hold: whose the wallet's session is afterwards (that is the pages' doing, and no fault of
// the walk library changes it).
//
// FAULTS IT IS HELD AGAINST, each planted alone in signup-steps.mjs `vaultButton`; the second step fails each time,
// and says:
//   a showing pressed only where it was pressed already (so never): at the limit, "did not reach <the wallet>: the
//     vault's page still shows "Let <the wallet> use <the account>?", with the button "Let <the wallet> use <the
//     account>" (<the vault>/grant.html), which could not be pressed; did: nothing; pressed on the vault's page:
//     nothing";
//   a press that is made and not written down: "carryOn says it pressed the vault page's button 0 time(s): []";
//   the screen's heading read from an element the page does not have: "the press was at <the vault>/grant.html,
//     under "", on "Let <the wallet> use <the account>"; the vault's question is at ...";
//   where the screen is, written without the page's path: "the press was at <the vault>, under ...";
//   the button's words read from the heading: "the press was at <the vault>/grant.html, under "Let <the wallet> use
//     <the account>?", on "Let <the wallet> use <the account>?"; ...".
//
// Every step prints "ok" or "FAIL"; the first failure ends the run.
import { kindOf, readableName } from "../../../Tokens/ui/e2e/names.mjs";

if (process.env.VAULT_PARTITIONED !== "1" || process.env.FRAMES_PARTITIONED !== "1" || process.env.VAULT_APPROVE === "1") {
    console.error(
        "carry-on-vault-question.mjs: not started: it is walked in the Safari storage mode (VAULT_PARTITIONED=1 FRAMES_PARTITIONED=1, with Vault e2e/partitioned.mjs loaded before it) and without VAULT_APPROVE, which would answer the vault's question in carryOn's place. Nothing was walked, and no browser was started.",
    );
    process.exit(2);
}
// (Loading signin-lib.mjs starts the browser: after the question above.)
const { S, app, carryOn, check, done, person, root, sessionSub, signUp, step, toFirstScreen, wallet } = await import("./signin-lib.mjs");

const A = process.argv[3] ?? readableName("vq7");
const a = await person("A", true);
/** The network's name as a page writes it: without the port. */
const NETWORK = root.replace(/:\d+$/, "");

await step(a, `${A} signs up on the way to ${app}`, async (page) => {
    await toFirstScreen(page);
    const did = await signUp(a, A);
    return `${kindOf(A)}; did: ${did.join(", ")}; pressed on the vault's page: ${did.pressed.length} time(s)`;
});

await step(a, `${A} goes to the wallet by its address, nobody pressing: the vault's page asks, and carryOn answers it, its button pressed ONCE`, async () => {
    // (The visitor's page is the window the sign-up ended in: `a.page`.)
    await a.page.goto(`${S}://${wallet}.${root}/`);
    const did = await carryOn(a, A, { host: `${wallet}.${root}`, limit: Number(process.env.CARRY_LIMIT ?? 45000) });
    check(did.pressed.length === 1, `carryOn says it pressed the vault page's button ${did.pressed.length} time(s): ${JSON.stringify(did.pressed)} (no question at all: is the loader loaded?)`);
    const one = did.pressed[0];
    const asks = `Let ${wallet}.${NETWORK} use ${A}`;
    check(
        one.at === `vault.${root}/grant.html` && one.heading === `${asks}?` && one.button === asks,
        `the press was at ${one.at}, under "${one.heading}", on "${one.button}"; the vault's question is at vault.${root}/grant.html, under "${asks}?", on "${asks}"`,
    );
    return `pressed once: "${one.button}" under "${one.heading}" (${one.at}); did besides: ${did.join(", ") || "nothing"}; the wallet's session then: ${(await sessionSub(a, wallet)) ?? "nobody's"}`;
});

await done(`account: ${A}`);
