// THE LINES OF AN ORDER GIVE WAY BEFORE THE FORM LEAVES THE WINDOW (a layout choice of the page's, changeable).
// Where the form would end under the window's bottom edge, the lines between its fields and its button are held to
// the room that is left and scroll inside it, so that the fields and the button stay in view. This is the rule of
// how high, and of which lines are then in view: to whole lines, never to a part of one, and the lines that say what
// the order costs are the last to leave. The form measures (components/form.tsx `useHeldLines`).

/** The fewest lines the held box shows: one, whole. With room for none nothing is held. */
export const LEAST_LINES = 1;

/** A line of the list as it stands with nothing held: how high it is, and the gap over it where a line stands right over it. */
export type Line = { high: number; gap: number };
/**
 * How a list is held. `high`: the height of its lines in view, with the gaps between them. `shows`: how many whole
 * lines that is. `kept`: the lines that stay in view whatever the list is scrolled to (their places in the list, in
 * the list's own order). `first`: the kept lines are all the room has, so the list BEGINS with them and the others
 * are a scroll away under them; false: the kept lines stand at the list's foot and the others pass under them.
 */
export type Hold = { high: number; shows: number; kept: number[]; first: boolean };

/**
 * HOW A LIST OF LINES IS HELD TO ITS ROOM, or null where nothing is held. `lines`: every line of the list, in its
 * order. `room`: what there is for the lines themselves, with the gaps between them. `units`: the lines that leave
 * last (their places in `lines`), in the order they are kept; a unit is one line, or lines that stay or leave
 * together (a fee and, right under it, the surcharge inside it).
 * THEY ALL FIT (to the half pixel a browser rounds by): null; nothing is held and nothing scrolls.
 * THEY DO NOT: THE ROOM IS GIVEN TO WHOLE LINES, so that no line is cut by the box's edge. First to the units, in
 * their order: A UNIT IS KEPT WHERE IT FITS WHOLE in what is left, and one that does not fit whole is passed over
 * for the next that fits (so a unit of two lines is never broken in two). Then to the other lines, in the list's own
 * order, as far as each fits whole. What is kept stays in view; the rest is scrolled to.
 * ROOM FOR FEWER THAN `least` WHOLE LINES: null; the form stays as it is, and the page scrolls.
 */
export const hold = (lines: readonly Line[], units: readonly (readonly number[])[], room: number, least: number = LEAST_LINES): Hold | null => {
    // (what lines take standing one under the other: each its height, and the gap over each but the topmost)
    const takes = (set: readonly number[]) => set.reduce((sum, i) => sum + lines[i].high + lines[i].gap, 0) - (set.length ? lines[Math.min(...set)].gap : 0);
    const fits = (set: readonly number[]) => takes(set) <= room + 0.5;
    if (fits(lines.map((_, i) => i))) return null;
    const shown: number[] = [];
    for (const unit of units) if (unit.length > 0 && fits([...shown, ...unit])) shown.push(...unit);
    const kept = [...shown].sort((a, b) => a - b);
    for (let i = 0; i < lines.length; i++) {
        if (kept.includes(i)) continue;
        if (!fits([...shown, i])) break;
        shown.push(i);
    }
    return shown.length < least ? null : { high: takes(shown), shows: shown.length, kept, first: shown.length === kept.length };
};
