// HOME · ACTING IN THE BACKGROUND, THE SWITCHES (the rules: background-core.ts): rows of Home's settings, in the
// section where the other things an app may do are (main.ts `settingsRows`, "apps"), built as those rows are: a rule,
// the group's name, one line of Home's own under it (what these switches allow), and for each app that asked a row
// that is its switch, with the app's mark and name as Home says them and under the name what the app wrote when it
// asked, set apart as the app's own words (`.app-said`, background.css). An app that never asked has no row; where
// none asked there is nothing, not even the name or the line. What else Home has to set for an app that has a row
// here stands directly under that row (`beside`: signed-settings.ts, the switch "Can see your activity").
//
// WHERE NOTHING CHANGED, HOME SAYS SO IN ITS OWN WORDS (`BACKGROUND_WORDS.notKept`, `.notRead`, `.why`): under the
// row of a switch the supervisor did not turn; and, where its list could not be read, in the rows' place, with the
// press that reads it again. The supervisor's own word for why is never shown.
import { BACKGROUND_NAME, BACKGROUND_WORDS, type SwitchesSaid } from "./background-core";
import type { BackgroundRow } from "./hooks";

type El = <K extends keyof HTMLElementTagNameMap>(tag: K, attrs?: Record<string, string>, ...kids: (Node | string)[]) => HTMLElementTagNameMap[K];

/** What a row of these is pressed by: `data-do` of the row; its app is `data-app`. And "Try again", where the list could not be read. */
export const BACKGROUND_DO = "background";
export const BACKGROUND_AGAIN = "background-again";

/**
 * The rows, for the supervisor's list as it is now, in its order. `said`: what could not be read or was not turned
 * (background-core.ts `SwitchesSaid`). `app`: an app as Home names it, and its mark. `beside`: the rows that stand
 * directly under an app's row, where another switch of Home's is that app's too (none: nothing); `apart`: Home's
 * sentence that the row was not turned stands between, so that they begin a frame of their own.
 */
export const backgroundRows = (el: El, rows: readonly BackgroundRow[], said: SwitchesSaid, app: (account: string) => { name: string; mark: Node }, beside?: (account: string, apart: boolean) => Node[]): Node[] => {
    const head = () => [el("div", { class: "rule" }), el("div", { class: "head" }, el("span", {}, BACKGROUND_NAME))];
    if (said.failed)
        return [
            ...head(),
            el("p", { class: "said", id: "bg-failed", role: "alert" }, said.failed.why ? `${BACKGROUND_WORDS.notRead} ${BACKGROUND_WORDS.why[said.failed.why]}` : BACKGROUND_WORDS.notRead),
            el("button", { class: "item", type: "button", id: "bg-again", "data-do": BACKGROUND_AGAIN }, el("div", {}, BACKGROUND_WORDS.again)),
        ];
    if (!rows.length) return [];
    return [
        ...head(),
        el("p", { class: "said", id: "bg-group" }, BACKGROUND_WORDS.group),
        ...rows.flatMap((row) => {
            const { name, mark } = app(row.app);
            const made = el("button", { class: "item switch-row", type: "button", role: "switch", "aria-checked": String(row.on), "data-do": BACKGROUND_DO, "data-app": row.app }, mark, el("div", {}, name, ...(row.reason ? [el("small", { class: "app-said" }, row.reason)] : [])), el("span", { class: `switch${row.on ? " on" : ""}`, "aria-hidden": "true" }));
            const refused = said.refused?.app === row.app ? said.refused : undefined;
            return [made, ...(refused ? [el("p", { class: "said", id: "bg-refused", role: "alert" }, `${BACKGROUND_WORDS.notKept(name)} ${BACKGROUND_WORDS.why[refused.why]}`)] : []), ...(beside?.(row.app, refused !== undefined) ?? [])];
        }),
    ];
};
