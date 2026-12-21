// THE SYSTEM'S NOTIFICATIONS AND THE SWITCHES, WALKED AS A PERSON MEETS THEM (src/notify-core.ts,
// src/notify-settings.ts, src/alerts-panel.ts, src/badge-core.ts): the switch "Notifications" at the top of the list
// of alerts while the person was never asked, the same switch in Settings, the switch of each app under it, and what
// is raised while the window is out of sight. The steps are given the page by their runner (`t`): the dummy-hooks page
// (notify-mock.mjs). What the sample says is the runner's, handed in as `t.sample`: nothing of it is read from the page.
//
// A CONTROL IS PRESSED ONLY WHERE A PERSON CAN SEE IT: `pressOn` and `seen` (launcher-steps.mjs) find it whole in the
// window, at rest, with nothing over it, and press it there with the pointer. THE PRESSES OF HOME'S OWN ARE COUNTED
// (`t.pressed`), and so are THE BROWSER'S OWN QUESTIONS (`t.device.prompts()`) and Home's (`t.asked()`).
//
// WHAT IS NOT A PERSON'S PRESS IN HOME, and is played by the runner:
//   t.world     the apps and the chain (the strip at the page's foot): notice(), block(), away() ("Away": a notice
//               arrives each time the window goes out of sight), settings() (the strip's "Settings": the way to Home's
//               settings on this page, and back to the home screen)
//   t.device    the browser and the system around the page:
//                 prompts()        how many times the browser's own question was put to the person on this load
//                 waiting()        that question is up now
//                 answer(word)     the person answers it: "granted", "denied", or "default" (they put it away)
//                 raised()         the system's notifications raised on this load: [{ title, body, tag, closed }]
//                 pressRaised(n)   the person presses the n-th of them
//                 hide(), show()   the window goes out of sight, and comes back
//                 forward()        how many times the page brought its window forward
//
// WHAT ELSE `t` IS: page, engine, check, errors, names, picture, narrow, scheme, sample, me, meAgain; badges() (what
// the page notes of the badges: { asked: [{ app }], counts, unseen, off }); state() (the open apps: { front });
// sentTo(app) (the place inside the app its page was sent to); homeShown(); goHome(); again(account, counting) (the
// page loaded anew, signed in as `account`, where `counting` apps say a count: the device keeps what it kept);
// asked() (Home's own questions that are up).
import { icon, pressOn, seen } from "./launcher-steps.mjs";

/**
 * THE BROWSER AND THE SYSTEM, PLAYED (it runs in the page, before the page's own code, at every load). `permission`:
 * the browser's word when the walk begins ("default": never asked); `none`: a browser with no such notifications.
 * What the walk reads and does is `window.__played`. A runner adds it to its browser as a script that runs before the
 * page's own: here, so that every runner of these things plays the browser the same way.
 */
export const played = ({ permission, none }) => {
    const play = (window.__played = { hidden: false, prompts: 0, raised: [], forward: 0, reply: null });
    Object.defineProperty(Document.prototype, "visibilityState", { configurable: true, get: () => (play.hidden ? "hidden" : "visible") });
    Object.defineProperty(Document.prototype, "hidden", { configurable: true, get: () => play.hidden });
    play.sight = (hidden) => {
        play.hidden = hidden;
        document.dispatchEvent(new Event("visibilitychange"));
    };
    const focus = window.focus.bind(window);
    window.focus = () => {
        play.forward++;
        focus();
    };
    if (none) {
        delete window.Notification;
        return;
    }
    // (A browser keeps its word for a site across loads: here, beside what the page itself keeps.)
    const KEPT = "walk.played.permission";
    class Played {
        static get permission() {
            return localStorage.getItem(KEPT) ?? permission;
        }
        static requestPermission() {
            play.prompts++;
            return new Promise((done) => {
                play.reply = (word) => {
                    play.reply = null;
                    if (word !== "default") localStorage.setItem(KEPT, word);
                    done(Played.permission);
                };
            });
        }
        constructor(title, options = {}) {
            this.title = title;
            this.body = options.body;
            this.tag = options.tag;
            this.onclick = null;
            this.closed = false;
            play.raised.push(this);
        }
        close() {
            this.closed = true;
        }
    }
    window.Notification = Played;
};

const same = (a, b) => JSON.stringify(a) === JSON.stringify(b);
const BELL = "#alerts";
const PANEL = "#panel-alerts";
const ASK = `${PANEL} #alerts-ask`;
const PANE = '#settings .st-pane[data-section="general"]';
const DEVICE = `${PANE} #notify-switch`;
const appSwitch = (app) => `${PANE} [data-do="badge-switch"][data-app="${app}"]`;

