// THE MARGIN FORM'S LINES GIVE WAY BEFORE THE FORM LEAVES THE WINDOW (a layout choice of the page's, changeable).
// Where the form would end under the window's bottom edge, the lines between its fields and its button are held to
// the room that is left and scroll inside it, so that the fields and the button stay in view. This is the rule of
// how high: to whole lines, never to a part of one; the form measures (components/margin.tsx `useHeldLines`).

/** The fewest lines the held box shows: one, whole. With room for none nothing is held. */
export const LEAST_LINES = 1;

/**
 * The height the lines are held to, or null where nothing is held. `ends`: where each line ends, from the top of the
 * lines' box with nothing held, in order (the last: the lines' own height). `room`: what the window leaves for them,
 * with the rest of the form over and under them.
 * THEY FIT (to the half pixel a browser rounds by): null; nothing is held and nothing scrolls. THEY DO NOT: AS MUCH OF
 * THE ROOM AS ENDS AT THE FOOT OF A LINE, so that no line is cut by the box's edge: the lines in view are whole, and
 * the rest is scrolled to. ROOM FOR FEWER THAN `least` WHOLE LINES: null; the form stays as it is, and the page
 * scrolls.
 */
export const heldHeight = (ends: readonly number[], room: number, least: number = LEAST_LINES): number | null => {
    const fit = ends.filter((end) => end <= room + 0.5);
    return fit.length === ends.length || fit.length < least ? null : fit[fit.length - 1];
};
