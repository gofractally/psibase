// HOME · THE RULE OF THE QUESTION SHEET (ask-hold.ts) DONE TO THE SHEET AND TO THE FRAME OF ITS PAGE (issue 2945).
//
// main.ts makes the frame and hears what happens to it: the frame loaded, the page's hello was taken, the page said
// how tall it is, the page went elsewhere. It says each of these here, and THIS FILE DOES WHAT THE RULE SAYS, the
// same way wherever a sheet is made (the dock's page; the dummy-hooks page, where a walk presses a played page):
//   - `--ask-h` on the sheet: none as the sheet comes up (the style sheet's own height, and nothing of the sheet
//     before); then the height the page said, given AT ONCE (dock.css: no glide), and given before the frame is
//     uncovered, so that the page is first seen in a sheet of its own height;
//   - `data-waiting` on the frame while the page is not drawn (dock.css: not drawn);
//   - `inert` on the frame while the page is held: no press, and the person's Tab does not walk into it;
//   - AND IT HEARS WHEN THE SHEET HAS COME IN (`up`): the page is held while anything the frame is in still moves;
//   - the class `hold` on the sheet while the page is held (dock.css: the pointer, and the cursor that says wait);
//     not for a page that went elsewhere, which nobody waits for.
//
// THE KEYS. The pointer alone is not enough: a button of the page that has the keys takes Enter and Space wherever
// it now stands. AS A HOLD BEGINS WITH THE KEYS IN THE PAGE THEY ARE PUT ON THE SHEET'S TITLE BAR (the dock's own
// place for them, where they were as the sheet came up). Not `blur()` on the frame: Playwright's WebKit 27.2 then
// leaves the frame's document with the keys (seen: Enter reached the page). AND `inert` DOES NOT KEEP A PAGE FROM
// PUTTING THE KEYS ON A BUTTON OF ITS OWN BY ITS OWN SCRIPT (seen: that WebKit lets a framed page at any time,
// Chromium 159 one the person pressed in a moment ago; the frame was `inert` both times). So whoever made the
// sheet says when the keys moved (`keysMoved`: its window's blur, a task later), and KEYS THAT GOT INTO A HELD PAGE
// ARE PUT BACK ON THE TITLE BAR. Between the page's taking them and that, the page has them: a page that takes them
// over and over has them part of the time. That is the limit of what can be done from outside a frame.
// WHEN A HOLD ENDS THE KEYS GO TO THE PAGE, which is where the person's answer goes (and the page's own "wait a
// moment" starts from its window's focus): `focus({ preventScroll: true })`, so that nothing of the dock's is
// scrolled for it. NOT WHERE THE PERSON PUT THE KEYS ON SOMETHING ELSE MEANWHILE (the sheet's close, the dock's
// top bar): keys taken from there would send an Enter meant for that into the page.
//
// This file names no browser object and reads no clock of its own: it is given the sheet, the frame, the sheet's
// title bar, the clock and what has the keys.
import { sheetCameIn, sheetGone, sheetGreeted, sheetLoaded, sheetOpened, sheetSaid, sheetStands } from "./ask-hold";

/** A box the frame is in, and the next one out: what of it is being moved now, each with the word of its ending. */
export type FrameBox = {
    getAnimations?(): readonly { readonly finished: { then(ended: () => void, back: () => void): unknown }; readonly effect?: { getComputedTiming(): { endTime?: unknown } } | null }[];
    readonly parentElement: FrameBox | null;
};
/** What is done to the frame of the page. */
export type HeldFrame = {
    dataset: { waiting?: string };
    toggleAttribute(name: string, force?: boolean): boolean;
    focus(options?: { preventScroll?: boolean }): void;
    readonly contentWindow: { focus(): void } | null;
    readonly parentElement: FrameBox | null;
};
/** What is done to the sheet (`#ask`). */
export type HeldSheet = {
    style: { setProperty(name: string, value: string): void; removeProperty(name: string): unknown };
    classList: { toggle(name: string, force?: boolean): boolean };
};
/** The clock: one that never runs backwards, in milliseconds; and its way to come back later (what `later` gives is what `never` takes). */
export type HoldClock = {
    now(): number;
    later(run: () => void, ms: number): unknown;
    never(timer: unknown): void;
};

