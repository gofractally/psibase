// HOME'S "BACKGROUND TRANSACTIONS" ON A NODE, AGAINST THE REAL SUPERVISOR (the rule: packages/user/Supervisor/
// BACKGROUND-SEND.md). What background-mock.mjs shows on sample data, shown here where a real app's plugin asks and
// sends: the question Home draws, its switch in Settings, and the notice. One engine a run (ENGINE=chromium|webkit),
// two people with a browser profile and a passkey each, who enter by the network's front page and do everything
// from Home.
//
// THE CHAIN is the keeper's (packages/system/MultiAuth/ui/e2e/chain.mjs: a node with NO test flag, its vault unlocked
// by the admin's passkey, every visitor signs in, sign-up open). What a person is, how a press is made and what is
// counted are that folder's too (walk-lib.mjs): nothing of them is written a second time here.
//
// THE APP THAT ASKS is this folder's background-app: an account of its own (`stampcard1`, "Stamp Card"), a page, a
// client plugin and a service with one action (`stamp`: one more stamp on the sender's card). It is no part of any
// build. Before a run it is made and put on the keeper's chain, with this tree's Home:
//     cargo build --release --offline --locked --target wasm32-unknown-unknown --manifest-path background-app/plugin/Cargo.toml --target-dir <dir>
//         (its stamp_card_plugin.wasm is copied to background-app/dist/client/client-plugin.wasm)
//     cargo-psibase package --psitest <psitest> --manifest-path background-app/service/Cargo.toml --target-dir <dir>
//     node ../../../../system/MultiAuth/ui/e2e/chain-ask.mjs install <dir>/wasm32-wasip1/release/packages/BackgroundApp.psi --reinstall
//     node ../../../../system/MultiAuth/ui/e2e/chain-ask.mjs install <this tree's Home.psi> --reinstall
//
// WHAT THE APP DOES BY ITSELF. At each visit of its page (it is loaded in front, or Home brings it back to the front)
// its plugin sends one `stamp` OF ITS OWN ACCORD: from the host's wake (`wake_at`), by a task that serves no call of
// the page, under `submit_under(words)`, whether the switch is on or not. NO PAGE CALL IS AT ITS ROOT, so the host
// judges it by the switch and by nothing else (step 2 shows it is so). The page shows what the host answered.
//
// WHAT IT HOLDS, each on a line of its own ("ok" / "FAIL"):
//   1  ONE signs up by passkey from the front page and is in Home
//   2  ONE adds the app in the App Store's list ("Add": one transaction, no passkey prompt) and opens it by its icon
//      in Home's grid: its page is under Home's bar. NEVER ASKED: the page says the switch is off, its plugin's own
//      send was refused in the host's words for the switch, and the chain has no stamp
//   3  the page's button has the plugin ask: Home draws the question. The app's reason came out as the characters
//      the app wrote (it carries markup's); the sheet's body is Home's own fixed sentences with the app's reason set
//      apart between them, and nothing else; "Allow" alone is the primary press
//   4  "Not now": the plugin's call is answered false; asked again, no question is drawn and the answer is false at
//      once; Settings (the full frame), section Apps, has the app's switch, OFF
//   5  the switch turned ON there, and back to the app with the browser's Back: the page says the switch is on, its
//      plugin's own send was applied (ONE's card on the chain has one stamp), ONE transaction, NO passkey prompt; and
//      Home's notice says so in Home's sentence, with the app's words set apart as the app's own
//   6  the switch turned OFF there, and back: the page says off, the plugin's own send is refused in the host's
//      words, nothing was pushed, the chain still has one stamp and Home's notice still says one
//   7  TWO signs up by passkey, adds the app and opens it, as ONE did
//   8  NEVER ASKED AGAIN (another person): the question closed by its × is answered false and keeps nothing (asked
//      again, the question is drawn again); then "Allow": answered true, and the host says the switch is on
//   9  every press was made where the thing is drawn; no request left for a name that is not the chain's
//
// NOTHING IS PRESSED FOR ASSURANCE. What is counted: every request made of a person's passkey and every transaction
// their browser pushed (the last lines say all of them). Back is the browser's, as a person has it.
//
// A CHECK STANDS HERE ONLY IF A FAULT PLANTED IN THE SOURCE WAS SEEN TO TURN IT RED (background-node-faults.mjs names
// the fault of each, and the step it must turn red). What a row or a notice says beside what is checked is said in
// the step's line, not checked: background-mock.mjs checks those on sample data, with faults of its own.
//
// NOT WALKED HERE, and why (BACKGROUND-SEND.md's numbers):
//   - conditions 1 to 5, 9 to 12 (a plain `submit`, a joined or evidenced transaction, another app's plugin or
//     another service's action, an account-control service, a publication): each needs an app that misbehaves in
//     that one way, and Home draws nothing for any of them (refused before signing is not told). They are the
//     host's own, tested where the host is (Supervisor ui/src/host/*background*.test.ts)
//   - condition 6 (a role in use): no role is made here. Home shows no switches to a person in a role
//   - conditions 7 and 14 (no page of the app open; the app open at its own address only): an app's page at its own
//     address sends the tab to Home (common-lib `onlyInHome`), so a person's press does not come to that state
//   - condition 13 (a refill would be needed): needs an account that is out of fuel
//   - a question that ends with the page's call (two minutes), a wake that is replaced or outlives its last page
//   - a transaction signed and sent that the network refused (the notice's "was refused"); the fuel a transaction
//     used (no answer of the network states it today: Home says none)
//   - an answer pressed too soon; several apps asking at once; a browser that keeps nothing: background-mock.mjs
//     shows what Home draws for each, on sample data
//   - a phone's width and the dark scheme (this walk is 1280 by 800, light); a real finger; real Safari
//     (Playwright's WebKit is not Safari); the terminal's side (clpsi)
//   - a send that a call of the app's OPEN PAGE is at the root of (gofractally/psibase#2771: not decided)
//
//   [ENGINE=webkit] [STOP=<step number>] [GO_ON=1] node background.mjs
//
// It makes no folder of its own: its pictures go to the keeper's run folder, which the keeper removes.
import {
    ENGINE, HOME, T, accountMenu, check, closeBrowser, costs, counted, counts, frameOf, freeName, homeState, notes, outcomeOf, person, press, red, reds, reads, refusedNames, shot, signUp, since, step, tally,
    until,
} from "../../../../system/MultiAuth/ui/e2e/walk-lib.mjs"; // prettier-ignore
import { icon, screensOf } from "./launcher-steps.mjs";

