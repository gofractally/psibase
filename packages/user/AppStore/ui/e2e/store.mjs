// The App Store in a real browser, as a first-time user, on a chain where
// the apps below are listed (the script that drives a run deploys them, or
// the chain's own boot listed them: see STORE.md and the header of each step).
//
// EVERY STEP IS IN HOME'S FRAME, AS A SIGNED-IN PERSON. Only Home's page
// knows who is signed in: the store at its own address knows nobody (that
// is visitor.mjs's walk), so a person's store is the one Home frames at
// /@appstore/..., and what the store asks for that person goes through Home.
// `openStore` is the one way in here.
//
//   node store.mjs <port>
//   env: PSIBASE_HOST, PSIBASE_CA, NODE_EXTRA_CA_CERTS, SHOTS,
//        APP (a listed app with a complete listing that is on nobody's
//             dock yet, is no game, is NOT pre-added and states no
//             `minQuota` in its listing: its add is kept on the device
//             and sends nothing; default forum. Not contacts or any
//             other app of the package's pre-added list, STORE.md
//             "Pre-added apps": such a card says "On every dock" and
//             is not counted),
//        NEEDS (a listed app whose listing states a `minQuota`, on
//               nobody's dock yet; optional: with it, the one question
//               of an add with a need is walked),
//        SEARCH (letters of its name; default: the first three of the
//                name on its card),
//        BARE (a listed app with no listing files; optional),
//        PHASE: "first" (default): a first person signs up, sees the
//               card and the page, adds, removes; a second person adds
//               and both are counted; then what the frame may ask.
//               "gone": after BARE's site was removed: it is not there.
//
// Beside it: packages/user/Home/ui/e2e/lib.mjs, and playwright-core.
import { HOME, T, carryOn, check, done, frameOf, originOf, person, rand, root, shots, signUpAtWww, step } from "./lib.mjs";

const APP = process.env.APP ?? "forum";
const BARE = process.env.BARE ?? "";
const NEEDS = process.env.NEEDS ?? "";
const PHASE = process.env.PHASE ?? "first";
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
/**
 * The store's frame in Home, once it shows a page of the store at `path` (its own path; undefined: wherever it is).
 * Kept as `p.store`: a frame is another one after Home is loaded again.
 */
const storeIn = async (p, path) => {
    p.store = await until(`the store's page${path ? ` ${path}` : ""} in Home's frame`, async () => {
        if (await p.page.locator("#stray").isVisible().catch(() => false)) throw new Error("Home does not show the store");
        const frame = frameOf(p.page, "appstore");
        if (!frame || (path !== undefined && new URL(frame.url()).pathname !== path)) return undefined;
        return (await frame.locator('[data-testid="app-card"], [data-testid="app-page"], [data-testid="not-in-store"]').count()) > 0 && frame;
    });
    return p.store;
};
/** Opens a page of the store as `who`: Home's address for it, and the store in Home's frame. */
const openStore = async (p, who, path = "/") => {
    await p.page.goto(`${HOME}/@appstore${path}`);
    await carryOn(p, who, async () => new URL(p.page.url()).host === `home.${root}` && (await p.page.evaluate(() => window.__home?.account)) === who, 90000);
    const frame = await storeIn(p, path);
    check(new URL(p.page.url()).pathname === `/@appstore${path}`, `Home's address is ${p.page.url()}`);
    // (The dock draws the one bar: the store's own account line is not shown in the frame.)
    check(!(await frame.locator('[data-testid="whoami"]').isVisible()), "the store's own account line is shown inside Home");
    return frame;
};
/** Home loaded again where it is: the store is in a new frame, at the path it had. */
const loadAgain = async (p) => {
    const path = new URL(p.store.url()).pathname;
    // (Home's address follows the frame's a moment after the frame went there, and the reload is of Home's address:
    // a list that is shown at once, from what the plugin holds, leaves no wait of its own before this.)
    await until("Home's address for the store's page", async () => new URL(p.page.url()).pathname === `/@appstore${path}`);
    await p.page.reload();
    return storeIn(p, path);
};
const cardOf = (scope, app) => scope.locator(`[data-testid="app-card"][data-app="${app}"]`);
const words = async (locator) => (await locator.innerText()).replace(/\s+/g, " ").trim();

