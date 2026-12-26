// The account menu that every app shows (shared-ui account-menu), where it
// meets the sign-in page: Accounts & keys goes to key management and comes
// back to the same app; Log out leaves the account in that app, and nobody
// stays in an app signed out.
//
//   PSIBASE_HOST=<host> NODE_EXTRA_CA_CERTS=~/.psibase-dev-ca/ca.pem node account-menu.mjs <port>
//
// (with signin-lib.mjs beside it).
import { S, accounts, done, newAccount, readableName, root, snap, step } from "./signin-lib.mjs";

const A = readableName("am1");
accounts({ A });
const a = await newAccount("A", A);
console.log(`ok   ${A} signs up`);

// The network's home page: the app the network's bare name leads to.
const home = "www";
const enter = async (page, appName, host) => {
    await page.goto(`${S}://supervisor.${root}/sign-in.html?app=${appName}&path=/`);
    // An app that is entered as whoever is signed in asks nothing.
    const asked = page.locator(`text=Continue as ${A}`);
    const there = (u) => u.host.startsWith(host + ".");
    await Promise.race([asked.waitFor({ timeout: 60000 }), page.waitForURL(there, { timeout: 60000 })]).catch(() => {});
    if (!there(new URL(page.url()))) await asked.click();
    await page.waitForURL(there, { timeout: 60000 });
    await page.waitForLoadState("networkidle", { timeout: 8000 }).catch(() => {}); await page.waitForTimeout(2500);
};
const menuText = async (page) => (await page.locator('[role="menu"]').first().innerText()).replace(/\s+/g, " ").trim();

await step(a, "home page: the standard menu opens from the top right", async (page) => {
    await enter(page, home, home);
    await page.click('button[aria-label="Account menu"]');
    await page.waitForSelector('[role="menu"]');
    // (The window as it is, not the full page: see signin-lib.mjs `snap`.)
    await snap(a, "menu-home", { fullPage: false });
    return menuText(page);
});

await step(a, "Accounts & keys goes to key management and comes back to the same app", async (page) => {
    await page.click('[role="menuitem"]:has-text("Accounts & keys")');
    await page.waitForSelector("#view-manage:not([hidden])", { timeout: 30000 });
    const url = new URL(page.url());
    const ways = (await page.locator("#mg-below button").allTextContents()).join(" | ");
    if (!ways.includes("Home (")) throw new Error("no way home: " + ways);
    const brand = await page.getAttribute("#network", "href");
    if (!brand || !brand.endsWith(`${root}/`)) throw new Error("network name is not a home link: " + brand);
    await page.click("#mg-below >> text=Choose an account");
    await page.waitForSelector(`text=Continue as ${A}`, { timeout: 30000 });
    return `manage for app=${url.searchParams.get("app")}; back offers the account chooser`;
});

await step(a, "a sidebar app shows the same menu from the bottom left", async (page) => {
    await enter(page, "explorer", "explorer");
    await page.click('[aria-label="Account menu"]');
    await page.waitForSelector('[role="menu"]');
    // (The window as it is, not the full page: see signin-lib.mjs `snap`.)
    await snap(a, "menu-explorer", { fullPage: false });
    return menuText(page);
});

await step(a, "Log out leaves the account and asks which account to use; nobody stays in the app signed out", async (page) => {
    await page.click('[role="menuitem"]:has-text("Log out")');
    await page.waitForSelector(`text=Continue as ${A}`, { timeout: 60000 });
    const at = new URL(page.url());
    if (!at.host.startsWith("supervisor.")) throw new Error("after Log out the page is " + at.href);
    const c = (await a.context.cookies(`${S}://explorer.${root}/`)).find((c) => c.name === "__Host-SESSION");
    const sub = c ? JSON.parse(Buffer.from(c.value.split(".")[1], "base64url").toString()).sub : "(none)";
    if (sub === A) throw new Error("still signed in as " + sub);
    await snap(a, "after-logout");
    // Opening the app again without choosing does not show it signed out.
    const tab = await a.context.newPage();
    await tab.goto(`${S}://explorer.${root}/`);
    await tab.waitForSelector(`text=Continue as ${A}`, { timeout: 60000 });
    await tab.close();
    await page.click(`text=Continue as ${A}`);
    await page.waitForURL((u) => u.host.startsWith("explorer."), { timeout: 60000 });
    return `app session after Log out: "${sub}"; reopening asks again; choosing ${A} returns to the app`;
});
await done(`account: ${A}`);