/** A colour as the browser says it: whether anything of it is drawn, and its three parts 0 to 255. */
const colourOf = (colour) => {
    const parts = (colour.match(/-?[\d.]+(?:e-?\d+)?/g) ?? []).map(Number);
    const unit = colour.startsWith("color(");
    const [r, g, b] = parts.slice(0, 3).map((part) => (unit ? part * 255 : part));
    return { r, g, b, there: parts.length >= 3 && (parts[3] ?? 1) > 0.02, light: (0.2126 * r + 0.7152 * g + 0.0722 * b) / 255 };
};
const until = (page, test, arg) =>
    page.waitForFunction(test, arg, { timeout: 2000 }).then(
        () => true,
        () => false,
    );
/** What the runner is asked comes to be so (asked again until it is, two seconds at the most): whether it did. */
const comes = async (ask) => {
    for (const end = Date.now() + 2000; ; ) {
        if (await ask()) return true;
        if (Date.now() > end) return false;
        await new Promise((next) => setTimeout(next, 30));
    }
};
/** The page has drawn what it had to draw: two frames on. */
const settled = (t) => t.page.evaluate(() => new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done))));
/** A press of Home's own, on something in sight: counted. */
const press = async (t, selector, what) => {
    const did = await pressOn(t, selector, what);
    if (did) t.pressed++;
    return did;
};
const pointerAway = async (t) => {
    const bar = await t.page.evaluate(() => document.getElementById("top").getBoundingClientRect().bottom);
    await t.page.mouse.move(3, bar + 3);
};

// ---------------------------------------------------------------------------------------------------------
// What is read of the page (reading is not pressing).
// ---------------------------------------------------------------------------------------------------------
/** The list of alerts as it is drawn: whether it is open, the things in it in their order, the switch at its top (null: none), and its rows. */
const listNow = async (t) => {
    await pointerAway(t);
    return t.page.evaluate(() => {
        const panel = document.getElementById("panel-alerts");
        const box = (node) => {
            const b = node.getBoundingClientRect();
            return { left: b.left, top: b.top, right: b.right, bottom: b.bottom };
        };
        const drawn = (node) => {
            const b = node.getBoundingClientRect();
            const style = getComputedStyle(node);
            return b.width > 0 && b.height > 0 && style.visibility !== "hidden" && style.display !== "none";
        };
        const kids = [...panel.children].filter(drawn);
        const ask = kids.find((node) => node.getAttribute("role") === "switch");
        const rows = kids.filter((node) => node.hasAttribute("data-alert-app"));
        return {
            open: panel.classList.contains("open") && getComputedStyle(panel).visibility !== "hidden",
            order: kids.map((node) => (node === ask ? "switch" : node.hasAttribute("data-alert-app") ? "row" : node.tagName.toLowerCase())),
            ask: ask
                ? { tag: ask.tagName, words: ask.textContent, checked: ask.getAttribute("aria-checked"), disabled: ask.disabled, box: box(ask), bell: Boolean(ask.querySelector(".bell")?.getBoundingClientRect().width), drawnOn: ask.querySelector(".switch")?.classList.contains("on") ?? null }
                : null,
            rows: rows.map((row) => ({ app: row.getAttribute("data-alert-app"), id: row.getAttribute("data-alert-id"), box: box(row) })),
            box: box(panel),
            switches: document.querySelectorAll("#panel-alerts [role=switch]").length,
        };
    });
};
const atRest = (t) =>
    until(t.page, () => {
        const panel = document.getElementById("panel-alerts");
        const style = getComputedStyle(panel);
        return panel.classList.contains("open") && style.opacity === "1" && style.visibility === "visible" && (style.transform === "none" || style.transform === "matrix(1, 0, 0, 1, 0, 0)");
    });
const putAway = (t) => until(t.page, () => !document.getElementById("panel-alerts").classList.contains("open"));
/** The bell is pressed and its list has come down: what it shows. Null: it did not come down. */
const openList = async (t) => {
    if (!(await press(t, BELL, "the bell"))) return null;
    return (await atRest(t)) ? listNow(t) : null;
};
const closeList = async (t) => (await press(t, BELL, "the bell, to put its list away")) && (await putAway(t));
const bellCount = (t) => t.page.evaluate(() => document.querySelector("#alerts .count")?.textContent ?? null);
const bellSays = async (t, count) => {
    await comes(async () => (await bellCount(t)) === count);
    return bellCount(t);
};
/** The count an icon of the screen in front carries (null: none is drawn). */
const iconCount = (t, key) =>
    t.page.evaluate((selector) => {
        const count = document.querySelector(`${selector} .count`);
        return count && count.getBoundingClientRect().width > 0 && getComputedStyle(count).display !== "none" ? count.textContent : null;
    }, icon(key));
const iconSays = async (t, key, count) => {
    await comes(async () => (await iconCount(t, key)) === count);
    return iconCount(t, key);
};

