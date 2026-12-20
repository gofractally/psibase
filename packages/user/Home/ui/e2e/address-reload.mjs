// AN ADDRESS THE DOCK WRITES, LOADED BY ITSELF, ON A NODE (gofractally/psibase#2740). One engine a run
// (ENGINE=chromium|webkit), one person with a browser profile and a passkey, who enters by the network's front page
// and does everything from Home.
//
// THE CHAIN is the keeper's (packages/system/MultiAuth/ui/e2e/chain.mjs: a node with no test flag, its vault unlocked
// by the admin's passkey, every visitor signs in, sign-up open). What a person is, how a press is made and what is
// counted are that folder's too (walk-lib.mjs): nothing of them is written a second time here.
//
// WHAT IT HOLDS, each on a line of its own ("ok" / "FAIL"):
//   1  ONE signs up by passkey from the front page and is in Home
//   2  ONE opens "New shared account" from Home's account menu, by ONE press of its row (the row is Home's own: the
//      app is not added, and no page of the App Store comes up; Home's README, decision 46): a page of an app whose
//      place ENDS LIKE A FILE. THE DOCK'S ADDRESS IS READ: the app, then its place as the app has it
//      (/@auth-multi/new.html). FROM HERE ON THE PAGE IS ONE OF AN APP THAT IS NOT IN THE PERSON'S LIST: at each load
//      of the address (steps 3 to 5) Home asks the chain where the app's account stands before it frames the page
//   3  (i) RELOAD: the same page under Home's bar, at the same address, and not the node's "Not found". THE NODE
//      ITSELF is asked for the address as this person, by a fetch of the dock's own page (which the dock's worker
//      leaves to the network): 200, the dock's page, byte for byte its index. Who answered the reload (the node or
//      the dock's worker) is said; in Chromium a reload past the worker (a hard reload) is made too: the node's page
//   4  (ii) THE SAME ADDRESS IN A NEW TAB of the same profile: the same page under Home's bar
//   5  (iii) BACK AND FORWARD: Back is the place before, under Home's bar; Forward is the page again
//   6  (iv) A PLACE WITH NO ENDING has the address it always had: the Wallet from the account menu, the app and
//      then its place as the app has it
//   7  (v) A FILE'S NAME THAT NAMES NOTHING, under no path the dock's site lists, is still not found:
//      /assets/nothing.js, as a visit and as a fetch
//   8  (vi) ANOTHER SINGLE-PAGE SITE of the chain, which lists no routes (OTHER): a place with no ending is its
//      page, and one that ends like a file and names nothing is still not found. Asked of the chain beside the
//      pages, as the admin (the keeper's `ask`)
//   9  every press was made where the thing is drawn; no request left for a name that is not the chain's
//
// NOTHING IS PRESSED FOR ASSURANCE: a reload, a new tab, Back and Forward are the browser's, as a person has them.
//
//   [ENGINE=webkit] [STOP=<step number>] [SKIP=<step numbers, with commas>] [GO_ON=1] node address-reload.mjs
//
// (GO_ON=1: a failed step does not end the walk. For a run on a chain that does not have the change, where each
// step that needs it is to be seen failing by itself. SKIP: steps left out, for the same chain: after a failed
// reload the window says "Not found" and nothing of Home is left to press, so step 6 is shown there with 3 to 5
// left out.)
import { keeper } from "../../../../system/MultiAuth/ui/e2e/chain-lib.mjs";
import {
    ENGINE, HOME, T, accountMenu, addApp, check, closeBrowser, costs, counted, counts, frameOf, freeName, homeState, inView, notes, person, press, red, reds, refusedNames, shot, signUp, step, tally, until,
    words,
} from "../../../../system/MultiAuth/ui/e2e/walk-lib.mjs"; // prettier-ignore

