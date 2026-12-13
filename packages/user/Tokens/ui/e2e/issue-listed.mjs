// A TOKEN JUST CREATED IS LISTED: someone signs up, opens the wallet's
// Issue page, creates a token, and the page lists it under "Tokens you
// issue" without being loaded again; it is still listed after a reload.
//
//   PSIBASE_HOST=<the network's name> NODE_EXTRA_CA_CERTS=<ca.pem> node issue-listed.mjs <port>
//
// Signs up as the Supervisor's browser scripts do (Supervisor/ui/e2e/signin-lib.mjs: every new account enters by
// an invite, gofractally/psibase#2532). That library takes playwright-core from node_modules, so both e2e
// directories are run from a copy that lies under a directory holding node_modules/playwright-core, e.g.
//   <dir>/node_modules/playwright-core
//   <dir>/packages/user/Tokens/ui/e2e/issue-listed.mjs
//   <dir>/packages/user/Supervisor/ui/e2e/{signin-lib,signup-steps}.mjs
import { S, T, check, done, person, rand, root, shots, signUp, step, welcome } from "../../../Supervisor/ui/e2e/signin-lib.mjs";

const A = `il${rand()}`;
const WALLET = `${S}://tokens.${root}`;
const p = await person("A", true);
// (A sign-up ends in the vault's window, which is the person's page from then on.)
let page = p.page;
let loads = 0;
const owned = () => page.locator('[data-testid="owned-token"]');
const NONE = "You issue no tokens. Create one above.";

await step(p, `${A} signs up and opens the wallet's Issue page, which says that ${A} issues no tokens`, async () => {
    // Signed out, the wallet's own page says "Log in to continue" (an older one was sent to the sign-in page at
    // once): either way the sign-in page's first screen is next, and "Create an account" on it.
    await page.goto(`${WALLET}/issuer`).catch(() => {});
    const logIn = page.getByRole("button", { name: "Log in", exact: true }).first();
    await Promise.race([logIn.waitFor({ timeout: T }).then(() => logIn.click()).catch(() => undefined), welcome(page).catch(() => undefined)]);
    await welcome(page);
    // The sign-up ends in Home; the wallet is then entered as whoever is signed in.
    await signUp(p, A, { host: `tokens.${root}` });
    page = p.page;
    await page.goto(`${WALLET}/issuer`);
    await page.locator("#create-name").waitFor({ timeout: 2 * T });
    await page.getByText(NONE).waitFor({ timeout: T });
    check((await owned().count()) === 0, "a new account is shown a token it issues");
    // Not "framenavigated": that also fires for the router's own moves.
    page.on("load", () => loads++);
});

// (Not fatal: whether a reload shows the token is asked either way.)
await step(p, "the token is created, and the page lists it under the tokens the account issues, with its name, without being loaded again", async () => {
    await page.fill("#create-name", "ta");
    await page.fill("#create-precision", "4");
    await page.fill("#create-max", "1000000");
    await page.getByRole("button", { name: "Create token" }).click();
    await page.locator("[data-sonner-toast]").filter({ hasText: "Token created" }).first().waitFor({ timeout: T });
    const said = Date.now();
    const row = owned().first();
    await row.waitFor({ timeout: 30000 }).catch(() => {
        throw new Error(`the page said "Token created" and lists no token 30 s later${loads ? "" : ", not having been loaded again"}`);
    });
    check(loads === 0, `the page was loaded again ${loads} time(s)`);
    check((await owned().count()) === 1, `${await owned().count()} tokens are listed`);
    await row.getByText(`${A}.TA`).first().waitFor({ timeout: T });
    await row.getByRole("button", { name: "Mint" }).waitFor({ timeout: T });
    check((await page.getByText(NONE).count()) === 0, "the page lists the token and says that the account issues none");
    await page.screenshot({ path: `${shots}/issue-listed.png`, fullPage: true });
    return `token ${await row.getAttribute("data-token")}, listed ${((Date.now() - said) / 1000).toFixed(1)} s after "Token created"`;
}, false);

await step(p, "after a reload the page still lists the token", async () => {
    await page.reload();
    await page.locator("#create-name").waitFor({ timeout: T });
    const row = owned().first();
    await row.waitFor({ timeout: 30000 }).catch(() => {
        throw new Error("the token is not listed after a reload either");
    });
    check((await owned().count()) === 1, `${await owned().count()} tokens are listed`);
    await row.getByText(`${A}.TA`).first().waitFor({ timeout: T });
    return `token ${await row.getAttribute("data-token")}`;
});

await done();