const a = await person({ width: 1200, height: 900 });

if (PHASE === "gone") {
    await step(a, `a visitor's account opens the store: ${BARE}, whose site was removed, is not there; asked for by its address, the front page says so`, async () => {
        await signUpAtWww(a, alice);
        await openStore(a, alice);
        await until("the cards", async () => (await cardOf(a.store, APP).count()) === 1);
        check((await cardOf(a.store, BARE).count()) === 0, `${BARE} still has a card`);
        await shot(a, "20-front-after-site-removed");
        await openStore(a, alice, `/app/${BARE}`);
        await a.store.waitForSelector('[data-testid="not-in-store"]', { timeout: T });
        // (No page of its own, #3172: the front page, with the one line that names it.)
        check((await words(a.store.locator('[data-testid="not-in-store"]'))) === `${BARE} is not in the store.`, `the line does not name ${BARE}`);
        await until("the cards under the line", async () => (await cardOf(a.store, APP).count()) === 1);
        await shot(a, "21-page-of-app-without-site");
        // (An app that IS listed, opened next, has its page: the answer about the one before is not taken for it.)
        await cardOf(a.store, APP).click();
        await a.store.waitForSelector('[data-testid="app-page"]', { timeout: T });
        check((await a.store.locator('[data-testid="not-in-store"]').count()) === 0, `${APP}'s page is under the line about ${BARE}`);
        const icon = await a.store.evaluate((app) => fetch(`/listing/${app}/icon`).then((r) => r.status), BARE);
        check(icon === 404, `the picture door still answers ${icon} for ${BARE}`);
    });
    await done();
}

await step(a, `${alice} makes an account at the network's landing page`, async () => {
    await signUpAtWww(a, alice);
});

let category, SEARCH;
await step(a, "opens the App Store in Home: a search box, the categories, and a card for each listed app", async () => {
    await openStore(a, alice);
    await until("the card", async () => (await cardOf(a.store, APP).count()) === 1);
    const card = await words(cardOf(a.store, APP));
    check(/Added by 0/.test(card) && /Updated \d+ \w+ \d{4}/.test(card), `the card says "${card}"`);
    check((await words(a.store.locator('[data-testid="categories"]'))).startsWith("All Games Productivity Money"), "the categories are not in the row");
    check((await a.store.locator('[data-testid="search"]').count()) === 1, "there is no search box");
    category = /(\w+) · Added by/.exec(card)?.[1]?.toLowerCase();
    check(category && category !== "games" && (await a.store.locator(`[data-category="${category}"]`).count()) === 1, `the card's category is "${category}"`);
    SEARCH = process.env.SEARCH ?? (await cardOf(a.store, APP).locator("span.font-semibold").first().innerText()).trim().slice(0, 3);
    check(SEARCH.length > 0, "the card has no name");
    const icon = cardOf(a.store, APP).locator("img");
    await until("the icon to load", async () => icon.evaluate((img) => img.complete && img.naturalWidth > 0));
    await shot(a, "01-front");
    return card;
});

if (BARE) {
    await step(a, `${BARE}, an app with no listing files, has a card with its letter for an icon`, async () => {
        const card = cardOf(a.store, BARE);
        check((await card.count()) === 1, "it has no card");
        check((await card.locator("img").count()) === 0, "it shows a picture it does not have");
        return words(card);
    });
}

