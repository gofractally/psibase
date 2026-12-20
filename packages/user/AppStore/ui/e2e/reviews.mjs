// Ratings and reviews in a real browser, as first-time users, on a chain
// where APP is listed, is not pre-added and has no review (STORE.md,
// "Ratings and reviews").
//
// EVERY STEP IS IN HOME'S FRAME, AS A SIGNED-IN PERSON (see store.mjs:
// only Home's page knows who is signed in; `openStore` is the one way in).
//
//   node reviews.mjs <port>
//   env: PSIBASE_HOST, PSIBASE_CA, NODE_EXTRA_CA_CERTS, SHOTS, APP (default contacts)
//
// Three people. The first adds the app, rates and reviews it (with text
// that tries to be markup), sees the card and the page change, edits,
// leaves the app and comes back, and removes the review. The second has
// not added the app: it reads the reviews and is offered no way to write
// one. The third adds, reviews, and sees both.
//
// Beside it: packages/user/Home/ui/e2e/lib.mjs, and playwright-core.
import { HOME, T, carryOn, check, done, frameOf, person, rand, root, shots, signUpAtWww, step } from "./lib.mjs";

const APP = process.env.APP ?? "contacts";
const alice = `ra${rand()}`;
const bob = `rb${rand()}`;
const carol = `rc${rand()}`;
const HOSTILE = `Good <script>alert(1)</script> <img src=x onerror=alert(2)> [x](javascript:alert(3)) thanks @${bob}\nsecond line`;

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

const at = (scope, id) => scope.locator(`[data-testid="${id}"]`);
const has = async (scope, id) => (await at(scope, id).count()) > 0;
const summary = async (scope) => ({ average: await words(at(scope, "rating-average")), count: await words(at(scope, "rating-count")) });
const says = (scope, average, count) => until(`the rating ${average}, ${count}`, async () => (await has(scope, "rating-average")) && (await summary(scope)).average === average && (await summary(scope)).count === count);
/** Nothing a review brought is an element that runs, shows a picture or leads away. */
const inert = async (scope) => {
    const section = at(scope, "ratings");
    check((await section.locator("script, img, iframe, a, object, embed").count()) === 0, "the reviews hold an element that is not text");
    check((await scope.evaluate(() => window.__reviewRan === undefined)) === true, "something of a review ran");
};

const a = await person({ width: 1200, height: 900 });
const dialogs = [];
a.page.on("dialog", (d) => {
    dialogs.push(d.message());
    void d.dismiss();
});

await step(a, `${alice} makes an account and opens the App Store: the card of ${APP} shows no rating (nobody reviewed it)`, async () => {
    await signUpAtWww(a, alice);
    await openStore(a, alice);
    await until("the card", async () => (await cardOf(a.store, APP).count()) === 1);
    check(!(await has(cardOf(a.store, APP), "card-rating")), "a card with no review shows a rating");
    check(!/0\.0|\(0\)/.test(await words(cardOf(a.store, APP))), "the card says 0.0");
    await shot(a, "01-front-no-rating");
});

await step(a, `the app's page: "No reviews yet", and the one line "Add this app to write a review": no form`, async () => {
    await cardOf(a.store, APP).click();
    await a.store.waitForSelector('[data-testid="ratings"]', { timeout: T });
    check((await words(at(a.store, "no-reviews"))) === "No reviews yet.", "it does not say there are none");
    check((await words(at(a.store, "add-to-review"))) === "Add this app to write a review", "the line is not there");
    check(!(await has(a.store, "review-form")), "somebody who has not added the app is offered the form");
    await shot(a, "02-page-not-added");
});

await step(a, "Add app: the form appears; five stars of at least 44 px each; Post waits for a rating", async () => {
    await a.store.click('[data-testid="add-app"]');
    await a.store.waitForSelector('[data-testid="in-dock"]', { timeout: T });
    await a.store.waitForSelector('[data-testid="review-form"]', { timeout: T });
    for (let n = 1; n <= 5; n++) {
        const box = await at(a.store, `star-${n}`).boundingBox();
        check(box.width >= 44 && box.height >= 44, `star ${n} is ${box.width} x ${box.height}`);
    }
    check(await at(a.store, "review-post").isDisabled(), "Post is offered with no rating");
    await shot(a, "03-page-added-form");
});

