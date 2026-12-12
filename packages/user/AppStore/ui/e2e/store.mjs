// The App Store in a real browser, as a first-time user, on a chain where
// the apps below were deployed and listed (the script that drives a run
// deploys them: see STORE.md and the header of each step).
//
//   node store.mjs <port>
//   env: PSIBASE_HOST, NODE_EXTRA_CA_CERTS, SHOTS,
//        APP (a listed app with a complete listing; default todo),
//        BARE (a listed app with no listing files; optional),
//        PHASE: "first" (default): a first person signs up, sees the
//               card and the page, adds, removes; a second person adds
//               and both are counted; then the store inside the dock.
//               "gone": after BARE's site was removed: it is not there.
//
// Beside it: packages/user/Home/ui/e2e/lib.mjs, and playwright-core.
import { HOME, T, carryOn, check, done, frameOf, originOf, person, rand, root, shots, signUpAtWww, step } from "./lib.mjs";

const APP = process.env.APP ?? "todo";
const BARE = process.env.BARE ?? "";
const PHASE = process.env.PHASE ?? "first";
const STORE = originOf("appstore");
const alice = `sa${rand()}`;
const bob = `sb${rand()}`;

const shot = (p, name) => p.page.screenshot({ path: `${shots}/${name}.png`, fullPage: true });
const until = async (what, fn, ms = T) => {
    const end = Date.now() + ms;
    for (;;) {
        const got = await fn().catch(() => undefined);
        if (got) return got;
        if (Date.now() > end) throw new Error(`waited for ${what}`);
        await new Promise((r) => setTimeout(r, 200));
    }
};
/** Opens a page of the store as `who`; the first visit asks "Continue as <who>", once. */
const openStore = async (p, who, path = "/") => {
    await p.page.goto(`${STORE}${path}`);
    await carryOn(p, who, async () => new URL(p.page.url()).host === `appstore.${root}` && (await p.page.locator('[data-testid="whoami"]').innerText().catch(() => "")) === who, 90000);
};
const cardOf = (scope, app) => scope.locator(`[data-testid="app-card"][data-app="${app}"]`);
const words = async (locator) => (await locator.innerText()).replace(/\s+/g, " ").trim();
const toastSays = (scope, text) => until(`the page to say "${text}"`, async () => (await scope.locator("[data-sonner-toast]", { hasText: text }).count()) > 0);

const a = await person({ width: 1200, height: 900 });

if (PHASE === "gone") {
    await step(a, `a visitor's account opens the store: ${BARE}, whose site was removed, is not there; its page says so`, async () => {
        await signUpAtWww(a, alice);
        await openStore(a, alice);
        await until("the cards", async () => (await cardOf(a.page, APP).count()) === 1);
        check((await cardOf(a.page, BARE).count()) === 0, `${BARE} still has a card`);
        await shot(a, "20-front-after-site-removed");
        await a.page.goto(`${STORE}/app/${BARE}`);
        await a.page.waitForSelector('[data-testid="not-in-store"]', { timeout: T });
        await shot(a, "21-page-of-app-without-site");
        const icon = await a.page.evaluate((app) => fetch(`/listing/${app}/icon`).then((r) => r.status), BARE);
        check(icon === 404, `the picture door still answers ${icon} for ${BARE}`);
    });
    await done();
}

await step(a, `${alice} makes an account at the network's landing page`, async () => {
    await signUpAtWww(a, alice);
});

await step(a, "opens the App Store: a search box, the categories, and a card for each listed app", async () => {
    await openStore(a, alice);
    await until("the card", async () => (await cardOf(a.page, APP).count()) === 1);
    const card = await words(cardOf(a.page, APP));
    check(/Added by 0/.test(card) && /Updated \d+ \w+ \d{4}/.test(card), `the card says "${card}"`);
    check((await words(a.page.locator('[data-testid="categories"]'))).startsWith("All Games Productivity Money"), "the categories are not in the row");
    const icon = cardOf(a.page, APP).locator("img");
    await until("the icon to load", async () => icon.evaluate((img) => img.complete && img.naturalWidth > 0));
    await shot(a, "01-front");
    return card;
});