await step(a, "the category row and the search narrow the list", async () => {
    await a.store.click('[data-category="games"]');
    await until("no card under Games", async () => (await cardOf(a.store, APP).count()) === 0);
    await a.store.waitForSelector('[data-testid="no-apps"]', { timeout: T });
    await a.store.click(`[data-category="${category}"]`);
    await until("the card under its category", async () => (await cardOf(a.store, APP).count()) === 1);
    await a.store.click('[data-category=""]');
    await a.store.fill('[data-testid="search"]', "zzzz");
    await until("nothing for zzzz", async () => (await a.store.locator('[data-testid="app-card"]').count()) === 0);
    await a.store.fill('[data-testid="search"]', SEARCH);
    await until(`the card for '${SEARCH}'`, async () => (await cardOf(a.store, APP).count()) === 1);
    check((await a.store.locator('[data-testid="app-card"]').count()) < 4, `'${SEARCH}' narrows nothing`);
    await shot(a, "02-front-search");
    await a.store.fill('[data-testid="search"]', "");
    return `${category}; '${SEARCH}'`;
});

await step(a, "choosing the card opens the app's page in the store, not the app: icon, name, developer, dates, screenshots, About from markdown, Works with, Links, and Add app", async () => {
    await until("the card", async () => (await cardOf(a.store, APP).count()) === 1);
    await cardOf(a.store, APP).click();
    await a.store.waitForSelector('[data-testid="app-page"]', { timeout: T });
    // The store's own address in the frame, and Home's address for it: neither is the app's.
    const inFrame = new URL(a.store.url());
    check(inFrame.pathname === `/app/${APP}` && inFrame.host === `appstore.${root}`, `the store's address is ${a.store.url()}`);
    await until("Home's address", async () => new URL(a.page.url()).pathname === `/@appstore/app/${APP}`).catch(() => check(false, `Home's address is ${a.page.url()}`));
    const active = await a.page.evaluate(() => window.__home?.active);
    check(active === "appstore", `Home shows ${active}, not the store`);
    const page = await words(a.store.locator('[data-testid="app-page"]'));
    check(page.includes(`@${APP}`) && /Published \d+ \w+ \d{4}/.test(page) && /Updated \d+ \w+ \d{4}/.test(page), `the page says "${page.slice(0, 300)}"`);
    check((await a.store.locator('[data-testid="add-app"]').innerText()) === "Add app", "there is no Add app");
    // The description is drawn from markdown: a heading, a list, strong text, a code block, and a link with its host said.
    const about = a.store.locator('[data-testid="about"]');
    check((await about.locator("h2, h3").count()) > 0 && (await about.locator("li").count()) > 0, "the description has no heading or list");
    check((await about.locator("script, img, iframe").count()) === 0, "the description holds something that is not text");
    for (const link of await about.locator("a").all()) {
        check((await link.getAttribute("href")).startsWith("https://") && (await link.getAttribute("target")) === "_blank", "a link of the description is not https in its own tab");
    }
    if ((await a.store.locator('[data-testid="shots"] img').count()) > 0) {
        await until("the screenshots to load", async () => a.store.locator('[data-testid="shots"] img').first().evaluate((img) => img.complete && img.naturalWidth > 0));
    }
    await shot(a, "03-app-page");
    return page.slice(0, 200);
});