/** The app, the App Store, and the app as every sentence of Home's names one: the account, then what its listing calls it. */
const APP = "stampcard1";
const STORE = "appstore";
const NAMED = `@${APP} ("Stamp Card")`;
/** The app's own words, WRITTEN HERE ON THEIR OWN (background-app/site/page.js): why it asks, and what each transaction is. */
const REASON = "Add a stamp to your card <b>each time</b> you come to this page";
const WORDS = "add one stamp to your card";
/** Home's own: the name of what is asked, the sentence before the app's words, the three after them, the notice. */
const NAME = "Background transactions";
const ASKS = (app) => `${app} would like to submit transactions in the background for the following purposes:`;
const THEN = ["These may use your fuel.", "You will be notified each time it acts.", "You can change this at any time in Settings › Apps."];
const ACTED = (app) => `${app} submitted a transaction in the background`;
/** The host's own: how it refuses a transaction no page asked for while the switch is not on (BACKGROUND-SEND.md, "The sentences", condition 8). */
const NOT_ON = (user) => `host: no page asked for this transaction: "${NAME}" is not switched on for ${APP} as ${user} on this device`;
const ROW = `#settings .switch-row:not(.signed-row)[data-app="${APP}"]`;
const NOTICE = `#bg-notices .bg-notice[data-app="${APP}"]`;
const CLEAR = "rgba(0, 0, 0, 0)";
/** For what comes at once or not at all (a switch that turns, an answer with no question): not the minute a page's load may take. */
const SOON = 20000;

