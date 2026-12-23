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
// WHAT THE FILE HOLDS IS NO RECORD, AND THE PERSON MAY START ANEW (settings-kept.ts `anewOffered`): one press under
// the reason (`anewRow`), and Home's own question before anything is written (`anewQuestion`): what goes, one line
// each, and what stays. What the press and the question do is settings-anew.ts.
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

/** What starts new settings is pressed by (`data-do`), in Settings and in Home's question; and what leaves the question. */
export const ANEW_DO = "settings-anew";
export const ANEW_YES = "settings-anew-yes";
export const ANEW_NO = "settings-anew-no";
/** The question's id. */
export const ANEW_ASK = "settings-anew-ask";
/** EVERY WORD OF STARTING ANEW. `goes`: what the record holds, as Settings and the home screen name it, one line each. */
export const ANEW_WORDS = {
    press: "Start with new settings",
    starting: "Starting…",
    title: "Start with new settings?",
    lead: "What was kept for this account cannot be read. New settings take its place:",
    goes: ["Appearance", "How your home screen is arranged", "Apps that may reach you when closed", "Apps that may use camera and microphone", "Apps blocked from asking for approvals", "Hosts you did not allow"],
    stays: "Your accounts, your apps and your files stay as they are.",
    no: "Cancel",
    changed: "Your settings were changed from somewhere else just now, so nothing was started anew. They are shown as they are.",
    failed: (why: string) => `New settings were not started: ${why}`,
} as const;
/** The one press that starts anew, under the reason; none where it is not offered. `busy`: it was pressed and answered, and the write is on its way. */
export const anewRow = (el: El, offered: boolean, busy: boolean): Node[] =>
    offered ? [el("button", { class: "press", type: "button", id: ANEW_DO, "data-do": ANEW_DO, ...(busy ? { disabled: "", "aria-busy": "true" } : {}) }, busy ? ANEW_WORDS.starting : ANEW_WORDS.press)] : [];
/** HOME'S OWN QUESTION BEFORE ANYTHING IS WRITTEN: what goes, one line each; what stays; "Cancel", which has the keyboard when it comes, and the one press that starts anew. */
export const anewQuestion = (el: El): HTMLDialogElement =>
    el(
        "dialog",
        { id: ANEW_ASK, "aria-labelledby": `${ANEW_ASK}-title` },
        el("h2", { id: `${ANEW_ASK}-title` }, ANEW_WORDS.title),
        el("p", {}, ANEW_WORDS.lead),
        el("ul", {}, ...ANEW_WORDS.goes.map((line) => el("li", {}, line))),
        el("p", { class: "stays" }, ANEW_WORDS.stays),
        el("div", { class: "answers" }, el("button", { class: "press quiet", type: "button", "data-do": ANEW_NO, autofocus: "" }, ANEW_WORDS.no), el("button", { class: "press", type: "button", "data-do": ANEW_YES }, ANEW_WORDS.press)),
    );