// gofractally/psibase#2624: an app whose listing states no need is ADDED AT ONCE, with no transaction and no
// question. The add is kept on this device until a transaction of the account's carries it; the count on the
// page is the chain's, so it does not move.
await step(a, `Add app, for an app that states no need: the page says whose apps before the press and "In @${alice}'s apps" at once after it, with Open and Remove; nobody is asked; the count is the chain's and stays 0`, async () => {
    check((await words(a.store.locator('[data-testid="adds-for"]'))) === `Adds to @${alice}'s apps.`, "the page does not say whose apps it is added to");
    const says = await words(a.store.locator('[data-testid="storage-says"]'));
    check(/may keep up to 256 KB in your files once you use it\.$/.test(says) && !/asked/.test(says), `the page says "${says}" of its place in the files`);
    await a.store.click('[data-testid="add-app"]');
    await a.store.waitForSelector('[data-testid="in-dock"]', { timeout: T });
    check((await words(a.store.locator('[data-testid="in-dock"]'))).startsWith(`In @${alice}'s apps`), "the page does not say whose apps it is in");
    // (No approval page was put over the store's: the store's frame is still the one shown.)
    check((await a.page.locator('iframe[src*="/approve.html"]').count()) === 0, "an approval page was shown for an app that states no need");
    check((await words(a.store.locator('[data-testid="page-added"]'))).includes("Added by 0"), "the count moved, though nothing reached the chain");
    check((await a.store.getAttribute('[data-testid="open-app"]', "href")) === `${originOf(APP)}/`, "Open does not lead to the app");
    check((await a.store.getAttribute('[data-testid="open-app"]', "target")) === null, "Open asks for a window of its own");
    await shot(a, "04-app-page-added");
});

await step(a, "Remove, before the add reached the chain: nothing is sent; the page offers Add app again and the count is 0; it is still so after Home is loaded again", async () => {
    await a.store.click('[data-testid="remove-app"]');
    await a.store.waitForSelector('[data-testid="add-app"]', { timeout: T });
    check((await words(a.store.locator('[data-testid="page-added"]'))).includes("Added by 0"), "the count is not 0");
    await loadAgain(a);
    await a.store.waitForSelector('[data-testid="add-app"]', { timeout: T });
    check((await words(a.store.locator('[data-testid="page-added"]'))).includes("Added by 0"), "the count is not 0 after the page is loaded again");
    await shot(a, "05-app-page-removed");
});

await step(a, "adds it again", async () => {
    await a.store.click('[data-testid="add-app"]');
    await a.store.waitForSelector('[data-testid="in-dock"]', { timeout: T });
});

if (BARE) {
    await step(a, `the page of ${BARE}: its name and dates, and no section for what it does not have`, async () => {
        await openStore(a, alice, `/app/${BARE}`);
        await a.store.waitForSelector('[data-testid="app-page"]', { timeout: T });
        const page = await words(a.store.locator('[data-testid="app-page"]'));
        check(!/About|Works with|Links/.test(page), `it has an empty section: "${page}"`);
        check((await a.store.locator('[data-testid="shots"]').count()) === 0, "it has a row of screenshots");
        await shot(a, "06-app-page-no-listing-files");
        return page;
    });
}

const b = await person({ width: 1200, height: 900 });
await step(b, `${bob}, a second person, opens the app's page by Home's address for it: ${alice}'s add, kept on her device, is nobody else's to see (not hers on this device, not in the count); ${bob} adds it and it is in his apps at once`, async () => {
    await signUpAtWww(b, bob);
    await openStore(b, bob, `/app/${APP}`);
    await b.store.waitForSelector('[data-testid="add-app"]', { timeout: T });
    check((await words(b.store.locator('[data-testid="page-added"]'))).includes("Added by 0"), "an add that is kept on another device is counted");
    await b.store.click('[data-testid="add-app"]');
    await b.store.waitForSelector('[data-testid="in-dock"]', { timeout: T });
    check((await words(b.store.locator('[data-testid="in-dock"]'))).startsWith(`In @${bob}'s apps`), "the page does not say whose apps it is in");
    await b.store.click('[data-testid="back"]');
    await shot(b, "07-front-second-account-added");
});

