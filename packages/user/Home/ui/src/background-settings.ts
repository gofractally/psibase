// HOME · ACTING IN THE BACKGROUND, THE SWITCHES (the rules: background-core.ts): rows of Home's settings, in the
// section where the other things an app may do are (main.ts `settingsRows`, "apps"), built as those rows are: a rule,
// the group's name, and for each app that asked a row that is its switch, with the app's mark and name as Home says
// them and under the name the reason the app gave. An app that never asked has no row; where none asked there is
// nothing, not even the name.
import { BACKGROUND_NAME } from "./background-core";
import type { BackgroundRow } from "./hooks";

type El = <K extends keyof HTMLElementTagNameMap>(tag: K, attrs?: Record<string, string>, ...kids: (Node | string)[]) => HTMLElementTagNameMap[K];

/** What a row of these is pressed by: `data-do` of the row; its app is `data-app`. */
export const BACKGROUND_DO = "background";

/** The rows, for the supervisor's list as it is now, in its order. `app`: an app as Home names it, and its mark. */
export const backgroundRows = (el: El, rows: readonly BackgroundRow[], app: (account: string) => { name: string; mark: Node }): Node[] =>
    rows.length
        ? [
              el("div", { class: "rule" }),
              el("div", { class: "head" }, el("span", {}, BACKGROUND_NAME)),
              ...rows.map((row) => {
                  const { name, mark } = app(row.app);
                  return el("button", { class: "item switch-row", type: "button", role: "switch", "aria-checked": String(row.on), "data-do": BACKGROUND_DO, "data-app": row.app }, mark, el("div", {}, name, el("small", {}, row.reason)), el("span", { class: `switch${row.on ? " on" : ""}`, "aria-hidden": "true" }));
              }),
          ]
        : [];