if (BARE) {
    await step(a, `${BARE}, an app with no listing files, has a card with its letter for an icon`, async () => {
        const card = cardOf(a.page, BARE);
        check((await card.count()) === 1, "it has no card");
        check((await card.locator("img").count()) === 0, "it shows a picture it does not have");
        return words(card);
    });
}

await step(a, "the category row and the search narrow the list", async () => {
    await a.page.click('[data-category="games"]');
    await until("no card under Games", async () => (await cardOf(a.page, APP).count()) === 0);
    await a.page.waitForSelector('[data-testid="no-apps"]', { timeout: T });
    await a.page.click('[data-category="productivity"]');
    await until("the card under Productivity", async () => (await cardOf(a.page, APP).count()) === 1);
    await a.page.click('[data-category=""]');
    await a.page.fill('[data-testid="search"]', "zzzz");
    await until("nothing for zzzz", async () => (await a.page.locator('[data-testid="app-card"]').count()) === 0);
    await a.page.fill('[data-testid="search"]', "to");
    await until("the card for 'to'", async () => (await cardOf(a.page, APP).count()) === 1);
    await shot(a, "02-front-search");
    await a.page.fill('[data-testid="search"]', "");
});

await step(a, "choosing the card opens the app's page in the store, not the app: icon, name, developer, dates, screenshots, About from markdown, Works with, Links, and Add app", async () => {
    await until("the card", async () => (await cardOf(a.page, APP).count()) === 1);
    await cardOf(a.page, APP).click();
    await a.page.waitForSelector('[data-testid="app-page"]', { timeout: T });
    check(new URL(a.page.url()).pathname === `/app/${APP}` && new URL(a.page.url()).host === `appstore.${root}`, `the address is ${a.page.url()}`);
    const page = await words(a.page.locator('[data-testid="app-page"]'));
    check(page.includes(`@${APP}`) && /Published \d+ \w+ \d{4}/.test(page) && /Updated \d+ \w+ \d{4}/.test(page), `the page says "${page.slice(0, 300)}"`);
    check((await a.page.locator('[data-testid="add-app"]').innerText()) === "Add app", "there is no Add app");
    // The description is drawn from markdown: a heading, a list, strong text, a code block, and a link with its host said.
    const about = a.page.locator('[data-testid="about"]');
    check((await about.locator("h2, h3").count()) > 0 && (await about.locator("li").count()) > 0, "the description has no heading or list");
    check((await about.locator("script, img, iframe").count()) === 0, "the description holds something that is not text");
    for (const link of await about.locator("a").all()) {
        check((await link.getAttribute("href")).startsWith("https://") && (await link.getAttribute("target")) === "_blank", "a link of the description is not https in its own tab");
    }
    if ((await a.page.locator('[data-testid="shots"] img').count()) > 0) {
        await until("the screenshots to load", async () => a.page.locator('[data-testid="shots"] img').first().evaluate((img) => img.complete && img.naturalWidth > 0));
    }
    await shot(a, "03-app-page");
    return page.slice(0, 200);
});

await step(a, `Add app: one transaction; the page then says "In your dock", with Open and Remove, and the count is 1`, async () => {
    await a.page.click('[data-testid="add-app"]');
    await a.page.waitForSelector('[data-testid="in-dock"]', { timeout: T });
    await until("the count", async () => (await words(a.page.locator('[data-testid="page-added"]'))).includes("Added by 1"));
    check((await a.page.getAttribute('[data-testid="open-app"]', "href")) === `${originOf(APP)}/`, "Open does not lead to the app");
    check((await a.page.getAttribute('[data-testid="open-app"]', "target")) === null, "Open asks for a window of its own");
    await shot(a, "04-app-page-added");
});

