// HOME · THE ROWS OF SETTINGS THAT SHOW AND CHANGE THE ACCOUNT'S SETTINGS RECORD (settings-kept.ts), as the dock's
// page (main.ts `settingsRows`) and its mock (launcher-mock.tsx) both draw them.
//
// HOW THINGS LOOK: three choices, the one that holds marked. A look that was never chosen shows as Auto.
//
// WHERE NOTHING CAN BE WRITTEN (a later build wrote the file, or what the file holds is no record: settings-kept.ts
// `cannotChange`) EVERY CONTROL THAT WOULD WRITE IS OFF, AND THE REASON STANDS BESIDE IT: one line with the rows
// (`offLine`), which each control that is off names as what describes it (`offAttrs`). Nothing waits for a press to
// fail.
//
// A CHANGE THAT WAS NOT KEPT (settings-kept.ts `notChanged`) is said in the dock's own corner with one press that
// takes it away (`saidLine`).
//
// This file imports types only.
import type { HomeSettings } from "./desk";

type El = <K extends keyof HTMLElementTagNameMap>(tag: K, attrs?: Record<string, string>, ...kids: (Node | string)[]) => HTMLElementTagNameMap[K];
export type Look = NonNullable<HomeSettings["appearance"]>;

/** The three looks, in the order they stand, each with its name. */
export const LOOKS: readonly (readonly [Look, string])[] = [["dark", "Dark"], ["auto", "Auto"], ["light", "Light"]];
/** What a look's choice is pressed by: `data-do` of its button is this and the look. */
export const LOOK_DO = "look-";
/** HOW THINGS LOOK NOW: the look the person chose; where they chose none, Auto. */
export const lookOf = (settings: Pick<HomeSettings, "appearance"> | undefined): Look => settings?.appearance ?? "auto";

/** The line that says why nothing can be changed: its id, which every control that is off names. */
export const SETTINGS_OFF = "settings-off";
/** What a control that would write the settings is drawn with: nothing more while they can be written; off, and described by the reason, while they cannot (`off`: the reason). */
export const offAttrs = (off: string | undefined): Record<string, string> => (off === undefined ? {} : { disabled: "", "aria-describedby": SETTINGS_OFF });
/** The reason, as a line with the rows; none while the settings can be written. */
export const offLine = (el: El, off: string | undefined): Node[] => (off === undefined ? [] : [el("p", { class: "said", id: SETTINGS_OFF, role: "status" }, off)]);

/** "Appearance": the three looks, the one that holds marked, and under them what that means. `off`: why none can be chosen now. */
export const appearanceRow = (el: El, settings: Pick<HomeSettings, "appearance"> | undefined, off: string | undefined): Node => {
    const now = lookOf(settings);
    return el(
        "div",
        { class: "choice", id: "me-appearance" },
        el("span", { id: "me-appearance-name" }, "Appearance"),
        el("div", { class: "seg", role: "radiogroup", "aria-labelledby": "me-appearance-name" }, ...LOOKS.map(([value, name]) => el("button", { type: "button", role: "radio", "aria-checked": String(value === now), "data-do": `${LOOK_DO}${value}`, ...offAttrs(off) }, name))),
        el("small", {}, now === "auto" ? "As this device is set, in every app" : `${now === "dark" ? "Dark" : "Light"}, in every app`),
    );
};

/** What the line about a change that was not kept is taken away by: `data-do` of its one press. */
export const SAID_OK = "settings-said-ok";
/** A change that was not kept, said: the words, and the one press that takes them away. */
export const saidLine = (el: El, words: string): Node[] => [el("p", {}, words), el("button", { class: "press quiet", type: "button", "data-do": SAID_OK }, "OK")];
