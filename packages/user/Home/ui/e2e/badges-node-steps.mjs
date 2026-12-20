// THE APPS' BADGES IN HOME ITSELF, ON A CHAIN, AS ONE PERSON MEETS THEM: the steps of badges-node.mjs. The page is
// Home's own, the apps are the network's, their client plugins answer, and the chain's time is what the node's blocks
// say. What is drawn is read by the readers the made-up page's walk reads it with (badges-steps.mjs: the icons, the
// bell, the list, the lines), so that the two walks look at the same things the same way.
//
// NOTHING HERE KNOWS AN APP. Each step is handed a ROW of the runner's table: the app, how the walk makes its count go
// up by one (`t.raise`), and the place its notice `id` opens (`row.place(id)`). ONE RAISE IS ONE MORE ON THE APP'S
// ICON AND ONE NOTICE MORE: that is what the steps expect of a row.
//
// A PRESS IS `t.press`: the runner hands in walk-lib's `press` (the thing is drawn, in the window, with nothing over
// it; anything else is a RED there). No press rule is written here. A long list is scrolled to the thing first, as a
// person scrolls. EVERY WAIT IS ON A CONDITION (`t.until`, walk-lib's): nothing waits on a clock.
//
// WHAT IS ASKED OF PLUGINS IS THE RUNNER'S NOTE (`t.asks`): each message the dock posts to the supervisor's frame on a
// channel of its own (`dock/<app>`), noted in that frame before the frame's own code runs. A question is
// { app, action: "open" | "call", method, view, at }.
//
// WHAT `t` IS:
//   page, engine, narrow     the person's window of Home; the browser's engine; whether the window is a phone's
//   me, number               the account that walks, and its NUMBER in digits (what a device keeps its marks under)
//   dock                     the dock's own account: the channel of Home's own plugin is its
//   sameAccount(a, b)        two spellings are one account where their numbers are one
//   check(ok, what)          one line, counted; the walk goes on
//   need(ok, what)           what the next lines stand on: where it is not so, the step ends there
//   until(what, ask, ms)     asked again until it answers something; not in `ms`: the step ends there
//   press(selector, what)    a press in Home's own page; pressed(): how many the person has made
//   cost(), costs(from)      what the person's browser pushed and asked of the passkey since `from`: { pushes, prompts }
//   home()                   what Home's page says it holds (window.__home): { account, role, active, badges, apps,
//                            read, names, off, written, routes, slots }; null: no page of Home's is up
//   arrive()                 Home's address with nobody signed in; its words for where the tab is then
//   firstStay()              { asks, heads } of the first page of Home's, from its load to the next page of Home's
//                            (null: there was no next)
//   reloaded(), up()         the browser's reload, to where the new page's own code starts; Home up as the account
//   reload()                 both
//   loads()                  how many times a page of Home's was loaded
//   mark(), asks(from)       a place in the note of the dock's questions; the questions from there on
//   events(from), states(from)   the events the supervisor's frame told Home's page of from there on ({ app, name,
//                            at }), and what each host said of itself ({ app, status, session, user, at })
//   answers(from, app, method)   what the app's plugin answered to each such call of the dock's from there on:
//                            { ok, said } (the answer's first letters, or why it was refused)
//   told(from)               everything noted from there on, in the order it came (loads, questions, answers,
//                            events with their first words, hosts' states)
//   issue, openLine(what)    the issue a line is OPEN under on head; such a line as it was found: printed in full
//                            with "OPEN (issue N)", counted apart from what passed and what failed
//   pageNotes()              everything noted of the page that is up now, its load first: the questions, the events,
//                            and what each host said of itself ({ kind: "state", app, status, session, at })
//   sinceLoad()              the questions of the page that is up now
//   heads()                  how many times Home's own page asked the node for its head (GET /common/tapos/head)
//   chainTime()              the head's time, in seconds, by a request of the walk's own (not this browser's)
//   goHome(), open(app)      the home screen in front; an app opened by its icon (walk-lib's)
//   settings(), leaveSettings()   Settings at "General", from the account's menu; back to where the person was
//   raise(row, account?)     the row's way: one more for the account (the person, where none is named)
//   raised(row, account?)    the raises made so far, the oldest first: each { from, to }, the chain's times around it
//   role                     { account, enter(), leave() }: an account the person acts as, made by the runner
//   device                   PLAYED (no headless browser has a notification of the system to press, nor a window to
//                            hide): raised(), press(n), hide(), show(), forward(); and the device's clock:
//                            clockAhead(ms) from the next load on, clockOff() how far the page's is ahead
//   picture(name)
import { atRest, bellNow, fuelLines, iconsNow, isOpen, listNow, putAway, titleLine } from "./badges-steps.mjs";

const same = (a, b) => JSON.stringify(a) === JSON.stringify(b);
const BELL = "#alerts";
const rowOf = (app, id) => `#panel-alerts [data-alert-app="${app}"][data-alert-id="${id}"]`;
/** The two questions of the common form: Home's own plugin is asked the chain's time, an app's its badge. */
const TIME = "chain_time";
const BADGE = "badge";
const BADGE_CHANGED = "badge_changed";
/** The event by which Home's own plugin says each later time. */
const TIME_CHANGED = "chain_time_changed";
/** Where a device keeps what the person has seen (Home's README, decision 47). */
const MARKS_KEY = "home.badges.v1";
/** The one sign Home has for "no network": its tip. */
const NO_NETWORK = "No network";
const [MINUTE, HOUR, DAY] = [60, 3600, 86400];
/**
 * A BLOCK IS A SECOND on the walk's chain; the time is held to be known within this long of the question (the socket's
 * own start is in it). A figure to set when the walk has been run: it never was.
 */
