// HOME · "ERASE WHAT THIS BROWSER KEPT", THE ROWS (the rules: erase-core.ts; gofractally/psibase#3342): rows of Home's
// settings, the last card of "General" (main.ts `settingsRows`), built as the other rows are. A rule, then:
//
//   - THE ONE PRESS, which says in itself what is erased and that it cannot be undone. It asks; it erases nothing.
//     Where the word would not be taken it is disabled, and the reason stands under it and describes it.
//   - or, in its place, THE QUESTION ("for every account in this browser?") with "Erase" and "Cancel". While the
//     erasing runs the progress is on "Erase" itself: it is busy, with the browser's own bar that moves in it (no
//     clock of Home's: the frame's answer ends it), and neither press is taken.
//   - under the one press, after an erasing: that it is erased, as a line that is announced; or why not, as an alert.
//
// Every word is Home's own (`ERASE_WORDS`); the frame's word for a failure is never shown.
import { ERASE_WORDS, type EraseShown } from "./erase-core";

type El = <K extends keyof HTMLElementTagNameMap>(tag: K, attrs?: Record<string, string>, ...kids: (Node | string)[]) => HTMLElementTagNameMap[K];

/** What each press is of: `data-do`. The first press (it asks), "Erase" (the second press: it does it), "Cancel". */
export const ERASE_ASK = "erase-ask";
export const ERASE_YES = "erase-yes";
export const ERASE_NO = "erase-no";

/** The rows, for what is to be shown now. */
export const eraseRows = (el: El, shown: EraseShown): Node[] => {
    const rule = el("div", { class: "rule" });
    if (shown.is === "asked" || shown.is === "running") {
        const running = shown.is === "running";
        return [
            rule,
            el(
                "div",
                { class: "choice", id: "erase-confirm", role: "group", "aria-labelledby": "erase-ask" },
                el("span", { id: "erase-ask" }, ERASE_WORDS.ask),
                el(
                    "div",
                    { class: "row" },
                    el("button", { class: "press", type: "button", id: "erase-yes", "data-do": ERASE_YES, ...(running ? { disabled: "", "aria-busy": "true" } : {}) }, ERASE_WORDS.yes, ...(running ? [el("progress", { "aria-label": ERASE_WORDS.running })] : [])),
                    el("button", { class: "press quiet", type: "button", id: "erase-no", "data-do": ERASE_NO, ...(running ? { disabled: "" } : {}) }, ERASE_WORDS.no),
                ),
            ),
        ];
    }
    const off = shown.is === "disabled";
    const line =
        shown.is === "erased"
            ? el("p", { class: "said", id: "erase-said", role: "status" }, ERASE_WORDS.erased)
            : shown.is === "failed"
              ? el("p", { class: "said", id: "erase-said", role: "alert" }, ERASE_WORDS.why[shown.why])
              : shown.is === "disabled"
                ? el("p", { class: "said", id: "erase-said" }, ERASE_WORDS.off[shown.why])
                : undefined;
    return [
        rule,
        el("button", { class: "item", type: "button", id: "erase-kept", "data-do": ERASE_ASK, ...(off ? { disabled: "", "aria-describedby": "erase-said" } : {}) }, el("div", {}, ERASE_WORDS.name, el("small", {}, ERASE_WORDS.about))),
        ...(line ? [line] : []),
    ];
};
