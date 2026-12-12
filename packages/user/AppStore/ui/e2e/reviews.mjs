// Ratings and reviews in a real browser, as first-time users, on a chain
// where APP is listed, is not pre-added and has no review (STORE.md,
// "Ratings and reviews").
//
//   node reviews.mjs <port>
//   env: PSIBASE_HOST, NODE_EXTRA_CA_CERTS, SHOTS, APP (default todo)
//
// Three people. The first adds the app, rates and reviews it (with text
// that tries to be markup), sees the card and the page change, edits,
// leaves the app and comes back, and removes the review. The second has
// not added the app: it reads the reviews and is offered no way to write
// one. The third adds, reviews, and sees both.
//
// Beside it: packages/user/Home/ui/e2e/lib.mjs, and playwright-core.
import { HOME, T, carryOn, check, done, frameOf, originOf, person, rand, root, shots, signUpAtWww, step } from "./lib.mjs";

const APP = process.env.APP ?? "todo";
const STORE = originOf("appstore");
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
const openStore = async (p, who, path = "/") => {
    await p.page.goto(`${STORE}${path}`);
    await carryOn(p, who, async () => new URL(p.page.url()).host === `appstore.${root}` && (await p.page.locator('[data-testid="whoami"]').innerText().catch(() => "")) === who, 90000);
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
    await until("the card", async () => (await cardOf(a.page, APP).count()) === 1);
    check(!(await has(cardOf(a.page, APP), "card-rating")), "a card with no review shows a rating");
    check(!/0\.0|\(0\)/.test(await words(cardOf(a.page, APP))), "the card says 0.0");
    await shot(a, "01-front-no-rating");
});

await step(a, `the app's page: "No reviews yet", and the one line "Add this app to write a review": no form`, async () => {
    await cardOf(a.page, APP).click();
    await a.page.waitForSelector('[data-testid="ratings"]', { timeout: T });
    check((await words(at(a.page, "no-reviews"))) === "No reviews yet.", "it does not say there are none");
    check((await words(at(a.page, "add-to-review"))) === "Add this app to write a review", "the line is not there");
    check(!(await has(a.page, "review-form")), "somebody who has not added the app is offered the form");
    await shot(a, "02-page-not-added");
});

await step(a, "Add app: the form appears; five stars of at least 44 px each; Post waits for a rating", async () => {
    await a.page.click('[data-testid="add-app"]');
    await a.page.waitForSelector('[data-testid="in-dock"]', { timeout: T });
    await a.page.waitForSelector('[data-testid="review-form"]', { timeout: T });
    for (let n = 1; n <= 5; n++) {
        const box = await at(a.page, `star-${n}`).boundingBox();
        check(box.width >= 44 && box.height >= 44, `star ${n} is ${box.width} x ${box.height}`);
    }
    check(await at(a.page, "review-post").isDisabled(), "Post is offered with no rating");
    await shot(a, "03-page-added-form");
});

await step(a, "rates it 4 stars with text that tries to be markup: posted as the text it is; the page shows 4.0, 1 review, the bars, and the review first as Your review", async () => {
    await a.page.click('[data-testid="star-4"]');
    await a.page.fill('[data-testid="review-box"]', HOSTILE);
    const counted = await words(at(a.page, "review-count"));
    check(counted === `${[...HOSTILE].length} / 1,000`, `the count says "${counted}"`);
    await shot(a, "04-form-filled");
    await a.page.click('[data-testid="review-post"]');
    await a.page.waitForSelector('[data-testid="my-review"]', { timeout: T });
    await says(a.page, "4.0", "1 review");
    check((await at(a.page, "my-review").locator('[data-testid="review-text"]').innerText()) === HOSTILE, "the text is not what was typed");
    check((await at(a.page, "rating-bars").locator('[data-stars="4"]').getAttribute("data-count")) === "1", "the 4-star bar is not 1");
    check((await has(a.page, "review-edit")) && (await has(a.page, "review-remove")), "there is no Edit or Remove");
    await inert(a.page);
    check(dialogs.length === 0, `a dialog opened: ${dialogs.join(" | ")}`);
    check((await at(a.page, "ratings").locator(`[data-account="${bob}"]`).count()) === 0, "@name in a review became an account");
    await shot(a, "05-page-reviewed-light");
    return await words(at(a.page, "my-review"));
});

await step(a, `the card on the front page now says "4.0 (1)"; it is still so after a reload`, async () => {
    await a.page.click('[data-testid="back"]');
    await until("the card's rating", async () => (await words(at(cardOf(a.page, APP), "card-rating"))) === "4.0 (1)");
    check((await at(cardOf(a.page, APP), "card-rating").locator("svg").count()) === 1, "the card's star is not drawn");
    await a.page.reload();
    await until("the card's rating after a reload", async () => (await words(at(cardOf(a.page, APP), "card-rating"))) === "4.0 (1)");
    await shot(a, "06-front-card-rated");
});

