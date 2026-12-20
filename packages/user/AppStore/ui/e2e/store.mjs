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
//             dock yet and is no game; default contacts),
//        SEARCH (letters of its name; default: the first three of the
//                name on its card),
//        BARE (a listed app with no listing files; optional),
//        PHASE: "first" (default): a first person (whose name does not
//               fit an account number) signs up, sees the card and the
//               page, adds, removes; a second person (whose name fits)
//               adds and both are counted; then what the frame may ask.
//               "gone": after BARE's site was removed: it is not there.
//
// Beside it: packages/user/Home/ui/e2e/lib.mjs, the names coder
// (packages/shared-ui/lib/account-codec.ts and the two files it imports,
// account-model.ts and account-form.ts), and playwright-core.
import { accountName, accountNumber } from "./account-codec.ts";
import { HOME, T, carryOn, check, done, frameOf, originOf, person, rand, root, shots, signUpAtWww, step } from "./lib.mjs";

const APP = process.env.APP ?? "contacts";
const BARE = process.env.BARE ?? "";
const PHASE = process.env.PHASE ?? "first";
// THE TWO PEOPLE ARE CHOSEN, NOT LEFT TO THE DRAW (gofractally/psibase#2718): the first has a name that does NOT fit
// an account number (a hashed account: the chain's events and the store's answers say it by its number, whose text
// is `#...` and not the name), the second a name that does. What the store says to a person after "Add app" comes
// by the service's event, which names the account by number: with both names left to the draw (`sa` and six letters:
// 114 of 20000 such names did not fit) the walk met the first kind in fewer than one run of a hundred. Whether a name
// fits is asked of the tree's own coder of names. (A free name has a digit in it.)
const drawn = (prefix, fits) => {
    for (;;) {
        const name = `${prefix}${rand()}1`;
        if ((accountName(accountNumber(name)) === name) === fits) return name;
    }
};
const alice = drawn("sa", false);
const bob = drawn("sb", true);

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
    await step(a, `a visitor's account opens the store: ${BARE}, whose site was removed, is not there; its page says so`, async () => {
        await signUpAtWww(a, alice);
        await openStore(a, alice);
        await until("the cards", async () => (await cardOf(a.store, APP).count()) === 1);
        check((await cardOf(a.store, BARE).count()) === 0, `${BARE} still has a card`);
        await shot(a, "20-front-after-site-removed");
        await openStore(a, alice, `/app/${BARE}`);
        await a.store.waitForSelector('[data-testid="not-in-store"]', { timeout: T });
        await shot(a, "21-page-of-app-without-site");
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

await step(a, `Add app: one transaction; the page then says "In your dock", with Open and Remove, and the count is 1`, async () => {
    await a.store.click('[data-testid="add-app"]');
    await a.store.waitForSelector('[data-testid="in-dock"]', { timeout: T });
    await until("the count", async () => (await words(a.store.locator('[data-testid="page-added"]'))).includes("Added by 1"));
    check((await a.store.getAttribute('[data-testid="open-app"]', "href")) === `${originOf(APP)}/`, "Open does not lead to the app");
    check((await a.store.getAttribute('[data-testid="open-app"]', "target")) === null, "Open asks for a window of its own");
    await shot(a, "04-app-page-added");
});

await step(a, "Remove: the page offers Add app again and the count is 0; it is still so after Home is loaded again", async () => {
    await a.store.click('[data-testid="remove-app"]');
    await a.store.waitForSelector('[data-testid="add-app"]', { timeout: T });
    await until("the count", async () => (await words(a.store.locator('[data-testid="page-added"]'))).includes("Added by 0"));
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
await step(b, `${bob}, a second person, opens the app's page by Home's address for it and adds it: the card says "Added by 2"`, async () => {
    await signUpAtWww(b, bob);
    await openStore(b, bob, `/app/${APP}`);
    await b.store.waitForSelector('[data-testid="add-app"]', { timeout: T });
    check((await words(b.store.locator('[data-testid="page-added"]'))).includes("Added by 1"), "the first person's add is not counted");
    await b.store.click('[data-testid="add-app"]');
    await b.store.waitForSelector('[data-testid="in-dock"]', { timeout: T });
    await b.store.click('[data-testid="back"]');
    await until("the card's count", async () => (await words(cardOf(b.store, APP))).includes("Added by 2"));
    await shot(b, "07-front-second-account-added-by-2");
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

await step(a, `${alice} opens the store in Home again: the cards, the count of both, and the app's page says it is in her dock`, async () => {
    await openStore(a, alice);
    await until("the card's count", async () => (await words(cardOf(a.store, APP))).includes("Added by 2"));
    await shot(a, "08-dock-front");
    await cardOf(a.store, APP).click();
    await a.store.waitForSelector('[data-testid="in-dock"]', { timeout: T });
    await shot(a, "09-dock-app-page");
});

await done();