const KNOWN_WITHIN_MS = 4000;

/** HOW LONG AGO, as the list says it: "now" under a minute, then whole minutes, hours, days. (The rule as a person reads it, written here: not read from the page's code.) */
export const agoSaid = (seconds) => (!(seconds >= MINUTE) ? "now" : seconds < HOUR ? `${Math.floor(seconds / MINUTE)}m` : seconds < DAY ? `${Math.floor(seconds / HOUR)}h` : `${Math.floor(seconds / DAY)}d`);
/**
 * What the list may say of a notice made between `from` and `to` (the chain's times the walk read around it) when the
 * walk reads the head's time as `head`: Home's own word of the time is a block or two beside the walk's reading.
 */
const SLACK = 3;
const agoMay = (head, { from, to }) => [...new Set([agoSaid(head - SLACK - to), agoSaid(head + SLACK - from)])];
/** What a notice says a minute later. */
const nextAgo = (said) => (said === "now" ? "1m" : /^\d+m$/.test(said) ? `${Number(said.slice(0, -1)) + 1}m` : null);

/** A place inside an app, as its page says it: the place itself, or something under it. */
const atPlace = (route, place) => typeof route === "string" && (route === place || ["/", "?", "#"].some((next) => route.startsWith(`${place}${next}`)));
const isCall = (method) => (one) => one.action === "call" && one.method === method;
/** How many times each app was asked `method`. */
const timesAsked = (asks, method) => {
    const times = {};
    for (const one of asks.filter(isCall(method))) times[one.app] = (times[one.app] ?? 0) + 1;
    return times;
};
const saysTimes = (times) => Object.entries(times).map(([app, n]) => `${app} ${n}`).join(", ") || "nobody";
/** The apps Home follows now: the account's, without those whose switch is off. */
const followedOf = (home) => home.apps.filter((app) => !home.off.includes(app));
const onceEach = (times, apps) => same(Object.keys(times).sort(), [...apps].sort()) && Object.values(times).every((n) => n === 1);
/** Whether it came to be so in `ms` (waited on the condition). */
const comes = (t, what, ask, ms = 20000) => t.until(what, ask, ms).then(() => true, () => false); // prettier-ignore

const iconOf = async (t, app) => (await iconsNow(t)).find((one) => one.key === app) ?? null;
/** The number on the app's icon; null: it has none. */
const countOf = async (t, app) => (await iconOf(t, app))?.count ?? null;
/** The bell's number; null: the bell has none; undefined: no bell is drawn. */
const bellCount = async (t) => {
    const bell = await bellNow(t);
    return bell && bell.box.width > 0 ? bell.count : undefined;
};
/** The bell is pressed and its list has come down: the list as it is drawn. */
const openList = async (t) => {
    await t.press(BELL, "the bell");
    t.need(await atRest(t), "the bell's list did not come down");
    return listNow(t);
};
const closeList = async (t) => {
    if (!(await isOpen(t))) return;
    await t.press(BELL, "the bell, to put its list away");
    t.need(await putAway(t), "the bell did not put its own list away");
};
const agoOf = (t, row) => t.page.evaluate((selector) => document.querySelector(`${selector} .alert-ago`)?.textContent ?? null, rowOf(row.app, row.id));
/** The icon the walk reads a count on is where a person sees it: on the page of the home screen that is in front. */
const iconInFront = async (t, row, name) => {
    const icon = await iconOf(t, row.app);
    t.need(icon && icon.inFront, `${name} has no icon on the page of the home screen that is in front: the walk reads its count where a person sees it`);
    return icon;
};
/** The page that is up now: once each app Home follows was asked, what was asked. */
const askedHere = async (t, from) => {
    const home = await t.home();
    const followed = followedOf(home);
    const now = () => (from === undefined ? t.sinceLoad() : t.asks(from));
    await comes(t, `each of the ${followed.length} apps Home follows to be asked "${BADGE}"`, async () => followed.every((app) => timesAsked(now(), BADGE)[app] >= 1), 30000);
    return { home, followed, asks: now(), badge: timesAsked(now(), BADGE) };
};

// ---------------------------------------------------------------------------------------------------------
// 1. NOBODY IS SIGNED IN: nothing is asked.
// ---------------------------------------------------------------------------------------------------------
export async function signedOut(t) {
    const { check } = t;
    const where = await t.arrive();
    const put = t.asks(0).filter((one) => isCall(TIME)(one) || isCall(BADGE)(one));
    check(put.length === 0, `1. with nobody signed in (${where}) the dock asks no plugin for the chain's time and no app for a badge${put.length ? `: NOT ${put.map((one) => `${one.app} ${one.method}`).join(", ")}` : ""}`);
    check(t.heads() === 0, `1. and Home's own page asks the node for no head (${t.heads()} requests)`);
    const home = await t.home();
    if (!home) return;
    const bell = await bellNow(t);
    check(home.badges.as === null && home.badges.known === false && Object.keys(home.badges.counts).length === 0 && home.badges.unseen === 0 && (!bell || bell.box.width === 0), `1. Home follows nobody's badges and draws no bell (${JSON.stringify(home.badges)}; the bell: ${bell ? Math.round(bell.box.width) : "none"})`);
}
/**
 * 1, AT ITS END: the page that stood with nobody signed in is gone (the tab went on to the sign-up, and a page of
 * Home's was loaded after it). Whatever it asked while it stood is noted by now: nothing waited for it on a clock.
 */
