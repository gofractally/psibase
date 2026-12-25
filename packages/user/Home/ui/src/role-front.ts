// THE APP IN FRONT ACROSS A CHANGE OF ROLE (gofractally/psibase#2930).
//
// WHEN THE ROLE IN USE CHANGES (a role is entered, a role is left, a rung of the stack is gone) every app's frame is
// taken down: no page goes on as the account that was in use (main.ts `roleChanged`, `confirmNow`, `leftRole`). THE
// APP THAT WAS IN FRONT IS NOTED THEN, with its place, and once the supervisor's frame has taken the role it is loaded
// afresh, as the account now in use. That takes a moment, and the person does not wait for it.
//
// ONE RULE, HERE AND NOWHERE ELSE (`frontAfterRole`): THE NOTE STANDS ONLY WHILE THE PERSON OPENED NOTHING SINCE.
// Anything the person opens before the role is taken drops it: another app, Settings, the home screen, a step Back or
// Forward. What they opened is what is in front, and the app noted does not come back over it. What the dock does by
// itself meanwhile (it draws, it takes the frames down, it puts up the notice of a role that was left) drops nothing.
//
// WHAT WAS WRONG: the dock took "no app is in front" for "nothing was opened since". Settings and the home screen are
// the dock's own page, with no app in front; so the app noted came back over the Settings the person had just opened.
//
// This file imports nothing and names no browser object: it is given what the dock knows.

/** An app and a place in it; `at` undefined: where the app last was. */
export type FrontNote = { app: string; at: string | undefined };

/**
 * WHAT COMES IN FRONT ONCE THE ROLE IS TAKEN: the app to show, loaded afresh, and where; undefined: nothing is shown,
 * and what is in front stays as it is.
 *
 * - AN APP IS IN FRONT AND ITS FRAME STANDS: it stays. (The person opened it since, the app noted itself or another:
 *   it is not loaded a second time, and not moved to the place noted.)
 * - AN APP IS IN FRONT AND HAS NO FRAME (its page went with the role's): it is loaded afresh; at the place noted where
 *   it is the app noted and the note stands, else where it last was.
 * - NO APP IS IN FRONT: the app noted comes back only where the note stands. (The dock itself took it from the front,
 *   for the notice of a role that was left. Where the person opened the dock's own page since, nothing comes back.)
 */
export const frontAfterRole = (now: {
    /** What was in front when the role changed; undefined: no app was. */
    note: FrontNote | undefined;
    /** The app in front now; undefined: the dock's own page (the home screen, Settings, a line of the dock's). */
    active: string | undefined;
    /** The frames that stand now, by the app. */
    frames: { has(app: string): boolean };
    /** Whether the person opened something since the note was taken. */
    opened: boolean;
}): FrontNote | undefined => {
    const stands = now.opened ? undefined : now.note;
    if (now.active === undefined) return stands;
    if (now.frames.has(now.active)) return undefined;
    return stands?.app === now.active ? stands : { app: now.active, at: undefined };
};

/** What the dock knows, asked when it is needed (main.ts: `active`, the desk's routes, `frames`). */
export type FrontDock = {
    /** The app in front; undefined: the dock's own page. */
    active(): string | undefined;
    /** Where the app last was, as the desk keeps it. */
    at(app: string): string | undefined;
    /** The frames that stand, by the app. */
    frames: { has(app: string): boolean };
};

/** A note of what was in front, taken at a change of role. */
export type Noted = {
    /**
     * ONCE THE ROLE IS TAKEN: what comes in front (`frontAfterRole`), by what the dock knows then. The dock shows it
     * at once; where it has to wait before it may frame that app, the keeper holds it (`held`).
     */
    back(): FrontNote | undefined;
};

export type RoleFront = {
    /** THE PERSON OPENED SOMETHING (an app, Settings, the home screen, a step Back or Forward): every note taken before stands no longer. */
    opened(): void;
    /**
     * NOTED, at a change of role: the app in front and its place. `of`: that app and place instead (the app asked
     * for while the notice of a role that was left is up: it is the one that comes up on OK).
     */
    note(of?: FrontNote): Noted;
    /**
     * THE APP THAT COMES BACK HAS TO WAIT. The dock shows `app` at `at` by itself (nobody's asking, no new entry of
     * the tab's history) and may not frame it yet: whether it may is asked first (main.ts `show`), and that takes a
     * moment in which the person may open something. WHERE `app` IS THE APP A NOTE LAST SAID COMES IN FRONT (`back`),
     * and the person opened nothing since it said so, the wait is part of that coming back: the app is noted here, at
     * this place, and what comes out of the wait is what this note says then, by the one rule (nothing over what the
     * person opened meanwhile). undefined: it is not an app coming back, and its wait is as any arrival's.
     */
    held(app: string, at: string | undefined): Noted | undefined;
};

export const roleFront = (dock: FrontDock): RoleFront => {
    /** How many things the person opened. A note stands while this is what it was when the note was taken. */
    let openings = 0;
    /** The app a note last said comes in front, and how many things the person had opened when it said so. */
    let coming: { app: string; opened: number } | undefined;
    const keeper: RoleFront = {
        opened() {
            openings += 1;
        },
        note(of) {
            const app = dock.active();
            const note = of ?? (app === undefined ? undefined : { app, at: dock.at(app) });
            const taken = openings;
            return {
                back: () => {
                    const front = frontAfterRole({ note, active: dock.active(), frames: dock.frames, opened: openings !== taken });
                    coming = front && { app: front.app, opened: openings };
                    return front;
                },
            };
        },
        held: (app, at) => (coming?.app === app && coming.opened === openings ? keeper.note({ app, at }) : undefined),
    };
    return keeper;
};