export type AskHold = {
    /** The frame's document loaded (the first load). */
    loaded(): void;
    /** The page's hello was taken. */
    greeted(): void;
    /** The page says how tall it is (whatever it said: ask-sheet.ts rules on it). */
    said(height: unknown): void;
    /** The page went elsewhere in its frame: it is not drawn again. */
    gone(): void;
    /**
     * THE SHEET IS UP: the frame is in it and it is shown. Said once, by whoever put it up. From here its coming-in is
     * watched, and the page is held until it has ended: every animation of every box the frame is in, the sheet's
     * body first (dock.css `sheet-down`), is waited for; one that was taken back has ended too, one that never ends
     * is not waited for, and where there is none (the person asked for no motion) the sheet has come in at once.
     */
    up(): void;
    /** The keys went somewhere (said a task after the window's blur, which is how a page's taking them is heard of): out of a held page they are taken again. */
    keysMoved(): void;
    /** The sheet comes down: nothing is done to it or to the frame from here on. */
    end(): void;
    /** Whether the page is drawn. */
    readonly shown: boolean;
};

export const holdAsk = (at: {
    sheet: HeldSheet;
    frame: HeldFrame;
    holdMs: number;
    clock: HoldClock;
    /** Whether the page may take a press at all once it is not held (main.ts: not what a role only reads). */
    pressable(): boolean;
    /** The sheet's title bar: the dock's own place for the keys while the page may not have them (it has them as the sheet comes up: main.ts `underAsking`). */
    bar: { focus(options?: { preventScroll?: boolean }): void };
    /** What has the keys now (the document's `activeElement`; null: nothing). */
    keys(): unknown;
    /** Where the keys are when nothing has them: the document's body. */
    nowhere: unknown;
    /** The page is drawn, for the first time. */
    drawn?(): void;
}): AskHold => {
    let sheet = sheetOpened(at.holdMs);
    let over = false;
    let timer: unknown;
    let shown = false;
    let held = false;
    /** The page may have the keys and be pressed: it is drawn, not held, and what a person presses at all. */
    let takes = false;
    /** The keys, where the page has them, are put on the sheet's title bar. */
    const park = () => {
        if (at.keys() === at.frame) at.bar.focus({ preventScroll: true });
    };
    /** The sheet and the frame are made as the rule says they stand now; and it is looked at again when the rule says. */
    const look = () => {
        if (over) return;
        at.clock.never(timer);
        timer = undefined;
        const now = at.clock.now();
        const stands = sheetStands(sheet, now);
        // (The height first: the frame is not uncovered in a sheet of another height than the page's.)
        if (stands.height !== undefined) at.sheet.style.setProperty("--ask-h", `${stands.height}px`);
        if (stands.shown) delete at.frame.dataset.waiting;
        else at.frame.dataset.waiting = "1";
        takes = !stands.held && at.pressable();
        // (A page that may not have the keys and has them: a hold began with them in it.)
        if (!takes) park();
        at.frame.toggleAttribute("inert", !takes);
        at.sheet.classList.toggle("hold", stands.held && !sheet.gone);
        const first = stands.shown && !shown;
        const freed = held && !stands.held;
        shown = stands.shown;
        held = stands.held;
        if (first) at.drawn?.();
        if (freed && takes) {
            const on = at.keys();
            if (on === null || on === at.frame || on === at.bar || on === at.nowhere) {
                at.frame.focus({ preventScroll: true });
                at.frame.contentWindow?.focus();
            }
        }
        if (stands.again !== undefined) timer = at.clock.later(look, stands.again - now);
    };
    const heard = (next: typeof sheet) => {
        sheet = next;
        look();
    };
    at.sheet.style.removeProperty("--ask-h");
    look();
    return {
        up() {
            if (over) return;
            // (One more than what moves: counted down here too, so that nothing moving is "come in" at once.)
            let moving = 1;
            const ended = () => void (--moving === 0 && heard(sheetCameIn(sheet)));
            for (let box = at.frame.parentElement; box; box = box.parentElement)
                for (const one of box.getAnimations?.() ?? []) {
                    if (one.effect?.getComputedTiming().endTime === Number.POSITIVE_INFINITY) continue;
                    moving++;
                    one.finished.then(ended, ended);
                }
            ended();
        },
        loaded: () => heard(sheetLoaded(sheet, at.clock.now())),
        greeted: () => heard(sheetGreeted(sheet, at.clock.now())),
        said: (said) => heard(sheetSaid(sheet, said, at.clock.now())),
        gone: () => heard(sheetGone(sheet)),
        keysMoved() {
            if (!over && !takes) park();
        },
        end() {
            over = true;
            at.clock.never(timer);
            at.sheet.classList.toggle("hold", false);
        },
        get shown() {
            return shown;
        },
    };
};
