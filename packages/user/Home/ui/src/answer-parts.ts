// HOME · THE BROWSER'S PARTS FOR THE ANSWERS OF A QUESTION OF THE DOCK'S OWN (answer-hold.ts; issue 2945).
//
// common-lib's `standing` looks where the answers stand when the window says it changed, when the document's root or
// body changed its size, and when it is asked. A question of the dock's is drawn in a box of its own that lies OVER
// the page (the bar under the dock's top bar, a sheet, a notice), and that box changes its size with neither the
// window nor the document changing theirs: a person opens the "Details" of an action and the sheet grows; a line of
// the question wraps; the page above the sheet's foot says another height. THE SIZES OF THOSE BOXES ARE WATCHED TOO:
// the answers are looked at when one changes, with nobody having drawn and nobody having pressed, and an answer that
// moved is held, and drawn so, from there.
//
// (What moves an answer and changes no size of these is still seen at the press itself: answer-hold.ts looks there.)
import { type StandingParts, standingParts } from "../../../CommonApi/common/packages/common-lib/src/standing";

/**
 * The browser's parts (`now`: the page's clock, or a walk's), with the sizes of `boxes` among what is watched: the
 * boxes whose size moves the answers, as they are when a question is drawn (asked for anew for each question's watch).
 */
export const answerParts = (boxes: () => readonly (Element | null | undefined)[], now?: () => number): StandingParts => {
    const parts = standingParts(now);
    if (typeof ResizeObserver === "undefined") return parts;
    return {
        ...parts,
        sized: (run) => {
            const rest = parts.sized?.(run);
            const sizes = new ResizeObserver(run);
            for (const box of boxes()) if (box) sizes.observe(box);
            return () => {
                sizes.disconnect();
                rest?.();
            };
        },
    };
};
