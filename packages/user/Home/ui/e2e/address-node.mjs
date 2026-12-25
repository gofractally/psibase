// "THE ADDRESS DECIDES THE VIEW", ON A NODE: Home's page as a chain serves it, with the apps' real pages in their
// frames. One engine a run (ENGINE=chromium|webkit), one person with a browser profile and a passkey, who signs up
// from the network's front page and then only moves between views. NOTHING IS SENT but the sign-up; nothing is added.
//
// THE CHAIN is the keeper's (packages/system/MultiAuth/ui/e2e/chain.mjs: a node with no test flag, every visitor
// signs in, sign-up open). What a person is, how a press is made and what is counted are that folder's
// (walk-lib.mjs); the round trip of a view is round-trip.mjs; what Home's places are is address-places.mjs. The same
// round trips on made-up apps, with a planted fault for every check, are address-views.mjs (no chain).
//
// THE RULE (the owner, 2026-12-21): every view a person can be at has its own address, and loading that address shows
// that view; a person's move adds one entry to the tab's history, so that Back returns to where they were; only a
// correction of the same place replaces the entry. Each line below is "ok" or "FAIL", with the address and what is
// in front as they were read:
//
//   a  home, an app's icon (the Wallet): the press, a reload at that address, Back, Forward
//   b  home, THE APP STORE'S ICON: the store's own page at the store's address (the press, a reload, Back, Forward);
//      then one app's card in it (the store's page moves within itself): Back (the store's front), Back (the home
//      screen)
//   c  home, an app, a second page inside it (the store again, and a card): Back (its first page, the address with
//      it, no cover of the dock's over it, AND THE PAGE NOT LOADED AGAIN), Back (the home screen), Forward twice;
//      then the second page's address LOADED BY ITSELF (a reload), and Back from there (its first page: no Back
//      "does nothing"), Back (the home screen)
//   d  an app at a place inside it, then another app that is open by the network menu's row: Back is the first app
//      WHERE IT WAS, Back again its first page, Forward twice
//   e  an app whose page corrects its first address (Files: its own folder in place of "/"): the press, a reload,
//      Back (the home screen, and it stays: nothing sends the tab forward again), Forward
//   f  Settings from the account's menu, then one section of it: each the press, a reload, Back, Forward
//   g  A PAGE WHOSE ROUTER IS react-router's (the Wallet: no `dock.onRoute`, so what it hears of Back is the `popstate`
//      the page library dispatches): its own link to a second place (Activity, /history: nothing is sent), Back (its
//      first place, DRAWN, and the page not loaded again), Forward, a reload there, Back
//
// "IN FRONT", for the two pages the walk moves within, is what THE PAGE DRAWS, not only its frame's address: the
// store's front or its page of one app, and the place the Wallet's own navigation marks as shown. (A page whose
// address was written and whose router was not told draws the place it was at.)
//
// "Back", "Forward" and the reload are the browser's own, asked of the tab as a person's buttons ask them.
//
//   [ENGINE=webkit] [ONLY=a,c] node address-node.mjs
//
// WHAT IT NEEDS OF THE CHAIN: the pages it moves within (the App Store's and the Wallet's) built with the page library
// of the same tree as Home. A page built with an older library keeps entries of its own in the tab's history: they
// are gone when the tab is loaded again, and Back then does nothing once for each (parts b, c and g say so, as a
// FAIL). The person is signed out by the account menu's row at the end, whatever failed.
//
// NOT WALKED HERE: a page that takes its routes from the dock (`dock.onRoute`: Chat, Favor, Psi; Chat's router is
// not there before Chat is set up, which is a chain write of the person's); a phone's width.
import {
    ENGINE, HOME, T, accountMenu, closeBrowser, counts, freeName, homeScreen, hostOf, person, press, reds, signUp, step, tally, until,
} from "../../../../system/MultiAuth/ui/e2e/walk-lib.mjs"; // prettier-ignore

import { places } from "./address-places.mjs";
import { addressOf, roundTrips } from "./round-trip.mjs";

