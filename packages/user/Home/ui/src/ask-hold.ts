// HOME · THE SHEET OF ANOTHER APP'S QUESTION: WHEN ITS PAGE IS DRAWN, AND WHEN IT TAKES A PRESS OR A KEY (issue 2945).
//
// The page in the sheet is another app's, of another origin. The dock cannot see where its buttons are; it knows only
// what it does to the page's frame itself, and what the page says: its hello, and how tall it is (ask-sheet.ts). A
// SHEET THAT CHANGES ITS HEIGHT CHANGES WHAT IS SEEN OF THE PAGE IN IT: more of it or less, and a page that lays
// itself out by its window's height is laid out anew. Measured on a node (issue 2945): the frame went from the 160 px
// a sheet starts with to the page's 579 in one glide of about 120 ms, a new size at every picture; the page's buttons
// did not move inside the page, and lay under the frame's foot until the glide was over. NO PRESS THAT REACHED
// ANOTHER BUTTON THAN THE ONE AIMED AT HAS BEEN SHOWN. The rule is kept all the same (it costs a moment, and a page
// need not be laid out as that one was): A PRESS IS AN ANSWER ONLY TO WHAT STOOD STILL UNDER IT.
//
// THE RULE, kept here and nowhere else (ask-hold-frame.ts does it to the sheet and the frame; main.ts says what happened):
//   - THE PAGE IS NOT DRAWN before its hello was taken AND a height it said was given to the sheet. The hello alone
//     does not draw it: nobody sees the page in a sheet of another height than its own.
//   - A PAGE THAT SAYS HELLO AND NEVER A HEIGHT IS NEVER DRAWN and never takes a press or a key. Nothing is guessed
//     for it and no clock draws it: a sheet whose height nobody said may still move. (What the person is told in its
//     place is the dock's own line for a page that did not come up: main.ts `noPage`.)
//   - THE PAGE TAKES NO PRESS AND NO KEY until the frame's document has loaded, the page is drawn, and THE SHEET HAS
//     STOOD STILL for `holdMs`: counted from the LAST of the load, the hello and the last change of the height.
//     (The first of these is the hold the sheet always had: the asking page chose when it came up, and a press the
//     person was already making for that page is not this one's answer.)
//   - AND UNTIL THE SHEET HAS COME IN. The hold is not lifted while the sheet's own coming-in still runs (dock.css
//     `sheet-down`), however much time has passed: by this rule, and not because 200 ms happen to be fewer than the
//     hold's. A frame under a box that is being moved is not where a press is aimed: a walker's press on one was given
//     to the dock's own page and the page in the frame got nothing (seen with Playwright 1.65.1, which does not ask
//     what its press will hit where anything above a frame has a transform; issue 2945). ask-hold-frame.ts hears when
//     the coming-in ended; where nothing of the sheet moves, that is at once.
//   - EVERY LATER HEIGHT THAT IS NOT THE ONE THE SHEET HAS holds the page again, for the whole of `holdMs` from that
//     change. The same height said again changes nothing and holds nothing; neither does what is not a height
//     (ask-sheet.ts `sheetHeight`: not a number, not finite, zero, under zero).
//   - THE FIRST HOLD HOLDS THE KEYS TOO; A LATER ONE HOLDS THE POINTER ONLY (`sheetKeyed`). The first hold is the one
//     from the sheet's opening until its page was free once: a sheet that appears must not take a key the person
//     was pressing for something else. A height that changes AFTER the page was free once moves what is under the
//     pointer or a finger, and that is what is held; a key goes to what has the keys wherever that stands, so
//     taking the keys then would protect nothing the page's own buttons do not hold for themselves (the library's
//     `standing` holds them after a move), and it would break typing: a person who types in a field of the page as
//     the page grows would lose a second of letters, and their place, at every change.
//   - A PAGE THAT WENT ELSEWHERE in its frame is not drawn again, whatever it says.
//
// A HEIGHT IS GIVEN TO THE SHEET AT ONCE, IN ONE STEP (dock.css: the sheet's body has no glide; a height that was
// eased in changed the frame on every picture for as long, and the page in it was laid out anew at each; that glide
// was a change of size and no transform, and it is not what lost a press). So the moment a height is said is the
// moment the sheet last changed its size: THE RULE NEEDS NO WORD THAT A HEIGHT "HAS BEEN REACHED", and has none.
//
// Nothing here touches the page and nothing here reads a clock: every time is handed in, of one clock that never
// runs backwards (the caller's), in milliseconds.
// (The library's file by its path, as the dock reads every part of it: one constant of it is in the dock's own files.)
import { STANDING_MS } from "../../../CommonApi/common/packages/common-lib/src/standing";
import { sheetHeight } from "./ask-sheet";

