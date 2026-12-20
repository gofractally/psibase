// THE SYSTEM'S NOTIFICATIONS AND THE SWITCHES, WITH FAULTS PLANTED: which checks of the walk of the dummy-hooks page
// (notify-mock.mjs) does each fault turn red, and is there a fault for every check? How it is run, and what it says:
// mock-faults.mjs.
//
//   node e2e/notify-faults.mjs <chromium|webkit> [a word of a fault's name, or several: "a|b"] [--jobs=N] [--stop] [--json=<file>]
import { faultRun } from "./mock-faults.mjs";

/** What the switch shows, what a press does, what a device keeps, and what is raised. */
const CORE = "src/notify-core.ts";
/** The switches as drawn. */
const ROWS = "src/notify-settings.ts";
/** The list of alerts as drawn. */
const PANEL = "src/alerts-panel.ts";
/** Who is followed, and what is handed on as new. */
const KEEPER = "src/badges.ts";
/** The switch of each app. */
const BADGE = "src/badge-core.ts";
/** Home's own style sheet. */
const DOCK = "src/dock.css";
/** The dummy-hooks page's own: what stands around the notifier and the switches there, as Home's page stands around them. */
const MOCK = "src/launcher-mock.tsx";

const NOW = "const notifyNow = () => notifyState(notifyDevice(), notifyKept.off());";
const PRESS = "if (target.closest(`[data-do=\"${NOTIFY_DO}\"]`)) return void notifyPress(notifyDevice(), notifyKept).then(() => draw());";
const LIST = `alertsPanel(el, mark, keeper.rows(), nameOf, notifyNow() === "ask", keeper.notLive())`;
const KEPT = "const notifyKept = keptNotify({ getItem: (key) => localStorage.getItem(key), setItem: (key, value) => localStorage.setItem(key, value), removeItem: (key) => localStorage.removeItem(key) });";
const FOLLOW = "followedOf(apps.map((one) => one.app), badgeSwitches));";
const TURN = "        turnBadge(badged.dataset.app);\n        return draw();";
const OPEN_NOTICE = "    closePanel();\n    showAt(app, place);\n    $(view";
const GENERAL = "notifyRows(el, notifyNow(), SIGNED_IN ? apps.map((one) => ({ app: one.app, name: one.name, mark: mark(one.app, one.name) })) : [], badgeSwitches)";
const ASK_ROW = `    ...(ask ? [notifySwitch(el, "ask", ALERTS_ASK)] : []),\n`;
const HEADING = `    el("h2", { class: "alerts-head" }, ...(notLive ? [el("span", { class: "alerts-title" }, ALERTS_HEAD, el("span", { id: ALERTS_NOT_LIVE, class: "fuel off", role: "img", "aria-label": NO_NETWORK, title: NO_NETWORK }, el("i")))] : [ALERTS_HEAD])),\n`;
const ASKED = "const answer = await device.requestPermission();";
const ON_ONLY = `notifyState(device, deps.switchedOff()) !== "on"`;
const RAISE = "const made = new device(deps.name(app), { body: bodyOf(notice), tag: `badge ${of}` });";
const DEVICE = "            const device = deps.device();\n";
const DEVICE_ID = `type: "button", id, role: "switch", "aria-checked": String(state === "on"), "data-do": NOTIFY_DO,`;
const DEVICE_SWITCH = "el(\"span\", { class: `switch${state === \"on\" ? \" on\" : \"\"}`, \"aria-hidden\": \"true\" }),";
const DEVICE_NAME = `        el("div", {}, NOTIFY_NAME),\n`;
const DEVICE_BELL = `el("span", { class: "notify-mark", "aria-hidden": "true" }, el("span", { class: "bell" })),`;
const REFUSED_HOW = `...(refused ? { disabled: "", "aria-disabled": "true" } : {})`;
const DEVICE_ROWS = `...(state === "none" ? [] : [el("div", { class: "rule" }), notifySwitch(el, state, NOTIFY_SWITCH)]),`;
const GROUP = `              el("div", { class: "head", id: BADGES_GROUP }, el("span", {}, BADGES_NAME)),\n`;
const IF_APPS = "    ...(apps.length\n        ? [";
const FOLLOWED = "const on = followsBadge(switches, app);";
const APP_ROW = "return el(\"button\", { class: \"item switch-row badge-row\", type: \"button\", role: \"switch\", \"aria-checked\": String(on), \"data-do\": BADGE_DO, \"data-app\": app }, mark, el(\"div\", {}, name), el(\"span\", { class: `switch${on ? \" on\" : \"\"}`, \"aria-hidden\": \"true\" }));";
const STRUCK = `.notify-row.cant .notify-mark::after { content: ""; position: absolute; left: 50%; top: -2px; bottom: -2px; width: 2px; margin-left: -1px; border-radius: 1px; background: currentColor; box-shadow: 0 0 0 1.5px var(--card); transform: rotate(-45deg); }\n`;
const OUTLINE = ".notify-row.cant .switch { background: none; box-shadow: inset 0 0 0 1.5px var(--line); }\n";
const DIMMED = ".notify-row.cant { color: var(--dim); cursor: default; }\n";

