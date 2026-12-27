// THE OPEN APPS (the owner, 2026-12-20: "The Network Dropdown menu ... should really show Open apps, and the home
// screen is where people organize their favorites"; "users should be able to close apps").
//
// AN APP IS OPEN WHILE THE DOCK HOLDS A FRAME OF ITS PAGE (main.ts `frames`): brought to the front by the person, by
// an address or by another app's page, or loaded behind what is in front. The network's panel lists those and no
// others (net-panel.ts), THE ONE MOST RECENTLY IN FRONT FIRST; an app that has a frame and was never in front comes
// after them, in the order the frames were made.
//
// CLOSE (the × of an app's row) TAKES THE APP'S FRAME AWAY, with everything the dock holds of its page: the same
// function that takes away the frame of an app that left the account's list (main.ts `dropGone`), `drop`, and no copy
// of it. What is on top of the stage for the app, or was opened for it, goes first; the desk keeps nothing of it, so
// that it opens at its first page the next time; and if it was in front, the home screen is shown.
//
// A THING OF THIS PAGE'S LIFE: nothing here is kept, nothing is written, and nothing runs on a clock. This file
// imports nothing and names no browser object: it is given the dock's own records and what to call.

/**
 * WHAT THE DOCK HOLDS OF EACH APP'S PAGE, by the app (main.ts): its frame; what the page last said of itself (its
 * title, its height); that it said hello; that its page did not come up (`silent`) or went elsewhere (`left`); and the
 * rule's word for its slot (slot.ts).
 */
export type Books<F, S = unknown> = {
    frames: Map<string, F>;
    titles: Map<string, string>;
    heights: Map<string, number>;
    greeted: Map<string, number>;
    silent: Set<string>;
    slots: Map<string, S>;
    left: Set<string>;
};

export type OpenDeps<F, S = unknown> = {
    books: Books<F, S>;
    /** The frame's page is gone: what it had open through the dock is closed. Called before the frame leaves the document. */
    forget(frame: F): void;
    /** The app in front; undefined: the dock's own page. */
    front(): string | undefined;
    /** What is on top of the stage for the app, or was opened for it, is taken down (an approval it asked for, a window opened for it). */
    onTop(app: string): void;
    /** The desk keeps nothing of the app: not open, no place. */
    unkept(app: string): void;
    /** The home screen is shown. */
    home(): void;
    /** What the dock shows is drawn as it is now. */
    draw(): void;
};

export type OpenApps = {
    /** `front` is in front now (undefined: the dock's own page). Said at every draw; only a change of it moves anything. */
    seen(front: string | undefined): void;
    /** The open apps, the one most recently in front first. */
    list(): string[];
    /** NOTHING OF THE APP'S PAGE STAYS: its frame leaves the document, and every record of the page goes with it. */
    drop(app: string): void;
    /** The person closes the app. False: it is not open, and nothing was done. */
    close(app: string): boolean;
    /** Nobody's apps are open any longer (the account changed): the order is forgotten. The frames are the caller's to take away. */
    clear(): void;
};

export const openApps = <F extends { remove(): void }, S = unknown>(deps: OpenDeps<F, S>): OpenApps => {
    /** The apps that were in front, the latest first. */
    let recent: string[] = [];
    const drop = (app: string) => {
        const { frames, titles, heights, greeted, silent, slots, left } = deps.books;
        const frame = frames.get(app);
        if (frame) {
            deps.forget(frame);
            frame.remove();
            frames.delete(app);
        }
        titles.delete(app);
        heights.delete(app);
        greeted.delete(app);
        silent.delete(app);
        slots.delete(app);
        left.delete(app);
        recent = recent.filter((other) => other !== app);
    };
    return {
        seen(front) {
            if (front === undefined || recent[0] === front) return;
            recent = [front, ...recent.filter((other) => other !== front)];
        },
        list() {
            const framed = [...deps.books.frames.keys()];
            return [...recent.filter((app) => deps.books.frames.has(app)), ...framed.filter((app) => !recent.includes(app))];
        },
        drop,
        close(app) {
            if (!deps.books.frames.has(app)) return false;
            const wasFront = deps.front() === app;
            deps.onTop(app);
            drop(app);
            deps.unkept(app);
            if (wasFront) deps.home();
            else deps.draw();
            return true;
        },
        clear() {
            recent = [];
        },
    };
};
