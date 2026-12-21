// THE BELL BY THE ACCOUNT'S NAME, AND THE LIST IT OPENS ("Alerts"): what the apps would tell the person now (badges.ts).
//
// THE BELL carries the number of notices the person has not seen on this device, written as an icon's count is
// (badge-core.ts `countText`); none to see: the bell alone. THE LIST is headed "Alerts", the newest first across the
// apps. A row is ONE PRESS (it brings its app forward at the notice's place):
//     the app's mark and its listed name, AS HOME DRAWS THEM, and how long ago;
//     under them the notice's two lines, the app's own words.
// HOME CANNOT CHECK AN APP'S WORDS: they are put in the page AS TEXT, never as markup, and always under the name and
// the mark that are Home's. A row that was not seen when the list was opened is marked (`new`). Nothing to list:
// "No alerts".
//
// WHILE THE PERSON WAS NEVER ASKED whether Home may raise the system's notifications (notify-core.ts `notifyState` is
// "ask"), the switch "Notifications" stands at the top of the list, off (notify-settings.ts `notifySwitch`): the press
// that asks the browser. It is Home's own row, not a notice, and is there whether or not there is anything to list.
//
// WHILE THE LIST IS NOT LIVE (`notLive`: the node tells this page of no block, so what is listed is as of the last
// moment and nothing in it changes by itself; badges.ts), ITS TITLE CARRIES HOME'S ONE SIGN OF "NO NETWORK": the line
// that is the fuel bar without its green (dock.css `.fuel.off`, its tip "No network"), under the title as the fuel's
// line is under the account's name. No sentence says it. Live: the title alone, and no such line.
//
// Built with the dock's own `el` and `mark`, handed in: this file touches no page, and is tested without one.
import { countText } from "./badge-core";
import type { AlertRow } from "./badges";
import { NO_NETWORK } from "./host-link";
import { notifySwitch } from "./notify-settings";

type El = <K extends keyof HTMLElementTagNameMap>(tag: K, attrs?: Record<string, string>, ...kids: (Node | string)[]) => HTMLElementTagNameMap[K];

/** The bell's id in the bar, and its list's. */
export const ALERTS_BELL = "alerts";
export const ALERTS_PANEL = "panel-alerts";
/** What a row is pressed by: the app, and the notice's id in digits. */
export const ALERT_APP = "data-alert-app";
export const ALERT_ID = "data-alert-id";
export const ALERTS_HEAD = "Alerts";
export const ALERTS_NONE = "No alerts";
/** The id of the switch "Notifications" at the top of the list. */
export const ALERTS_ASK = "alerts-ask";
/** The id of the line under the title while the list is not live. */
export const ALERTS_NOT_LIVE = "alerts-not-live";

/** The bell's words for who does not see it: what it opens, and how many are new. */
export const bellLabel = (unseen: number): string => (countText(unseen) ? `${ALERTS_HEAD}, ${countText(unseen)} new` : ALERTS_HEAD);

/** The bell: `unseen` notices were not seen (0: no number, and the bell stays); `open`: its list is. */
export const alertsBell = (el: El, unseen: number, open: boolean): HTMLElement =>
    el(
        "button",
        { id: ALERTS_BELL, class: "btn", type: "button", "aria-label": bellLabel(unseen), "aria-haspopup": "true", "aria-expanded": String(open), "aria-controls": ALERTS_PANEL },
        el("span", { class: "bell", "aria-hidden": "true" }),
        ...(countText(unseen) ? [el("span", { class: "count", "aria-hidden": "true" }, countText(unseen))] : []),
    );

/** The list: `rows` as badges.ts gives them, `name` the app's listed name. `ask`: the person was never asked whether Home may notify them. `notLive`: what is listed is as of the last moment. */
export const alertsPanel = (el: El, mark: (app: string, name: string) => Node, rows: readonly AlertRow[], name: (app: string) => string, ask = false, notLive = false): (Node | string)[] => [
    el("h2", { class: "alerts-head" }, ...(notLive ? [el("span", { class: "alerts-title" }, ALERTS_HEAD, el("span", { id: ALERTS_NOT_LIVE, class: "fuel off", role: "img", "aria-label": NO_NETWORK, title: NO_NETWORK }, el("i")))] : [ALERTS_HEAD])),
    ...(ask ? [notifySwitch(el, "ask", ALERTS_ASK)] : []),
    ...(rows.length
        ? rows.map((row) =>
              el(
                  "button",
                  { class: `alert${row.fresh ? " new" : ""}`, type: "button", [ALERT_APP]: row.app, [ALERT_ID]: row.id },
                  mark(row.app, name(row.app)),
                  el("span", { class: "alert-words" }, el("span", { class: "alert-from" }, el("span", { class: "alert-app" }, name(row.app)), el("span", { class: "alert-ago" }, row.ago)), el("b", { class: "alert-title" }, row.title), el("span", { class: "alert-text" }, row.text)),
              ),
          )
        : [el("p", { class: "alerts-none" }, ALERTS_NONE)]),
];
