// THE APPS' BADGES, WITH FAULTS PLANTED: which checks of the walk of the dummy-hooks page (badges-mock.mjs) does each
// fault turn red, and is there a fault for every check? How it is run, and what it says: mock-faults.mjs.
//
//   node e2e/badges-faults.mjs <chromium|webkit> [a word of a fault's name, or several: "a|b"] [--jobs=N] [--stop] [--json=<file>]
import { faultRun } from "./mock-faults.mjs";

/** How a count is written, how long ago, and what a device keeps. */
const CORE = "src/badge-core.ts";
/** Who is followed, and what a person is shown. */
const KEEPER = "src/badges.ts";
/** The bell and its list as drawn. */
const PANEL = "src/alerts-panel.ts";
/** The bell that stays the element it is, and the list that gives way to Home's own notices. */
const PAGE = "src/alerts-page.ts";
/** The home screen's icons. */
const LAUNCHER = "src/launcher.tsx";
const ICONS = "src/launcher.css";
/** Home's own style sheet. */
const DOCK = "src/dock.css";
/** The dummy-hooks page's own: what stands around the keeper there, as Home's page stands around it. */
const MOCK = "src/launcher-mock.tsx";
/** The dummy hooks: the apps' plugins and the node, played. */
const DUMMY = "src/hooks-dummy.ts";
/** The one judgment of whether a host is connected, and the words of its sign. */
const LINK = "src/host-link.ts";

const KEPT = [
    "                return number === 0n ? new Map() : marksOf(storage.getItem(MARKS_KEY), chain, String(number), (app) => appNamePattern.test(app));",
    "            } catch {",
    "                return new Map();",
    "            }",
    "        },",
    "        write(account, marks) {",
    "            try {",
    "                const number = numberOf(account);",
    "                if (number !== 0n) storage.setItem(MARKS_KEY, withMarks(storage.getItem(MARKS_KEY), chain, String(number), marks));",
].join("\n");
const AGES_DRAWN = "            if (!opening && (turned || (open && draws === drawn && agesSaid() !== ages))) emit();\n";
const WHILE_OPEN_FRESH = "            for (const notice of picture.notices) if (was.seen === undefined || notice.id > was.seen) fresh.add(keyOf(app, notice.id));\n";
const WHILE_OPEN_SEEN = "            if (was.seen === undefined || picture.notices[0].id > was.seen) now.seen = picture.notices[0].id;\n";
const OPENED_FRESH = "                for (const notice of notices) if (was.seen === undefined || notice.id > was.seen) fresh.add(keyOf(app, notice.id));\n";
const TWO_LINES = `el("b", { class: "alert-title" }, row.title), el("span", { class: "alert-text" }, row.text)`;
const COUNT_AT = "top: 0; right: calc(50% - var(--mark) / 2 - 9px);";
const COUNT_INK = "background: var(--count); color: var(--on-count); font-size: 12.5px;";
const BELL_BOX = "#alerts { position: relative; flex: none; justify-content: center; min-width: 36px; padding: 0 8px; }";
const ROW_PRESS = "    closePanel();\n    showAt(app, place);";
const SIGN = `el("span", { id: ALERTS_NOT_LIVE, class: "fuel off", role: "img", "aria-label": NO_NETWORK, title: NO_NETWORK }, el("i"))`;
const HEADING = `    el("h2", { class: "alerts-head" }, ...(notLive ? [el("span", { class: "alerts-title" }, ALERTS_HEAD, ${SIGN})] : [ALERTS_HEAD])),\n`;
const IF_READ = "                if (read) again(since);\n";
const ASKS_AGAIN = "            of.follower?.stop();\n            start(app, of, wanted.as);";
const NOT_LIVE = "return account !== null && time !== undefined && asOf;";
const TITLE_BOX = ".alerts-title { position: relative; display: inline-grid; padding-bottom: 6px; }";
const TITLE_LINE = ".alerts-title .fuel { position: absolute; left: 0; right: 0; bottom: 0; height: 3px; border-radius: 2px; }";
const NET_PRESS = "        net = !net;\n        dummy.headLost(!net);\n        return draw();";
const BAR_NOW = `        bar.classList.toggle("off", !net);\n        bar.title = fuelTip();`;
const HEAD_READ = `                    toldTime = time;\n                    said("chainTime");\n                    return lost;`;