/** `find` stands exactly once in `file`; `put` takes its place. */
const FAULTS = [
    // ---- when the browser is asked ----
    { name: "the browser is asked whenever the switch is drawn", file: MOCK, find: NOW, put: "const notifyNow = () => (void notifyDevice()?.requestPermission(), notifyState(notifyDevice(), notifyKept.off()));" },
    { name: "the browser is asked as the page loads", file: MOCK, find: "const tells = notifier({", put: "void notifyDevice()?.requestPermission();\nconst tells = notifier({" },
    { name: "the browser is asked twice at a press", file: CORE, find: ASKED, put: `void device.requestPermission();\n        ${ASKED}` },
    { name: "the browser is asked when a notice comes", file: CORE, find: DEVICE, put: `${DEVICE}            void device?.requestPermission();\n` },
    { name: "a press on the switch asks nobody", file: MOCK, find: `    ${PRESS}\n`, put: "" },
    { name: "the switch can be pressed once only", file: MOCK, find: PRESS, put: 'if (target.closest(`[data-do="${NOTIFY_DO}"]`)) return void (document.body.dataset.pressedOnce ? undefined : ((document.body.dataset.pressedOnce = "1"), notifyPress(notifyDevice(), notifyKept).then(() => draw())));' },
    { name: "a press on the switch puts the list away", file: MOCK, find: PRESS, put: 'if (target.closest(`[data-do="${NOTIFY_DO}"]`)) return void (closePanel(), notifyPress(notifyDevice(), notifyKept).then(() => draw()));' },
    { name: "the page is not drawn again when the browser has its answer", file: MOCK, find: PRESS, put: 'if (target.closest(`[data-do="${NOTIFY_DO}"]`)) return void notifyPress(notifyDevice(), notifyKept);' },
    { name: "the list is put away when the browser has its answer", file: MOCK, find: PRESS, put: 'if (target.closest(`[data-do="${NOTIFY_DO}"]`)) return void notifyPress(notifyDevice(), notifyKept).then(() => (closePanel(), draw()));' },

    // ---- the switch at the top of the list ----
    { name: "the switch is never at the top of the list", file: PANEL, find: ASK_ROW, put: "" },
    { name: "the switch stands at the top of the list whether or not the person was asked", file: PANEL, find: ASK_ROW, put: `    notifySwitch(el, "ask", ALERTS_ASK),\n` },
    { name: "the switch stands over the list's heading", file: PANEL, find: `${HEADING}${ASK_ROW}`, put: `${ASK_ROW}${HEADING}` },
    { name: "the switch at the top of the list is drawn on", file: PANEL, find: ASK_ROW, put: ASK_ROW.replace(`"ask"`, `"on"`) },
    { name: "the list is not told that the person was never asked", file: MOCK, find: LIST, put: "alertsPanel(el, mark, keeper.rows(), nameOf, false, keeper.notLive())" },
    { name: "the list has the switch until the person refuses", file: MOCK, find: LIST, put: `alertsPanel(el, mark, keeper.rows(), nameOf, notifyNow() !== "refused" && notifyNow() !== "none", keeper.notLive())` },

    // ---- what the switch shows ----
    { name: "the switch is named Alerts", file: ROWS, find: `export const NOTIFY_NAME = "Notifications";`, put: `export const NOTIFY_NAME = "Alerts";` },
    { name: "the switch has no bell", file: ROWS, find: DEVICE_BELL, put: `el("span", { class: "notify-mark", "aria-hidden": "true" }),` },
    { name: "the switch is no button", file: ROWS, find: "        \"button\",\n        { class: `item switch-row notify-row", put: "        \"div\",\n        { class: `item switch-row notify-row" },
    { name: "the switch is no switch to who does not see it", file: ROWS, find: DEVICE_ID, put: DEVICE_ID.replace(` role: "switch",`, "") },
    { name: "whatever is not switched off is said on", file: ROWS, find: DEVICE_ID, put: DEVICE_ID.replace(`String(state === "on")`, `String(state !== "off")`) },
    { name: "on is drawn off", file: ROWS, find: DEVICE_SWITCH, put: DEVICE_SWITCH.replace("`switch${state === \"on\" ? \" on\" : \"\"}`", `"switch"`) },
    { name: "refused is shown as never asked", file: CORE, find: `if (device.permission === "denied") return "refused";`, put: `if (device.permission === "denied") return "ask";` },
    { name: "a browser with no such notifications is shown a switch that asks", file: CORE, find: `if (!device) return "none";`, put: `if (!device) return "ask";` },
    { name: "allowed is shown off", file: CORE, find: `return switchedOff ? "off" : "on";`, put: `return "off";` },
    { name: "Settings draws the switch as never asked, whatever the browser says", file: MOCK, find: GENERAL, put: GENERAL.replace("notifyRows(el, notifyNow(),", `notifyRows(el, notifyNow() === "none" ? "none" : "ask",`) },
    { name: "Settings, General has no rows", file: MOCK, find: GENERAL, put: "[]" },

    // ---- refused: by its shape ----
    { name: "a refused switch can be pressed", file: ROWS, find: REFUSED_HOW, put: `...(refused ? { "aria-disabled": "true" } : {})` },
    { name: "a refused switch is not said to be one that cannot be pressed", file: ROWS, find: REFUSED_HOW, put: `...(refused ? { disabled: "" } : {})` },
    { name: "a refused switch has the shape of one that is off", file: ROWS, find: "${refused ? \" cant\" : \"\"}", put: "" },
    { name: "the refused switch's bell is not struck through", file: DOCK, find: STRUCK, put: "" },
    { name: "the refused switch's track is filled as one that is off", file: DOCK, find: OUTLINE, put: "" },
    { name: "the refused switch's name is not dimmed", file: DOCK, find: DIMMED, put: ".notify-row.cant { cursor: default; }\n" },
    { name: "a sentence stands by the refused switch", file: ROWS, find: DEVICE_NAME, put: `        el("div", {}, NOTIFY_NAME, ...(refused ? [el("small", {}, "Blocked in this browser's settings")] : [])),\n` },
    { name: "a switch that was switched off is drawn as refused", file: ROWS, find: `const refused = state === "refused";`, put: `const refused = state === "refused" || state === "off";` },

    // ---- a press on the switch in Settings ----
    { name: "a press while it is on switches nothing", file: CORE, find: `if (state === "on") return kept.turn(false);`, put: `if (state === "on") return;` },
    { name: "a press while it is on asks the browser", file: CORE, find: `if (state === "on") return kept.turn(false);`, put: `if (state === "on") return void (await device?.requestPermission());` },
    { name: "a press while it is off leaves it off", file: CORE, find: `if (state === "off") return kept.turn(true);`, put: `if (state === "off") return;` },
    { name: "the device's switch is kept for as long as the page", file: MOCK, find: KEPT, put: "const held = new Map<string, string>();\nconst notifyKept = keptNotify({ getItem: (key) => held.get(key) ?? null, setItem: (key, value) => void held.set(key, value), removeItem: (key) => void held.delete(key) });" },

    // ---- what is raised, and when ----
    { name: "what is new is not handed to the notifier", file: MOCK, find: ", announce: (app, notices) => tells.announce(app, notices) });", put: " });" },
    { name: "raised while the window is in sight too", file: CORE, find: "            if (!deps.hidden()) return;\n", put: "" },
    { name: "the page says the window is out of sight when it is in sight", file: MOCK, find: `    hidden: () => document.visibilityState === "hidden",`, put: `    hidden: () => document.visibilityState !== "hidden",` },
    { name: "Away brings no notice when the window goes out of sight", file: MOCK, find: `    if (away && document.visibilityState === "hidden") arrive();`, put: `    if (away && document.visibilityState === "visible") arrive();` },
    { name: "every notice an app says is handed on as new", file: KEEPER, find: "deps.announce?.(app, picture.announced);", put: "deps.announce?.(app, picture.notices);" },
    { name: "a newer time of the chain has no follower read again", file: KEEPER, find: "            for (const of of [...following.values()]) of.follower?.again();\n", put: "" },
    { name: "a notification is titled with the app's account, not its listed name", file: CORE, find: RAISE, put: RAISE.replace("deps.name(app)", "app") },
    { name: "a notification is titled with the app's own words", file: CORE, find: RAISE, put: RAISE.replace("deps.name(app)", "notice.title") },
    { name: "a notification says the notice's title alone", file: CORE, find: RAISE, put: RAISE.replace("bodyOf(notice)", "notice.title") },
    { name: "markup is taken out of what is raised", file: CORE, find: "[notice.title, notice.text].filter(", put: `[notice.title, notice.text].map((line) => line.replace(/<[^>]*>/g, "")).filter(` },
    { name: "what is raised is cut short", file: CORE, find: RAISE, put: RAISE.replace("bodyOf(notice)", "bodyOf(notice).slice(0, 120)") },
    { name: "the switch kept on this device is not looked at when a notice comes", file: CORE, find: ON_ONLY, put: `notifyState(device, false) !== "on"` },
    { name: "the page tells the notifier the switch is on, whatever is kept", file: MOCK, find: "    switchedOff: () => notifyKept.off(),", put: "    switchedOff: () => false," },
    { name: "raised though the person refused", file: CORE, find: ON_ONLY, put: `notifyState(device, deps.switchedOff()) === "ask"` },
    { name: "the notifier reads the browser's word without looking whether it has one", file: CORE, find: DEVICE, put: `${DEVICE}            void (device as Device).permission;\n` },
    // (An app whose first answer was a refusal: what it says first is where Home starts from, and announces nothing.)
    { name: "an app that refused Home's question says a notice as the first thing it says", file: MOCK, find: "    saysFirst(app);\n", put: "" },

    // ---- a press on a notification ----
    { name: "a notice is opened as it is raised, before any press", file: CORE, find: "                        made.close?.();\n                    };\n", put: "                        made.close?.();\n                    };\n                    (made.onclick as () => void)();\n" },
    { name: "a press opens the notice and leaves the window where it is", file: CORE, find: "                        deps.focus();\n", put: "" },
    { name: "the page does not bring its window forward", file: MOCK, find: "    focus: () => window.focus(),", put: "    focus: () => undefined," },
    { name: "a press brings the window forward and opens nothing", file: CORE, find: "if (deps.who() === who) deps.open(app, String(notice.id));", put: "" },
    { name: "a notification's press brings its app forward where it was, not at the notice's place", file: MOCK, find: "    open: (app, id) => openNotice(app, id),", put: "    open: (app) => show(app)," },
    { name: "a press leaves the notification up", file: CORE, find: "                        made.close?.();\n", put: "" },
    { name: "a notice that is opened counts every notice as seen", file: MOCK, find: OPEN_NOTICE, put: `    keeper.opened();\n${OPEN_NOTICE}` },

    // ---- the switch of each app ----
    { name: "the apps' switches have no name over them", file: ROWS, find: GROUP, put: "" },
    { name: "the apps' switches are named Notifications", file: ROWS, find: `export const BADGES_NAME = "Badges and alerts";`, put: `export const BADGES_NAME = "Notifications";` },
    { name: "the apps' switches are in the order of the alphabet", file: ROWS, find: "...apps.map(({ app, name, mark }) => {", put: "...[...apps].sort((a, b) => a.name.localeCompare(b.name)).map(({ app, name, mark }) => {" },
    { name: "an app is named by its account, not as Home lists it", file: ROWS, find: APP_ROW, put: APP_ROW.replace(`el("div", {}, name)`, `el("div", {}, app)`) },
    { name: "an app's switch has no mark", file: ROWS, find: APP_ROW, put: APP_ROW.replace(` }, mark, el("div"`, ` }, el("div"`) },
    { name: "an app's switch is no switch to who does not see it", file: ROWS, find: APP_ROW, put: APP_ROW.replace(` role: "switch",`, "") },
    { name: "an app's switch is drawn off until it is switched on", file: ROWS, find: FOLLOWED, put: "const on = switches?.[app] === true;" },
    { name: "a sentence explains the apps' switches", file: ROWS, find: GROUP, put: `${GROUP}              el("p", { class: "said" }, "Apps that are off show no count and no alert."),\n` },
    { name: "the apps' switches are gone where the device's is refused", file: ROWS, find: IF_APPS, put: `    ...(apps.length && state !== "refused"\n        ? [` },
    { name: "the apps' switches are gone where the browser has no such notifications", file: ROWS, find: IF_APPS, put: `    ...(apps.length && state !== "none"\n        ? [` },
    { name: "a browser with no such notifications is shown the device's switch", file: ROWS, find: DEVICE_ROWS, put: `...[el("div", { class: "rule" }), notifySwitch(el, state === "none" ? "ask" : state, NOTIFY_SWITCH)],` },
    { name: "a press on an app's switch turns nothing", file: MOCK, find: TURN, put: "        return draw();" },
    { name: "a press on an app's switch turns another app's", file: MOCK, find: TURN, put: "        turnBadge(apps[1].app);\n        return draw();" },
    { name: "an app's switch switches the device's off too", file: MOCK, find: TURN, put: "        turnBadge(badged.dataset.app);\n        notifyKept.turn(false);\n        return draw();" },
    { name: "an app that is switched off is followed all the same", file: MOCK, find: FOLLOW, put: "apps.map((one) => one.app));" },
    { name: "one app switched off stops every app", file: BADGE, find: "apps.filter((app) => followsBadge(switches, app));", put: "(Object.keys(switches ?? {}).length ? [] : [...apps]);" },
    { name: "an app's switch cannot be turned on again", file: BADGE, find: "return on ? others : { ...others, [app]: false };", put: "return { ...others, [app]: false };" },
    { name: "an app followed no longer loses what was seen of it", file: KEEPER, find: "        following.delete(app);\n", put: "        following.delete(app);\n        marks.delete(app);\n" },
    { name: "an app's switch is not kept", file: MOCK, find: "        localStorage.setItem(SWITCHES_KEPT, JSON.stringify(badgeSwitches));\n", put: "        void SWITCHES_KEPT;\n" },
];

await faultRun({ faults: FAULTS, walk: "notify-mock.mjs", me: "notify-faults.mjs", scratchName: "notify-faults" });