/** Settings, section General, as it is drawn (null: it is not what the stage shows): what stands in it in its order, the device's switch (null: none), and the apps' switches. */
const paneNow = async (t) => {
    await pointerAway(t);
    return t.page.evaluate((PANE) => {
        const pane = document.querySelector(PANE);
        if (!pane || document.getElementById("settings").hidden) return null;
        const track = (row) => {
            const drawn = row.querySelector(".switch");
            const style = getComputedStyle(drawn);
            return { ground: style.backgroundColor, outline: style.boxShadow, on: drawn.classList.contains("on") };
        };
        const device = pane.querySelector("#notify-switch");
        const struck = (row) => {
            const mark = row.querySelector(".notify-mark");
            if (!mark) return false;
            const line = getComputedStyle(mark, "::after");
            return line.content === '""' && parseFloat(line.width) > 0 && parseFloat(line.height) > parseFloat(line.width) * 4;
        };
        return {
            order: [...pane.children].map((kid) => (kid.classList.contains("st-group") ? `name: ${kid.textContent}` : kid.classList.contains("st-card") ? `frame: ${[...kid.children].map((row) => row.id || row.dataset.app).join(" ")}` : kid.className)),
            device: device
                ? { tag: device.tagName, role: device.getAttribute("role"), words: device.textContent, checked: device.getAttribute("aria-checked"), disabled: device.disabled, saidDisabled: device.getAttribute("aria-disabled"), ink: getComputedStyle(device).color, track: track(device), struck: struck(device), bell: Boolean(device.querySelector(".bell")?.getBoundingClientRect().width) }
                : null,
            apps: [...pane.querySelectorAll('[data-do="badge-switch"]')].map((row) => ({ app: row.dataset.app, tag: row.tagName, role: row.getAttribute("role"), name: row.querySelector(":scope > div")?.textContent ?? "", checked: row.getAttribute("aria-checked"), mark: row.firstElementChild?.classList.contains("mark") ? row.firstElementChild.textContent : null, ink: getComputedStyle(row).color, track: track(row) })),
            // (Every word a person reads in the section, and how many of them are sentences of Home's.)
            words: [...pane.querySelectorAll(".st-group, .st-card > * > div")].map((node) => node.textContent),
            sentences: pane.querySelectorAll(".said, p, small").length,
            sideways: document.documentElement.scrollWidth - innerWidth,
        };
    }, PANE);
};
const paneSays = async (t, test) => {
    await comes(async () => {
        const pane = await paneNow(t);
        return Boolean(pane) && test(pane);
    });
    return paneNow(t);
};
/**
 * THE PERSON GOES TO SETTINGS, GENERAL. The way to Home's settings on this page is the strip's "Settings" (the
 * runner's: this page's account button opens nothing); from there the presses are the person's own, in Home's frame:
 * "General" in the list beside (wide), or back to the list and then "General" (a phone).
 */
const toGeneral = async (t) => {
    if (!(await t.world.settings())) return null;
    await until(t.page, () => !document.getElementById("settings").hidden && Boolean(document.querySelector("#settings .st-pane")));
    if (!(await t.page.evaluate((PANE) => Boolean(document.querySelector(PANE)), PANE))) {
        if (t.narrow && !(await press(t, "#settings .st-back", "the way back to the list of Settings"))) return null;
        if (!(await press(t, '#settings [data-settings-go="general"]', `"General" in the list of Settings`))) return null;
    }
    await until(t.page, (PANE) => Boolean(document.querySelector(PANE)), PANE);
    return paneNow(t);
};
/** And back to the home screen (the strip's "Settings" again: the runner's). */
const leaveSettings = async (t) => (await t.world.settings()) && (await t.homeShown());

const raisedSays = (raised) => JSON.stringify(raised.map((one) => [one.title, one.body]));
/** The system's notifications come to be `n`: waited for, then read. */
const raisedCome = async (t, n) => {
    await comes(async () => (await t.device.raised()).length === n);
    return t.device.raised();
};
/** The apps and the chain said what they had to say and the page drew it: what is raised by then. `moved`: what of the page shows that it was told (waited for). */
const raisedAfter = async (t, moved) => {
    await comes(moved);
    await settled(t);
    return t.device.raised();
};
const chainTime = (t) => t.page.evaluate(() => Number(document.documentElement.dataset.chainTime));
/** The world says one more notice while the window is as it is: waited for by the chain's time on the page. */
const oneMore = async (t) => {
    const before = await chainTime(t);
    if (!(await t.world.notice())) return null;
    return raisedAfter(t, async () => (await chainTime(t)) > before);
};