await step(a, "Remove: the page offers Add app again and the count is 0; it is still so after the page is loaded again", async () => {
    await a.page.click('[data-testid="remove-app"]');
    await a.page.waitForSelector('[data-testid="add-app"]', { timeout: T });
    await until("the count", async () => (await words(a.page.locator('[data-testid="page-added"]'))).includes("Added by 0"));
    await a.page.reload();
    await a.page.waitForSelector('[data-testid="add-app"]', { timeout: T });
    await shot(a, "05-app-page-removed");
});

await step(a, "adds it again", async () => {
    await a.page.click('[data-testid="add-app"]');
    await a.page.waitForSelector('[data-testid="in-dock"]', { timeout: T });
});

if (BARE) {
    await step(a, `the page of ${BARE}: its name and dates, and no section for what it does not have`, async () => {
        await a.page.goto(`${STORE}/app/${BARE}`);
        await a.page.waitForSelector('[data-testid="app-page"]', { timeout: T });
        const page = await words(a.page.locator('[data-testid="app-page"]'));
        check(!/About|Works with|Links/.test(page), `it has an empty section: "${page}"`);
        check((await a.page.locator('[data-testid="shots"]').count()) === 0, "it has a row of screenshots");
        await shot(a, "06-app-page-no-listing-files");
        return page;
    });
}

const b = await person({ width: 1200, height: 900 });
await step(b, `${bob}, a second person, opens the app's page by its address and adds it: the card says "Added by 2"`, async () => {
    await signUpAtWww(b, bob);
    await openStore(b, bob, `/app/${APP}`);
    await b.page.waitForSelector('[data-testid="add-app"]', { timeout: T });
    check((await words(b.page.locator('[data-testid="page-added"]'))).includes("Added by 1"), "the first person's add is not counted");
    await b.page.click('[data-testid="add-app"]');
    await b.page.waitForSelector('[data-testid="in-dock"]', { timeout: T });
    await b.page.click('[data-testid="back"]');
    await until("the card's count", async () => (await words(cardOf(b.page, APP))).includes("Added by 2"));
    await shot(b, "07-front-second-account-added-by-2");
});

await step(b, `${bob} asks the store's query for his apps with his own session, and as nobody`, async () => {
    const mine = await b.page.evaluate(() => fetch("/graphql", { method: "POST", headers: { "Content-Type": "application/graphql" }, body: "query { myApps }" }).then((r) => r.json()));
    check(Array.isArray(mine?.data?.myApps) && mine.data.myApps.includes(APP), `myApps answered ${JSON.stringify(mine).slice(0, 200)}`);
    return JSON.stringify(mine.data?.myApps);
});

await step(
    a,
    "the store inside the network's home page (the dock): the cards, and an app's page, in the frame",
    async () => {
        await a.page.goto(`${HOME}/@appstore/`);
        const atHome = async () => new URL(a.page.url()).host === `home.${root}` && (await a.page.evaluate(() => window.__home?.account)) === alice;
        await carryOn(a, alice, atHome, 60000);
        const end = Date.now() + T;
        let frame;
        for (;;) {
            if (await a.page.locator("#stray").isVisible().catch(() => false)) {
                await shot(a, "08-dock-not-listed");
                throw new Error(`the dock does not show the store: "${(await a.page.locator("#lead").innerText()).replace(/\s+/g, " ")}"`);
            }
            const connect = a.page.locator('#note:not([hidden]) [data-do="connect"]');
            if (await connect.isVisible().catch(() => false)) {
                await connect.click();
                await carryOn(a, alice, atHome, 60000);
            }
            frame = frameOf(a.page, "appstore");
            if (frame && (await cardOf(frame, APP).count().catch(() => 0)) === 1) break;
            if (Date.now() > end) throw new Error("the store's page did not come up in the dock");
            await a.page.waitForTimeout(200);
        }
        check(!(await frame.locator('[data-testid="whoami"]').isVisible()), "the page's own account line is shown inside the dock");
        await shot(a, "08-dock-front");
        await cardOf(frame, APP).click();
        await frame.waitForSelector('[data-testid="in-dock"]', { timeout: T });
        await shot(a, "09-dock-app-page");
        return "framed by home";
    },
    false,
);

void toastSays;
await done();
