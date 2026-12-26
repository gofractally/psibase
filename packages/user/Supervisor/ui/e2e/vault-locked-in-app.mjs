// A transaction in an app's page that needs the account's signature while
// the account's vault is locked (gofractally/psibase#2334, section 8): the
// visitor is taken to the vault's page, the passkey unlocks the vault, the
// page says that what they were doing was not sent and is to be done again,
// and back in the app it goes through with no passkey.
//
//   PSIBASE_HOST=<host> NODE_EXTRA_CA_CERTS=~/.psibase-dev-ca/ca.pem node vault-locked-in-app.mjs <port>
//
// (with signin-lib.mjs beside it). The app is the network's wallet, and the
// transaction is creating a token there.
import { PROVIDER, S, T, accounts, carryOn, check, done, person, prompts, readableName, root, sessionSub, step, wallet, welcome } from "./signin-lib.mjs";

const A = readableName("vl1");
accounts({ A });
const WALLET = `${S}://${wallet}.${root}`;
const a = await person("A", true);

const toIssue = async (page) => {
    await page.goto(`${WALLET}/`);
    await page.getByRole("link", { name: "Issue", exact: true }).first().click({ timeout: T });
    await page.locator("#create-precision").waitFor({ timeout: T });
};
const createToken = async (page) => {
    await page.fill("#create-precision", "4");
    await page.fill("#create-max", "1000");
    await page.getByRole("button", { name: "Create token" }).click();
};
const tokens = (page) => page.locator("main [data-token]").evaluateAll((els) => [...new Set(els.map((e) => e.getAttribute("data-token")))]);

await step(a, `${A} signs up on the way to the wallet`, async (page) => {
    await page.goto(`${WALLET}/`);
    await welcome(page);
    await page.click(PROVIDER);
    await carryOn(a, A, { host: `${wallet}.${root}` });
    check((await sessionSub(a, wallet)) === A, `the wallet's session is ${await sessionSub(a, wallet)}`);
});

let before = [];
await step(a, `with ${A}'s vault locked, creating a token in the wallet takes the visitor to the vault's page, which unlocks with the passkey and says to do it again; nothing was sent`, async (page) => {
    await page.goto(`${S}://vault.${root}/?account=${A}`);
    await page.waitForSelector("#lock:not([hidden])", { timeout: T });
    await page.click("#lock");
    await page.waitForFunction(() => document.getElementById("state-text")?.textContent === "Locked", null, { timeout: T });
    await toIssue(page);
    before = await tokens(page);
    a.log.length = 0;
    a.visited.length = 0;
    await createToken(page);
    await page.waitForURL((u) => u.host === `vault.${root}` && u.pathname === "/passkey.html", { timeout: T });
    const asked = new URL(page.url()).searchParams;
    check(asked.get("do") === "vault" && asked.get("account") === A, `the vault's page was opened as ${page.url()}`);
    // The passkey is used; then the page says what happened and waits.
    await page.waitForFunction(() => document.getElementById("title")?.textContent === "Your vault is unlocked", null, { timeout: T });
    const said = (await page.locator("#lede").innerText()).trim();
    check(said.includes(`${wallet}.`) && said.includes("was not sent") && said.includes("do it again"), `the vault's page says: "${said}"`);
    check(prompts(a).get === 1 && prompts(a).create === 0, `the passkey: ${JSON.stringify(prompts(a))}`);
    const back = (await page.locator("#act").innerText()).trim();
    check(back.startsWith("Back to ") && back.includes(wallet), `the button says "${back}"`);
    await page.click("#act");
    await page.waitForURL((u) => u.host === `${wallet}.${root}`, { timeout: T });
    await page.locator("main").waitFor({ timeout: T });
    await page.waitForTimeout(1500);
    await toIssue(page);
    const now = await tokens(page);
    check(now.length === before.length, `a token was created while the vault was locked: ${before} then ${now}`);
    return `"${said}"; by way of ${a.visited.map((u) => new URL(u).host.split(".")[0] + new URL(u).pathname).filter((v, i, all) => v !== all[i - 1]).join(" > ")}`;
});

await step(a, "done again in the wallet, the token is created, and the passkey is not asked for", async (page) => {
    a.log.length = 0;
    await createToken(page);
    await page.waitForFunction((n) => new Set([...document.querySelectorAll("main [data-token]")].map((e) => e.getAttribute("data-token"))).size > n, before.length, { timeout: 60000 });
    check(new URL(page.url()).host === `${wallet}.${root}`, `the visitor is at ${page.url()}`);
    check(prompts(a).get === 0 && prompts(a).create === 0, `the passkey: ${JSON.stringify(prompts(a))}`);
    return `tokens: ${(await tokens(page)).join(", ")}`;
});

await done(`account: ${A}`);