await step(b, `${bob}'s apps: the store's plugin, asked in Home's frame, answers them as ${bob}; the store's own address, asked from the same frame with no word from Home, answers nobody`, async () => {
    const mine = await b.store.evaluate(async () => {
        const lib = await import("/common/common-lib.js");
        try {
            return (await lib.clientPlugin().call("my_apps", {})).map((card) => card.account);
        } catch (error) {
            return `refused: ${error?.message ?? error}`;
        }
    });
    check(Array.isArray(mine) && mine.includes(APP), `my_apps answered ${JSON.stringify(mine).slice(0, 200)}`);
    const bare = await b.store.evaluate(() => fetch("/graphql", { method: "POST", headers: { "Content-Type": "application/graphql" }, body: "query { myApps }" }).then((r) => r.json()));
    check((bare?.data?.myApps ?? null) === null && /sign in/.test(bare?.errors?.[0]?.message ?? ""), `the store's own address answered ${JSON.stringify(bare).slice(0, 200)}`);
    return `${JSON.stringify(mine)}; at its own address: "${bare.errors[0].message}"`;
});

await step(a, `${alice} opens the store in Home again: the cards, and the app's page says it is in her apps (her kept add is still hers after the page is loaded again)`, async () => {
    await openStore(a, alice);
    await a.store.waitForSelector('[data-testid="app-card"]', { timeout: T });
    await shot(a, "08-dock-front");
    await cardOf(a.store, APP).click();
    await a.store.waitForSelector('[data-testid="in-dock"]', { timeout: T });
    await shot(a, "09-dock-app-page");
});

if (NEEDS) {
    // An app whose listing states a need: ONE question, Files' own page, shown by the dock over the store's; a yes
    // is one transaction of the add and the grant (with the adds kept above riding first, so they are counted now).
    const asking = () => until("Files' approval page in the dock", async () => a.page.frames().find((f) => /\/approve\.html/.test(f.url()) && new URL(f.url()).host.startsWith("ipfs.")));
    await step(a, `Add app, for ${NEEDS}, whose listing states a need: the page says so; Files asks ONE question, "Add @${NEEDS}? It may keep up to ...", with Add app and Don't add; No adds nothing`, async () => {
        await openStore(a, alice, `/app/${NEEDS}`);
        await a.store.waitForSelector('[data-testid="add-app"]', { timeout: T });
        const says = await words(a.store.locator('[data-testid="storage-says"]'));
        check(/needs up to .+ of your files to work\. You are asked before it is added\.$/.test(says), `the page says "${says}"`);
        await a.store.click('[data-testid="add-app"]');
        const sheet = await asking();
        await sheet.waitForSelector('[data-testid="approve-asks"]', { timeout: T });
        const asks = (await sheet.locator('[data-testid="approve-asks"]').innerText()).replace(/\s+/g, " ").trim();
        check(asks.startsWith(`Add @${NEEDS}? It may keep up to `) && asks.endsWith(" in your files."), `Files asks "${asks}"`);
        check((await sheet.locator('[data-testid="approve-yes"]').innerText()) === "Add app" && (await sheet.locator('[data-testid="approve-no"]').innerText()) === "Don't add", "the two answers are not Add app and Don't add");
        check(!(await sheet.locator('[data-testid="approve-amount"]').isVisible()), "the question has an amount to change");
        await shot(a, "10-needs-question");
        await sheet.click('[data-testid="approve-no"]');
        await a.store.waitForSelector('[data-testid="add-app"]', { timeout: T });
        check((await a.store.locator('[data-testid="in-dock"]').count()) === 0, "the app was added after a no");
    });
    await step(a, "Add app again, and Yes: one transaction; the page says it is in her apps and the count is 1", async () => {
        await a.store.click('[data-testid="add-app"]');
        const sheet = await asking();
        await sheet.waitForSelector('[data-testid="approve-yes"]', { timeout: T });
        await sheet.click('[data-testid="approve-yes"]');
        await a.store.waitForSelector('[data-testid="in-dock"]', { timeout: T });
        await until("the count", async () => (await words(a.store.locator('[data-testid="page-added"]'))).includes("Added by 1"));
        await shot(a, "11-needs-added");
    });
    await step(a, `the add of ${APP}, kept until now, rode that transaction: its card counts her`, async () => {
        await openStore(a, alice);
        await until("the card's count", async () => (await words(cardOf(a.store, APP))).includes("Added by 1"));
    });
}

await done();