// ---------------------------------------------------------------------------------------------------------
// THE WALK of a person who was never asked, and allows: the same steps at a wide window and on a phone, in light and in
// dark. It starts at the sample as a device meets it for the first time: nothing seen, nothing kept, never asked.
// ---------------------------------------------------------------------------------------------------------
export async function walk(t) {
    const { page, check, sample: s } = t;
    const name = (app) => t.names[app];
    t.pressed = 0;
    const [first, second, third, fourth] = s.arrivals;
    const wordsOf = (one) => [name(one.app), `${one.title}\n${one.text}`];

    // ---- never asked: loading the page asks nothing; the list has the switch at its top ----
    check((await bellSays(t, String(s.unseen))) === String(s.unseen) && (await t.device.prompts()) === 0 && (await t.device.raised()).length === 0, `the page is loaded and the browser has asked the person nothing, and nothing is raised (${await t.device.prompts()} questions, ${(await t.device.raised()).length} raised)`);
    let list = await openList(t);
    if (!list) return check(false, "the list of alerts did not open");
    const top = list.ask;
    check(Boolean(top) && same(list.order.slice(0, 3), ["h2", "switch", "row"]) && list.switches === 1 && top.box.bottom <= list.rows[0].box.top + 0.5, `never asked: one switch stands at the top of the list, under its heading and over every notice (${list.order.join(" ")})`);
    check(Boolean(top) && top.tag === "BUTTON" && top.words === "Notifications" && top.checked === "false" && top.drawnOn === false && top.bell && !top.disabled, `the switch is named Notifications, has a bell, and is off (${JSON.stringify(top && { words: top.words, checked: top.checked, on: top.drawnOn, bell: top.bell })})`);
    check(list.rows.length === s.rows.length && (await t.device.prompts()) === 0, `the notices are listed under it as they are, and opening the list asked the browser nothing (${list.rows.length} rows, ${await t.device.prompts()} questions)`);
    await t.picture("alerts-ask");

    // ---- the press that asks: once, by the browser itself ----
    if (!(await press(t, ASK, "the switch Notifications at the top of the list"))) return;
    await comes(() => t.device.waiting());
    list = await listNow(t);
    check((await t.device.prompts()) === 1 && (await t.device.waiting()), `a press on it has the browser ask the person, once (${await t.device.prompts()})`);
    check(list.open && Boolean(list.ask) && list.ask.checked === "false", `while the browser's question is up the switch stays as it was: off (${list.ask?.checked ?? "gone"})`);
    await t.device.answer("granted");
    await until(page, () => !document.querySelector("#panel-alerts [role=switch]"));
    list = await listNow(t);
    check(list.ask === null && list.open && list.rows.length === s.rows.length, `allowed: the switch leaves the list, and the list stays open with its notices (${list.order.join(" ")})`);
    check((await t.device.prompts()) === 1 && (await t.asked()) === 0 && t.pressed === 2, `from the home screen that took two presses, the bell and the switch, and one question, the browser's; Home asked nothing (${t.pressed} presses, ${await t.device.prompts()} and ${await t.asked()} questions)`);
    if (!(await closeList(t))) return check(false, "the list was not put away");

    // ---- a notice that comes while the window is in sight: the bell says it, nothing is raised ----
    let raised = await oneMore(t);
    if (!raised) return;
    check((await bellSays(t, "1")) === "1" && raised.length === 0, `a notice that comes while the window is in sight is counted by the bell and NOT raised (bell ${await bellCount(t)}, ${raised.length} raised)`);

    // ---- out of sight: raised, under the app's listed name, with the app's two lines as text ----
    if (!(await t.world.away())) return;
    await t.device.hide();
    raised = await raisedCome(t, 1);
    check(raised.length === 1 && same([raised[0].title, raised[0].body], wordsOf(second)), `a notice that comes while the window is out of sight is raised as the system's own: titled ${name(second.app)}, the app's listed name, over the notice's two lines (${raisedSays(raised)})`);
    check(raised.length === 1 && !raised.some((one) => one.body.startsWith(first.title)), `the one that came while the window was in sight is not raised late (${raisedSays(raised)})`);
    await t.device.show();
    await t.device.hide();
    raised = await raisedCome(t, 2);
    const marked = await page.evaluate(() => ({ planted: Boolean(document.getElementById("planted")), title: document.title }));
    check(raised.length === 2 && same([raised[1].title, raised[1].body], wordsOf(third)) && !marked.planted && marked.title !== "planted", `what an app writes as markup is handed to the system as the characters it is, under the name that is Home's (${raisedSays(raised.slice(1))})`);
    await t.device.show();
    if (!(await t.world.away())) return;
    await t.device.hide();
    raised = (await oneMore(t)) ?? [];
    check(raised.length === 3 && same([raised[2].title, raised[2].body], wordsOf(fourth)), `the longest two lines an app can write are raised whole (${raisedSays(raised.slice(2))})`);
    let before = await chainTime(t);
    if (!(await t.world.block())) return;
    raised = await raisedAfter(t, async () => (await chainTime(t)) > before && (await t.device.raised()).length >= 4);
    check(raised.length === 4 && same([raised[3].title, raised[3].body], [name(s.held.app), `${s.held.title}\n${s.held.text}`]), `a notice held back until the chain's time reached it is raised when it comes (${raisedSays(raised.slice(3))})`);
    before = await chainTime(t);
    if (!(await t.world.block())) return;
    raised = await raisedAfter(t, async () => (await chainTime(t)) > before);
    check(raised.length === 4 && new Set(raised.map((one) => one.tag)).size === 4, `ONE FOR EACH NOTICE, NEVER TWICE: more blocks raise nothing again (${raised.length} raised, ${new Set(raised.map((one) => one.tag)).size} different)`);
    check((await t.device.prompts()) === 1, `raising asks the browser nothing (${await t.device.prompts()} questions in all)`);

    // ---- a press on a notification: the window forward, the notice's place opened as its row opens it ----
    const pressed = second;
    const place = `${pressed.path}/${pressed.id}`;
    check((await t.device.forward()) === 0 && (await t.state()).front === null, `until a notification is pressed the window is not brought forward and no app is in front (${await t.device.forward()}, ${(await t.state()).front})`);
    await t.device.pressRaised(0);
    await t.device.show();
    await comes(async () => (await t.state()).front === pressed.app);
    raised = await t.device.raised();
    check((await t.device.forward()) === 1, `a press on a notification brings Home's window forward (${await t.device.forward()})`);
    check((await t.state()).front === pressed.app && (await t.sentTo(pressed.app)) === place, `and opens the notice's place in its app, as its row of the list does: ${name(pressed.app)} at ${place} (${(await t.state()).front} at ${await t.sentTo(pressed.app)})`);
    check(raised[0].closed && raised.slice(1).every((one) => !one.closed), `the notification that was pressed is put away, and no other (${raised.map((one) => (one.closed ? "away" : "up")).join(" ")})`);
    check((await t.asked()) === 0 && (await t.device.prompts()) === 1 && !(await listNow(t)).open, `nothing is asked on the way, and the list is not open (${await t.asked()}, ${await t.device.prompts()})`);
    check((await bellSays(t, String(s.raisedUnseen))) === String(s.raisedUnseen), `raising and pressing is not seeing the list: the bell still says ${s.raisedUnseen} (${await bellCount(t)})`);
    await t.picture("at-the-place");
    if (!(await t.goHome())) return check(false, "the way back to the home screen did not work");
    t.pressed++;

    // ---- Settings, General: the switch, and one for each app ----
    let pane = await toGeneral(t);
    if (!pane) return check(false, "Settings, General did not open");
    check(Boolean(pane.device) && pane.device.tag === "BUTTON" && pane.device.role === "switch" && pane.device.words === "Notifications" && pane.device.bell, `in Settings, General: a switch named Notifications, with a bell (${JSON.stringify(pane.device && { words: pane.device.words, role: pane.device.role })})`);
    check(Boolean(pane.device) && pane.device.checked === "true" && pane.device.track.on && !pane.device.disabled && !pane.device.struck, `allowed: it is on (${pane.device?.checked})`);
    check(same(pane.order, [`frame: notify-switch`, `name: ${s.group}`, `frame: ${s.apps.join(" ")}`]), `it stands in a frame of its own; under it, named "${s.group}", one switch for each app the person added, in their order (${pane.order.join(" | ")})`);
    check(same(pane.apps.map((one) => one.name), s.apps.map(name)) && pane.apps.every((one) => one.tag === "BUTTON" && one.role === "switch" && one.mark === name(one.app).charAt(0)), `each app's switch carries the app's mark and listed name as Home draws them (${pane.apps.map((one) => `${one.mark} ${one.name}`).join(", ")})`);
    check(pane.apps.length === s.apps.length && pane.apps.every((one) => one.checked === "true" && one.track.on), `EVERY APP'S SWITCH IS ON FROM THE START (${pane.apps.filter((one) => one.checked !== "true").map((one) => one.name).join(", ") || "all on"})`);
    check(pane.sentences === 0 && pane.sideways <= 0, `no sentence explains the switches, and nothing runs past the window (${pane.sentences}, ${pane.sideways}px)`);
    const onTrack = pane.device?.track.ground ?? "";
    await t.picture("settings");

    // ---- an app's switch off: no notification of it ----
    const off = s.switched;
    if (!(await press(t, appSwitch(off.app), `the switch of ${name(off.app)}`))) return;
    pane = await paneSays(t, (pane) => pane.apps.find((one) => one.app === off.app)?.checked === "false");
    const turned = pane.apps.find((one) => one.app === off.app);
    check(turned.checked === "false" && !turned.track.on && turned.track.ground !== onTrack && pane.apps.filter((one) => one.app !== off.app).every((one) => one.checked === "true" && one.track.on), `a press on ${name(off.app)}'s switch turns it off, and no other (${pane.apps.filter((one) => one.checked !== "true").map((one) => one.name).join(", ")})`);
    check(pane.device.checked === "true" && (await t.device.prompts()) === 1, `the device's switch stays on, and the browser is asked nothing (${pane.device.checked}, ${await t.device.prompts()})`);
    const offTrack = turned.track.ground;
    await t.device.hide();
    raised = (await oneMore(t)) ?? [];
    check(raised.length === 4, `out of sight, a notice of ${name(off.app)} comes: it is NOT raised (${raised.length} raised, ${raisedSays(raised.slice(4))})`);
    await t.device.show();

    // ---- the device's switch off, and on again: no question either way ----
    if (!(await press(t, DEVICE, "the switch Notifications"))) return;
    pane = await paneSays(t, (pane) => pane.device?.checked === "false");
    check(pane.device.checked === "false" && !pane.device.track.on && pane.device.track.ground === offTrack && !pane.device.disabled && !pane.device.struck, `a press on the switch Notifications turns it off: drawn as an app's switch that is off, and still to be pressed (${pane.device.checked}, ${pane.device.track.ground})`);
    check((await t.device.prompts()) === 1, `switching it off asks the browser nothing (${await t.device.prompts()})`);
    await t.device.hide();
    raised = (await oneMore(t)) ?? [];
    check(raised.length === 4, `switched off: a notice that comes out of sight is NOT raised (${raised.length} raised, ${raisedSays(raised.slice(4))})`);
    await t.device.show();
    await t.picture("settings-off");
    if (!(await press(t, DEVICE, "the switch Notifications"))) return;
    pane = await paneSays(t, (pane) => pane.device?.checked === "true");
    check(pane.device.checked === "true" && pane.device.track.ground === onTrack && (await t.device.prompts()) === 1, `a press turns it on again, with no question of the browser's: it was allowed before (${pane.device.checked}, ${await t.device.prompts()})`);
    await t.device.hide();
    raised = (await oneMore(t)) ?? [];
    check(raised.length === 5 && raised[4].title === name(s.again.app) && raised[4].tag !== raised[1].tag, `on again: the next notice out of sight is raised, that of ${name(s.again.app)} (${raisedSays(raised.slice(4))})`);
    await t.device.show();

    // ---- the app that is switched off: no count, no alert ----
    if (!(await leaveSettings(t))) return check(false, "the home screen did not come back");
    const kept = Object.entries(s.counts).filter(([app]) => app !== off.app);
    const gone = await iconSays(t, off.app, null);
    const counts = Object.fromEntries(await Promise.all(Object.keys(s.counts).map(async (app) => [app, await iconCount(t, app)])));
    check(gone === null, `${name(off.app)}, switched off, carries NO COUNT on its icon (${gone ?? "none"})`);
    check(kept.every(([app, count]) => counts[app] === count), `the other apps carry theirs: ${kept.map(([app, count]) => `${name(app)} ${count}`).join(", ")} (${kept.map(([app]) => `${name(app)} ${counts[app] ?? "none"}`).join(", ")})`);
    check((await bellSays(t, String(off.unseenWithout))) === String(off.unseenWithout), `the bell does not count its notices: ${off.unseenWithout} (${await bellCount(t)})`);
    list = await openList(t);
    if (!list) return check(false, "the list of alerts did not open");
    check(same(list.rows.map((row) => [row.app, row.id]), off.listWithout), `the list has NO ALERT of ${name(off.app)}, and every other app's (${list.rows.map((row) => `${row.app} ${row.id}`).join(", ")})`);
    check(list.ask === null && list.switches === 0, `asked before: no switch stands at the top of the list (${list.order.slice(0, 2).join(" ")})`);
    await t.picture("alerts-app-off");
    if (!(await closeList(t))) return check(false, "the list was not put away");

    // ---- on again: what it said meanwhile is new, what was seen stays seen ----
    if (!(await toGeneral(t)) || !(await press(t, appSwitch(off.app), `the switch of ${name(off.app)}`))) return;
    pane = await paneSays(t, (pane) => pane.apps.find((one) => one.app === off.app)?.checked === "true");
    check(pane.apps.every((one) => one.checked === "true"), `a press turns ${name(off.app)}'s switch on again (${pane.apps.filter((one) => one.checked !== "true").map((one) => one.name).join(", ") || "all on"})`);
    if (!(await leaveSettings(t))) return check(false, "the home screen did not come back");
    check((await iconSays(t, off.app, off.countAgain)) === off.countAgain, `its icon carries its count again, as the app says it now: ${off.countAgain} (${await iconCount(t, off.app)})`);
    check((await bellSays(t, String(off.unseenAgain))) === String(off.unseenAgain), `what it said meanwhile is new, and what was seen stays seen: the bell says ${off.unseenAgain} (${await bellCount(t)})`);
    list = await openList(t);
    if (!list) return check(false, "the list of alerts did not open");
    check(same(list.rows.filter((row) => row.app === off.app).map((row) => row.id), off.rowsAgain), `its alerts are listed again (${list.rows.filter((row) => row.app === off.app).map((row) => row.id).join(", ")})`);
    if (!(await closeList(t))) return check(false, "the list was not put away");

    // ---- what is kept: both switches off, the page loaded anew under the account's other spelling ----
    if (!(await toGeneral(t)) || !(await press(t, appSwitch(off.app), `the switch of ${name(off.app)}`)) || !(await paneSays(t, (pane) => pane.apps.find((one) => one.app === off.app)?.checked === "false"))) return;
    if (!(await press(t, DEVICE, "the switch Notifications")) || !(await paneSays(t, (pane) => pane.device?.checked === "false"))) return;
    // (One app fewer says a count from here on.)
    await t.again(t.meAgain, s.counting - 1);
    const asked = (await t.badges()).asked.map((one) => one.app);
    const others = s.apps.filter((app) => app !== off.app);
    check(!asked.includes(off.app) && others.every((app) => asked.filter((one) => one === app).length === 1), `the page loaded anew: Home ASKS ${name(off.app)} NOTHING, and each other app once (${asked.join(" ")})`);
    check((await iconSays(t, off.app, null)) === null && (await iconSays(t, kept[0][0], kept[0][1])) === kept[0][1], `and ${name(off.app)} has no count, while ${name(kept[0][0])} has its own (${await iconCount(t, off.app)}, ${await iconCount(t, kept[0][0])})`);
    pane = await toGeneral(t);
    if (!pane) return check(false, "Settings, General did not open");
    check(pane.device?.checked === "false" && !pane.device.disabled && pane.apps.filter((one) => one.checked !== "true").map((one) => one.app).join() === off.app, `both switches are as they were left, off, under the account's other spelling too (Notifications ${pane.device?.checked}; off: ${pane.apps.filter((one) => one.checked !== "true").map((one) => one.name).join(", ")})`);
    check((await t.device.prompts()) === 0 && (await t.device.raised()).length === 0, `and the browser asked nothing on this load (${await t.device.prompts()})`);
}