/** A page whose place ends like a file: "New shared account" (/new.html), its app, the account menu's row for it, and the page's own mark. */
const APP = "auth-multi";
const ROW = "#me-make-shared";
const FORM = "#new-shared #name";
/** Another single-page site of the chain (its package carries `_spa` and no `_routes`), with no server of its own. */
const OTHER = "config";
const from = Date.now();
const stopAt = Number(process.env.STOP ?? 99);
const skipped = new Set((process.env.SKIP ?? "").split(",").filter(Boolean).map(Number));
/** Whether step `n` is part of this run. */
const runs = (n) => stopAt >= n && !skipped.has(n);
let one;
try {
    const ONE = freeName("r1");
    console.log(`the walk: ${ENGINE}; ${ONE} at ${HOME}`);
    one = await person("one", { width: 1280, height: 800 });
    /** The dock's address of the page, as read in step 2, and the page's place in its app. */
    let at, place;

    const addressOf = (page) => {
        const u = new URL(page.url());
        return `${u.pathname}${u.search}${u.hash}`;
    };
    /** A frame's own place in its app: its path, query and fragment. */
    const placeOf = addressOf;
    /** The node's own answer to a path of the dock's host, asked as this person: a fetch, which the dock's worker does not answer. */
    const nodeSays = (page, target) =>
        page.evaluate(async (target) => {
            const reply = await fetch(target, { cache: "no-store" });
            // (The dock's index as the node has it: asked with a query, which the worker leaves to the network too.)
            const index = await (await fetch("/index.html?asked=by-the-walk", { cache: "no-store" })).text();
            const text = await reply.text();
            return { status: reply.status, type: (reply.headers.get("content-type") ?? "").split(";")[0], index: text === index, text: text.slice(0, 120) };
        }, target);
    /** The page of step 2 is what the window shows, under Home's bar, as ONE. */
    const thePage = async (page, what) => {
        // (As it starts, the dock may make the app's frame more than once: the one that stays is the one whose form
        // is drawn. A frame that went away while it was asked is asked for again.)
        const frame = await until(`${what}: the app's page under the dock, its form drawn`, async () => {
            const f = frameOf(page, APP);
            return f && placeOf(f) === place && (await f.locator(FORM).isVisible()) ? f : undefined;
        });
        await inView(page, page.locator("#me"), `${what}: Home's bar, the account's button`);
        await inView(page, frame.locator(FORM), `${what}: the page's form`);
        const state = await homeState(page);
        check(state.account === ONE && state.active === APP, `${what}: Home says ${JSON.stringify(state)}`);
        check(addressOf(page) === at, `${what}: the address is ${addressOf(page)}, not ${at}`);
        return frame;
    };
    const notFound = async (page) => words(await page.locator("body").innerText().catch(() => "")) === "Not found";
    /**
     * Home's account menu, open and DRAWN FOR GOOD. Home draws the menu's rows again whenever what they say changes
     * (a new person's fuel and roles arrive just after sign-up), and the library's press looks at a row twice: where
     * it is, then what is on top there. A row that was drawn again between the two looks is no longer in the page at
     * the second, which then reads the window's corner: "on top: header#top", a red that is the walk's and not the
     * page's (seen once in seven openings; build probes say the row is on top at its centre at every frame). So a
     * row is pressed once the menu has been the same for twelve drawn frames. A condition, not a pause.
     */
    const menuAtRest = async (p) => {
        const menu = await accountMenu(p);
        await until("the account menu drawn for good", () =>
            p.page.evaluate(async () => {
                const panel = document.querySelector("#panel-me.open");
                if (!panel) return false;
                const was = panel.innerHTML;
                for (let frame = 0; frame < 12; frame += 1) {
                    await new Promise((drawn) => requestAnimationFrame(drawn));
                    if (panel.innerHTML !== was) return false;
                }
                return true;
            }),
        );
        return menu;
    };

    await step(one, `1. ${ONE} signs up by passkey from the front page and is in Home`, () => signUp(one, ONE));

    if (runs(2))
        await step(one, `2. ONE press of the account menu's "＋ New shared account": the page is under the dock, nothing added, and THE ADDRESS IS READ`, async () => {
            const menu = await menuAtRest(one);
            await inView(one.page, menu.locator(ROW), 'the menu\'s row "New shared account"');
            const before = counted(one);
            await press(one, one.page, one.page, `#panel-me.open ${ROW}:visible`, 'the account menu: "＋ New shared account"');
            // (A new person has not added the app, and is not asked to: the row is Home's own, and its page comes up
            // at the press. The App Store's page of the app in front instead is the fault of gofractally/psibase#2765.)
            const front = await until(`"New shared account" in front, or the App Store's page of ${APP}`, async () => {
                const active = (await homeState(one.page)).active;
                return active === APP || active === "appstore" ? active : undefined;
            });
            check(front === APP, `the press on Home's own row brought up the App Store's page of ${APP}, not the page it offers`);
            const frame = await until(`${APP} under the dock`, async () => frameOf(one.page, APP));
            await frame.locator(FORM).waitFor({ state: "visible", timeout: T });
            place = placeOf(frame);
            await until("the dock's address names the page", async () => addressOf(one.page) === `/@${APP}${place}`);
            at = addressOf(one.page);
            const last = new URL(frame.url()).pathname.split("/").filter(Boolean).pop() ?? "";
            check(last.includes("."), `the page's place is ${place}: its last name has no ending, so this walk shows nothing with it`);
            const cost = await costs(one, before, { pushes: 0 }, 'the row "＋ New shared account"');
            await shot(one, one.page, "2-the-page");
            return `the row, one press: ${cost}; the app's page is ${new URL(frame.url()).host}${place}; THE DOCK'S ADDRESS: ${HOME}${at}`;
        });

    if (runs(3))
        await step(one, "3. (i) RELOAD: the same page under Home's bar, at the same address; the node itself answers the address with the dock's page", async () => {
            const reply = await one.page.reload({ waitUntil: "domcontentloaded" });
            const who = reply?.fromServiceWorker() ? "the dock's worker" : "the node";
            await shot(one, one.page, "3-reloaded-at-once");
            check(reply?.status() === 200 && !(await notFound(one.page)), `the reload was answered ${reply?.status()} by ${who}: the window says "${words(await one.page.locator("body").innerText().catch(() => "")).slice(0, 80)}"`);
            await thePage(one.page, "after the reload");
            const node = await nodeSays(one.page, at);
            check(node.status === 200 && node.type === "text/html" && node.index, `the node itself answers ${at} with ${node.status} ${node.type}: "${words(node.text)}"`);
            await shot(one, one.page, "3-reloaded");
            // A RELOAD PAST THE WORKER (a person's hard reload, which a browser sends to the network): the node's own
            // answer as a page. Chromium only: Playwright's WebKit has no such reload to ask for.
            let hard = "";
            if (ENGINE === "chromium") {
                const cdp = await one.context.newCDPSession(one.page);
                const [past] = await Promise.all([
                    one.page.waitForResponse((r) => r.request().isNavigationRequest() && r.frame() === one.page.mainFrame(), { timeout: T }),
                    cdp.send("Page.reload", { ignoreCache: true }),
                ]);
                check(!past.fromServiceWorker() && past.status() === 200, `the reload past the worker was answered ${past.status()}${past.fromServiceWorker() ? " by the worker" : ""}`);
                await thePage(one.page, "after the reload past the worker");
                await shot(one, one.page, "3-reloaded-past-the-worker");
                await cdp.detach().catch(() => {});
                hard = "; a reload past the worker: the node, 200, the same page";
            }
            return `answered by ${who}; the node itself: ${node.status} ${node.type}, its index page${hard}`;
        });

    if (runs(4))
        await step(one, "4. (ii) THE SAME ADDRESS IN A NEW TAB of the same profile: the same page under Home's bar", async () => {
            const tab = await one.context.newPage();
            const reply = await tab.goto(`${HOME}${at}`, { waitUntil: "domcontentloaded" });
            const who = reply?.fromServiceWorker() ? "the dock's worker" : "the node";
            check(reply?.status() === 200 && !(await notFound(tab)), `the new tab was answered ${reply?.status()} by ${who}: the window says "${words(await tab.locator("body").innerText().catch(() => "")).slice(0, 80)}"`);
            await thePage(tab, "in the new tab");
            await shot(one, tab, "4-new-tab");
            await tab.close();
            return `answered by ${who}`;
        });

    if (runs(5))
        await step(one, "5. (iii) BACK AND FORWARD: Back is the place before, under Home's bar; Forward is the page again", async () => {
            await one.page.goBack({ waitUntil: "domcontentloaded" });
            const back = await until("Back: another address of the dock", async () => (addressOf(one.page) !== at && new URL(one.page.url()).origin === HOME ? addressOf(one.page) : undefined));
            await one.page.locator("#me").waitFor({ state: "visible", timeout: T });
            check(!(await notFound(one.page)), `Back: the window says "Not found" at ${back}`);
            await until("Back: Home as the person", async () => (await homeState(one.page)).account === ONE);
            await inView(one.page, one.page.locator("#me"), "after Back: Home's bar, the account's button");
            await shot(one, one.page, "5-back");
            await one.page.goForward({ waitUntil: "domcontentloaded" });
            await until("Forward: the page's address", async () => addressOf(one.page) === at);
            check(!(await notFound(one.page)), 'Forward: the window says "Not found"');
            await thePage(one.page, "after Forward");
            await shot(one, one.page, "5-forward");
            return `Back: ${back}; Forward: ${at}`;
        });

    if (runs(6))
        await step(one, "6. (iv) A PLACE WITH NO ENDING has the address it always had: the Wallet from the account menu", async () => {
            const menu = await menuAtRest(one);
            const row = menu.locator("#me-money");
            await inView(one.page, row, 'the menu\'s row "Wallet"');
            const wallet = await row.getAttribute("data-open");
            await press(one, one.page, one.page, "#panel-me.open #me-money:visible", 'the account menu: "Wallet"');
            // (An app the person has not added is added first, in its page of the App Store, ONE "Add app": Home says which it is.)
            const shown = await until("the Wallet, or its page in the App Store", async () => {
                const active = (await homeState(one.page)).active;
                return active === wallet || active === "appstore" ? active : undefined;
            });
            const frame = shown === wallet ? await until("the Wallet under the dock", async () => frameOf(one.page, wallet)) : await addApp(one, wallet, '"Wallet"');
            await frame.locator("body").waitFor({ state: "visible", timeout: T });
            const here = await until("the dock's address names the Wallet's place", async () => {
                const its = await frame.evaluate(() => `${location.pathname}${location.search}${location.hash}`);
                return addressOf(one.page) === `/@${wallet}${its}` ? its : undefined;
            });
            const last = here.split(/[?#]/)[0].split("/").filter(Boolean).pop() ?? "";
            check(!last.includes("."), `the Wallet's place is ${here}: it ends like a file, so it is not the case this step shows`);
            await shot(one, one.page, "6-no-ending");
            return `THE DOCK'S ADDRESS: ${HOME}${addressOf(one.page)} (the app, then its place ${here})`;
        });

    if (runs(7))
        await step(one, "7. (v) A FILE'S NAME THAT NAMES NOTHING, under no path the dock's site lists, is still not found: /assets/nothing.js", async () => {
            const node = await nodeSays(one.page, "/assets/nothing.js");
            check(node.status === 404 && words(node.text) === "Not found", `the node answers /assets/nothing.js with ${node.status}: "${words(node.text)}"`);
            const tab = await one.context.newPage();
            const reply = await tab.goto(`${HOME}/assets/nothing.js`, { waitUntil: "domcontentloaded" });
            check(reply?.status() === 404 && (await notFound(tab)), `a visit to /assets/nothing.js is answered ${reply?.status()}: "${words(await tab.locator("body").innerText().catch(() => "")).slice(0, 80)}"`);
            await shot(one, tab, "7-not-found");
            await tab.close();
            return `a visit: 404 "Not found" (${reply?.fromServiceWorker() ? "the dock's worker" : "the node"}); a fetch: 404 "Not found"`;
        });

    if (runs(8))
        await step(one, `8. (vi) ANOTHER SINGLE-PAGE SITE, which lists no routes (${OTHER}): a place with no ending is its page; one that ends like a file and names nothing is not found`, async () => {
            // (Asked as a browser asks: a site's file that is stored compressed is sent only to who accepts it so.
            // What is compared is the bytes as they came: the page's, and "Not found".)
            const ask = (target) => keeper({ cmd: "ask", service: OTHER, target, headers: { "Accept-Encoding": "br" } });
            const listed = await ask("/_routes");
            const index = await ask("/");
            const route = await ask("/some/route");
            check(index.status === 200 && route.status === 200 && route.text === index.text, `${OTHER} is not a single-page site here: / is ${index.status}, /some/route is ${route.status}`);
            // (A site with no `_routes`: that path is a place with no ending like any other, and gets the page.)
            check(listed.status === 200 && listed.text === index.text, `${OTHER} answers /_routes with ${listed.status}: it may have the file`);
            const answers = [];
            for (const target of ["/some/nothing.html", "/@app/new.html", "/assets/nothing.js"]) {
                const said = await ask(target);
                check(said.status === 404 && words(said.text) === "Not found", `${OTHER} answers ${target} with ${said.status}: "${words(said.text).slice(0, 80)}"`);
                answers.push(`${target}: ${said.status} "${words(said.text)}"`);
            }
            return `/some/route: ${route.status}, its page; ${answers.join("; ")}`;
        });
} catch (e) {
    if (!e?.stopped) {
        counts.fail += 1;
        console.log(`FAIL the walk itself: ${e?.stack ?? e}`);
    }
} finally {
    if (one?.outside.length) red(one.tag, `REQUESTS TO A NAME THAT IS NOT THE CHAIN'S: ${[...new Set(one.outside)].slice(0, 5).join(", ")}`);
    const cost = one ? await tally(one).catch((e) => `one: not counted: ${e?.message ?? e}`) : "";
    await closeBrowser();
    const refused = await refusedNames();
    if (refused.length) red(`[${ENGINE}]`, `the keeper's proxy refused ${refused.length} request(s) to other names: ${refused.slice(0, 3).join(" | ")}`);
    console.log(`${reds.length ? "FAIL" : "ok  "} [${ENGINE}] 9. every press was made where the thing is drawn, in the window, with nothing over it; no request left for another name${reds.length ? ` — ${reds.length} red` : ""}`);
    for (const n of notes) console.log(`note ${n}`);
    for (const r of reds) console.log(`red  ${r}`);
    if (cost) console.log(`cost [${ENGINE}] ${cost}`);
    console.log(`home address reload walk ${ENGINE}: ${counts.ok + (reds.length ? 0 : 1)} passed, ${counts.fail + (reds.length ? 1 : 0)} failed, ${((Date.now() - from) / 1000).toFixed(0)} s`);
    process.exitCode = counts.fail || reds.length ? 1 : 0;
}