/**
 * HOME'S HOLD: how long the sheet of another app's question must have stood still before its page takes a press or
 * a key, and how long each question Home draws itself takes none after it came up (main.ts `hostHeld`, `holdCarried`;
 * background-core.ts, signed-core.ts). THE FIGURE IS THE LIBRARY'S, `STANDING_MS`: how long a page that asks holds
 * its OWN buttons after they moved. HOME'S IS THAT AND A MARGIN OF ITS OWN, said here and nowhere else. The page in
 * the sheet hears of a move after the dock made it (a new size is told to it at a later picture), and counts from
 * then: a sheet Home no longer holds over a page that still holds its own buttons would look ready and take nothing.
 */
export const ASK_HOLD_MS = STANDING_MS + 200;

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
    /** The sheet has come in: nothing moves it any more. */
    readonly cameIn?: true;
    /** The page was free once: its first hold is over, and a hold from here on is a later one. */
    readonly freed?: true;
    /** The page went elsewhere in its frame. */
    readonly gone?: true;
};

/** How the sheet stands at one moment. */
export type SheetStands = {
    /** The page is drawn. */
    readonly shown: boolean;
    /** The page takes no press of the pointer or a finger. (And no key either while this is its first hold: `sheetKeyed`.) */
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

/** How the sheet stands at `now`. */
export const sheetStands = (sheet: SheetHold, now: number): SheetStands => {
    const { loadedAt, greetedAt, height, changedAt } = sheet;
    if (sheet.gone) return { shown: false, held: true, height, again: undefined };
    // (A height the sheet has was said at some time: `changedAt` is there whenever `height` is.)
    if (greetedAt === undefined || height === undefined || changedAt === undefined) return { shown: false, held: true, height, again: undefined };
    if (loadedAt === undefined) return { shown: true, held: true, height, again: undefined };
    // (Still coming in: whatever time has passed, it is held until something says it has come in.)
    if (!sheet.cameIn) return { shown: true, held: true, height, again: undefined };
    // (Still since the last thing that brought it up or moved it.)
    const free = Math.max(loadedAt, greetedAt, changedAt) + sheet.holdMs;
    return now < free ? { shown: true, held: true, height, again: free } : { shown: true, held: false, height, again: undefined };
};

/**
 * WHETHER THE PAGE MAY HAVE THE KEYS at `now`. Not before it is drawn, and not while it is FIRST held; from the moment
 * it was free once it may, for good, held again or not: A LATER HOLD HOLDS THE POINTER AND NOT THE KEYS. (Not a page
 * that went elsewhere: it is not drawn.)
 */
export const sheetKeyed = (sheet: SheetHold, now: number): boolean => {
    const stands = sheetStands(sheet, now);
    return stands.shown && (!stands.held || sheet.freed === true);
};

/**
 * The page says how tall it is. What is not a height, and the height the sheet has, change nothing; nor does a page
 * that went elsewhere. A height that changes while the sheet stands free ends the first hold for good: the page was
 * free once (by the clock that is handed in: whether anybody looked at the sheet meanwhile is not asked).
 */
export const sheetSaid = (sheet: SheetHold, said: unknown, now: number): SheetHold => {
    const tall = sheetHeight(said);
    if (sheet.gone || tall === undefined || tall === sheet.height) return sheet;
    // (THE FIRST HOLD IS OVER where the sheet stands free as its height changes; and what is over stays over: `...sheet`.)
    const over = !sheetStands(sheet, now).held;
    return { ...sheet, height: tall, changedAt: now, ...(over ? { freed: true as const } : {}) };
};

/** The sheet has come in: its coming-in ended, or nothing of it moves at all. */
export const sheetCameIn = (sheet: SheetHold): SheetHold => (sheet.cameIn ? sheet : { ...sheet, cameIn: true });

/** The page went elsewhere in its frame: it is not drawn again and takes nothing, whatever it says after. */
export const sheetGone = (sheet: SheetHold): SheetHold => (sheet.gone ? sheet : { ...sheet, gone: true });