await step(a, "rates it 4 stars with text that tries to be markup: posted as the text it is; the page shows 4.0, 1 review, the bars, and the review first as Your review", async () => {
    await a.store.click('[data-testid="star-4"]');
    await a.store.fill('[data-testid="review-box"]', HOSTILE);
    const counted = await words(at(a.store, "review-count"));
    check(counted === `${[...HOSTILE].length} / 1,000`, `the count says "${counted}"`);
    await shot(a, "04-form-filled");
    await a.store.click('[data-testid="review-post"]');
    await a.store.waitForSelector('[data-testid="my-review"]', { timeout: T });
    await says(a.store, "4.0", "1 review");
    check((await at(a.store, "my-review").locator('[data-testid="review-text"]').innerText()) === HOSTILE, "the text is not what was typed");
    check((await at(a.store, "rating-bars").locator('[data-stars="4"]').getAttribute("data-count")) === "1", "the 4-star bar is not 1");
    check((await has(a.store, "review-edit")) && (await has(a.store, "review-remove")), "there is no Edit or Remove");
    await inert(a.store);
    check(dialogs.length === 0, `a dialog opened: ${dialogs.join(" | ")}`);
    check((await at(a.store, "ratings").locator(`[data-account="${bob}"]`).count()) === 0, "@name in a review became an account");
    await shot(a, "05-page-reviewed-light");
    return await words(at(a.store, "my-review"));
});

await step(a, `the card on the front page now says "4.0 (1)"; it is still so after a reload`, async () => {
    await a.store.click('[data-testid="back"]');
    await until("the card's rating", async () => (await words(at(cardOf(a.store, APP), "card-rating"))) === "4.0 (1)");
    check((await at(cardOf(a.store, APP), "card-rating").locator("svg").count()) === 1, "the card's star is not drawn");
    await loadAgain(a);
    await until("the card's rating after a reload", async () => (await words(at(cardOf(a.store, APP), "card-rating"))) === "4.0 (1)");
    await shot(a, "06-front-card-rated");
});

const b = await person({ width: 1200, height: 900 });
await step(b, `${bob}, who has not added the app, opens its page: reads the review; is offered the one line and no form`, async () => {
    await signUpAtWww(b, bob);
    await openStore(b, bob, `/app/${APP}`);
    await says(b.store, "4.0", "1 review");
    await until("the review", async () => (await at(b.store, "reviews").locator(`[data-testid="review"][data-account="${alice}"]`).count()) === 1);
    check((await at(b.store, "reviews").locator('[data-testid="review-text"]').innerText()) === HOSTILE, "the review reads differently to another account");
    check((await words(at(b.store, "add-to-review"))) === "Add this app to write a review", "the line is not there");
    check(!(await has(b.store, "review-form")) && !(await has(b.store, "star-input")), "somebody who has not added the app is offered the form");
    await inert(b.store);
    await shot(b, "07-second-account-cannot-review");
});

