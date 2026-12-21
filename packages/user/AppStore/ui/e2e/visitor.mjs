// THE STORE AS A VISITOR BROWSES IT: a browser new to the network (no cookie of any kind, nobody signed in), on a
// node that answers only requests somebody answers for (the identity gate ON), with apps listed in the store.
// The store is a public app (the package's install: `http.setPublic`): its page, its list and a listing's pictures
// are a visitor's to see, and what is a person's (the asker's apps, whether the asker has an app, the asker's own
// review) is answered to nobody.
//
//   node visitor.mjs <https port>
//   env: PSIBASE_HOST, PSIBASE_CA (the CA's pem; required), SHOTS,
//        APP (a listed app with an icon; default tokens), CATEGORY (its category as the row shows it; default Money),
//        OTHER (a listed app of another category; default contacts)
// Beside it: packages/user/Home/ui/e2e/lib.mjs, and playwright-core.
//
// EACH STEP AND THE FAULT IT IS THERE FOR (both were planted and failed their steps, STORE.md "A visitor"):
//   the install action `setPublic` taken out (the store's host is not public) -> the first step: the visitor is
//     sent to the sign-in page;
//   the store's own refusal taken out of its query service (`mine` answers nobody a list) -> the last step.
//
// THE STORE IS USED IN HOME (gofractally/psibase#2892): the store's own address typed into a tab ends at
// home.<network>/@appstore/ with the store in Home's frame, for a visitor as for an account, and that is where this
// walk drives it (in-home.mjs, of packages/user/Home/ui/e2e, beside this file with lib.mjs).
import { appIn } from "./in-home.mjs";
import { T, check, done, originOf, person, root, shots, step } from "./lib.mjs";

const APP = process.env.APP ?? "tokens";
const CATEGORY = process.env.CATEGORY ?? "Money";
const OTHER = process.env.OTHER ?? "contacts";
const STORE = originOf("appstore");
const words = async (locator) => (await locator.innerText()).replace(/\s+/g, " ").trim();
const cardOf = (page, app) => page.locator(`[data-testid="app-card"][data-app="${app}"]`);

const v = await person({ width: 1200, height: 900 });
// (The tab, answering as the store's document while it shows it: in-home.mjs `asPage`. `page.tab`: the tab.)
const store = appIn(v.page, "appstore", root);
const page = store.asPage();
// Everything the node answered this browser that was a refusal or a way to the sign-in page.
const turnedAway = [];
v.context.on("response", (r) => {
    const to = r.headers().location ?? "";
    if (r.status() === 401 || r.status() === 403 || /\/common\/enter|sign-in/.test(to)) turnedAway.push(`${r.status()} ${r.request().method()} ${r.url().slice(0, 120)}${to ? ` -> ${to.slice(0, 80)}` : ""}`);
});
const sessions = async () => (await v.context.cookies()).filter((c) => /SESSION|VISITOR/i.test(c.name)).map((c) => `${c.name}@${c.domain}`);

await step(v, "a visitor with no cookie types the store's own address: the tab ends at Home with the store open, the page is the store's, nobody is signed in, and the categories and a card for each listed app are there", async () => {
    check((await v.context.cookies()).length === 0, "the browser is not new: it has cookies");
    await store.open("/");
    await page.waitForFunction(() => (document.querySelector('[data-testid="categories"]')?.textContent ?? "").includes("Network"), null, { timeout: T }).catch(() => {});
    const at = new URL(page.url());
    check(at.host === `appstore.${root}` && at.pathname === "/", `the store is at ${page.url().slice(0, 140)}`);
    if (store.where() === "home") {
        // THE IN-HOME FORM of "at its own address": the tab is Home's, at the store's place, and Home names nobody.
        check(page.tab.url() === `https://home.${root}/@appstore/`, `the tab is at ${page.tab.url().slice(0, 140)}`);
        check(!(await page.tab.evaluate(() => window.__home?.account).catch(() => "?")), "Home names an account for a visitor");
    }
    const row = await words(page.locator('[data-testid="categories"]'));
    check(row.startsWith("All Games Productivity Money"), `the categories: "${row}"`);
    await cardOf(page, APP).waitFor({ timeout: T });
    check((await cardOf(page, OTHER).count()) === 1, `${OTHER} has no card`);
    check((await page.locator('[data-testid="header-sign-in"]').count()) === 1 && (await page.locator('[data-testid="whoami"]').count()) === 0, "the page does not show that nobody is signed in");
    check((await sessions()).length === 0, `the visitor has a session: ${await sessions()}`);
    await page.screenshot({ path: `${shots}/visitor-1-front.png` });
    return `${row}; cards: ${(await page.locator('[data-testid="app-card"]').evaluateAll((cards) => cards.map((c) => c.dataset.app))).join(", ")}`;
});