// ---------------------------------------------------------------------------------------------------------
// A PERSON WHO PUTS THE BROWSER'S QUESTION AWAY, THEN REFUSES IT.
// ---------------------------------------------------------------------------------------------------------
export async function refused(t) {
    const { page, check, sample: s } = t;
    const name = (app) => t.names[app];
    t.pressed = 0;
    let list = await openList(t);
    if (!list?.ask) return check(false, "the list of alerts has no switch at its top");
    if (!(await press(t, ASK, "the switch Notifications at the top of the list"))) return;
    await comes(() => t.device.waiting());
    await t.device.answer("default");
    await settled(t);
    list = await listNow(t);
    check(Boolean(list.ask) && list.ask.checked === "false" && list.open && (await t.device.prompts()) === 1, `the person puts the browser's question away: the switch stays at the top of the list, off (${list.ask?.checked ?? "gone"}, ${await t.device.prompts()} question)`);
    if (!(await press(t, ASK, "the switch Notifications at the top of the list, again"))) return;
    await comes(() => t.device.waiting());
    check((await t.device.prompts()) === 2, `a second press asks again: the browser asks only when the person presses (${await t.device.prompts()})`);
    await t.device.answer("denied");
    await until(page, () => !document.querySelector("#panel-alerts [role=switch]"));
    list = await listNow(t);
    check(list.ask === null && list.open && list.rows.length === s.rows.length, `refused: the switch leaves the list, which stays open (${list.order.join(" ")})`);
    if (!(await closeList(t))) return check(false, "the list was not put away");
    await t.device.hide();
    let raised = (await oneMore(t)) ?? [];
    check(raised.length === 0, `refused: a notice that comes out of sight is NOT raised (${raised.length})`);
    await t.device.show();

    // ---- Settings: off, and it says so by its shape ----
    let pane = await toGeneral(t);
    if (!pane?.device) return check(false, "Settings, General has no switch Notifications");
    const off = s.switched;
    check(pane.apps.length === s.apps.length && pane.apps.every((one) => one.checked === "true"), `refused: the apps' switches are there all the same, on (${pane.apps.length})`);
    if (!pane.apps.length || !(await press(t, appSwitch(off.app), `the switch of ${name(off.app)}`))) return;
    pane = await paneSays(t, (pane) => pane.apps.find((one) => one.app === off.app)?.checked === "false");
    const plainOff = pane.apps.find((one) => one.app === off.app);
    const plainOn = pane.apps.find((one) => one.app !== off.app);
    const device = pane.device;
    check(device.checked === "false" && !device.track.on, `refused: the switch Notifications in Settings is off (${device.checked})`);
    check(device.disabled && device.saidDisabled === "true", `it cannot be pressed, and is said so to who does not see it (${device.disabled}, ${device.saidDisabled})`);
    const [track, offGround] = [colourOf(device.track.ground), colourOf(plainOff.track.ground)];
    check(device.struck && !track.there && device.track.outline !== "none" && offGround.there && device.ink !== plainOn.ink, `IT SAYS SO BY ITS SHAPE: its bell is struck through, its switch is an empty outline where one that is off is filled, and its name is dimmed (${device.struck}, ${device.track.ground} against ${plainOff.track.ground}, ${device.ink} against ${plainOn.ink})`);
    check(pane.sentences === 0 && same(pane.words, ["Notifications", s.group, ...s.apps.map(name)]), `NO SENTENCE: the section says the switches' names and nothing else (${pane.sentences}; ${pane.words.slice(0, 3).join(" | ")} ...)`);
    const at = await seen(t, DEVICE, "the refused switch Notifications", false);
    if (!at) return;
    await page.mouse.click(at.x, at.y);
    await settled(t);
    pane = await paneNow(t);
    check(pane.device.checked === "false" && (await t.device.prompts()) === 2 && !(await t.device.waiting()), `a press on it changes nothing, and the browser is not asked again (${pane.device.checked}, ${await t.device.prompts()})`);
    await t.picture("settings-refused");

    // ---- loaded anew: refused is not "never asked" ----
    await t.again(t.me, s.counting - 1);
    list = await openList(t);
    if (!list) return check(false, "the list of alerts did not open");
    check(list.ask === null && list.switches === 0 && (await t.device.prompts()) === 0, `the page loaded anew: no switch at the top of the list, and the browser asks nothing (${list.order.slice(0, 2).join(" ")}, ${await t.device.prompts()})`);
}

