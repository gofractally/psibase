// THE MARGIN FORM'S LINES GIVE WAY BEFORE THE FORM LEAVES THE WINDOW (a layout choice of the page's, changeable).
// Where the form would end under the window's bottom edge, the lines between its fields and its button are held to
// the room that is left and scroll inside it, so that the fields and the button stay in view. This is the rule of
// how high; the form measures (components/margin.tsx `useHeldLines`).

/** The least the lines are held to: three of them. With less room than this nothing is held. */
export const LEAST_LINES = 56;

/**
 * The height the lines are held to, in whole pixels, or null where nothing is held. `whole`: the lines' own height
 * with nothing held. `room`: what the window leaves for them, with the rest of the form over and under them.
 * THEY FIT (to the half pixel a browser rounds by): null; nothing is held and nothing scrolls. THEY DO NOT, and the
 * room is `least` or more: the room. LESS ROOM THAN THAT: null; the form stays as it is, and the page scrolls.
 */
export const heldHeight = (whole: number, room: number, least: number = LEAST_LINES): number | null => (whole <= room + 0.5 || room < least ? null : Math.floor(room));