/** The apps the walk goes to, as a new person's home screen has them, and what the bar calls each. */
const WALLET = "tokens";
const FILES = "ipfs";
const STORE = "appstore";
const NAMES = { [WALLET]: "Wallet", [FILES]: "Files", [STORE]: "App Store" };
/** What a person presses in the store's page to go to its page of one app: a card of its front. */
const CARD = '[data-testid="app-card"]';
/** In the Wallet's page, its own link to a second place of it (react-router's `NavLink`): nothing is sent by going there. */
const WALLET_SECOND = "/history";
const WALLET_LINK = `[data-testid="tabbar"] a[href="${WALLET_SECOND}"]:visible`;
/**
 * THE PLACE A PAGE DRAWS THAT IT IS AT, for the pages the walk moves within. The store: its page of one app (which
 * app), or its front (the cards, or its line that there are none). The Wallet: the place its own navigation marks as
 * the one shown.
 */
const DRAWS = {
    [STORE]: (frame) =>
        frame.evaluate(() => {
            const drawn = (el) => !!el && el.getClientRects().length > 0;
            const one = document.querySelector('[data-testid="app-page"][data-app]');
            if (drawn(one)) return `/app/${one.dataset.app}`;
            return [...document.querySelectorAll('[data-testid="cards"], [data-testid="no-apps"]')].some(drawn) ? "/" : "(neither the store's front nor its page of one app is drawn)";
        }),
    [WALLET]: (frame) =>
        frame.evaluate(() => {
            const marked = [...document.querySelectorAll('[data-testid="tabbar"] a[aria-current="page"]')].find((a) => a.getClientRects().length > 0);
            return marked?.getAttribute("href") ?? "(the Wallet's navigation marks no place as shown)";
        }),
};
/** A section of Settings other than the one its bare address shows. */
const SECTION = "apps";
const ONLY = process.env.ONLY ? new Set(process.env.ONLY.split(",")) : null;
/** How long a place may take to be in front. */
const WAIT = Number(process.env.WALK_WAIT ?? 30000);

