// A TOKEN'S PUBLIC TOTALS ON ITS PAGE (gofractally/psibase#2470): someone
// signs up, opens the network token's page in the wallet, and reads how
// much it is used: the accounts holding it, the transfers between
// accounts and their amount, and what went into or out of an app's
// keeping, each a line in plain words with a figure.
//
//   PSIBASE_HOST=<the network's name> NODE_EXTRA_CA_CERTS=<ca.pem> node stats.mjs <port>
//
// Run from a directory that holds node_modules/playwright-core, with the
// dock walk's helpers beside it (Home/ui/e2e/lib.mjs).
//
// THE WALLET IS WHEREVER THE NETWORK SHOWS IT (gofractally/psibase#2892): its own address is typed into the tab, and
// its page is then the tab's own document or Home's frame of the wallet. `page` is the tab answering as the wallet's
// document (Home/ui/e2e/in-home.mjs `asPage`); `p.page` is the tab itself.
import { T, carryOn, check, done, originOf, person, rand, root, shots, signUpAtWww, step } from "../../../Home/ui/e2e/lib.mjs";
import { appIn } from "../../../Home/ui/e2e/in-home.mjs";

const A = `st${rand()}`;
const p = await person();
const wallet = appIn(p.page, "tokens", root);
const page = wallet.asPage();

await step(p, `${A} signs up and opens the wallet's page of the network's token`, async () => {
    await signUpAtWww(p, A);
    // (The wallet may send a newcomer to log in: a navigation cut short is not a fault.)
    const open = () => page.goto(`${originOf("tokens")}/token/1`).catch(() => {});
    await open();
    const atWallet = async () => !!wallet.where();
    const up = async () => (await atWallet()) && (await page.locator('[data-testid="token-title"]').isVisible().catch(() => false));
    const end = Date.now() + T * 3;
    while (!(await up())) {
        if (Date.now() > end) throw new Error(`the token's page did not come up; the tab is at ${p.page.url()}`);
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
    return (await page.locator('[data-testid="token-title"]').innerText()).trim();
});

await step(p, "the page says how much the token is used: four lines in plain words, each with a figure, and an (i) that says what is counted", async () => {
    // The token's details open with the (i) beside its name.
    if (!(await page.locator('[data-testid="token-details"]').count())) await page.getByRole("button", { name: "Details and settings" }).first().click();
    const use = page.locator('[data-testid="token-use"]').first();
    await use.waitFor({ timeout: T });
    const line = async (key) => (await use.locator(`[data-testid="token-use-${key}"]`).innerText()).replace(/\s+/g, " ").trim();
    const lines = { holders: await line("holders"), transfers: await line("transfers"), volume: await line("volume"), custody: await line("custody") };
    check(/^Accounts holding it [\d,]+$/.test(lines.holders), lines.holders);
    check(/^Transfers between accounts [\d,]+$/.test(lines.transfers), lines.transfers);
    check(/^Amount transferred [\d,]+\.\d{4}$/.test(lines.volume), lines.volume);
    check(/^Moved into or out of an app’s keeping [\d,]+ times?, [\d,]+\.\d{4}$/.test(lines.custody), lines.custody);
    // The network gave this account its welcome and its fuel: the token has moved.
    check(Number(lines.transfers.replace(/\D/g, "")) >= 1, `no transfer is counted: ${lines.transfers}`);
    const text = (await use.innerText()).toLowerCase();
    for (const word of ["trustee", "beneficiary", "escrow", "custody"]) check(!text.includes(word), `the section says "${word}"`);
    await use.locator('[data-testid="info"]').click();
    await page.locator('[data-testid="info-text"]').getByText("A transfer is counted when tokens become another account’s").waitFor({ timeout: T });
    await page.keyboard.press("Escape");
    await use.scrollIntoViewIfNeeded();
    await page.screenshot({ path: `${shots}/token-use.png`, fullPage: true });
    return Object.values(lines).join(" | ");
});

await done();