const same = (a, b) => JSON.stringify(a) === JSON.stringify(b);
const from = Date.now();
const stopAt = Number(process.env.STOP ?? 99);
/** Whether step `n` is part of this run. */
const runs = (n) => stopAt >= n;

// ------------------------------------------------------------------ what a page shows, read as a person reads it
/** The app's page: its last visit (which load, which visit, what became of the plugin's own send, in whose words), the switch as the host says it, and the last answer to its button. */
const pageNow = (frame) =>
    frame.evaluate(() => {
        const under = (id) => {
            const node = document.getElementById(id);
            return node && !node.hidden ? node.textContent : "";
        };
        const sent = document.getElementById("sent"), asked = document.getElementById("asked"); // prettier-ignore
        return { load: sent.dataset.load ?? "", turn: Number(sent.dataset.turn), state: sent.dataset.state, said: under("sent-words"), on: document.getElementById("switch").dataset.on, asks: Number(asked.dataset.asks), answer: asked.dataset.answer, askSaid: under("asked-words") };
    });
/** Home's question, if one is up: who it says asks, what it says is asked, the reason, and every word of its body with whose it is. */
const sheetNow = (page) =>
    page.evaluate(() => {
        const all = document.querySelectorAll("#bg-ask");
        const sheet = all[0];
        const body = sheet?.querySelector("#bg-ask-body");
        if (!sheet || !body) return null;
        const leaves = [...body.querySelectorAll("*")].filter((node) => !node.children.length);
        return {
            sheets: all.length,
            app: sheet.querySelector("#bg-ask-app")?.textContent ?? null,
            what: sheet.querySelector("#bg-ask-what")?.textContent ?? null,
            reason: sheet.querySelector("#bg-ask-reason")?.textContent ?? null,
            reasonParts: sheet.querySelector("#bg-ask-reason")?.children.length ?? -1,
            // (Each with whose words it is: the app's, where it stands in the block of the app's own words; else Home's.)
            said: leaves.map((node) => [node.closest(".app-said") ? "app" : "home", node.textContent.trim()]),
            all: body.textContent.replace(/\s+/g, " ").trim(),
            presses: [...sheet.querySelectorAll("button")].map((button) => ({ says: button.textContent.trim(), ground: getComputedStyle(button).backgroundColor })),
        };
    });
/** A question is up, alone, and its sheet has come down (it is no longer sliding). */
const sheetUp = (page) => page.evaluate(() => document.querySelectorAll("#bg-ask").length === 1 && ["#bg-ask > header", "#bg-ask-body"].every((part) => document.querySelector(part)?.getAnimations().length === 0));
const sheetGone = (page) => until("Home's question gone", () => page.evaluate(() => !document.getElementById("bg-ask")), SOON);
/** The two answers are drawn whole: until then Home takes neither (its moment of taking no press). */
const answersWhole = (page) => until("the question's two answers drawn whole", () => page.evaluate(() => ["bg-ask-allow", "bg-ask-not-now"].every((id) => document.getElementById(id) && getComputedStyle(document.getElementById(id)).opacity === "1")), SOON);
/** The app's switch in Settings: as it says it is. Null: there is none. */
const rowNow = (page) =>
    page.evaluate((selector) => {
        const row = document.querySelector(selector);
        const said = row?.querySelector(":scope > div");
        return row ? { on: row.getAttribute("aria-checked"), name: said?.firstChild?.textContent ?? null, reason: said?.querySelector("small")?.textContent ?? null } : null;
    }, ROW);
/** Home's notice of the app, if it is up: Home's sentence, its facts, the app's words in their block, and every word of the line that is NOT in that block. */
const noticeNow = (page) =>
    page.evaluate((selector) => {
        const line = document.querySelector(selector);
        if (!line) return null;
        return {
            what: line.querySelector(".bg-notice-what")?.textContent ?? null,
            facts: line.querySelector(".bg-notice-facts")?.textContent ?? null,
            said: line.querySelector(".app-said")?.textContent ?? null,
            homes: [...line.querySelectorAll("*")].filter((node) => !node.children.length && !node.closest(".app-said")).map((node) => node.textContent.trim()),
        };
    }, NOTICE);

