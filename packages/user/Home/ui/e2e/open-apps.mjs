// open-apps.mjs: THE OPEN APPS IN THE NETWORK'S PANEL, IN HOME ITSELF ON A CHAIN, AS ONE NEW PERSON MEETS THEM. The
// steps are open-apps-steps.mjs, the same that are walked on the dummy hooks (open-apps-mock.mjs); here the page is
// Home's own, the apps are the network's, and nothing is a stand-in.
//
//   1. a person signs up by passkey from the network's front page and is in Home (walk-lib `signUp`). The name is
//      drawn on purpose (Tokens e2e/names.mjs): a READABLE one, or with HASHED_USER=1 one that is stored hashed;
//   2. the home screen, by the bar's network button and its "Home" where the sign-up left a page in front;
//   3. the App Store's icon: Home's own list of the store, and "Add" beside TWO apps the person does not have; each
//      is an icon on the home screen;
//   4. the two are opened by their icons, and one the person had. In a wide window the walk looks, in each one's own
//      page, for a way to another place of the same app (the steps leave an app at another place), and the one that
//      has it is made the second of the list, by its icon;
//   5. THE STEPS, at the window's size: 1280x900 `wide` (the list, the mark, the closes; an app brought forward; an
//      app behind closed; the app in front closed; opened again, at its first page, in a new frame; the panel with no
//      app open), 390x844 `phone` (the grid, the closes in the cells' corners, a close, the app in front);
//   6. what it cost: the presses, the transactions pushed, what was asked of the passkey.
//
// A PRESS IS MADE WHERE THE THING IS DRAWN: in the window, whole, at rest, with nothing over it (launcher-steps.mjs
// `pressOn`; inside an app's page, walk-lib's `press`), and each is counted. Nothing waits on a clock: every wait is
// on something the page shows or says.
//
// ONE SIZE A RUN (VIEW); with no VIEW, 1280x900 and then 390x844, a run and a person each. THE SIGN-UP IS MADE IN A
// 1280x900 WINDOW IN BOTH (its pages are not this walk's); for 390x844 the window is made that size, dark, when Home
// is reached, and everything of Home is pressed at that size.
//
// THE CHAIN is the keeper's (packages/system/MultiAuth/ui/e2e/chain.mjs, chain-lib.mjs: a production chain on https,
// no test flag); this walk boots none and stops none. Chromium has its own virtual passkey device; WebKit is
// Playwright's WebKit with a software passkey (walk-lib.mjs says both): NOT Safari.
//
//   [ENGINE=webkit] [VIEW=1280x900|390x844] [HASHED_USER=1] [SHOTS=<a folder for pictures>] [WALK_STOP=1]
//       node open-apps.mjs
import { spawnSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

import { hashedName, kindOf, readableName } from "../../../Tokens/ui/e2e/names.mjs";
import { icon, intoSight, pressOn, toScreenOf } from "./launcher-steps.mjs";
import { phone, placed, wide } from "./open-apps-steps.mjs";

const VIEWS = ["1280x900", "390x844"];
// (No size named: each size is walked by a run of its own, one after the other.)
if (process.env.VIEW === undefined) {
    let bad = 0;
    for (const VIEW of VIEWS) bad += spawnSync(process.execPath, [...process.execArgv, fileURLToPath(import.meta.url)], { stdio: "inherit", env: { ...process.env, VIEW } }).status === 0 ? 0 : 1;
    process.exit(bad ? 1 : 0);
}
if (!VIEWS.includes(process.env.VIEW)) {
    console.error(`not started: VIEW is one of ${VIEWS.join(", ")} (see the top of this file)`);
    process.exit(2);
}
const VIEW = process.env.VIEW;
const [W, Hh] = VIEW.split("x").map(Number);
const NARROW = W <= 700;
const SHOTS = process.env.SHOTS ? path.resolve(process.env.SHOTS) : null;
if (SHOTS) fs.mkdirSync(SHOTS, { recursive: true });
const STOP = process.env.WALK_STOP === "1";
/** The App Store's account: its icon on the home screen is the way to Home's own list of the store. */
const STORE_APP = "appstore";

// (The keeper's chain is asked for as this is loaded: with none up there is nothing to walk.)
const lib = await import("../../../../system/MultiAuth/ui/e2e/walk-lib.mjs").catch((e) => {
    console.error(`not started: the keeper's chain could not be reached (${String(e?.message ?? e).split("\n")[0]})`);
    process.exit(2);
});
const { ENGINE, HOME, check: need, closeBrowser, costs, counted, counts, frameOf, homeState, notes, person, press, reds, signUp, since, tally, until, words } = lib;

const NAME = process.env.HASHED_USER === "1" ? hashedName("oa7") : readableName("oa7");
const began = Date.now();
console.log(`the open apps in Home, on a chain: ${ENGINE} ${VIEW}; ${kindOf(NAME)}; Home is ${HOME}`);

class Stopped extends Error {}
/** The person. Their window is 1280x900 until Home is reached. */
const p = await person("one", { width: 1280, height: 900, scheme: NARROW ? "dark" : "light" });
p.tag = `[${ENGINE} ${VIEW} ${p.label}]`;

// ------------------------------------------------------------------ what is said, and what is counted
/** A check of the shared steps: one line, counted; the walk goes on (WALK_STOP=1: it ends at the first that fails). */
const say = (ok, what) => {
    counts[ok ? "ok" : "fail"] += 1;
    console.log(`${ok ? "ok  " : "FAIL"} ${p.tag} ${what}`);
    if (!ok && STOP) throw new Stopped();
    return ok;
};
const picture = async (name) => {
    if (SHOTS) await p.page.screenshot({ path: path.join(SHOTS, `${ENGINE}-${VIEW}-${name}.png`) }).catch(() => {});
};
/** A step of this runner's own: what it found, the presses it made, how long it took. One that fails ends the walk: the next stands on it. */
const step = async (label, fn) => {
    p.log.length = 0;
    const from = Date.now(), pressed = p.presses; // prettier-ignore
    try {
        const said = await fn();
        counts.ok += 1;
        console.log(`ok   ${p.tag} ${label}${said ? ` — ${said}` : ""} (${p.presses - pressed} press${p.presses - pressed === 1 ? "" : "es"}, ${((Date.now() - from) / 1000).toFixed(1)} s)`);
    } catch (e) {
        if (e instanceof Stopped) throw e;
        counts.fail += 1;
        console.log(`FAIL ${p.tag} ${label} — ${String(e?.message ?? e).split("\n")[0].slice(0, 1500)}`);
        await picture(`fail-${counts.fail}`);
        console.log(`     at ${p.page.url().slice(0, 160)}: "${words(await p.page.locator("body").innerText().catch(() => "")).slice(0, 400)}"`);
        for (const line of p.log.slice(-20)) console.log(`     ${line}`);
        throw new Stopped();
    }
};

// ------------------------------------------------------------------ Home's window, as the steps are handed it
/** What went wrong in Home's own page while it was walked (an app's own page is not Home's). */
const errors = [];
/** The name a person reads for each app: what its icon on the home screen is called, read there before the panel is opened. */
const names = {};
/** Where each app's page was when it first came up, as the page said it to the dock. */
const firsts = {};
/** Every place each app's page has said it is at. */
const beenAt = {};
/** The frame each app's page was in, each time the steps asked where the page was: a number the walk gives a frame when it first sees it. */
const framesSeen = {};
const routeOf = (app) => p.page.evaluate((app) => window.__home?.routes?.[app] ?? null, app);
const frameMark = (app) =>
    p.page.evaluate((app) => {
        const frame = document.querySelector(`#stage iframe[data-app="${app}"]`);
        return frame ? (frame.__walkMark ??= `${performance.now()}/${Math.random()}`) : null;
    }, app);
/** The app's page has come up in its frame: it said hello to the dock, and nothing covers its place. */
const cameUp = (app) =>
    until(`the page of ${names[app] ?? app} to come up in its frame`, () =>
        p.page.evaluate((app) => {
            const slot = window.__home?.slots?.[app];
            return !!slot && slot.greeted === true && slot.cover === "";
        }, app),
    );
const homeScreenUp = () =>
    p.page
        .evaluate(() => {
            const track = document.querySelector("#desktop:not([hidden]) #launcher-root:not([hidden]) #track");
            return !!track && track.getClientRects().length > 0 && !!track.querySelector(".slot") && !document.querySelector("#stage iframe.on");
        })
        .catch(() => false);
const storeListUp = () =>
    p.page
        .evaluate(() => {
            const screen = document.getElementById("store-screen");
            return !!screen && !screen.hidden && screen.getClientRects().length > 0 && !!screen.querySelector(".store-row");
        })
        .catch(() => false);
/** THE STORE'S OWN PAGE IS IN FRONT, come up in its frame: what the panel's "Get more apps" brings in Home itself (the store's icon brings Home's own list of it). */
const storePageUp = () =>
    p.page
        .evaluate((store) => {
            const slot = window.__home?.slots?.[store];
            return window.__home?.active === store && !!slot && slot.greeted === true && slot.cover === "";
        }, STORE_APP)
        .catch(() => false);
/** Asked again until it is so, five seconds at the most: whether it came to be. */
const comes = async (ask) => {
    for (const end = Date.now() + 5000; ; ) {
        if (await ask()) return true;
        if (Date.now() > end) return false;
        await new Promise((next) => setTimeout(next, 40));
    }
};
/**
 * THE PRIMARY ACTIONS A SCREEN DRAWS: every button and link in `within` that is drawn filled with the page's own
 * accent, by what each says. (A screen offers one such action, or none: a list that offers the same one beside
 * each of its rows says one word.) A button that says a state it is in (pressed, checked, chosen) is not an action
 * offered: the chosen one of a row of filters is filled too.
 */
const primaries = (within) =>
    p.page.evaluate((within) => {
        const probe = document.createElement("i");
        document.body.append(probe);
        const filled = ["--go", "--acc"].map((name) => ((probe.style.background = `var(${name})`), getComputedStyle(probe).backgroundColor));
        probe.remove();
        const drawn = (node) => node.getClientRects().length > 0 && getComputedStyle(node).visibility !== "hidden";
        const state = (node) => ["aria-pressed", "aria-checked", "aria-selected", "aria-current"].some((name) => node.hasAttribute(name));
        return [...document.querySelectorAll(`${within} button, ${within} a`)].filter((node) => drawn(node) && !state(node) && filled.includes(getComputedStyle(node).backgroundColor)).map((node) => (node.textContent ?? "").replace(/\s+/g, " ").trim());
    }, within);

const t = {
    page: p.page,
    engine: ENGINE,
    check: say,
    errors,
    names,
    network: "",
    picture,
    // (What Home says of its own records, and which apps' frames are in the document.)
    state: () =>
        p.page.evaluate(() => {
            const home = window.__home;
            return {
                list: [...home.openApps],
                front: home.active ?? null,
                frames: [...document.querySelectorAll("#stage iframe[data-app]")].map((frame) => frame.dataset.app),
                titles: home.titles,
                heights: home.heights,
                greeted: Object.entries(home.slots).filter(([, slot]) => slot.greeted).map(([app]) => app), // prettier-ignore
                slots: Object.keys(home.slots),
            };
        }),
    // (Where the app's page says it is, once it has come up; and which frame it is in is noted.)
    place: async (app) => {
        await cameUp(app);
        (framesSeen[app] ??= []).push(await frameMark(app));
        return routeOf(app);
    },
    firstPlace: (app) => firsts[app],
    moveOn: (app) => moveOn(app),
    homeShown: () => comes(homeScreenUp),
    // (A page is loaded for it: waited on as an app's page is, not five seconds.)
    storeShown: () => until("the store's own page in front", storePageUp, 20000).then(() => true, () => false), // prettier-ignore
};

/** A press of this runner's own in Home's own document, under the steps' rule; one that cannot be made ends the step. */
const pressed = async (selector, what) => need(await pressOn(t, selector, what), `${what} was not pressed (the line above says why)`);
/** How many presses are being made by walk-lib's `press`, which counts its own. */
let byLib = 0;
/** A press inside an app's page (walk-lib's: the frame must be what the window shows there). */
const pressIn = async (frame, locator, what) => {
    byLib += 1;
    try {
        return await press(p, p.page, frame, locator, what);
    } finally {
        byLib -= 1;
    }
};
/** EVERY PRESS ON HOME'S WINDOW IS COUNTED, whoever makes it: the steps', this runner's, and the dot of a home screen's page. */
const countPresses = () => {
    const mouse = p.page.mouse;
    const click = mouse.click.bind(mouse);
    mouse.click = async (...at) => {
        if (!byLib) p.presses += 1;
        return click(...at);
    };
};

/**
 * HOME'S HOME SCREEN IN FRONT, as a person gets there: from the store's list by its "‹ Home"; with an app in front by
 * the network's button and the panel's "Home". Where it is in front already nothing is pressed. `look`: asked while
 * the panel is open (it is open for this press anyway).
 */
const homeScreen = async (look) => {
    if (await homeScreenUp()) return;
    if (await storeListUp()) await pressed("#store-back", 'the store\'s list: "‹ Home"');
    else {
        if (!(await p.page.locator("#panel-net.open").count())) await pressed("#net", "the bar's network button");
        await until("the network's panel to be open", async () => (await p.page.locator("#panel-net.open").count()) === 1);
        if (look) await look();
        await pressed('#panel-net [data-do="desktop"]', 'the network\'s panel: "Home"');
    }
    await until("Home's home screen in front", homeScreenUp);
};
/** An app is opened as a person opens one: by its icon on the home screen (on the screen it stands on: that screen's dot first). Its page has come up. */
const openByIcon = async (app) => {
    await homeScreen();
    names[app] ??= words(await p.page.locator(`#track .slot[data-key="${app}"] .name`).first().textContent());
    need(await toScreenOf(t, app), `${names[app] || app} has no icon on a screen of the home screen`);
    await pressed(icon(app), `the home screen: the icon of ${names[app]}`);
    await until(`${names[app]} in front`, async () => (await homeState(p.page)).active === app);
    await cameUp(app);
    firsts[app] ??= await routeOf(app);
    (beenAt[app] ??= new Set()).add(firsts[app]);
};
/**
 * A WAY TO ANOTHER PLACE OF THE SAME APP, in the app's own page: a link of the page's own origin that is drawn in the
 * window with nothing over it and leads to a place the page has not said it was at (not to a file, not to another
 * window). Only looked for here; null: the page shows none.
 */
const wayOn = async (app) => {
    const frame = frameOf(p.page, app);
    if (!frame) return null;
    const links = frame.locator("a[href]");
    const all = await links
        .evaluateAll(
            (anchors, been) =>
                anchors.map((a) => {
                    let to;
                    try {
                        to = new URL(a.href);
                    } catch {
                        return null;
                    }
                    const box = a.getBoundingClientRect();
                    const at = document.elementFromPoint(box.left + box.width / 2, box.top + box.height / 2);
                    const place = `${to.pathname}${to.search}${to.hash}`;
                    const own = to.origin === location.origin && (a.target === "" || a.target === "_self") && !a.hasAttribute("download") && !/\.[a-z0-9]+$/i.test(to.pathname);
                    const shown = box.width > 0 && box.height > 0 && getComputedStyle(a).visibility !== "hidden" && !!at && (at === a || a.contains(at));
                    return { place, says: (a.textContent ?? "").replace(/\s+/g, " ").trim().slice(0, 40), ok: own && shown && !been.includes(place) };
                }),
            [...(beenAt[app] ?? [])],
        )
        .catch(() => []);
    const size = p.page.viewportSize();
    for (const [n, one] of all.entries()) {
        if (!one?.ok) continue;
        const box = await links.nth(n).boundingBox().catch(() => null);
        if (box && box.x >= 0 && box.y >= 0 && box.x + box.width <= size.width + 0.5 && box.y + box.height <= size.height + 0.5) return { n, ...one };
    }
    return null;
};
/** The app in front goes on to another place of its own, by the person's press on such a link in its page; the page says where it is then. */
const moveOn = async (app) => {
    const frame = frameOf(p.page, app);
    need(frame, `${names[app]} has no page in the window`);
    const way = await wayOn(app);
    // (Nowhere it has not been: it stays where it is, which is not where it began.)
    if (!way) return void need(beenAt[app].size > 1, `${names[app]}'s page shows no way to another place of its own`);
    const before = await routeOf(app);
    const mark = await frameMark(app);
    await pressIn(frame, frame.locator("a[href]").nth(way.n), `${names[app]}'s own page: "${way.says}"`);
    await until(`${names[app]}'s page to say it is at another place than ${before}`, async () => (await routeOf(app)) !== before);
    beenAt[app].add(await routeOf(app));
    await cameUp(app);
    need((await frameMark(app)) === mark, `${names[app]}'s page was loaded in another frame by that press: it did not move on within itself`);
};

// ------------------------------------------------------------------ the walk
let start = [];
try {
    await step(`1. ${NAME} signs up by passkey from the network's front page and is in Home`, () => signUp(p, NAME));
    t.page = p.page;
    p.page.on("pageerror", (e) => {
        const from = String(e?.stack ?? "");
        // (Said by Home's own code, or by nobody that can be named: an app's own page is not Home's.)
        if (/\/\/home\./.test(from) || !/https?:\/\//.test(from)) errors.push(String(e?.message ?? e).slice(0, 200));
    });
    if (NARROW) await p.page.setViewportSize({ width: W, height: Hh });
    countPresses();

    await step("2. the home screen is in front, by the bar where the sign-up left a page in front", async () => {
        const was = (await homeState(p.page)).active;
        await homeScreen();
        t.network = words(await p.page.locator("#net b").textContent());
        need(t.network, "the bar's network button names no network");
        const open = await p.page.evaluate(() => [...window.__home.openApps]);
        need(open.length === 0, `with the home screen in front after the sign-up ${open.join(", ")} is open: the walk begins with no app open`);
        await picture("home-screen");
        return `in front before: ${was ?? "the home screen"}; the network is called "${t.network}"; no app is open`;
    });

    let added = [];
    await step('3. the App Store\'s icon brings Home\'s own list of the store; "Add" beside two apps the person does not have makes each an icon on the home screen', async () => {
        need(await toScreenOf(t, STORE_APP), "the App Store has no icon on a screen of the home screen");
        await pressed(icon(STORE_APP), "the home screen: the App Store's icon");
        await until("Home's own list of the store", storeListUp);
        const offered = await until("the store's list to offer two apps the person does not have", () =>
            p.page.evaluate(() => {
                const found = new Map();
                for (const row of document.querySelectorAll("#store-screen [data-store-app]")) if (row.querySelector(".app-add") && !found.has(row.dataset.storeApp)) found.set(row.dataset.storeApp, (row.querySelector(".app-words b")?.textContent ?? "").trim());
                return found.size >= 2 ? [...found].slice(0, 2).map(([app, name]) => ({ app, name })) : null;
            }),
        );
        const said = await primaries("#store-screen");
        need(new Set(said).size === 1, `the store's list draws ${new Set(said).size} primary actions (${[...new Set(said)].join(", ") || "none"}), not the one beside each app`);
        const costsSaid = [];
        for (const { app, name } of offered) {
            const row = `#store-screen [data-store-app="${app}"]`;
            const from = counted(p);
            need(await intoSight(t, `${row} .app-add`), `"Add" beside ${name} could not be brought into sight`);
            await pressed(`${row} .app-add`, `the store's list: "Add" beside ${name}`);
            await until(`${name} to be one of the person's apps, with "Open" beside it`, () => p.page.evaluate(([row, app]) => document.querySelector(`${row} .app-open`)?.textContent === "Open" && window.__home.store.apps.includes(app), [row, app]));
            costsSaid.push(`${name}: ${await costs(p, from, { pushes: 1, prompts: 0 }, `"Add" beside ${name}`)}`);
        }
        await picture("store-list");
        await homeScreen();
        added = offered.map((one) => one.app);
        await until("an icon of each on the home screen", () => p.page.evaluate((apps) => apps.every((app) => document.querySelector(`#track .slot[data-key="${app}"] .launch`)), added));
        return `added ${offered.map((one) => `"${one.name}" (${one.app})`).join(" and ")}; ${costsSaid.join("; ")}; the list's one primary action: "${said[0]}"`;
    });

    await step(`4. the two are opened by their icons, and one the person had: three apps are open behind the home screen${NARROW ? "" : ", the second of them one whose page has a way to another place of its own"}`, async () => {
        const from = counted(p);
        const [x, y] = added;
        const own = (await placed(t)).find((key) => !key.includes(":") && key !== STORE_APP && !added.includes(key));
        need(own, "the person has no app of their own on the home screen beside the two that were added");
        /** The open apps as this walk brought them to the front, the last one first. */
        let recent = [];
        const front = async (app) => {
            await openByIcon(app);
            recent = [app, ...recent.filter((other) => other !== app)];
        };
        const ways = {};
        for (const app of [x, own, y]) {
            await front(app);
            if (!NARROW) ways[app] = await wayOn(app);
        }
        let second = recent[1];
        if (!NARROW) {
            second = [own, y, x].find((app) => ways[app]);
            need(second, `none of ${[x, own, y].map((app) => names[app]).join(", ")} shows in its own page a link to another place of the same app: the walk cannot leave an app at another place`);
            // (It is made the second of the list as a person would: by the icons, the last one pressed being the first.)
            if (recent[0] === second) await front(recent[1]);
            else if (recent[2] === second) {
                await front(second);
                await front(recent[1]);
            }
        }
        let menu;
        await homeScreen(async () => (menu = await primaries("#panel-net")));
        need(menu && menu.length === 0, `the network's panel ${menu ? `draws a primary action (${menu.join(", ")}): it is a menu's rows` : "was not opened on the way to the home screen: what it draws was not looked at"}`);
        const now = await t.state();
        need(now.front === null && JSON.stringify(now.list) === JSON.stringify(recent), `Home says the open apps are ${now.list.join(", ")} with ${now.front ?? "the home screen"} in front, not ${recent.join(", ")} behind the home screen`);
        start = recent;
        return `open, the last one in front first: ${recent.map((app) => `"${names[app]}"`).join(", ")}${NARROW ? "" : `; "${names[second]}" has a way on in its page ("${ways[second].says}")`}; ${await costs(p, from, { pushes: 0, prompts: 0 }, "opening three apps")}`;
    });

    console.log(`== ${p.tag} 5. the steps of open-apps-steps.mjs, ${NARROW ? "phone" : "wide"}`);
    const from = counted(p);
    const pressedBefore = p.presses;
    if (NARROW) await phone(t, start);
    else {
        await wide(t, start);
        // (The steps asked where the second app's page was before it was closed and after it was opened again: the
        // frame it was in then is another one, made for that opening.)
        const seen = framesSeen[start[1]] ?? [];
        say(seen.length >= 2 && seen.at(-1) !== null && seen.slice(0, -1).every((mark) => mark !== seen.at(-1)), `opened again, ${names[start[1]]}'s page is in a new frame, not the one that was closed`);
    }
    const cost = since(p, from);
    say(cost.pushes.length === 0 && cost.prompts.length === 0, `the steps cost the person ${p.presses - pressedBefore} presses, no transaction and no prompt of the passkey (${cost.pushes.length} pushed; asked: ${cost.prompts.join(", ") || "nothing"})`);
} catch (e) {
    if (!(e instanceof Stopped)) {
        counts.fail += 1;
        console.log(`FAIL ${p.tag} the walk could not go on: ${String(e?.stack ?? e).split("\n").slice(0, 3).join(" | ")}`);
    }
}

// ------------------------------------------------------------------ what it cost, and how it ended
console.log(`${reds.length ? "FAIL" : "ok  "} ${p.tag} every press inside an app's page and on the way into Home was made where the thing is drawn${reds.length ? `: NOT ${reds.length} (${reds.join(" | ")})` : ""}`);
if (notes.length) console.log(`     ${notes.length} note(s), above`);
console.log(`cost [${ENGINE} ${VIEW}] ${await tally(p).catch((e) => `not counted: ${e.message}`)}`);
await closeBrowser();
const failed = counts.fail + (reds.length ? 1 : 0);
console.log(`the open apps in Home, on a chain, ${ENGINE} ${VIEW}: ${counts.ok} passed, ${failed} failed, ${Math.round((Date.now() - began) / 1000)} s`);
process.exit(failed ? 1 : 0);