const b = await person({ width: 1200, height: 900 });
await step(b, `${bob}, who has not added the app, opens its page: reads the review; is offered the one line and no form`, async () => {
    await signUpAtWww(b, bob);
    await openStore(b, bob, `/app/${APP}`);
    await says(b.page, "4.0", "1 review");
    await until("the review", async () => (await at(b.page, "reviews").locator(`[data-testid="review"][data-account="${alice}"]`).count()) === 1);
    check((await at(b.page, "reviews").locator('[data-testid="review-text"]').innerText()) === HOSTILE, "the review reads differently to another account");
    check((await words(at(b.page, "add-to-review"))) === "Add this app to write a review", "the line is not there");
    check(!(await has(b.page, "review-form")) && !(await has(b.page, "star-input")), "somebody who has not added the app is offered the form");
    await inert(b.page);
    await shot(b, "07-second-account-cannot-review");
});

await step(b, `${bob} asks the store's plugin to review anyway (a call the page never makes for him): refused in plain words, and nothing changes`, async () => {
    const said = await b.page.evaluate(async (app) => {
        const lib = await import("/common/common-lib.js");
        try {
            return "posted: " + (await lib.clientPlugin().call("review", { account: app, stars: 5, text: "I never added it" }));
        } catch (error) {
            return String(error?.message ?? error);
        }
    }, APP);
    check(said.includes("Add this app to review it"), `the plugin said "${said}"`);
    check(!/abort|service '|panic|wasm/i.test(said), `the refusal is not plain words: "${said}"`);
    const reply = await b.page.evaluate(
        (app) => fetch("/graphql", { method: "POST", headers: { "Content-Type": "application/graphql" }, body: `query { rating(app: "${app}") { reviews average } myReview(app: "${app}") { stars } }` }).then((r) => r.json()),
        APP,
    );
    check(reply?.data?.rating?.reviews === 1 && reply.data.myReview === null, `the store answered ${JSON.stringify(reply).slice(0, 200)}`);
    return `"${said}"`;
});

const c = await person({ width: 1200, height: 900 });
await step(c, `${carol}, a third person, adds the app and gives it 5 stars: sees her own first, then ${alice}'s; 4.5, 2 reviews`, async () => {
    await signUpAtWww(c, carol);
    await openStore(c, carol, `/app/${APP}`);
    await c.page.click('[data-testid="add-app"]');
    await c.page.waitForSelector('[data-testid="review-form"]', { timeout: T });
    await c.page.click('[data-testid="star-5"]');
    await c.page.fill('[data-testid="review-box"]', "Does what it says.");
    await c.page.click('[data-testid="review-post"]');
    await c.page.waitForSelector('[data-testid="my-review"]', { timeout: T });
    await says(c.page, "4.5", "2 reviews");
    await until("the other review", async () => (await at(c.page, "reviews").locator(`[data-testid="review"][data-account="${alice}"]`).count()) === 1);
    check((await at(c.page, "reviews").locator(`[data-testid="review"][data-account="${carol}"]`).count()) === 0, "her own review is shown twice");
    const order = await c.page.evaluate(() => [...document.querySelectorAll('[data-testid="review"]')].map((el) => el.getAttribute("data-account")));
    check(order[0] === carol && order[1] === alice, `the order is ${order}`);
    await shot(c, "08-third-account-sees-both");
});

await step(b, `${bob} reloads: both reviews, newest first`, async () => {
    await b.page.reload();
    await says(b.page, "4.5", "2 reviews");
    const order = await until("two reviews", async () => {
        const got = await b.page.evaluate(() => [...document.querySelectorAll('[data-testid="reviews"] [data-testid="review"]')].map((el) => el.getAttribute("data-account")));
        return got.length === 2 && got;
    });
    check(order[0] === carol && order[1] === alice, `the order is ${order}`);
});

await step(a, `${alice} edits: the form holds what she wrote; 2 stars and new words replace it; 3.5, still 2 reviews`, async () => {
    await a.page.goto(`${STORE}/app/${APP}`);
    await a.page.waitForSelector('[data-testid="my-review"]', { timeout: T });
    await a.page.click('[data-testid="review-edit"]');
    await a.page.waitForSelector('[data-testid="review-form"]', { timeout: T });
    check((await a.page.inputValue('[data-testid="review-box"]')) === HOSTILE, "the form does not hold the review");
    check((await at(a.page, "star-4").getAttribute("aria-checked")) === "true", "the form does not hold the rating");
    await a.page.click('[data-testid="star-2"]');
    await a.page.fill('[data-testid="review-box"]', "Changed my mind.");
    await a.page.click('[data-testid="review-post"]');
    await says(a.page, "3.5", "2 reviews");
    await until("the new words", async () => (await at(a.page, "my-review").locator('[data-testid="review-text"]').innerText()) === "Changed my mind.");
    await shot(a, "09-edited");
});

await step(a, "removes the app from her dock: her review stays and shows; no Edit, the line says why; adds it again: Edit is back", async () => {
    await a.page.click('[data-testid="remove-app"]');
    await a.page.waitForSelector('[data-testid="add-app"]', { timeout: T });
    await a.page.waitForSelector('[data-testid="add-to-edit"]', { timeout: T });
    check(!(await has(a.page, "review-edit")) && (await has(a.page, "review-remove")), "Edit is offered, or Remove is not");
    await says(a.page, "3.5", "2 reviews");
    await shot(a, "10-left-the-app-review-stays");
    await a.page.click('[data-testid="add-app"]');
    await a.page.waitForSelector('[data-testid="review-edit"]', { timeout: T });
});

await step(a, "three widths and both schemes: nothing is wider than the screen", async () => {
    const fits = async (name) => {
        const wide = await a.page.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth);
        check(wide <= 0, `${name}: the page is ${wide} px wider than the screen`);
    };
    await shot(a, "11-reviews-light");
    await a.page.emulateMedia({ colorScheme: "dark" });
    await a.page.reload();
    await a.page.waitForSelector('[data-testid="my-review"]', { timeout: T });
    const dark = await a.page.evaluate(() => document.documentElement.classList.contains("dark") || document.documentElement.dataset.scheme === "dark");
    check(dark, "the page did not follow the dark scheme");
    await fits("dark");
    await shot(a, "12-reviews-dark");
    await a.page.setViewportSize({ width: 393, height: 852 });
    await a.page.waitForTimeout(300);
    await fits("phone, dark");
    await shot(a, "13-reviews-phone-dark");
    await a.page.click('[data-testid="review-edit"]');
    await a.page.waitForSelector('[data-testid="review-form"]', { timeout: T });
    for (let n = 1; n <= 5; n++) {
        const box = await at(a.page, `star-${n}`).boundingBox();
        check(box.width >= 44 && box.height >= 44, `phone: star ${n} is ${box.width} x ${box.height}`);
    }
    await fits("phone form, dark");
    await shot(a, "14-form-phone-dark");
    await a.page.click('[data-testid="review-cancel"]');
    await a.page.emulateMedia({ colorScheme: "light" });
    await a.page.reload();
    await a.page.waitForSelector('[data-testid="my-review"]', { timeout: T });
    await fits("phone, light");
    await shot(a, "15-reviews-phone-light");
    await a.page.goto(`${STORE}/`);
    await until("the card's rating", async () => (await words(at(cardOf(a.page, APP), "card-rating"))) === "3.5 (2)");
    await fits("phone front");
    await shot(a, "16-front-phone-light");
    await a.page.setViewportSize({ width: 1200, height: 900 });
});

