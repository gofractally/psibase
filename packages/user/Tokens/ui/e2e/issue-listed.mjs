// A TOKEN JUST CREATED IS LISTED: someone signs up, opens the wallet's
// Issue page, creates a token, and the page lists it under "Tokens you
// issue" without being loaded again; it is still listed after a reload.
//
//   PSIBASE_HOST=<the network's name> NODE_EXTRA_CA_CERTS=<ca.pem> node issue-listed.mjs <port>
//
// Run from a directory that holds node_modules/playwright-core, with the
// dock walk's helpers beside it (Home/ui/e2e/lib.mjs).
import { T, carryOn, check, done, originOf, person, rand, root, shots, signUpAtWww, step } from "../../../Home/ui/e2e/lib.mjs";

const A = `il${rand()}`;
const p = await person();
const { page } = p;
let loads = 0;
const owned = () => page.locator('[data-testid="owned-token"]');
const NONE = "You issue no tokens. Create one above.";

await step(p, `${A} signs up and opens the wallet's Issue page, which says that ${A} issues no tokens`, async () => {
    await signUpAtWww(p, A);
    // (The wallet may send a newcomer to log in: a navigation cut short is not a fault.)
    const open = () => page.goto(`${originOf("tokens")}/issuer`).catch(() => {});
    await open();
    const atWallet = async () => new URL(page.url()).host === `tokens.${root}`;
    const up = async () => (await atWallet()) && (await page.locator("#create-name").isVisible().catch(() => false));
    const end = Date.now() + T * 3;
    while (!(await up())) {
        if (Date.now() > end) throw new Error(`the Issue page did not come up; at ${page.url()}`);
        const logIn = page.getByRole("button", { name: "Log in", exact: true }).first();
        if (!(await atWallet())) {
            // The supervisor asks who enters the wallet: the account just made.
            await carryOn(p, A, atWallet, 90000);
        } else if (await logIn.isVisible().catch(() => false)) {
            await logIn.click();
            await carryOn(p, A, atWallet, 90000);
            await open();
        }
        await page.waitForTimeout(300);
    }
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
    await row.getByText(`${A}.ta`).first().waitFor({ timeout: T });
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
    await row.getByText(`${A}.ta`).first().waitFor({ timeout: T });
    return `token ${await row.getAttribute("data-token")}`;
});

await done();