// ---------------------------------------------------------------------------------------------------------
// A BROWSER WITH NO SUCH NOTIFICATIONS.
// ---------------------------------------------------------------------------------------------------------
export async function none(t) {
    const { check, sample: s } = t;
    const name = (app) => t.names[app];
    t.pressed = 0;
    const list = await openList(t);
    if (!list) return check(false, "the list of alerts did not open");
    check(list.ask === null && list.switches === 0 && same(list.order.slice(0, 2), ["h2", "row"]) && list.rows.length === s.rows.length, `a browser with no such notifications: NO SWITCH in the list of alerts, which lists its notices (${list.order.slice(0, 3).join(" ")})`);
    if (!(await closeList(t))) return check(false, "the list was not put away");
    await t.device.hide();
    const raised = (await oneMore(t)) ?? [];
    await t.device.show();
    check(raised.length === 0 && (await bellSays(t, "1")) === "1" && t.errors.length === 0, `a notice that comes out of sight is counted by the bell, and nothing goes wrong in the page (bell ${await bellCount(t)}; ${t.errors.join(" | ")})`);
    const pane = await toGeneral(t);
    if (!pane) return check(false, "Settings, General did not open");
    check(pane.device === null && same(pane.order, [`name: ${s.group}`, `frame: ${s.apps.join(" ")}`]), `in Settings, General: NO SWITCH Notifications; the apps' switches under their name (${pane.order.join(" | ").slice(0, 80)})`);
    check(pane.apps.length === s.apps.length && pane.apps.every((one) => one.checked === "true") && same(pane.apps.map((one) => one.name), s.apps.map(name)), `one switch for each app, on (${pane.apps.length})`);
    await t.picture("settings-none");
}

// ---------------------------------------------------------------------------------------------------------
// EVERY APP REFUSED HOME'S QUESTION AT FIRST (the page's `#badges-none`), in a browser the person allowed before. An app
// then says what it holds, as a plugin does once it has read the account's data, and after that one notice: what it
// says first is where Home starts from, and the notice after it is news.
// ---------------------------------------------------------------------------------------------------------
export async function unanswered(t) {
    const { check, sample: s } = t;
    const [first] = s.arrivals;
    t.pressed = 0;
    await t.device.hide();
    const raised = (await oneMore(t)) ?? [];
    await t.device.show();
    check(raised.length === 1 && same([raised[0].title, raised[0].body], [t.names[first.app], `${first.title}\n${first.text}`]), `an app that refused Home's question at first says what it holds and then a notice: the notice is raised, out of sight (${raisedSays(raised)})`);
}