export function leftSignedOut(t) {
    const stay = t.firstStay();
    t.need(stay, "no second page of Home's was loaded: what the first asked while it stood cannot be told");
    const put = stay.asks.filter((one) => isCall(TIME)(one) || isCall(BADGE)(one));
    t.check(put.length === 0 && stay.heads === 0, `1. for as long as that page stood, until the sign-up took the tab, the dock asked no plugin for the chain's time, no app for a badge${put.length ? ` (NOT ${put.map((one) => `${one.app} ${one.method}`).join(", ")})` : ""}, and the node for no head (${stay.heads})`);
}

// ---------------------------------------------------------------------------------------------------------
// 2, 3. SIGNED IN, THE PAGE LOADED ANEW: Home's own plugin is asked the chain's time ONCE EACH TIME HOME'S HOST SAYS
// IT IS LIVE and at nothing else (on a chain the host was found to say "starting, live" twice at a load: so twice), the
// time is known within a block, and only then each of the account's apps whose switch is on is asked `badge`, ONCE,
// each as its own view.
// (That the head is followed by ONE subscription is not to be seen from a page: the supervisor's host keeps its socket
// in a worker of its own. Home's client plugin's own tests hold that.)
// ---------------------------------------------------------------------------------------------------------
export async function askedOnce(t) {
    const { check } = t;
    const from = t.mark();
    await t.reloaded();
    // (Where it never comes to know it, the line says what Home's own plugin answered when it was asked: for whoever reads it.)
    if (!(await comes(t, "Home to know the chain's time", async () => (await t.home())?.badges.known === true, 60000))) {
        const asked = t.asks(from).filter((one) => one.app === t.dock && isCall(TIME)(one)).length;
        const answered = t.answers(from, t.dock, TIME).map((one) => (one.ok ? one.said.slice(0, 120) : `refused: ${one.said.slice(0, 300)}`));
        t.need(false, `Home to know the chain's time: not in 60 s. Its own plugin was asked "${TIME}" ${asked} time${asked === 1 ? "" : "s"} and answered: ${answered.join(" | ") || "nothing"}. On the dock's own channel since the reload: ${channelSaid(t, from, t.dock)}`);
    }
    const knownAt = Date.now();
    await t.up();
    const { home, followed, asks, badge } = await askedHere(t);
    const time = asks.filter((one) => one.app === t.dock && isCall(TIME)(one));
    // (What passed on the dock's own channel, in order, each with its time since the load: said in the check's line.)
    const notes = t.pageNotes();
    const own = notes.filter((one) => one.app === t.dock && (one.kind === "state" || one.action === "open" || isCall(TIME)(one)));
    const said = own.map((one) => `${one.at - notes[0].at} ms ${one.kind === "state" ? `the host says "${one.status}"${one.session === null ? "" : ` (session ${one.session})`}` : one.action === "open" ? "the channel is opened" : `asked ${TIME}`}`);
    // (ONCE EACH TIME HOME'S HOST SAYS IT IS LIVE, AND AT NOTHING ELSE: each question follows a "live" that came after
    // the host said something else, and each such "live" is followed by one question.)
    let [lives, owed, beside, last] = [0, 0, 0, null];
    for (const one of own) {
        if (one.kind === "state") {
            if (one.status === "live" && last !== "live") [lives, owed] = [lives + 1, owed + 1];
            last = one.status;
        } else if (isCall(TIME)(one)) owed > 0 ? owed-- : beside++;
    }
    check(lives >= 1 && time.length === lives && owed === 0 && beside === 0, `2. signed in, Home's own plugin is asked the chain's time once each time Home's host says it is live, and at nothing else (asked ${time.length} times; the host said "live" ${lives} times; on the dock's own channel: ${said.join("; ")})`);
    check(time.length >= 1 && knownAt - time[0].at <= KNOWN_WITHIN_MS, `2. the time is known within a block of the question (${time.length ? `${knownAt - time[0].at} ms` : "never asked"}; held to ${KNOWN_WITHIN_MS} ms)`);
    check(home.badges.as !== null && t.sameAccount(home.badges.as, t.me), `2. the badges Home follows are the account's own (it says ${home.badges.as})`);
    check(followed.length > 0 && onceEach(badge, followed), `3. each of the account's ${followed.length} apps whose switch is on was asked "${BADGE}" exactly once (${saysTimes(badge)})`);
    const strangers = followed.filter((app) => !asks.some((one) => one.action === "open" && one.app === app && one.view === app));
    check(strangers.length === 0, `3. each on a channel the dock opened as that app's own view${strangers.length ? `: NOT ${strangers.join(", ")}` : ""}`);
    const [clock, first] = [asks.findIndex(isCall(TIME)), asks.findIndex(isCall(BADGE))];
    check(clock !== -1 && (first === -1 || clock < first), `3. no app was asked before the chain's time was asked for (the time is question ${clock + 1} of this page, the first badge question ${first + 1})`);
    check(t.heads() === 0, `3. a node that tells the page of its blocks is asked for no head by Home's page (${t.heads()} requests)`);
    return `${followed.length} apps asked, once each`;
}