/** `find` stands exactly once in `file`; `put` takes its place. */
const FAULTS = [
    // ---- the count on an icon ----
    { name: "a count is written as it is, however large", file: CORE, find: "count > COUNT_MOST ? `${COUNT_MOST}+` : String(count));", put: "String(count));" },
    { name: "999 is written as 999+", file: CORE, find: "count > COUNT_MOST ?", put: "count >= COUNT_MOST ?" },
    { name: "a folder carries its first app's count, not the sum", file: CORE, find: "item.apps.reduce((sum, app) => sum + of(app), 0);", put: `of(item.apps[0] ?? "");` },
    { name: "a folder carries no count", file: LAUNCHER, find: "const count = countText(countOn(item, props.counts));", put: `const count = folder ? "" : countText(countOn(item, props.counts));` },
    { name: "an icon with no count carries an empty badge", file: LAUNCHER, find: `{count ? <span className="count">{count}</span> : null}`, put: `<span className="count">{count}</span>` },
    { name: "an icon's count is how many notices its app tells, not the count it says", file: KEEPER, find: "of.picture && of.picture.count > 0 ? [[app, of.picture.count] as const] : []", put: "of.picture && of.picture.notices.length > 0 ? [[app, of.picture.notices.length] as const] : []" },
    { name: "the page hands the icons no counts", file: MOCK, find: "        counts: keeper.counts(),\n        store: STORE_APP,", put: "        counts: {},\n        store: STORE_APP," },
    { name: "a count that changes alone is not drawn", file: KEEPER, find: `JSON.stringify([picture.count, picture.refused ?? "", `, put: `JSON.stringify([picture.refused ?? "", ` },
    { name: "the count stands over the icon's upper left corner", file: ICONS, find: COUNT_AT, put: "top: 0; left: calc(50% - var(--mark) / 2 - 9px);" },
    { name: "the count stands at the icon's foot", file: ICONS, find: COUNT_AT, put: "bottom: 0; right: calc(50% - var(--mark) / 2 - 9px);" },
    { name: "a longer count grows to the right, off its icon", file: ICONS, find: COUNT_AT, put: "top: 0; left: calc(50% + var(--mark) / 2 - 13px);" },
    { name: "an icon's count is the accent's colour, not red", file: ICONS, find: COUNT_INK, put: "background: var(--acc); color: var(--on-count); font-size: 12.5px;" },
    { name: "an icon's count is written in the page's ink, not white", file: ICONS, find: COUNT_INK, put: "background: var(--count); color: var(--text); font-size: 12.5px;" },
    { name: "the counts are hidden while the icons wiggle", file: ICONS, find: "box-shadow: 0 0 0 1.5px var(--bg); pointer-events: none; }", put: `box-shadow: 0 0 0 1.5px var(--bg); pointer-events: none; }\n#launcher[data-mode="edit"] .launch .count { display: none; }` },
    { name: "a carried icon's count is not drawn as a count", file: ICONS, find: ":is(#launcher, .lx-air) .launch .count {", put: "#launcher .launch .count {" },

    // ---- the bell ----
    { name: "the bell stands to the right of the account", file: DOCK, find: BELL_BOX, put: BELL_BOX.replace("flex: none;", "flex: none; order: 2;") },
    { name: "the bell is no wider than what is drawn in it", file: DOCK, find: BELL_BOX, put: BELL_BOX.replace("min-width: 36px; padding: 0 8px;", "min-width: 0; padding: 0;") },
    { name: "the bell is drawn in no ink", file: DOCK, find: ".bell { width: 19px; height: 19px; background: currentColor;", put: ".bell { width: 19px; height: 19px; background: none;" },
    { name: "nothing is drawn in the bell", file: PANEL, find: `        el("span", { class: "bell", "aria-hidden": "true" }),\n`, put: "" },
    { name: "the bell carries no number", file: PANEL, find: `        ...(countText(unseen) ? [el("span", { class: "count", "aria-hidden": "true" }, countText(unseen))] : []),\n`, put: "" },
    { name: "the bell's words do not say how many are new", file: PANEL, find: "(countText(unseen) ? `${ALERTS_HEAD}, ${countText(unseen)} new` : ALERTS_HEAD)", put: "ALERTS_HEAD" },
    { name: "the bell's number is the accent's colour, not red", file: DOCK, find: "place-items: center; background: var(--count); color: var(--on-count); font-size: 10.5px;", put: "place-items: center; background: var(--acc); color: var(--on-count); font-size: 10.5px;" },
    { name: "the bell in the bar keeps the number it was first drawn with", file: PAGE, find: "    if (bell.innerHTML !== now.innerHTML) bell.replaceChildren(...now.childNodes);\n", put: "" },
    { name: "the bell in the bar keeps the words it was first drawn with", file: PAGE, find: `for (const name of ["aria-label", "aria-expanded"]) {`, put: `for (const name of ["aria-expanded"]) {` },
    { name: "a device that has seen nothing counts nothing as not seen", file: CORE, find: "(seen === undefined ? notices.length : ", put: "(seen === undefined ? 0 : " },
    { name: "the notice at the mark counts as not seen", file: CORE, find: "notices.filter((notice) => notice.id > seen).length", put: "notices.filter((notice) => notice.id >= seen).length" },
    { name: "once something was seen nothing counts as not seen", file: CORE, find: ": notices.filter((notice) => notice.id > seen).length);", put: ": 0);" },
    { name: "nobody signed in: the bar has a bell all the same", file: MOCK, find: `: el("div", { class: "r" }, el("button", { id: "me", class: "btn", type: "button", "data-call": "" }, el("b", {}, "Sign in"))),`, put: `: el("div", { class: "r" }, alertsBell(el, 0, false), el("button", { id: "me", class: "btn", type: "button", "data-call": "" }, el("b", {}, "Sign in"))),` },
    { name: "nobody signed in: the apps are asked all the same", file: MOCK, find: "keeper.follow(SIGNED_IN ? dummy.data.account : null, followedOf(", put: "keeper.follow(dummy.data.account, followedOf(" },

    // ---- the list: where it is, what it lists, how it is drawn ----
    { name: "a wide window: the list is not hung at the window's right", file: DOCK, find: "#panel-me, #panel-intro, #panel-alerts { right:", put: "#panel-me, #panel-intro { right:" },
    { name: "a phone: the list is not as wide as the window", file: DOCK, find: `body[data-width="narrow"] #panel-intro, body[data-width="narrow"] #panel-alerts { top: var(--top);`, put: `body[data-width="narrow"] #panel-intro { top: var(--top);` },
    { name: "the list has no head", file: PANEL, find: HEADING, put: "" },
    { name: "with nothing to list the list says nothing", file: PANEL, find: `        : [el("p", { class: "alerts-none" }, ALERTS_NONE)]),`, put: "        : [])," },
    { name: "the list is the oldest first", file: KEEPER, find: "return mergeNotices(said).map(", put: "return mergeNotices(said).reverse().map(" },
    { name: "a notice that was seen leaves the list", file: KEEPER, find: "(of.picture?.notices.length ? [{ app, notices: of.picture.notices }] : [])", put: "(of.picture?.notices.length ? [{ app, notices: of.picture.notices.filter((one) => one.id > (marks.get(app)?.seen ?? -1n)) }] : [])" },
    { name: "a row names its app by its account, not its listed name", file: PANEL, find: `el("span", { class: "alert-app" }, name(row.app))`, put: `el("span", { class: "alert-app" }, row.app)` },
    { name: "a row has no mark", file: PANEL, find: "                  mark(row.app, name(row.app)),\n", put: "" },
    { name: "a notice's two lines are the other way round", file: PANEL, find: TWO_LINES, put: `el("b", { class: "alert-title" }, row.text), el("span", { class: "alert-text" }, row.title)` },
    { name: "an app's title is put in the page as markup", file: PANEL, find: `el("b", { class: "alert-title" }, row.title)`, put: `Object.assign(el("b", { class: "alert-title" }), { innerHTML: row.title })` },
    { name: "an app's text is put in the page as markup", file: PANEL, find: `el("span", { class: "alert-text" }, row.text)`, put: `Object.assign(el("span", { class: "alert-text" }), { innerHTML: row.text })` },
    { name: "an app's long lines are not wrapped", file: DOCK, find: ".alert-title, .alert-text { min-width: 0; overflow-wrap: anywhere; }", put: ".alert-title, .alert-text { min-width: 0; white-space: nowrap; }" },
    { name: "a row's words are the colour of the page's ground", file: DOCK, find: "border-radius: 10px; background: none; color: var(--text); text-align: left; }", put: "border-radius: 10px; background: none; color: var(--bg); text-align: left; }" },

    // ---- how long ago, and the chain's time ----
    { name: "a row does not say how long ago", file: PANEL, find: `el("span", { class: "alert-ago" }, row.ago)`, put: `el("span", { class: "alert-ago" })` },
    { name: "a notice under a minute old is not said to be now", file: CORE, find: `if (!(ago >= MINUTE)) return "now";`, put: `if (!(ago >= 0)) return "now";` },
    { name: "minutes are rounded up", file: CORE, find: "if (ago < HOUR) return `${Math.floor(ago / MINUTE)}m`;", put: "if (ago < HOUR) return `${Math.ceil(ago / MINUTE)}m`;" },
    { name: "days are said as hours", file: CORE, find: "if (ago < DAY) return", put: "if (ago < 7 * DAY) return" },
    { name: "how long ago is counted against the device's clock", file: KEEPER, find: "ago: agoOf(notice.at, time ?? notice.at)", put: "ago: agoOf(notice.at, Date.now() / 1000)" },
    { name: "the chain's time stays what it first was", file: KEEPER, find: "            time = told.data;\n", put: "            time ??= told.data;\n" },
    { name: "a later time does not bring what was held back", file: KEEPER, find: "            for (const of of [...following.values()]) of.follower?.again();\n", put: "" },
    { name: "an open list says its ages of before for ever: a later time with which nothing comes has nothing drawn", file: KEEPER, find: AGES_DRAWN, put: "            if (turned && !opening) emit();\n" },
    { name: "a row's age is looked at against its own time: a later time with which nothing comes has nothing drawn", file: KEEPER, find: "notices ?? []).map((notice) => agoOf(notice.at, time ?? notice.at)).join", put: "notices ?? []).map((notice) => agoOf(notice.at, notice.at)).join" },
    { name: "an open list has a node on the network asked for its head at each later time", file: KEEPER, find: AGES_DRAWN, put: `            if (open) void fetch("/common/tapos/head", { cache: "no-store" }).catch(() => undefined);\n${AGES_DRAWN}` },
    { name: "each later time has every app asked again", file: KEEPER, find: "            const drawn = draws;\n", put: "            const drawn = draws;\n            if (wanted) for (const [app, of] of following) (of.follower?.stop(), start(app, of, wanted.as));\n" },
    { name: "a notice stamped later than the chain's time is listed at once", file: KEEPER, find: "notAfter: () => time ?? Number.NaN", put: "notAfter: () => Number.POSITIVE_INFINITY" },

    // ---- seeing, and what is tinted ----
    { name: "opening the list moves no mark", file: KEEPER, find: "marks.set(app, { ...was, seen: notices[0].id });", put: "marks.set(app, { ...was });" },
    { name: "the page does not say that the list was opened", file: MOCK, find: `    if (which === "alerts") keeper.opened();\n`, put: "" },
    { name: "nothing is tinted when the list opens", file: KEEPER, find: OPENED_FRESH, put: "" },
    { name: "every row is tinted whenever the list opens", file: KEEPER, find: OPENED_FRESH, put: "                for (const notice of notices) fresh.add(keyOf(app, notice.id));\n" },
    { name: "a row that was not seen is not marked", file: PANEL, find: '{ class: `alert${row.fresh ? " new" : ""}`, type:', put: `{ class: "alert", type:` },
    { name: "a row that was not seen is drawn as any other", file: DOCK, find: ".alert.new { background: color-mix(in srgb, var(--acc) 16%, transparent); }", put: ".alert.new { }" },
    { name: "what was tinted stays tinted once the list is put away", file: KEEPER, find: "            open = false;\n            fresh.clear();\n            emit();", put: "            open = false;\n            emit();" },
    { name: "the page does not say that the list was put away", file: MOCK, find: `    if (was === "alerts") keeper.closed();\n`, put: "" },
    { name: "what comes while the list is open counts as not seen", file: KEEPER, find: WHILE_OPEN_SEEN, put: "" },
    { name: "what comes while the list is open is not tinted", file: KEEPER, find: WHILE_OPEN_FRESH, put: "" },
    { name: "nobody is told to draw when an app says less than before", file: KEEPER, find: "const another = of.drawn !== drawn;", put: "const another = of.drawn === undefined || drawn.length > of.drawn.length;" },

    // ---- what a device keeps ----
    { name: "what was seen is not written to the device", file: CORE, find: "...(seen !== undefined ? { seen: String(seen) } : {}) }]));", put: "}]));" },
    { name: "what was seen when the list opened is not written to the device", file: KEEPER, find: "            if (moved) keep();\n", put: "" },
    { name: "what was kept is read for no app", file: CORE, find: "if (marks.size >= MARKS_MOST || !isApp(app) || !isRecord(kept)) continue;", put: "if (marks.size >= MARKS_MOST || isApp(app) || !isRecord(kept)) continue;" },
    { name: "a mark past what a page's number holds is kept as a page's number", file: CORE, find: "{ seen: String(seen) }", put: "{ seen: String(Number(seen)) }" },
    { name: "what was seen is kept under the account's spelling, not its number", file: KEEPER, find: KEPT, put: KEPT.replaceAll("String(number)", "account") },
    { name: "what was seen is kept under one name for every account", file: KEEPER, find: KEPT, put: KEPT.replaceAll("String(number)", `"anybody"`) },

    // ---- a press on a row; what puts the list away ----
    { name: "a press opens the app at its first page, not at the notice's place", file: KEEPER, find: "return notice ? placeOf(deps.origin(app), notice.path) : null;", put: `return notice ? placeOf(deps.origin(app), "/") : null;` },
    { name: "a row's press brings its app forward where it was, not at the notice's place", file: MOCK, find: ROW_PRESS, put: "    closePanel();\n    show(app);" },
    { name: "a row's press leaves the list open", file: MOCK, find: ROW_PRESS, put: "    showAt(app, place);" },
    { name: "a row's press has its app say its notices no longer", file: MOCK, find: "    showAt(app, place);\n    $(view", put: "    showAt(app, place);\n    dummy.badgeSay(app, { count: 0, notices: [] });\n    $(view" },
    { name: "a press beside the list does not put it away", file: MOCK, find: "if (!inPanel && !strip && panel && !target.closest(`#${ALERTS_PANEL}`)) closePanel();", put: 'if (!inPanel && !strip && panel === "net" && !target.closest(`#${ALERTS_PANEL}`)) closePanel();' },
    { name: "the bell does not put its own list away", file: MOCK, find: 'if (target.closest(`#${ALERTS_BELL}`)) return panel === "alerts" ? closePanel() : openPanel("alerts");', put: 'if (target.closest(`#${ALERTS_BELL}`)) return openPanel("alerts");' },
    { name: "the list stays open under a question of Home's own", file: MOCK, find: `    if (up && panel === "alerts") closePanel();\n`, put: "" },
    { name: "nobody is told when Home posts a notice of its own", file: PAGE, find: "        if (more) posted();\n", put: "" },

    // ---- who is asked, and how often ----
    { name: "each app is asked twice", file: KEEPER, find: "                    const asked = channel.call(method);\n", put: "                    void channel.call(method).catch(() => undefined);\n                    const asked = channel.call(method);\n" },
    { name: "every app is asked again whenever the person's apps are handed in", file: KEEPER, find: "if (following.has(app)) continue;", put: "if (following.has(app)) unfollow(app);" },

    // ---- a node that tells the page of no block: what is shown is as of a moment, and the one sign of it ----
    { name: "opening the list is no moment", file: KEEPER, find: "            // (And it is a moment: where nothing comes by itself, what the list shows is brought up to date.)\n            atMoment(++moments);\n", put: "" },
    { name: "an app brought forward is no moment to the keeper", file: KEEPER, find: "        moment() {\n            atMoment(++moments);\n        },", put: "        moment() {},"  },
    { name: "the page's start is no moment", file: KEEPER, find: "            if (since !== undefined) atMoment(since);\n", put: "" },
    { name: "the apps are asked again at a moment though the node tells the page of every block", file: KEEPER, find: IF_READ, put: "                again(since);\n" },
    { name: "no app is asked again at a moment", file: KEEPER, find: IF_READ, put: "                void read;\n" },
    { name: "each app is asked twice at a moment", file: KEEPER, find: ASKS_AGAIN, put: `${ASKS_AGAIN}\n${ASKS_AGAIN}` },
    { name: "only the first app is asked again at a moment", file: KEEPER, find: "        for (const [app, of] of following) {\n            if (of.at >= since || of.under > 0) continue;", put: "        for (const [app, of] of [...following].slice(0, 1)) {\n            if (of.at >= since || of.under > 0) continue;" },
    { name: "an app that was asked once is never asked again", file: KEEPER, find: "                    asked.then(over, over);\n", put: "" },
    { name: "the keeper never says that what is shown is as of a moment", file: KEEPER, find: NOT_LIVE, put: "return false;" },
    { name: "the keeper says that what is shown is as of a moment while the node tells of every block", file: KEEPER, find: NOT_LIVE, put: "return account !== null && time !== undefined;" },
    { name: "the title's line is drawn with the fuel's green", file: PANEL, find: SIGN, put: SIGN.replace(`class: "fuel off"`, `class: "fuel"`) },
    { name: "the title's line has no words, for who sees it or who does not", file: PANEL, find: SIGN, put: SIGN.replace(`role: "img", "aria-label": NO_NETWORK, title: NO_NETWORK`, `"aria-hidden": "true"`) },
    { name: "the title's line says Not live", file: PANEL, find: SIGN, put: SIGN.replaceAll("NO_NETWORK", `"Not live"`) },
    { name: "the title's line is no picture to who does not see it", file: PANEL, find: SIGN, put: SIGN.replace(`role: "img", `, "") },
    { name: "the title's line has no tip", file: PANEL, find: SIGN, put: SIGN.replace(", title: NO_NETWORK", "") },
    { name: "the title carries the line while the list is live", file: PANEL, find: HEADING, put: HEADING.replace("...(notLive ? [", "...(notLive || !notLive ? [") },
    { name: "a sentence under the title says the list is not live", file: PANEL, find: HEADING, put: HEADING.replace(`${SIGN})]`, `${SIGN}, el("small", {}, "Not live"))]`) },
    { name: "the line is the heading's own, not held to the title's word", file: PANEL, find: HEADING, put: HEADING.replace(`[el("span", { class: "alerts-title" }, ALERTS_HEAD, ${SIGN})]`, `[ALERTS_HEAD, ${SIGN}]`) },
    { name: "the title's line is not filled from end to end", file: DOCK, find: ".alerts-title .fuel i { width: 100%; }", put: ".alerts-title .fuel i { width: 40%; }" },
    { name: "the title's line runs as wide as the list", file: DOCK, find: TITLE_BOX, put: TITLE_BOX.replace("inline-grid", "grid") },
    { name: "the title's line is drawn over the title's word", file: DOCK, find: TITLE_BOX, put: TITLE_BOX.replace("padding-bottom: 6px", "padding-bottom: 0") },
    { name: "the title's line is a bar as thick as a finger's rule", file: DOCK, find: TITLE_LINE, put: TITLE_LINE.replace("height: 3px", "height: 9px") },
    { name: "the title's line is laid over the top of the word, not under it", file: DOCK, find: TITLE_LINE, put: TITLE_LINE.replace("bottom: 0", "top: 0") },
    { name: "the line without network keeps the fuel's green", file: DOCK, find: ".fuel.off i { background: var(--dim); }", put: ".fuel.off i { background: var(--ok); }" },
    { name: "no network is said in other words", file: LINK, find: `export const NO_NETWORK = "No network";`, put: `export const NO_NETWORK = "Offline";` },
    { name: "the page's list is never told that it is not live", file: MOCK, find: `notifyNow() === "ask", keeper.notLive()));`, put: `notifyNow() === "ask"));` },
    { name: "the page does not say that an app was opened", file: MOCK, find: "    keeper.moment();\n    draw();\n};", put: "    draw();\n};" },
    { name: "going back to the home screen is a moment", file: MOCK, find: `const home = () => {\n    view = "home";\n    draw();`, put: `const home = () => {\n    view = "home";\n    keeper.moment();\n    draw();` },
    { name: "the page starts with no network, whatever its address", file: MOCK, find: "    net = !NOT_LIVE;\n", put: "    net = false;\n" },
    { name: "a page that is to start at such a node starts at one that tells it of every block", file: MOCK, find: "    if (NOT_LIVE) dummy.headLost(true, false);\n", put: "" },
    { name: "the fuel's line keeps its green while there is no network", file: MOCK, find: BAR_NOW, put: BAR_NOW.replace(`toggle("off", !net)`, `toggle("off", false)`) },
    { name: "the fuel's line is emptied while there is no network", file: MOCK, find: BAR_NOW, put: `${BAR_NOW}\n        if (!net) (bar.firstChild as HTMLElement).style.width = "0%";` },
    { name: "the fuel's tip says the fuel while there is no network", file: MOCK, find: "const fuelTip = () => (net ? `Fuel: ${fuelNow()}%` : NO_NETWORK);", put: "const fuelTip = () => `Fuel: ${fuelNow()}%`;" },
    { name: "the Network switch greys the line and the node goes on telling the page", file: MOCK, find: NET_PRESS, put: NET_PRESS.replace("        dummy.headLost(!net);\n", "") },
    { name: "the Network switch never connects again", file: MOCK, find: NET_PRESS, put: NET_PRESS.replace("net = !net;\n        dummy.headLost(!net);", "net = false;\n        dummy.headLost(true);") },
    { name: "the node telling the page of no block is itself a moment", file: MOCK, find: NET_PRESS, put: NET_PRESS.replace("        return draw();", "        keeper.moment();\n        return draw();") },
    { name: "A TIMER: while the node tells the page of no block a moment comes again and again by itself", file: MOCK, find: NET_PRESS, put: NET_PRESS.replace("        return draw();", "        if (!net) window.setInterval(() => keeper.moment(), 20);\n        return draw();") },
    { name: "the head is asked of a node on the network", file: DUMMY, find: "            headRead.push(data.account);\n", put: "            headRead.push(data.account);\n            void fetch(\"/common/tapos/head\", { cache: \"no-store\" }).catch(() => undefined);\n" },
    { name: "no block: an app's other value reaches the page by its event all the same", file: DUMMY, find: "            if (lost) return void unsaid.add(app);\n", put: "" },
    { name: "no block: a later block's time reaches the page by itself", file: DUMMY, find: "(lost ? toldTime : data.chainTime) as number", put: "data.chainTime" },
    { name: "a moment reads the head while the node tells the page of every block", file: DUMMY, find: "            if (!lost) return Promise.resolve(false);\n", put: "" },
    { name: "connected again: no plugin says the value it holds", file: DUMMY, find: "                for (const hear of [...(badgeHeard.get(app) ?? [])]) hear({ badge: structuredClone(data.badges[app]) });\n", put: "" },
    { name: "the time that a moment read is not handed to the page", file: DUMMY, find: HEAD_READ, put: HEAD_READ.replace(`                    said("chainTime");\n`, "") },
    { name: "a moment's read answers that nothing was read", file: DUMMY, find: HEAD_READ, put: HEAD_READ.replace("return lost;", "return false;") },
];

await faultRun({ faults: FAULTS, walk: "badges-mock.mjs", me: "badges-faults.mjs", scratchName: "badges-faults" });
