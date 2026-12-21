// HOME · THE SHEET OF ANOTHER APP'S QUESTION: WHEN ITS PAGE IS DRAWN, AND WHEN IT TAKES A PRESS OR A KEY (issue 2945).
//
// The page in the sheet is another app's, of another origin. The dock cannot see where its buttons are; it knows only
// what it does to the page's frame itself, and what the page says: its hello, and how tall it is (ask-sheet.ts). A
// SHEET THAT CHANGES ITS HEIGHT MOVES WHAT IS IN IT: a page laid out in the 160 px a sheet starts with is laid out
// again when the sheet is made as tall as the page says, and its buttons are then somewhere else. A press aimed at
// "Decline" where it was first seen landed where "Approve" then was.
//
// THE RULE, kept here and nowhere else:
//   - THE PAGE IS NOT DRAWN before its hello was taken AND a height it said was given to the sheet. The hello alone
//     does not draw it: nobody sees the page in a sheet of another height than its own.
//   - A PAGE THAT SAYS HELLO AND NEVER A HEIGHT IS NEVER DRAWN and never takes a press or a key. Nothing is guessed
//     for it and no clock draws it: a sheet whose height nobody said may still move. (What the person is told in its
//     place is the dock's own line for a page that did not come up: main.ts `noPage`.)
//   - THE PAGE TAKES NO PRESS AND NO KEY until the frame's document has loaded, the page is drawn, and THE SHEET HAS
//     STOOD STILL for `holdMs`: counted from the LAST of the load, the hello and the last change of the height.
//     (The first of these is the hold the sheet always had: the asking page chose when it came up, and a press the
//     person was already making for that page is not this one's answer.)
//   - EVERY LATER HEIGHT THAT IS NOT THE ONE THE SHEET HAS holds the page again, for the whole of `holdMs` from that
//     change. The same height said again changes nothing and holds nothing; neither does what is not a height
//     (ask-sheet.ts `sheetHeight`: not a number, not finite, zero, under zero).
//   - A PAGE THAT WENT ELSEWHERE in its frame is not drawn again, whatever it says.
//
// Nothing here touches the page and nothing here reads a clock: every time is handed in, of one clock that never
// runs backwards (the caller's), in milliseconds.
import { sheetHeight } from "./ask-sheet";

export type SheetHold = {
    /** How long the sheet must have stood still before its page takes a press or a key. */
    readonly holdMs: number;
    /** When the frame's document loaded (the first load: a later one is the page's own doing, `sheetGone`). */
    readonly loadedAt?: number;
    /** When the page's hello was taken. */
    readonly greetedAt?: number;
    /** The height the sheet has of the page's saying, and when it last became another. */
    readonly height?: number;
    readonly changedAt?: number;
    /** The page went elsewhere in its frame. */
    readonly gone?: true;
};

/** How the sheet stands at one moment. */
export type SheetStands = {
    /** The page is drawn. */
    readonly shown: boolean;
    /** The page takes no press and no key. */
    readonly held: boolean;
    /** The height the sheet's body is to have of the page's saying; undefined: none was said, and the style sheet's own stands. */
    readonly height: number | undefined;
    /** While held by the clock alone: when the hold ends if nothing happens before (to be looked at again then). Undefined: held until something happens, or not held. */
    readonly again: number | undefined;
};

/** A sheet comes up for a page: nothing of the page is known yet. */
export const sheetOpened = (holdMs: number): SheetHold => ({ holdMs });

/** The frame's document loaded. (Only the first load is the dock's: slot.ts.) */
export const sheetLoaded = (sheet: SheetHold, now: number): SheetHold => (sheet.loadedAt !== undefined ? sheet : { ...sheet, loadedAt: now });

/** The page's hello was taken (by the slot's rule, slot.ts). Said again, it is the same hello. */
export const sheetGreeted = (sheet: SheetHold, now: number): SheetHold => (sheet.greetedAt !== undefined ? sheet : { ...sheet, greetedAt: now });

/** The page says how tall it is. What is not a height, and the height the sheet has, change nothing; nor does a page that went elsewhere. */
export const sheetSaid = (sheet: SheetHold, said: unknown, now: number): SheetHold => {
    const tall = sheetHeight(said);
    if (sheet.gone || tall === undefined || tall === sheet.height) return sheet;
    return { ...sheet, height: tall, changedAt: now };
};

/** The page went elsewhere in its frame: it is not drawn again and takes nothing, whatever it says after. */
export const sheetGone = (sheet: SheetHold): SheetHold => (sheet.gone ? sheet : { ...sheet, gone: true });

/** How the sheet stands at `now`. */
export const sheetStands = (sheet: SheetHold, now: number): SheetStands => {
    const { loadedAt, greetedAt, height, changedAt } = sheet;
    if (sheet.gone) return { shown: false, held: true, height, again: undefined };
    // (A height the sheet has was said at some time: `changedAt` is there whenever `height` is.)
    if (greetedAt === undefined || height === undefined || changedAt === undefined) return { shown: false, held: true, height, again: undefined };
    if (loadedAt === undefined) return { shown: true, held: true, height, again: undefined };
    // (Still since the last thing that brought it up or moved it.)
    const free = Math.max(loadedAt, greetedAt, changedAt) + sheet.holdMs;
    return now < free ? { shown: true, held: true, height, again: free } : { shown: true, held: false, height, again: undefined };
};