// ---------------------------------------------------------------------------------------------------------
// 4. COUNTS CHANGE WITH NO RELOAD: one more for the account is one more on the icon and one more by the bell, while
// the page stays the page it was and asks nobody anything for it.
// ---------------------------------------------------------------------------------------------------------
export async function counted(t, row) {
    const { check } = t;
    const name = t.names[row.app] ?? row.app;
    await t.goHome();
    const icon = await iconInFront(t, row, name);
    const was = { count: Number(icon.count ?? 0), bell: Number((await bellCount(t)) ?? 0), loads: t.loads(), mark: t.mark(), heads: t.heads() };
    for (const n of [1, 2]) {
        await t.raise(row);
        const [count, bell] = [String(was.count + n), String(was.bell + n)];
        check(await comes(t, `the icon of ${name} to say ${count}`, async () => (await countOf(t, row.app)) === count), `4. one more for the account: the icon of ${name} says ${count} (it says ${(await countOf(t, row.app)) ?? "nothing"})`);
        check(await comes(t, `the bell to say ${bell}`, async () => (await bellCount(t)) === bell), `4. and the bell says ${bell} (it says ${(await bellCount(t)) ?? "nothing"})`);
    }
    const since = timesAsked(t.asks(was.mark), BADGE);
    check(t.loads() === was.loads && Object.keys(since).length === 0 && t.heads() === was.heads, `4. both came by themselves: the page was not loaded again (${t.loads() - was.loads} loads), no app was asked again (${saysTimes(since)}), no head was read (${t.heads() - was.heads})`);
    await t.picture("counts");
    return `${name}: ${was.count} to ${was.count + 2}; the bell ${was.bell} to ${was.bell + 2}`;
}

// ---------------------------------------------------------------------------------------------------------
// 5. "AGO" FOLLOWS THE CHAIN'S TIME. On a node of this machine the chain's time and the device's are the same clock,
// and a list that read the device's would pass: so THE DEVICE'S CLOCK IS PUT A DAY AHEAD in Home's page (from a load
// on), and the list must go on saying "now" and "1m", not "1d". And a notice grows a minute older BY ITSELF, with the
// list open: no press, no reload, nobody asked.
// (A NOTICE HELD BACK until its block is not staged here: on a node the page is a block behind at most. The reader's
// own tests and the made-up page's walk hold it.)
// ---------------------------------------------------------------------------------------------------------
export async function ago(t, row) {
    const { check } = t;
    const name = t.names[row.app] ?? row.app;
    const made = t.raised(row);
    await t.device.clockAhead(DAY * 1000);
    await t.reload();
    await t.goHome();
    const off = await t.device.clockOff();
    t.need(off > 23 * HOUR * 1000, `the walk could not put the device's clock a day ahead in Home's page (it is ${Math.round(off / 1000)} s ahead)`);
    const unseen = String(made.length);
    check(await comes(t, `the bell to say ${unseen} again`, async () => (await bellCount(t)) === unseen), `5. loaded anew before the list was ever opened, the bell says ${unseen} again (it says ${(await bellCount(t)) ?? "nothing"})`);
    const list = await openList(t);
    const rows = list.rows.filter((one) => one.app === row.app);
    t.need(rows.length === made.length, `the list has ${rows.length} notices of ${name}, not the ${made.length} the walk made`);
    const head = await t.chainTime();
    // (The newest first: the list's order.)
    const pairs = rows.map((one, i) => ({ row: one, made: made[made.length - 1 - i] }));
    const wrong = pairs.filter((pair) => !agoMay(head, pair.made).includes(pair.row.ago));
    check(wrong.length === 0, `5. with the device's clock a day ahead, each notice says how long ago it is by the CHAIN'S time (${pairs.map((pair) => `"${pair.row.ago}", ${head - pair.made.to} s after it`).join("; ")})`);
    const oldest = pairs.at(-1);
    const next = nextAgo(oldest.row.ago);
    t.need(next, `the oldest notice says "${oldest.row.ago}": the walk waits for a minute more of a notice that is minutes old at the most`);
    const from = { loads: t.loads(), mark: t.mark(), pressed: t.pressed() };
    const turned = await comes(t, `the oldest notice of ${name} to say ${next}`, async () => (await agoOf(t, oldest.row)) === next, 100000);
    const then = await t.chainTime();
    const since = timesAsked(t.asks(from.mark), BADGE);
    // (What Home's page was told meanwhile, for whoever reads a failure: the times its own plugin said by itself.)
    const told = t.events(from.mark).filter((one) => one.app === t.dock && one.name === TIME_CHANGED).length;
    const hostSaid = t.states(from.mark).filter((one) => one.app === t.dock).map((one) => `"${one.status}"`);
    check(turned && agoMay(then, oldest.made).includes(next), `5. the oldest notice says "${next}" when the chain is a minute further (it says "${await agoOf(t, oldest.row)}", ${then - oldest.made.to} s after it; meanwhile Home's plugin said a later time to the page ${told} times, and Home's host said of itself: ${hostSaid.join(", ") || "nothing"})`);
    check(t.loads() === from.loads && t.pressed() === from.pressed && Object.keys(since).length === 0 && (await isOpen(t)), `5. by itself, in the list as it stood open: nothing was pressed (${t.pressed() - from.pressed}), nothing loaded again, no app asked again (${saysTimes(since)})`);
    await t.picture("ago");
    return `"${oldest.row.ago}" to "${next}", the device's clock ${Math.round(off / HOUR / 1000)} h ahead`;
}

