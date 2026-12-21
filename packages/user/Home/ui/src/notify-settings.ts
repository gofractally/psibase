// HOME · NOTIFICATIONS, THE SWITCHES: rows of Home's settings (the full frame, settings.ts), built as its other
// switches are, and the same switch as a row of the list of alerts (alerts-panel.ts).
//
// THE SWITCH "Notifications" is this device's: whether Home raises the system's own notifications for what the apps
// tell (notify-core.ts). It is drawn from what `notifyState` says:
//   "ask"      off; a press asks the browser (the only way the browser's permission is ever asked for)
//   "on"       on; a press switches it off on this device
//   "off"      off; a press switches it on again
//   "refused"  the person refused the browser's question. THE SWITCH IS OFF AND SAYS SO BY ITS SHAPE: it cannot be
//              pressed (the browser's own settings alone can change it), its bell is struck through and its track is
//              an outline. No sentence.
//   "none"     this browser has no such notifications: there is no switch.
//
// UNDER IT, ONE SWITCH FOR EACH APP THE PERSON ADDED ("Badges and alerts"), with the app's mark and listed name as Home
// draws them: whether Home follows that app's badge (badge-core.ts `followsBadge`). Off: Home asks that app nothing,
// and shows no count and no alert of it. On from the start. These are the account's, and are there whatever the
// device's switch says: a count and the list need no permission of the browser.
import { type BadgeSwitches, followsBadge } from "./badge-core";
import type { NotifyState } from "./notify-core";

type El = <K extends keyof HTMLElementTagNameMap>(tag: K, attrs?: Record<string, string>, ...kids: (Node | string)[]) => HTMLElementTagNameMap[K];

/** What the device's switch is pressed by (`data-do`), wherever it is drawn; and an app's switch, whose app is `data-app`. */
export const NOTIFY_DO = "notify";
export const BADGE_DO = "badge-switch";
/** The device's switch by its name; its id in Settings; and the name over the apps' switches. */
export const NOTIFY_NAME = "Notifications";
export const NOTIFY_SWITCH = "notify-switch";
export const BADGES_NAME = "Badges and alerts";
export const BADGES_GROUP = "badge-switches";

/** THE SWITCH "Notifications" as a row, with the id `id`: a bell, its name, and the switch. Refused: off, struck, and not to be pressed. */
export const notifySwitch = (el: El, state: Exclude<NotifyState, "none">, id: string): HTMLElement => {
    const refused = state === "refused";
    return el(
        "button",
        { class: `item switch-row notify-row${refused ? " cant" : ""}`, type: "button", id, role: "switch", "aria-checked": String(state === "on"), "data-do": NOTIFY_DO, ...(refused ? { disabled: "", "aria-disabled": "true" } : {}) },
        el("span", { class: "notify-mark", "aria-hidden": "true" }, el("span", { class: "bell" })),
        el("div", {}, NOTIFY_NAME),
        el("span", { class: `switch${state === "on" ? " on" : ""}`, "aria-hidden": "true" }),
    );
};

/**
 * The rows: the device's switch in a frame of its own (none where the browser has no such notifications), then the
 * apps' switches in theirs, under their name, in the order the apps are handed in (a name ends the frame before it). `apps`: each app the person added, with its
 * listed name and its mark as Home draws them. `switches`: the account's (badge-core.ts). No app: no group.
 */
export const notifyRows = (el: El, state: NotifyState, apps: readonly { app: string; name: string; mark: Node }[], switches: BadgeSwitches | undefined): Node[] => [
    ...(state === "none" ? [] : [el("div", { class: "rule" }), notifySwitch(el, state, NOTIFY_SWITCH)]),
    ...(apps.length
        ? [
              el("div", { class: "head", id: BADGES_GROUP }, el("span", {}, BADGES_NAME)),
              ...apps.map(({ app, name, mark }) => {
                  const on = followsBadge(switches, app);
                  return el("button", { class: "item switch-row badge-row", type: "button", role: "switch", "aria-checked": String(on), "data-do": BADGE_DO, "data-app": app }, mark, el("div", {}, name), el("span", { class: `switch${on ? " on" : ""}`, "aria-hidden": "true" }));
              }),
          ]
        : []),
];