const from = Date.now();
let one;
let tag = "";
const check = (ok, what) => {
    counts[ok ? "ok" : "fail"] += 1;
    console.log(`${ok ? "ok  " : "FAIL"} ${tag} ${what}`);
    return !!ok;
};
const need = (ok, what) => {
    if (ok) return true;
    counts.fail += 1;
    console.log(`FAIL ${tag} THE WALK COULD NOT GO ON: ${what}`);
    return false;
};
try {
    const ONE = freeName("ad");
    console.log(`the walk: ${ENGINE}${ENGINE === "webkit" ? " (Playwright's WebKit, not Safari)" : ""}; ${ONE} at ${HOME}`);
    one = await person("one", { width: 1280, height: 800 });
    tag = one.tag;
    await step(one, `0. ${ONE} signs up by passkey from the front page and is in Home`, () => signUp(one, ONE));
    const { page } = one;
    const { home, app, settings, seen, frameOf } = places(page, { names: NAMES, draws: (frame, name) => DRAWS[name]?.(frame) });
    const trip = roundTrips({ page, check, need, wait: WAIT });
    /** A press on an icon of the home screen, where it is drawn. */
    const icon = (name) => press(one, page, page, `#track .slot[data-key="${name}"] .launch`, `the home screen: the icon of ${NAMES[name]}`);
    /** A press on something of an app's own page, in its frame. */
    const inPage = async (name, target, what) => {
        const frame = await until(`${NAMES[name]}'s page under the dock`, () => frameOf(name));
        return press(one, page, frame, typeof target === "string" ? target : target(frame), what);
    };
    /** One part of the walk: it starts from the home screen, and a failure in it does not end the walk. */
    const part = async (letter, name, steps) => {
        if (ONLY && !ONLY.has(letter)) return;
        console.log(`== ${letter}: ${name}`);
        try {
            await homeScreen(one);
            await steps();
        } catch (e) {
            check(false, `${letter}: the walk could not go on: ${String(e?.message ?? e).split("\n")[0].slice(0, 400)} (the tab is at ${addressOf(page)}; drawn: ${JSON.stringify(await seen().catch(() => ({})))})`);
        }
    };

    await part("a", "an app's icon", async () => {
        await trip.round("a: the Wallet's icon", { from: home, to: app(WALLET), open: () => icon(WALLET) });
    });

    /**
     * The store's front in front, REACHED FROM THE HOME SCREEN BY ONE PRESS OF ITS ICON (so that Back from it is the
     * home screen), and the app its first card is of. The store is shown where it was left, as every app is: left at
     * its page of one app, its own way back is pressed first (a move of the person's, an entry of its own), and the
     * icon is pressed again from the home screen.
     */
    const storeFront = async (words) => {
        await icon(STORE);
        await until("the App Store in front", async () => (await seen()).frames.includes(STORE) && !!(await frameOf(STORE)));
        const frame = await frameOf(STORE);
        if ((await frame.evaluate(() => location.pathname)) !== "/") {
            await inPage(STORE, '[data-testid="back"]', "the store's page of one app: its way back to the store's front");
            await until("the store's front in front", async () => addressOf(page) === app(STORE).address);
            await homeScreen(one);
            await icon(STORE);
        }
        if (!(await trip.at(words, app(STORE)))) return undefined;
        const card = (await frameOf(STORE)).locator(CARD).first();
        await card.waitFor({ state: "visible", timeout: T });
        return card.getAttribute("data-app");
    };
    const card = (which) => inPage(STORE, (f) => f.locator(`${CARD}[data-app="${which}"]`).first(), `the store's page: the card of ${which}`);

    await part("b", "the App Store's icon, then one app's card in the store", async () => {
        if (!(await trip.round("b: the App Store's icon", { from: home, to: app(STORE), open: () => icon(STORE) }))) return;
        const first = (await frameOf(STORE)).locator(CARD).first();
        await first.waitFor({ state: "visible", timeout: T });
        const which = await first.getAttribute("data-app");
        await card(which);
        await trip.at(`b: the store's card of ${which}`, app(STORE, `/app/${which}`));
        await trip.back();
        await trip.at("b: from the store's page of one app, Back", app(STORE));
        await trip.back();
        await trip.at("b: and Back again", home);
        await trip.forward();
        await trip.forward();
        await trip.at("b: Forward twice, the store's page of that app again", app(STORE, `/app/${which}`));
    });

    await part("c", "an app, a second page inside it, Back, Back, Forward, Forward; then a reload there, Back, Back", async () => {
        const which = await storeFront("c: the App Store's icon");
        if (!which) return;
        const inner = app(STORE, `/app/${which}`);
        await card(which);
        await trip.at("c: a second page inside the app", inner);
        await (await frameOf(STORE)).evaluate(() => void (document.body.dataset.walk = "the same document"));
        await trip.back();
        await trip.at("c: then Back", app(STORE));
        check((await (await frameOf(STORE))?.evaluate(() => document.body.dataset.walk)) === "the same document", "c: then Back: the store's page was not loaded again");
        await trip.back();
        await trip.at("c: then Back again", home);
        await trip.forward();
        await trip.at("c: then Forward", app(STORE));
        await trip.forward();
        await trip.at("c: then Forward again", inner);
        await trip.reload();
        await trip.at("c: the second page's address, loaded by itself (a reload)", inner);
        await trip.back();
        await trip.at("c: after the reload, Back", app(STORE));
        await trip.back();
        await trip.at("c: after the reload, Back again", home);
    });

    await part("d", "an app at a place inside it, another open app by the network menu, Back, Back, Forward, Forward", async () => {
        // (The other app is open already: the network menu lists the apps that are open.)
        await icon(WALLET);
        if (!(await trip.at("d: the Wallet's icon, so that it is open", app(WALLET)))) return;
        await homeScreen(one);
        const which = await storeFront("d: the App Store's icon");
        if (!which) return;
        const inner = app(STORE, `/app/${which}`);
        await card(which);
        if (!(await trip.at("d: the first app, at a place inside it", inner))) return;
        await press(one, page, page, "#net", "Home's bar: the network's button");
        await page.waitForSelector("#panel-net.open", { timeout: T });
        await press(one, page, page, `#panel-net.open #net-open [data-open="${WALLET}"]:visible`, `the network's menu: the row of ${NAMES[WALLET]}`);
        await trip.at("d: the other app, by the network menu's row", app(WALLET));
        await trip.back();
        await trip.at("d: then Back", inner);
        await trip.back();
        await trip.at("d: then Back again", app(STORE));
        await trip.forward();
        await trip.at("d: then Forward", inner);
        await trip.forward();
        await trip.at("d: then Forward again", app(WALLET));
    });

    await part("e", "an app whose page corrects its first address", async () => {
        await trip.round("e: Files' icon", { from: home, to: app(FILES, `/@${ONE}/`), open: () => icon(FILES) });
    });

    await part("f", "Settings, and one section of it", async () => {
        const first = settings("", "general");
        const opened = await trip.round("f: the account menu's row Settings", {
            from: home,
            to: first,
            open: async () => {
                await accountMenu(one);
                await press(one, page, page, '#panel-me.open [data-do="me-settings"]:visible', "the account's menu: Settings");
            },
        });
        if (!opened) return;
        await trip.round(`f: Settings' section "${SECTION}"`, { from: first, to: settings(SECTION), open: () => press(one, page, page, `#settings [data-settings-go="${SECTION}"]:visible`, `Settings: the row of its section "${SECTION}"`) });
    });

    await part("g", "a page with react-router's router (the Wallet): a second place inside it, Back, Forward, a reload there, Back", async () => {
        // (Getting there is no check of this part: the icon is part a's, and a move inside a page is part c's.)
        await icon(WALLET);
        if (!need(await trip.reaches(app(WALLET)), "g: the Wallet's icon did not bring the Wallet's first place to the front")) return;
        const inner = app(WALLET, WALLET_SECOND);
        await inPage(WALLET, WALLET_LINK, "the Wallet's page: its own link to Activity");
        if (!need(await trip.reaches(inner), "g: the Wallet's own link did not bring its second place to the front")) return;
        await (await frameOf(WALLET)).evaluate(() => void (document.body.dataset.walk = "the same document"));
        await trip.back();
        await trip.at("g: then Back", app(WALLET));
        check((await (await frameOf(WALLET))?.evaluate(() => document.body.dataset.walk)) === "the same document", "g: then Back: the Wallet's page was not loaded again");
        await trip.forward();
        await trip.at("g: then Forward", inner);
        await trip.reload();
        await trip.at("g: the second place's address, loaded by itself (a reload)", inner);
        await trip.back();
        await trip.at("g: after the reload, Back", app(WALLET));
    });

    // (Signed out by the account menu's row, as a person does.)
    await step(
        one,
        `the end: ${ONE} signs out`,
        async () => {
            if (hostOf(page) !== new URL(HOME).host) await page.goto(`${HOME}/`, { waitUntil: "domcontentloaded" });
            await accountMenu(one);
            await press(one, page, page, '#panel-me.open [data-do="sign-out"]:visible', "the account's menu: Sign out");
            await until("signed out, at Home as nobody", async () => {
                if (await page.locator("#leave-go").isVisible().catch(() => false)) await press(one, page, page, "#leave-go", "signing out: its one button");
                return hostOf(page) === new URL(HOME).host && (await page.evaluate(() => window.__home && window.__home.account === null).catch(() => false));
            });
        },
        { fatal: false },
    );
    console.log(`     ${await tally(one)}`);
} catch (e) {
    if (!e?.stopped) {
        counts.fail += 1;
        console.log(`FAIL the walk stopped: ${String(e?.stack ?? e).split("\n").slice(0, 4).join(" | ")}`);
    }
}
await one?.context.close().catch(() => {});
await closeBrowser();
for (const r of reds) console.log(`  RED ${r}`);
console.log(`\n  ${counts.ok} passed\n  ${counts.fail} failed\n  ${reds.length} red (a press made where the thing was not drawn)\n  ${((Date.now() - from) / 1000).toFixed(0)} s, ${ENGINE}`);
process.exit(counts.fail || reds.length ? 1 : 0);
