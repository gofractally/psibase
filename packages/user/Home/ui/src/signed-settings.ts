// HOME · THE RECORD OF WHAT THIS BROWSER SENT, THE SWITCHES (the rules: signed-core.ts): rows of Home's settings, in
// the section where the other things an app may do are (main.ts `settingsRows`, "apps"), built as those rows are.
// EVERY APP THAT HAS A LINE HAS ONE SWITCH, "Can see your activity", AND AN APP WITH NO LINE HAS NONE:
//
//   an app that also has the switch "Background transactions": this switch is the row directly under that one, in
//   the same frame, with the same words and no second mark (`signedBeside`, handed to background-settings.ts); where
//   Home's sentence that the other switch was not turned stands between the two, this one begins a frame of its
//   own, and says whose it is as a row of its own does;
//   an app that has only this switch: a row of its own, with the app's mark and name as Home says them and the
//   switch's words under the name, in a group under Home's name for it (`signedRows`).
//
// A switch shows what the supervisor's list says. WHERE NOTHING CHANGED, HOME SAYS SO IN ITS OWN WORDS
// (`SIGNED_WORDS.notKept`, `.notRead`, `.whySwitch`): under the row of a switch whose line was not written; and, where
// the list could not be read, in the group's place, with the press that reads it again. The supervisor's own word for
// why is never shown. Nothing an app wrote is in any of these rows.
import type { SignedLine } from "./hooks";
import { SIGNED_NAME, SIGNED_WORDS, type SignedSwitchesSaid } from "./signed-core";

type El = <K extends keyof HTMLElementTagNameMap>(tag: K, attrs?: Record<string, string>, ...kids: (Node | string)[]) => HTMLElementTagNameMap[K];
/** An app as Home names it, and its mark. */
type Named = (account: string) => { name: string; mark: Node };

/** What a row of these is pressed by: `data-do` of the row; its app is `data-app`. And "Try again", where the list could not be read. */
export const SIGNED_DO = "signed";
export const SIGNED_AGAIN = "signed-again";

/** One app's switch, and under it why its line was not written, where it was not. `also`: it stands under that app's other switch, whose row has the app's mark and name. */
const switchOf = (el: El, line: SignedLine, said: SignedSwitchesSaid, app: Named, also: boolean): Node[] => {
    const { name, mark } = app(line.app);
    const made = el(
        "button",
        { class: `item switch-row signed-row${also ? " also" : ""}`, type: "button", role: "switch", "aria-checked": String(line.allowed), "aria-label": `${name}: ${SIGNED_WORDS.switch}`, "data-do": SIGNED_DO, "data-app": line.app },
        // (Under the app's other switch the mark's place is kept, empty: the words stand under the app's name.)
        also ? el("span", { class: "mark none", "aria-hidden": "true" }) : mark,
        also ? el("div", {}, SIGNED_WORDS.switch) : el("div", {}, name, el("small", {}, SIGNED_WORDS.switch)),
        el("span", { class: `switch${line.allowed ? " on" : ""}`, "aria-hidden": "true" }),
    );
    const refused = said.refused?.app === line.app ? said.refused : undefined;
    return refused ? [made, el("p", { class: "said", id: "signed-refused", role: "alert" }, `${SIGNED_WORDS.notKept(name)} ${SIGNED_WORDS.whySwitch[refused.why]}`)] : [made];
};

/**
 * What stands under the row of an app's other switch: this switch, where the app has a line (none: nothing). For the
 * supervisor's list as it is now; `said`: what was not written (signed-core.ts `SignedSwitchesSaid`). `apart`: a line
 * of Home's stands between that row and this one, which then has the app's mark and name itself.
 */
export const signedBeside =
    (el: El, lines: readonly SignedLine[], said: SignedSwitchesSaid, app: Named) =>
    (account: string, apart = false): Node[] => {
        const line = lines.find((one) => one.app === account);
        return line ? switchOf(el, line, said, app, !apart) : [];
    };

/**
 * The rows of the apps that have only this switch, in the list's order, under a rule and Home's name for it; where
 * every app with a line has its switch beside another (`beside`: the apps that do), nothing. Where the list could not
 * be read: Home's words for that, and the press that reads it again.
 */
export const signedRows = (el: El, lines: readonly SignedLine[], said: SignedSwitchesSaid, app: Named, beside: ReadonlySet<string>): Node[] => {
    const head = () => [el("div", { class: "rule" }), el("div", { class: "head" }, el("span", {}, SIGNED_NAME))];
    if (said.failed)
        return [
            ...head(),
            el("p", { class: "said", id: "signed-failed", role: "alert" }, said.failed.why ? `${SIGNED_WORDS.notRead} ${SIGNED_WORDS.whySwitch[said.failed.why]}` : SIGNED_WORDS.notRead),
            el("button", { class: "item", type: "button", id: "signed-again", "data-do": SIGNED_AGAIN }, el("div", {}, SIGNED_WORDS.again)),
        ];
    const alone = lines.filter((line) => !beside.has(line.app));
    return alone.length ? [...head(), ...alone.flatMap((line) => switchOf(el, line, said, app, false))] : [];
};