/**
 * A LIST IS SCROLLED AS A PERSON SCROLLS IT (a wheel, over the middle of the window) until the thing is whole inside
 * what Home shows under its bar (the stage). True once it is; false where it is not in the page, or does not come.
 * NOTHING IS CHECKED OF IT HERE: a thing that did not come into sight is said by the press that follows (walk-lib's
 * `press`: "NOT IN THE WINDOW").
 */
const intoSight = async (page, selector) => {
    for (let n = 0; n < 12; n += 1) {
        const at = await page.evaluate((selector) => {
            const box = document.querySelector(selector)?.getBoundingClientRect();
            const stage = document.getElementById("stage").getBoundingClientRect();
            const [top, bottom] = [Math.max(stage.top, 0), Math.min(stage.bottom, innerHeight)];
            return box ? { whole: box.top >= top && box.bottom <= bottom, by: (box.top + box.bottom) / 2 - (top + bottom) / 2, x: innerWidth / 2, y: (top + bottom) / 2 } : null;
        }, selector);
        if (!at) return false;
        if (at.whole) return true;
        await page.mouse.move(at.x, at.y);
        await page.mouse.wheel(0, at.by);
        await page.evaluate(() => new Promise((drawn) => requestAnimationFrame(() => requestAnimationFrame(drawn))));
    }
    return false;
};