// ---------------------------------------------------------------------------------------------------------
// 6. OPENING THE LIST CLEARS THE BELL'S NUMBER, and it stays cleared after a reload: what was seen is kept on the
// device under the account's NUMBER (two spellings of one account are one), and a notice that comes after it is the
// only one counted. (The list is open: step 5 left it so.)
// ---------------------------------------------------------------------------------------------------------
export async function seen(t, row) {
    const { check } = t;
    const name = t.names[row.app] ?? row.app;
    t.need(await isOpen(t), "the bell's list is not open: this step begins where the one before left it");
    check((await bellCount(t)) === null, `6. with its list open the bell has no number (it says ${(await bellCount(t)) ?? "nothing"})`);
    await closeList(t);
    const count = await countOf(t, row.app);
    await t.reload();
    await t.goHome();
    // (The app has answered again: its icon says its count. What the bell says is then of what the app said.)
    t.need(await comes(t, `the icon of ${name} to say ${count} again`, async () => (await countOf(t, row.app)) === count), `after the reload the icon of ${name} does not say ${count} again`);
    check((await bellCount(t)) === null, `6. loaded anew, the bell still has no number: the notices were seen (it says ${(await bellCount(t)) ?? "nothing"})`);
    const kept = await t.page.evaluate((key) => localStorage.getItem(key), MARKS_KEY);
    let accounts = [];
    try {
        accounts = Object.values(JSON.parse(kept ?? "{}")).flatMap((ofChain) => Object.entries(ofChain));
    } catch {
        // (Nothing readable is kept: the check below says so.)
    }
    const mine = accounts.filter(([account, marks]) => account === t.number && marks?.[row.app]?.seen !== undefined);
    check(mine.length === 1 && accounts.every(([account]) => /^\d+$/.test(account)), `6. what was seen is kept on the device under the account's NUMBER, ${t.number} (kept under: ${accounts.map(([account]) => account).join(", ") || "nothing"})`);
    await t.raise(row);
    check(await comes(t, "the bell to say 1", async () => (await bellCount(t)) === "1"), `6. one notice more: the bell counts that one alone (it says ${(await bellCount(t)) ?? "nothing"})`);
    const list = await openList(t);
    const rows = list.rows.filter((one) => one.app === row.app);
    const made = t.raised(row);
    check(rows.length === made.length && same(rows.map((one) => one.marked), rows.map((_, i) => i === 0)), `6. the list has the ${made.length} notices of ${name}, the newest alone marked as new (${rows.map((one) => (one.marked ? "new" : "seen")).join(", ")})`); // prettier-ignore
    await closeList(t);
    return `kept under ${t.number}`;
}

// ---------------------------------------------------------------------------------------------------------
// 7. A PRESS ON A ROW SHOWS THE APP AT THE NOTICE'S PLACE: the bell and the row, two presses, nothing asked.
// ---------------------------------------------------------------------------------------------------------
export async function placed(t, row) {
    const { check } = t;
    const name = t.names[row.app] ?? row.app;
    await t.goHome();
    const from = { cost: t.cost(), pressed: t.pressed() };
    const list = await openList(t);
    const first = list.rows.find((one) => one.app === row.app);
    t.need(first, `the list has no notice of ${name}`);
    const place = row.place(first.id);
    await t.press(rowOf(first.app, first.id), `the list: the newest notice of ${name}`);
    const there = await comes(t, `${name} in front at ${place}`, async () => {
        const home = await t.home();
        return home?.active === row.app && atPlace(home.routes[row.app], place) && home.slots[row.app]?.greeted === true && home.slots[row.app]?.cover === "";
    });
    const home = await t.home();
    check(there, `7. a press on the notice shows ${name} at ${place}, its page come up (in front: ${home?.active ?? "the home screen"}; its page says it is at ${home?.routes?.[row.app] ?? "no place"})`);
    check(await putAway(t), "7. and the list is put away by that press");
    const cost = await t.costs(from.cost);
    check(t.pressed() - from.pressed === 2 && cost.pushes === 0 && cost.prompts === 0, `7. the way there is the bell and the row: ${t.pressed() - from.pressed} presses, ${cost.pushes} transactions, ${cost.prompts} prompts of the passkey`);
    await t.picture("place");
    return `${name} at ${home?.routes?.[row.app]}`;
}

// ---------------------------------------------------------------------------------------------------------
// 8. THE APP'S SWITCH ("Badges and alerts", in Settings): off, the icon has no number, the list has no notice of it,
// and after a reload that app is NOT ASKED (the others are, once each). On again: asked once, with no reload.
// ---------------------------------------------------------------------------------------------------------
export async function switchedOff(t, row) {
    const { check } = t;
    const name = t.names[row.app] ?? row.app;
    const toggle = `#settings [data-do="badge-switch"][data-app="${row.app}"]`;
    const isOn = () => t.page.evaluate((selector) => document.querySelector(selector)?.getAttribute("aria-checked") ?? null, toggle);
    const turn = async (on) => {
        await t.settings();
        await t.page.locator(toggle).scrollIntoViewIfNeeded({ timeout: 20000 });
        t.need((await isOn()) === String(!on), `the switch of ${name} is not ${on ? "off" : "on"} in Settings (aria-checked: ${await isOn()})`);
        await t.press(toggle, `Settings, "Badges and alerts": the switch of ${name}`);
        t.need(await comes(t, `the switch of ${name} to be ${on ? "on" : "off"}`, async () => (await isOn()) === String(on)), `the press did not turn the switch of ${name} ${on ? "on" : "off"}`);
        // (The switch is one of the account's settings: its file is written before the walk goes on, so that what the
        // write pushes is counted here and not in the step after.)
        t.need(await comes(t, "the account's settings to be written", async () => (await t.home())?.written === true, 60000), `the account's settings were not written after the switch of ${name} was turned`);
        await t.leaveSettings();
        await t.goHome();
    };
    await t.goHome();
    const count = await countOf(t, row.app);
    t.need(count !== null, `the icon of ${name} has no number before its switch is turned: there is nothing to see go`);
    const from = t.cost();
    await turn(false);
    check(await comes(t, `the icon of ${name} to have no number`, async () => (await countOf(t, row.app)) === null), `8. its switch off, the icon of ${name} has no number (it says ${(await countOf(t, row.app)) ?? "nothing"})`);
    if ((await bellCount(t)) === undefined) check(true, "8. and no bell is drawn: no other app says a notice");
    else {
        const list = await openList(t);
        check(!list.rows.some((one) => one.app === row.app), `8. and the list has no notice of ${name} (${list.rows.filter((one) => one.app === row.app).length})`);
        await closeList(t);
    }
    await t.reload();
    await t.goHome();
    const after = await askedHere(t);
    check(!after.followed.includes(row.app) && after.badge[row.app] === undefined && onceEach(after.badge, after.followed), `8. loaded anew, ${name} is not asked "${BADGE}"; each other app is, once (${saysTimes(after.badge)})`);
    check((await countOf(t, row.app)) === null, `8. and its icon has no number (it says ${(await countOf(t, row.app)) ?? "nothing"})`);
    const [mark, loads] = [t.mark(), t.loads()];
    await turn(true);
    check(await comes(t, `the icon of ${name} to say ${count} again`, async () => (await countOf(t, row.app)) === count), `8. its switch on again, the icon of ${name} says ${count} again (it says ${(await countOf(t, row.app)) ?? "nothing"})`);
    const again = timesAsked(t.asks(mark), BADGE);
    check(same(again, { [row.app]: 1 }) && t.loads() === loads, `8. for which ${name} alone was asked, once, with no reload (${saysTimes(again)}; ${t.loads() - loads} loads)`);
    const cost = await t.costs(from);
    check(cost.prompts === 0, `8. the switch asked nothing of the passkey (${cost.prompts} prompts; ${cost.pushes} transactions pushed)`);
    return `off and on again; ${cost.pushes} transactions pushed`;
}