await step(
    a,
    "the store inside the dock: the app's page with its reviews in the frame, no header of its own; a reviewer's name is text, not a link",
    async () => {
        await a.page.goto(`${HOME}/@appstore/app/${APP}`);
        const atHome = async () => new URL(a.page.url()).host === `home.${root}` && (await a.page.evaluate(() => window.__home?.account)) === alice;
        await carryOn(a, alice, atHome, 60000);
        const frame = await until("the store's page in the dock", async () => {
            const f = frameOf(a.page, "appstore");
            return f && (await f.locator('[data-testid="my-review"]').count()) === 1 && f;
        });
        check(!(await frame.locator('[data-testid="whoami"]').isVisible()), "the page's own account line is shown inside the dock");
        check((await frame.locator('[data-testid="ratings"] a').count()) === 0, "a link is in the reviews");
        await until("the other review in the frame", async () => (await frame.locator(`[data-testid="reviews"] [data-testid="review"][data-account="${carol}"]`).count()) === 1);
        await shot(a, "17-dock-app-page");
        await frame.locator('[data-testid="ratings"]').scrollIntoViewIfNeeded();
        await a.page.waitForTimeout(300);
        await shot(a, "17-dock-reviews");
        return "framed by home";
    },
    false,
);

await step(a, `${alice} removes her review: it is gone for her and for others; 5.0, 1 review; she is offered the form again`, async () => {
    await a.page.goto(`${STORE}/app/${APP}`);
    await a.page.waitForSelector('[data-testid="my-review"]', { timeout: T });
    await a.page.click('[data-testid="review-remove"]');
    await a.page.waitForSelector('[data-testid="review-form"]', { timeout: T });
    await says(a.page, "5.0", "1 review");
    check(!(await has(a.page, "my-review")), "her review is still shown");
    await b.page.reload();
    await says(b.page, "5.0", "1 review");
    check((await at(b.page, "reviews").locator(`[data-account="${alice}"]`).count()) === 0, "the removed review is still shown to another account");
    await shot(a, "18-removed");
});

await step(c, `${carol} removes hers, the last one: "No reviews yet" again, and the card shows no rating (the walk leaves the app as it found it)`, async () => {
    await c.page.reload();
    await c.page.waitForSelector('[data-testid="my-review"]', { timeout: T });
    await c.page.click('[data-testid="review-remove"]');
    await c.page.waitForSelector('[data-testid="no-reviews"]', { timeout: T });
    check(!(await has(c.page, "rating-summary")) && !(await has(c.page, "page-rating")), "a rating is still shown");
    await c.page.click('[data-testid="back"]');
    await until("the card", async () => (await cardOf(c.page, APP).count()) === 1);
    check(!(await has(cardOf(c.page, APP), "card-rating")), "the card still shows a rating");
    await shot(c, "19-no-reviews-again");
});

await done();