let one, two;
try {
    const ONE = freeName("b1"), TWO = freeName("b2"); // prettier-ignore
    console.log(`the walk: ${ENGINE}; ${ONE} and ${TWO} at ${HOME}; the app is ${APP}`);
    one = await person("one", { width: 1280, height: 800 });

    /** The app's frame under Home's bar, as it is now (Home keeps it while the person is elsewhere in Home). */
    const appFrame = (p) => frameOf(p.page, APP);
    /** A visit of the app's page that began after `was` (`pageNow`), once the page says what became of its plugin's own send. */
    const visitAfter = (p, was, what) =>
        until(what, async () => {
            const frame = appFrame(p);
            const now = frame && (await pageNow(frame));
            return now && (now.load !== was.load || now.turn > was.turn) && !["starting", "waiting"].includes(now.state) ? now : undefined;
        });
    /** How many stamps the card of `account` has, by the chain's own word (the app's service's `stamps`, read in a transaction the producer's account sends). */
    const stamps = (account) => reads(APP, "stamps", { account });

    /**
     * Home's account menu, open and DRAWN FOR GOOD (address-reload.mjs says why: Home draws the menu's rows again
     * whenever what they say changes, and a row drawn again between the two looks of a press is a red of the walk's,
     * not the page's). A condition, not a pause.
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
    /** Home's own page with its grid of icons in front: where a new person is, or by the network's menu. */
    const toGrid = async (p) => {
        const { page } = p;
        if (!(await page.locator("#desktop:not([hidden])").isVisible().catch(() => false))) {
            if (!(await page.locator("#panel-net.open").count())) await press(p, page, page, "#net", "Home's bar: the network's button");
            await page.waitForSelector("#panel-net.open", { timeout: T });
            await press(p, page, page, '#panel-net.open [data-do="desktop"]:visible', "the network's menu: Home's own page");
        }
        await page.waitForFunction(() => window.__home?.store?.read === true && !document.getElementById("desktop").hidden && !document.getElementById("launcher-root").hidden && !!document.querySelector("#track .slot"), null, { timeout: T });
    };
    /**
     * THE PERSON ADDS THE APP AND OPENS IT FROM HOME'S GRID: the App Store's icon, "Add" beside the app in the
     * store's list (scrolled to, as a person scrolls a list), the way back, and the app's icon (on the screen of the
     * grid it stands on). The app's frame, once Home says it is in front and its page offers its button. `added`:
     * called when the store's list says the app is the person's, with what was counted before "Add" (before the
     * app's page is opened: what that page's plugin does is not the cost of adding).
     */
    const addAndOpen = async (p, added = async () => "") => {
        const { page } = p;
        await toGrid(p);
        await press(p, page, page, icon(STORE), "Home's grid: the App Store's icon");
        await page.waitForFunction(() => !document.getElementById("store-screen").hidden, null, { timeout: T });
        const add = `[data-store-app="${APP}"] .app-add`;
        await until(`the store's list offers "Add" beside ${APP}`, () => page.locator(add).count(), SOON);
        await intoSight(page, add);
        const before = counted(p);
        await press(p, page, page, add, `the store's list: "Add" beside ${NAMED}`);
        await page.waitForFunction((app) => document.querySelector(`[data-store-app="${app}"] .app-open`)?.textContent === "Open", APP, { timeout: T });
        const cost = await added(before);
        await intoSight(page, "#store-back");
        await press(p, page, page, "#store-back", 'the store\'s list: the way back ("Home")');
        await page.waitForFunction((selector) => document.getElementById("store-screen").hidden && !document.getElementById("launcher-root").hidden && !!document.querySelector(selector), icon(APP), { timeout: T });
        // (The screen of the grid the icon stands on, by its dot, where that is not the one in front.)
        const screen = (await screensOf(page)).findIndex((keys) => keys.includes(APP));
        const pager = () => page.evaluate(() => ({ at: document.getElementById("pager").scrollLeft, wide: document.getElementById("pager").clientWidth }));
        const now = await pager();
        if (screen > 0 && Math.abs(now.at - screen * now.wide) >= 0.6) {
            await press(p, page, page, `#dots .dot:nth-child(${screen + 1})`, "Home's grid: the dot of the screen the app's icon stands on");
            await until("the grid's screen with the app's icon in front", async () => Math.abs((await pager()).at - screen * now.wide) < 0.6, SOON);
        }
        await press(p, page, page, icon(APP), `Home's grid: the icon of ${NAMED}`);
        const frame = await until(`${APP}'s page under Home's bar`, async () => ((await homeState(page)).active === APP ? appFrame(p) : undefined));
        await frame.locator("#ask:not([disabled])").waitFor({ state: "visible", timeout: T });
        return { frame, cost };
    };
    /** Settings, section Apps, from the account's menu, with the app's switch scrolled into sight if it is there. */
    const toSwitches = async (p) => {
        const { page } = p;
        await menuAtRest(p);
        await press(p, page, page, '#panel-me.open [data-do="me-settings"]:visible', 'the account menu: "Settings"');
        await page.waitForSelector("#settings:not([hidden])", { timeout: T });
        const pane = page.locator('#settings .st-pane[data-section="apps"]');
        if (!(await pane.isVisible().catch(() => false))) await press(p, page, page, '#settings [data-settings-go="apps"]:visible', 'Settings: the section "Apps"');
        await pane.waitFor({ state: "visible", timeout: T });
        // (The account menu goes with a fade: what is looked at and pressed next is Settings with the menu gone.)
        await until("the account menu gone from sight", () => page.evaluate(() => getComputedStyle(document.getElementById("panel-me")).visibility === "hidden"), SOON);
    };
    /** Out of Settings by the browser's Back, to the app's page, and that page's visit that then begins. */
    const backToApp = async (p, was) => {
        await p.page.goBack({ waitUntil: "commit" });
        await until(`after Back: ${APP} in front again`, async () => (await homeState(p.page)).active === APP);
        return visitAfter(p, was, "the visit that begins when the page is in front again");
    };
    /** The page's button, pressed where it is drawn; `asks`: how many answers the page had before. */
    const ask = async (p, what) => {
        const frame = appFrame(p);
        const { asks } = await pageNow(frame);
        await press(p, p.page, frame, "#ask", what);
        return asks;
    };
    /** After a press on the page's button: Home's question is up, or the page has the answer (whichever comes). */
    const askedOrAnswered = (p, asks) =>
        until(
            "a question of Home's, or the answer on the app's page",
            async () => {
                if (await sheetUp(p.page)) return { sheet: true };
                const now = await pageNow(appFrame(p));
                return now.asks > asks && now.answer !== "asking" ? { sheet: false, ...now } : undefined;
            },
            SOON,
        );
    /** The answer the page shows once its plugin's call was answered (`asks`: how many it had before). */
    const answered = (p, asks) =>
        until(
            "the answer on the app's page",
            async () => {
                const now = await pageNow(appFrame(p));
                return now.asks > asks && now.answer !== "asking" ? now : undefined;
            },
            SOON,
        );

    await step(one, `1. ${ONE} signs up by passkey from the front page and is in Home`, () => signUp(one, ONE));

    if (runs(2))
        await step(one, `2. ${ONE} adds the app in the App Store's list and opens it by its icon in Home's grid: its page is under Home's bar; NEVER ASKED, its plugin's own send is refused`, async () => {
            const { frame, cost } = await addAndOpen(one, (before) => costs(one, before, { pushes: 1, prompts: 0 }, '"Add"'));
            const first = await visitAfter(one, { load: "", turn: 0 }, "the page's first visit");
            const onChain = await stamps(ONE);
            check(
                same([first.on, first.state, first.said], ["false", "refused", NOT_ON(ONE)]) && onChain === 0,
                `never asked: the page should say the switch is off and its plugin's own send refused in the host's words for the switch, and the chain no stamp; the page says ${JSON.stringify([first.on, first.state, first.said])}, the chain ${JSON.stringify(onChain)}`,
            );
            await shot(one, one.page, "2-the-app");
            return `"Add": ${cost}; the app's page is ${new URL(frame.url()).host}${new URL(frame.url()).pathname} under Home's bar; its plugin's own send: "${first.said}"; stamps on the chain: ${onChain}`;
        });

    if (runs(3))
        await step(one, "3. the page's button has the plugin ask: HOME DRAWS THE QUESTION, in its own fixed sentences, the app's reason set apart as text", async () => {
            await ask(one, "the app's page: its button");
            await until("Home's question", () => sheetUp(one.page), SOON);
            const now = await sheetNow(one.page);
            check(now.reason === REASON && now.reasonParts === 0, `the app's reason is shown as the characters it wrote, none of them an element: ${JSON.stringify(now.reason)} (${now.reasonParts} elements in it)`);
            const body = [["home", ASKS(NAMED)], ["app", REASON], ...THEN.map((sentence) => ["home", sentence]), ["home", "Allow"], ["home", "Not now"]];
            check(
                now.sheets === 1 && now.app === NAMED && now.what === NAME && same(now.said, body) && now.all === body.map((part) => part[1]).join("").replace(/\s+/g, " "),
                `the sheet: the title bar says ${JSON.stringify([now.app, now.what])}; its body, in order, each with whose words it is: ${JSON.stringify(now.said)}`,
            );
            const filled = now.presses.filter((button) => button.ground !== CLEAR).map((button) => button.says);
            check(same(now.presses.map((button) => button.says), ["×", "Allow", "Not now"]) && same(filled, ["Allow"]), `the sheet's presses are ${JSON.stringify(now.presses.map((button) => button.says))}, of which filled (primary): ${JSON.stringify(filled)}`);
            await shot(one, one.page, "3-the-question");
            return `"${now.app}", "${now.what}"; Home's sentences ${JSON.stringify([ASKS(NAMED), ...THEN])} with the app's own "${now.reason}" set apart between them; "Allow" alone is filled`;
        });

    if (runs(4))
        await step(one, '4. "Not now": the plugin\'s call is answered false; asked again, no question is drawn; Settings, section Apps, has the app\'s switch, OFF', async () => {
            const asks = (await pageNow(appFrame(one))).asks;
            await answersWhole(one.page);
            await press(one, one.page, one.page, "#bg-ask-not-now", 'Home\'s question: "Not now"');
            await sheetGone(one.page);
            const first = await answered(one, asks);
            check(first.answer === "false", `after "Not now" the plugin's call should be answered false: the page says ${JSON.stringify([first.answer, first.askSaid])}`);
            const again = await askedOrAnswered(one, await ask(one, "the app's page: its button, again"));
            check(!again.sheet && again.answer === "false", again.sheet ? `asked again after "Not now", Home drew the question again: "Not now" was not kept` : `asked again after "Not now", the page says ${JSON.stringify([again.answer, again.askSaid])}`);
            await toSwitches(one);
            const row = await until(`Settings, section Apps: a switch for ${APP}`, () => rowNow(one.page), SOON);
            await intoSight(one.page, ROW);
            check(row.on === "false", `the app's switch in Settings should be off: it says aria-checked="${row.on}"`);
            await shot(one, one.page, "4-settings-off");
            return `answered false; asked again: false, with no question; Settings › Apps: the switch of "${row.name}" is off, under it the app's own "${row.reason}"`;
        });

    if (runs(5))
        await step(one, "5. the switch turned ON in Settings, and Back: the host says on; the plugin's own send is APPLIED (read from the chain), with NO passkey prompt; Home's notice", async () => {
            const was = await pageNow(appFrame(one));
            const before = counted(one);
            await press(one, one.page, one.page, ROW, "Settings: the app's switch");
            await until("the switch says it is on", async () => (await rowNow(one.page))?.on === "true", SOON);
            const visit = await backToApp(one, was);
            const onChain = await stamps(ONE);
            check(
                same([visit.on, visit.state], ["true", "added"]) && onChain === 1,
                `switched on: the page should say the switch is on and one stamp added by itself, and the chain one stamp; the page says ${JSON.stringify([visit.on, visit.state, visit.said])}, the chain ${JSON.stringify(onChain)}`,
            );
            const notice = await until("Home's notice of the transaction", () => noticeNow(one.page), SOON);
            check(
                notice.what === ACTED(NAMED) && notice.said === WORDS && notice.homes.length === 4 && same(notice.homes.slice(1), [ACTED(NAMED), notice.facts, "×"]),
                `Home's notice should say "${ACTED(NAMED)}" in Home's words and "${WORDS}" set apart as the app's own, and nothing else of the app's: it says ${JSON.stringify(notice)}`,
            );
            const cost = await costs(one, before, { pushes: 1, prompts: 0 }, "the switch turned on, and the app's own send");
            await shot(one, one.page, "5-on-and-told");
            return `the host says on; the page: one stamp added by itself (the transaction's id as the host stated it: ${visit.said ? `"${visit.said}"` : "none"}); stamps on the chain: ${onChain}; ${cost}; Home's notice: "${notice.what}", ${notice.facts}, the app's own "${notice.said}"`;
        });

    if (runs(6))
        await step(one, "6. the switch turned OFF in Settings, and Back: the plugin's own send is REFUSED in the host's words, and nothing reaches the chain", async () => {
            const was = await pageNow(appFrame(one));
            const had = await stamps(ONE);
            await toSwitches(one);
            await until(`Settings, section Apps: a switch for ${APP}`, () => rowNow(one.page), SOON);
            await intoSight(one.page, ROW);
            const before = counted(one);
            await press(one, one.page, one.page, ROW, "Settings: the app's switch");
            await until("the switch says it is off", async () => (await rowNow(one.page))?.on === "false", SOON);
            const visit = await backToApp(one, was);
            const onChain = await stamps(ONE);
            const cost = since(one, before);
            await Promise.all(cost.pushes.map((push) => push.read));
            const notice = await noticeNow(one.page);
            check(
                same([visit.on, visit.state, visit.said], ["false", "refused", NOT_ON(ONE)]) && onChain === had && cost.pushes.length === 0 && notice?.what === ACTED(NAMED),
                `switched off: the page should say off and its plugin's own send refused in the host's words, the chain as many stamps as before (${had}), nothing pushed, and Home's notice still one transaction; the page says ${JSON.stringify([visit.on, visit.state, visit.said])}, the chain ${JSON.stringify(onChain)}, pushed: ${cost.pushes.map(outcomeOf).join(", ") || "nothing"}, the notice: ${JSON.stringify(notice?.what ?? null)}`,
            );
            await shot(one, one.page, "6-off-and-refused");
            return `the host says off; the plugin's own send: "${visit.said}"; stamps on the chain: ${onChain}, as before; nothing pushed; passkey prompts: ${cost.prompts.length}; Home's notice still says "${notice.what}"`;
        });

    if (runs(7)) {
        two = await person("two", { width: 1280, height: 800 });
        await step(two, `7. ${TWO} signs up by passkey, adds the app and opens it from Home's grid, as ${ONE} did`, async () => {
            const signed = await signUp(two, TWO);
            const { frame } = await addAndOpen(two);
            return `${signed}; the app's page is ${new URL(frame.url()).host} under Home's bar`;
        });
    }

    if (runs(8))
        await step(two, '8. NEVER ASKED AGAIN (another person): closed by its ×, the question is answered false and keeps nothing; asked again it is drawn again; "Allow" is kept as ON', async () => {
            const asks = await ask(two, "the app's page: its button");
            await until("Home's question", () => sheetUp(two.page), SOON);
            await answersWhole(two.page);
            await press(two, two.page, two.page, "#bg-ask-x", "Home's question: its ×");
            await sheetGone(two.page);
            const closed = await answered(two, asks);
            const again = await askedOrAnswered(two, await ask(two, "the app's page: its button, again"));
            check(closed.answer === "false" && again.sheet, again.sheet ? `closed with nothing pressed, the plugin's call should be answered false: the page says ${JSON.stringify([closed.answer, closed.askSaid])}` : `asked again after the ×, no question was drawn and the page says ${JSON.stringify([again.answer, again.askSaid])}: something was kept`);
            await answersWhole(two.page);
            await press(two, two.page, two.page, "#bg-ask-allow", 'Home\'s question: "Allow"');
            await sheetGone(two.page);
            const allowed = await answered(two, asks + 1);
            check(same([allowed.answer, allowed.on], ["true", "true"]), `after "Allow" the plugin's call should be answered true and the host say the switch is on: the page says ${JSON.stringify([allowed.answer, allowed.askSaid, allowed.on])}`);
            await shot(two, two.page, "8-allowed");
            return `the ×: answered false, and asked again the question is drawn again; "Allow": answered true, and the host says the switch is on`;
        });
} catch (e) {
    if (!e?.stopped) {
        counts.fail += 1;
        console.log(`FAIL the walk itself: ${e?.stack ?? e}`);
    }
} finally {
    const people = [one, two].filter(Boolean);
    for (const p of people) if (p.outside.length) red(p.tag, `REQUESTS TO A NAME THAT IS NOT THE CHAIN'S: ${[...new Set(p.outside)].slice(0, 5).join(", ")}`);
    const cost = [];
    for (const p of people) cost.push(await tally(p).catch((e) => `${p.label}: not counted: ${e?.message ?? e}`));
    await closeBrowser();
    const refused = await refusedNames();
    if (refused.length) red(`[${ENGINE}]`, `the keeper's proxy refused ${refused.length} request(s) to other names: ${refused.slice(0, 3).join(" | ")}`);
    console.log(`${reds.length ? "FAIL" : "ok  "} [${ENGINE}] 9. every press was made where the thing is drawn, in the window, with nothing over it; no request left for another name${reds.length ? ` — ${reds.length} red` : ""}`);
    for (const n of notes) console.log(`note ${n}`);
    for (const r of reds) console.log(`red  ${r}`);
    for (const line of cost) console.log(`cost [${ENGINE}] ${line}`);
    console.log(`home background node walk ${ENGINE}: ${counts.ok + (reds.length ? 0 : 1)} passed, ${counts.fail + (reds.length ? 1 : 0)} failed, ${((Date.now() - from) / 1000).toFixed(0)} s`);
    process.exitCode = counts.fail || reds.length ? 1 : 0;
}