// ---------------------------------------------------------------------------------------------------------
// 9. ANOTHER ACCOUNT IN USE: an account the person acts as (`t.role`). In it nothing of the person's own is shown,
// each of ITS apps is asked as that account, and what waits for IT is counted; back as the person, the person's own
// again and nothing of the role's.
// HOW OFTEN AN APP IS ASKED THERE, as it was found on a chain: once at the switch (its host may not have turned to
// the account yet: such an answer is the person's, and Home drops it), and once for each session of its host after
// that. So: asked AFTER its host said it runs as that account, and no more often than one more than its host's
// sessions.
// WHOSE HALF "one more for the account" IS: Home shows what the app's plugin says. Where the plugin SAID the count (an
// answer with it, or `badge_changed`) and the icon has none, that is Home's and a failure here. Where the plugin,
// asked as the account, answers none and says no change, there is nothing Home could show: that line is OPEN under
// the runner's issue (`t.openLine`, `t.issue`), printed with what the plugin said and counted apart; and where it HOLDS
// while it is held as open, that is a failure ("no longer open"), so that the mark is taken away the day it is mended.
// (ANOTHER PERSON SIGNING IN ON THE SAME DEVICE is not walked: walk-lib's sign-up holds that the device has one
// passkey. The made-up page's walk holds that case.)
// ---------------------------------------------------------------------------------------------------------
/** What came on the dock's channel to `app` from `from` on, in the order it came, each with the ms since the first: for whoever reads the run. */
const channelSaid = (t, from, app) => {
    const all = t.told(from).filter((one) => one.app === app);
    const short = (words) => (words.length > 90 ? `${words.slice(0, 90)}…` : words);
    const one = (said) =>
        said.kind === "state"
            ? `its host: "${said.status}" as ${said.user ?? "nobody named"} (session ${said.session ?? "none"})`
            : said.kind === "ask"
              ? said.action === "call" ? `asked "${said.method}" (${said.id})` : "the channel is opened" // prettier-ignore
              : said.kind === "reply"
                ? `answer (${said.id}): ${said.ok ? short(said.said) : `refused: ${short(said.said)}`}`
                : `it says "${said.name}"`;
    const seen = new Set();
    const once = (said) => {
        if (said.kind !== "event") return one(said);
        if (seen.has(`${said.name} ${said.said}`)) return `it says "${said.name}" again, the same`;
        seen.add(`${said.name} ${said.said}`);
        return `it says "${said.name}"${said.said ? `: ${said.said}` : ""}`;
    };
    return all.map((said) => `${said.at - all[0].at} ms ${once(said)}`).join("; ") || "nothing";
};
/** The count an answer to `badge` begins with; null: it says none that can be read. */
const countSaid = (answer) => (answer.ok ? Number(/^\{"count":(\d+)/.exec(answer.said)?.[1] ?? NaN) : NaN);
export async function inRole(t, row) {
    const { check, role } = t;
    const name = t.names[row.app] ?? row.app;
    await t.goHome();
    const mine = { count: await countOf(t, row.app), made: t.raised(row).length };
    const mark = t.mark();
    await role.enter();
    await t.until(`Home to follow the badges of ${role.account}`, async () => {
        const home = await t.home();
        return home?.read === true && home.badges.known === true && home.badges.as !== null && t.sameAccount(home.badges.as, role.account);
    });
    await t.goHome();
    const followed = followedOf(await t.home());
    /** Of one app since the switch: how often it was asked, how many sessions its host said, and whether its last question came after its host said it runs as the account. */
    const askedAs = (app) => {
        const all = t.told(mark).filter((one) => one.app === app);
        const states = all.filter((one) => one.kind === "state");
        const asks = all.filter((one) => one.kind === "ask" && isCall(BADGE)(one));
        const turned = states.find((one) => one.user !== null && t.sameAccount(one.user, role.account));
        // (A host that is "starting" on no session yet says 0: that is no session of it.)
        // (And what its plugin answered to the last of them: for whoever reads the run.)
        const last = asks.at(-1);
        const answer = last && all.find((one) => one.kind === "reply" && one.id === last.id && one.at >= last.at);
        const answered = !answer ? "no answer" : answer.ok ? `answered ${answer.said.slice(0, 60)}` : `refused: ${answer.said.slice(0, 100)}`;
        return { asks: asks.length, sessions: new Set(states.map((one) => one.session).filter((session) => session)).size, after: !!turned && asks.some((one) => one.at >= turned.at), answered };
    };
    await comes(t, `each of the ${followed.length} apps of ${role.account} to be asked "${BADGE}" once its host runs as that account`, async () => followed.every((app) => askedAs(app).after), 30000);
    await iconInFront(t, row, name);
    const bell = await bellCount(t);
    check((await countOf(t, row.app)) === null && (bell === undefined || bell === null), `9. nothing of the person's is shown there: the icon of ${name} has no number (${(await countOf(t, row.app)) ?? "none"}), the bell none (${bell ?? "none"})`);
    const raisedAt = t.mark();
    await t.raise(row, role.account);
    const came = await comes(t, `the icon of ${name} to say 1`, async () => (await countOf(t, row.app)) === "1");
    // (How often each app was asked in the account, now that its hosts have had the time to settle.)
    const times = followed.map((app) => ({ app, ...askedAs(app) }));
    check(
        followed.length > 0 && times.every((one) => one.after && one.asks <= one.sessions + 1),
        `9. as ${role.account}, each of ITS ${followed.length} apps is asked "${BADGE}" once its host runs as that account, and no more often than once at the switch and once for each session of its host (${times.map((one) => `${one.app} ${one.asks}, ${one.sessions} session${one.sessions === 1 ? "" : "s"}${one.after ? "" : ", NOT as the account"}, ${one.answered}`).join("; ")})`,
    );
    if (came) {
        // (The line is held as OPEN on head, by the runner's mark: where it holds, that mark is to be taken away.)
        check(false, `9. NO LONGER OPEN (issue ${t.issue}): one more for ${role.account} is counted, the icon of ${name} says 1; this walk still holds that line as open`);
        check(await comes(t, "the bell to say 1", async () => (await bellCount(t)) === "1"), `9. and the bell says 1 (it says ${(await bellCount(t)) ?? "nothing"})`);
    } else {
        // (WHOSE HALF. What the app's plugin said to the dock after the raise: a count in an answer, or a change by itself.)
        const answered = t.answers(raisedAt, row.app, BADGE).some((one) => countSaid(one) >= 1);
        const changed = t.told(raisedAt).some((one) => one.kind === "event" && one.app === row.app && one.name === BADGE_CHANGED);
        const said = `on the dock's channel to ${name} since the switch: ${channelSaid(t, mark, row.app)}`;
        if (answered || changed) check(false, `9. one more for ${role.account}: the icon of ${name} says 1 (it says ${(await countOf(t, row.app)) ?? "nothing"}, though its plugin said the count; Home holds ${JSON.stringify((await t.home())?.badges)}; ${said})`);
        else {
            // (The account is left and entered again, so that the app is asked anew now that it waits.)
            const again = t.mark();
            await role.leave();
            await role.enter();
            await t.goHome();
            await comes(t, `${name} to be asked "${BADGE}" anew as ${role.account}`, async () => {
                const all = t.told(again).filter((one) => one.app === row.app);
                const turned = all.find((one) => one.kind === "state" && one.user !== null && t.sameAccount(one.user, role.account));
                return !!turned && t.answers(again, row.app, BADGE).length > 0 && all.some((one) => one.kind === "reply" && one.at >= turned.at);
            });
            const anew = t.answers(again, row.app, BADGE);
            const shows = await comes(t, `the icon of ${name} to say 1`, async () => (await countOf(t, row.app)) === "1", 5000);
            if (shows) check(false, `9. one more for ${role.account} is shown only once the account is entered again: the icon of ${name} says 1 then, and its plugin said no "${BADGE_CHANGED}" when it came (${said})`);
            else t.openLine(`9. one more for ${role.account}: the icon of ${name} says 1 (it says nothing, and it is not Home's to count: asked as that account, the plugin of ${name} says none and said no "${BADGE_CHANGED}" after it). ${said}. Left and entered again, asked anew, it answered: ${anew.map((one) => (one.ok ? one.said.slice(0, 60) : `refused: ${one.said.slice(0, 60)}`)).join(" | ") || "nothing"}`);
        }
    }
    await t.picture("role");
    await role.leave();
    await t.until("Home to follow the person's own badges again", async () => {
        const home = await t.home();
        return home?.read === true && home.badges.known === true && home.badges.as !== null && t.sameAccount(home.badges.as, t.me);
    });
    await t.goHome();
    check(await comes(t, `the icon of ${name} to say ${mine.count} again`, async () => (await countOf(t, row.app)) === mine.count), `9. back as the person, the icon of ${name} says ${mine.count ?? "nothing"} again (it says ${(await countOf(t, row.app)) ?? "nothing"})`);
    const list = await openList(t);
    const rows = list.rows.filter((one) => one.app === row.app);
    check(rows.length === mine.made, `9. and the list has the person's ${mine.made} notices of ${name}, not the role's (${rows.length})`);
    await closeList(t);
    return came ? `as ${role.account} and back` : `as ${role.account} and back; what waits for ${role.account} was not counted (see the lines above)`;
}

// ---------------------------------------------------------------------------------------------------------
// 10. A NOTIFICATION OF THE SYSTEM: nothing is raised while Home's window is in sight; out of sight, a new notice is
// raised once, under the app's name; a press on it brings the window forward and opens the notice's place.
// (The browser's `Notification` and whether the window is in sight are PLAYED in both engines: `t.device`.)
// ---------------------------------------------------------------------------------------------------------
export async function notified(t, row) {
    const { check } = t;
    const name = t.names[row.app] ?? row.app;
    await t.goHome();
    const bell = Number((await bellCount(t)) ?? 0);
    await t.raise(row);
    t.need(await comes(t, `the bell to say ${bell + 1}`, async () => (await bellCount(t)) === String(bell + 1)), `the bell does not say ${bell + 1} after one more notice`);
    const inSight = await t.device.raised();
    check(inSight.length === 0, `10. with Home's window in sight a new notice is counted by the bell and nothing is raised (${inSight.length} raised)`);
    const forward = await t.device.forward();
    await t.device.hide();
    await t.raise(row);
    check(await comes(t, "a notification to be raised", async () => (await t.device.raised()).length === 1, 30000), `10. with the window out of sight, one more notice raises one notification (${(await t.device.raised()).length} raised)`);
    const one = (await t.device.raised())[0];
    t.need(one, "no notification was raised: there is none to press");
    // (Home's tag for it: the account's number, the app, the notice's id.)
    const tagged = new RegExp(`^badge ${t.number} ${row.app} (\\d+)$`).exec(String(one.tag));
    check(one.title === name && !!tagged, `10. it is titled with the app's name as Home has it, "${name}", and tagged with the account's number, the app and the notice (title "${one.title}", tag "${one.tag}")`);
    t.need(tagged, "the notification's tag names no notice: the place its press should open is not known");
    const place = row.place(tagged[1]);
    const from = t.cost();
    await t.device.press(0);
    await t.device.show();
    const there = await comes(t, `${name} in front at ${place}`, async () => {
        const home = await t.home();
        return home?.active === row.app && atPlace(home.routes[row.app], place);
    });
    const home = await t.home();
    const cost = await t.costs(from);
    check(there && (await t.device.forward()) === forward + 1, `10. a press on it brings Home's window forward and shows ${name} at ${place} (in front: ${home?.active ?? "the home screen"}, at ${home?.routes?.[row.app] ?? "no place"}; brought forward ${(await t.device.forward()) - forward} times)`);
    check(cost.pushes === 0 && cost.prompts === 0, `10. for which nothing is pushed and nothing asked of the passkey (${cost.pushes}, ${cost.prompts})`);
    return `"${one.title}" raised once, pressed`;
}

// ---------------------------------------------------------------------------------------------------------
// 11. A NODE AT ITS LIMIT (the runner is told so: the chain's node has no place for this browser's socket). What Home
// shows is brought up to date AT A MOMENT only (the list opened, an app opened), by ONE request of the node's head
// and one question to each app; the fuel's line under the account has lost its green, and the list's title carries
// the same line.
// (THE SUPERVISOR'S HOST TRIES THE NODE AGAIN every 30 to 60 s, and says "live" for a moment at each try: a moment
// that falls into one reads no head, and its check here fails. The walk makes each moment right after Home says it is
// not live. That nothing is asked ON A CLOCK is held by the unit tests, whose clock is theirs.)
// ---------------------------------------------------------------------------------------------------------
export async function atLimit(t, row) {
    const { check } = t;
    const name = t.names[row.app] ?? row.app;
    const notLive = () => t.until("Home to say that what it shows is as of a moment", async () => (await t.home())?.badges.notLive === true, 90000);
    await t.goHome();
    await notLive();
    const lines = await fuelLines(t);
    check(lines.length === 0 || lines.every((line) => line.off && line.tip === NO_NETWORK), `11. the fuel's line under the account has lost its green and says "${NO_NETWORK}" (${lines.map((line) => `${line.off ? "grey" : "green"} "${line.tip}"`).join(", ") || "this account has no fuel line: the bar has no sign"})`);
    // (A moment: the list opened.)
    let from = { heads: t.heads(), mark: t.mark() };
    const list = await openList(t);
    const title = await titleLine(t);
    check(list.open && !!title && title.off && title.label === NO_NETWORK && title.role === "img", `11. the list's title carries the same line (${title ? `${title.off ? "grey" : "green"}, "${title.label}"` : "none"})`);
    let there = await askedHere(t, from.mark);
    check(t.heads() - from.heads === 1 && onceEach(there.badge, there.followed), `11. the list opened is one moment: one request of the node's head (${t.heads() - from.heads}), each app asked once (${saysTimes(there.badge)})`);
    await t.picture("not-live");
    await closeList(t);
    // (One more waits for the account: it shows at the next moment, the app opened by its icon.)
    await iconInFront(t, row, name);
    const was = Number((await countOf(t, row.app)) ?? 0);
    await t.raise(row);
    await notLive();
    from = { heads: t.heads(), mark: t.mark() };
    await t.open(row.app);
    there = await askedHere(t, from.mark);
    check(t.heads() - from.heads === 1 && onceEach(there.badge, there.followed), `11. an app opened is one moment: one request of the node's head (${t.heads() - from.heads}), each app asked once (${saysTimes(there.badge)})`);
    // (Going back to the home screen is no moment: what the icon says is what that moment learned.)
    const back = { heads: t.heads(), mark: t.mark() };
    await t.goHome();
    check(await comes(t, `the icon of ${name} to say ${was + 1}`, async () => (await countOf(t, row.app)) === String(was + 1)), `11. after it the icon of ${name} says ${was + 1} (it says ${(await countOf(t, row.app)) ?? "nothing"})`);
    const since = timesAsked(t.asks(back.mark), BADGE);
    check(t.heads() === back.heads && Object.keys(since).length === 0, `11. going back to the home screen read no head (${t.heads() - back.heads}) and asked no app (${saysTimes(since)})`);
    return `${name}: ${was} to ${was + 1} at a moment`;
}