await step(b, `${bob} asks the store's plugin to review anyway (a call the page never makes for him): refused in plain words, and nothing changes`, async () => {
    const said = await b.store.evaluate(async (app) => {
        const lib = await import("/common/common-lib.js");
        try {
            return "posted: " + (await lib.clientPlugin().call("review", { account: app, stars: 5, text: "I never added it" }));
        } catch (error) {
            return String(error?.message ?? error);
        }
    }, APP);
    check(said.includes("Add this app to review it"), `the plugin said "${said}"`);
    check(!/abort|service '|panic|wasm/i.test(said), `the refusal is not plain words: "${said}"`);
    // Nothing changed: the store's own address says one review (what is everybody's to read), and the store's
    // plugin, asked as him through Home, says he has none.
    const rating = await b.store.evaluate((app) => fetch("/graphql", { method: "POST", headers: { "Content-Type": "application/graphql" }, body: `query { rating(app: "${app}") { reviews average } }` }).then((r) => r.json()), APP);
    check(rating?.data?.rating?.reviews === 1, `the store answered ${JSON.stringify(rating).slice(0, 200)}`);
    const his = await b.store.evaluate(async (app) => {
        const lib = await import("/common/common-lib.js");
        const page = await lib.clientPlugin().call("app", { account: app });
        return { mine: page.mine, my_review: page.my_review, reviews: Number(page.rating.reviews) };
    }, APP);
    check(his.mine === false && his.my_review === null && his.reviews === 1, `the plugin says of him ${JSON.stringify(his)}`);
    return `"${said}"`;
});

const c = await person({ width: 1200, height: 900 });
await step(c, `${carol}, a third person, adds the app and gives it 5 stars: sees her own first, then ${alice}'s; 4.5, 2 reviews`, async () => {
    await signUpAtWww(c, carol);
    await openStore(c, carol, `/app/${APP}`);
    await c.store.click('[data-testid="add-app"]');
    await c.store.waitForSelector('[data-testid="review-form"]', { timeout: T });
    await c.store.click('[data-testid="star-5"]');
    await c.store.fill('[data-testid="review-box"]', "Does what it says.");
    await c.store.click('[data-testid="review-post"]');
    await c.store.waitForSelector('[data-testid="my-review"]', { timeout: T });
    await says(c.store, "4.5", "2 reviews");
    await until("the other review", async () => (await at(c.store, "reviews").locator(`[data-testid="review"][data-account="${alice}"]`).count()) === 1);
    check((await at(c.store, "reviews").locator(`[data-testid="review"][data-account="${carol}"]`).count()) === 0, "her own review is shown twice");
    const order = await c.store.evaluate(() => [...document.querySelectorAll('[data-testid="review"]')].map((el) => el.getAttribute("data-account")));
    check(order[0] === carol && order[1] === alice, `the order is ${order}`);
    await shot(c, "08-third-account-sees-both");
});

await step(b, `${bob} reloads: both reviews, newest first`, async () => {
    await loadAgain(b);
    await says(b.store, "4.5", "2 reviews");
    const order = await until("two reviews", async () => {
        const got = await b.store.evaluate(() => [...document.querySelectorAll('[data-testid="reviews"] [data-testid="review"]')].map((el) => el.getAttribute("data-account")));
        return got.length === 2 && got;
    });
    check(order[0] === carol && order[1] === alice, `the order is ${order}`);
});

await step(a, `${alice} edits: the form holds what she wrote; 2 stars and new words replace it; 3.5, still 2 reviews`, async () => {
    await openStore(a, alice, `/app/${APP}`);
    await a.store.waitForSelector('[data-testid="my-review"]', { timeout: T });
    await a.store.click('[data-testid="review-edit"]');
    await a.store.waitForSelector('[data-testid="review-form"]', { timeout: T });
    check((await a.store.inputValue('[data-testid="review-box"]')) === HOSTILE, "the form does not hold the review");
    check((await at(a.store, "star-4").getAttribute("aria-checked")) === "true", "the form does not hold the rating");
    await a.store.click('[data-testid="star-2"]');
    await a.store.fill('[data-testid="review-box"]', "Changed my mind.");
    await a.store.click('[data-testid="review-post"]');
    await says(a.store, "3.5", "2 reviews");
    await until("the new words", async () => (await at(a.store, "my-review").locator('[data-testid="review-text"]').innerText()) === "Changed my mind.");
    await shot(a, "09-edited");
});

await step(a, "removes the app from her dock: her review stays and shows; no Edit, the line says why; adds it again: Edit is back", async () => {
    await a.store.click('[data-testid="remove-app"]');
    await a.store.waitForSelector('[data-testid="add-app"]', { timeout: T });
    await a.store.waitForSelector('[data-testid="add-to-edit"]', { timeout: T });
    check(!(await has(a.store, "review-edit")) && (await has(a.store, "review-remove")), "Edit is offered, or Remove is not");
    await says(a.store, "3.5", "2 reviews");
    await shot(a, "10-left-the-app-review-stays");
    await a.store.click('[data-testid="add-app"]');
    await a.store.waitForSelector('[data-testid="review-edit"]', { timeout: T });
});

await step(a, "three widths and both schemes: nothing is wider than the screen", async () => {
    const fits = async (name) => {
        const over = () => document.documentElement.scrollWidth - document.documentElement.clientWidth;
        const wide = await a.store.evaluate(over);
        check(wide <= 0, `${name}: the store's page is ${wide} px wider than its frame`);
        const home = await a.page.evaluate(over);
        check(home <= 0, `${name}: Home's page is ${home} px wider than the screen`);
    };
    await shot(a, "11-reviews-light");
    await a.page.emulateMedia({ colorScheme: "dark" });
    await loadAgain(a);
    await a.store.waitForSelector('[data-testid="my-review"]', { timeout: T });
    const dark = await a.store.evaluate(() => document.documentElement.classList.contains("dark") || document.documentElement.dataset.scheme === "dark");
    check(dark, "the page did not follow the dark scheme");
    await fits("dark");
    await shot(a, "12-reviews-dark");
    await a.page.setViewportSize({ width: 393, height: 852 });
    await a.page.waitForTimeout(300);
    await fits("phone, dark");
    await shot(a, "13-reviews-phone-dark");
    await a.store.click('[data-testid="review-edit"]');
    await a.store.waitForSelector('[data-testid="review-form"]', { timeout: T });
    for (let n = 1; n <= 5; n++) {
        const box = await at(a.store, `star-${n}`).boundingBox();
        check(box.width >= 44 && box.height >= 44, `phone: star ${n} is ${box.width} x ${box.height}`);
    }
    await fits("phone form, dark");
    await shot(a, "14-form-phone-dark");
    await a.store.click('[data-testid="review-cancel"]');
    await a.page.emulateMedia({ colorScheme: "light" });
    await loadAgain(a);
    await a.store.waitForSelector('[data-testid="my-review"]', { timeout: T });
    await fits("phone, light");
    await shot(a, "15-reviews-phone-light");
    await openStore(a, alice);
    await until("the card's rating", async () => (await words(at(cardOf(a.store, APP), "card-rating"))) === "3.5 (2)");
    await fits("phone front");
    await shot(a, "16-front-phone-light");
    await a.page.setViewportSize({ width: 1200, height: 900 });
});

await step(a, "the app's page opened by Home's address for it: its reviews in the frame, no header of its own; a reviewer's name is text, not a link", async () => {
    await openStore(a, alice, `/app/${APP}`);
    await a.store.waitForSelector('[data-testid="my-review"]', { timeout: T });
    check(!(await a.store.locator("header[data-dock-hide]").isVisible()), "the store's own header is shown inside Home");
    check((await a.store.locator('[data-testid="ratings"] a').count()) === 0, "a link is in the reviews");
    await until("the other review in the frame", async () => (await a.store.locator(`[data-testid="reviews"] [data-testid="review"][data-account="${carol}"]`).count()) === 1);
    await shot(a, "17-dock-app-page");
    await a.store.locator('[data-testid="ratings"]').scrollIntoViewIfNeeded();
    await a.page.waitForTimeout(300);
    await shot(a, "17-dock-reviews");
});

await step(a, `${alice} removes her review: it is gone for her and for others; 5.0, 1 review; she is offered the form again`, async () => {
    await openStore(a, alice, `/app/${APP}`);
    await a.store.waitForSelector('[data-testid="my-review"]', { timeout: T });
    await a.store.click('[data-testid="review-remove"]');
    await a.store.waitForSelector('[data-testid="review-form"]', { timeout: T });
    await says(a.store, "5.0", "1 review");
    check(!(await has(a.store, "my-review")), "her review is still shown");
    await loadAgain(b);
    await says(b.store, "5.0", "1 review");
    check((await at(b.store, "reviews").locator(`[data-account="${alice}"]`).count()) === 0, "the removed review is still shown to another account");
    await shot(a, "18-removed");
});

await step(c, `${carol} removes hers, the last one: "No reviews yet" again, and the card shows no rating (the walk leaves the app as it found it)`, async () => {
    await loadAgain(c);
    await c.store.waitForSelector('[data-testid="my-review"]', { timeout: T });
    await c.store.click('[data-testid="review-remove"]');
    await c.store.waitForSelector('[data-testid="no-reviews"]', { timeout: T });
    check(!(await has(c.store, "rating-summary")) && !(await has(c.store, "page-rating")), "a rating is still shown");
    await c.store.click('[data-testid="back"]');
    await until("the card", async () => (await cardOf(c.store, APP).count()) === 1);
    check(!(await has(cardOf(c.store, APP), "card-rating")), "the card still shows a rating");
    await shot(c, "19-no-reviews-again");
});

await done();