await step(v, `the visitor chooses the category ${CATEGORY}: ${APP} is in it, ${OTHER} is not`, async () => {
    await page.locator('[data-testid="categories"]').getByRole("button", { name: CATEGORY, exact: true }).click();
    await page.waitForFunction((other) => !document.querySelector(`[data-testid="app-card"][data-app="${other}"]`), OTHER, { timeout: T });
    check((await cardOf(page, APP).count()) === 1, `${APP} is not under ${CATEGORY}`);
    return words(cardOf(page, APP)).then((said) => said.slice(0, 120));
});

await step(v, `the visitor opens ${APP}'s page: its name, its description and ITS ICON, a picture the store's own host answers; to add it the page says to sign in`, async () => {
    await cardOf(page, APP).click();
    const appPage = page.locator(`[data-testid="app-page"][data-app="${APP}"]`);
    await appPage.waitFor({ timeout: T });
    check(new URL(page.url()).pathname === `/app/${APP}`, `the address is ${page.url()}`);
    const icon = appPage.locator(`img[src*="/listing/${APP}/icon"]`).first();
    await icon.waitFor({ timeout: T });
    const drawn = await icon.evaluate(async (img) => {
        if (!img.complete) await new Promise((r) => ((img.onload = r), (img.onerror = r)));
        return { width: img.naturalWidth, from: new URL(img.currentSrc || img.src).host };
    });
    check(drawn.width > 0 && drawn.from === `appstore.${root}`, `the icon: ${JSON.stringify(drawn)}`);
    const picture = await page.evaluate((app) => fetch(`/listing/${app}/icon`, { credentials: "omit", cache: "no-store" }).then(async (r) => ({ status: r.status, type: r.headers.get("content-type"), bytes: (await r.arrayBuffer()).byteLength })), APP);
    check(picture.status === 200 && /^image\//.test(picture.type ?? "") && picture.bytes > 100, `the picture door: ${JSON.stringify(picture)}`);
    check((await appPage.locator('[data-testid="sign-in-to-add"]').count()) === 1 && (await appPage.locator('[data-testid="add-app"], [data-testid="in-dock"]').count()) === 0, "the page offers a visitor more than signing in");
    await page.screenshot({ path: `${shots}/visitor-2-app.png` });
    return `${(await words(appPage)).slice(0, 90)}…; icon ${drawn.width}px, ${picture.type}, ${picture.bytes} bytes`;
});

await step(v, "all the while the node turned this visitor away from nothing of the store's, and no session was made", async () => {
    check(turnedAway.length === 0, `turned away: ${turnedAway.slice(0, 5).join("; ")}`);
    check((await sessions()).length === 0, `the visitor has a session: ${await sessions()}`);
    return `cookies: ${(await v.context.cookies()).map((c) => c.name).join(", ") || "none"}`;
});

await step(v, "WHAT IS A PERSON'S IS ANSWERED TO NOBODY: asked with no session, the store refuses the asker's apps in words, and says of an app's page neither that the asker has it nor a review of the asker's", async () => {
    const ask = (query) => page.evaluate((query) => fetch("/graphql", { method: "POST", credentials: "omit", cache: "no-store", headers: { "Content-Type": "application/graphql" }, body: query }).then(async (r) => ({ status: r.status, body: await r.json().catch(() => null) })), query);
    // (The same door answers the visitor what is everybody's: the refusals below are the store's own, not the node's.)
    const open = await ask("{ categories preAdded }");
    check(open.status === 200 && Array.isArray(open.body?.data?.categories) && Array.isArray(open.body?.data?.preAdded), `the open queries: ${JSON.stringify(open).slice(0, 200)}`);
    const said = [];
    for (const [field, query] of [["myApps", "{ myApps }"], ["myCards", "{ myCards { account name } }"], ["myAppsStamp", `{ myAppsStamp(account: "${APP}") }`]]) {
        const got = await ask(query);
        const error = got.body?.errors?.[0]?.message ?? "";
        check(got.status === 200 && /sign in/.test(error) && (got.body?.data?.[field] ?? null) === null, `${field} with no session: ${JSON.stringify(got).slice(0, 300)}`);
        said.push(`${field}: "${error}"`);
    }
    const answered = await ask(`{ app(account: "${APP}") { card { name } mine myReview { stars text } } myReview(app: "${APP}") { stars } }`);
    check(answered.status === 200 && answered.body?.data?.app?.card?.name && answered.body.data.app.mine === false && answered.body.data.app.myReview === null && answered.body.data.myReview === null, `the app's page with no session: ${JSON.stringify(page).slice(0, 300)}`);
    return `${said.join("; ")}; ${APP}'s page: mine false, no review of the asker's`;
});

await done();
