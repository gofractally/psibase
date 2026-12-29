// THE PRESS OF "LOG OUT" ON THE SIGN-IN PAGE'S QUESTION (main.ts, the `intent=guest` road): what it does, with what
// it asks of the page as doors, so that it is under test without a page.
//
// FOUR THINGS, IN THIS ORDER, for the app the page was opened for:
//   1. the page's key store logs whoever is logged in to the app out of it (host:login `logout-for`);
//   2. the app's host is told to drop its session, whatever the key store knew of it: an app that was entered without
//      this page hearing of it, by a sign-up that arrived at the app, has a session all the same;
//   3. this browser's record says the visitor left the app (device.ts `rememberChoice`);
//   4. the app is noted as left at the person's press (../left-list.ts `noteLeftByPress`: the dock is, for the sign-in
//      probe, as the frame's own sign-out notes it; gofractally/psibase#3405. No other app is).
// Each waits for the one before it. Where the first or the second fails, what it said goes to the console and the
// next is done all the same.

/** What the press asks of the page. */
export interface LeaveDoors {
    /** The page's key store's part for `app` (device.ts `logoutFor`). Rejects where it was not done. */
    logout(app: string): Promise<unknown>;
    /** The app's host at `origin` is told to drop its session (../host/sign-out.ts `dropHostSession`). Rejects where it kept it. */
    drop(origin: string): Promise<unknown>;
    /** This browser's record says the visitor left `app` (device.ts `rememberChoice`, with no account). */
    leave(app: string): void;
    /** `app` is noted as left at the person's press (../left-list.ts `noteLeftByPress`). */
    note(app: string): void;
    /** For the console: what a step said where it failed. Nothing of it is shown. */
    warn(...said: unknown[]): void;
}

/** Where the press was made: the app the page was opened for, and that app's own origin as it is served now. */
export interface LeaveAt {
    app: string;
    origin: string;
}

/** The press. Ends once all four were asked; the page then goes back to the app. */
export const leavePress = async (at: LeaveAt, doors: LeaveDoors): Promise<void> => {
    await doors.logout(at.app).catch((e: unknown) => doors.warn(e));
    await doors.drop(at.origin).catch((e: unknown) => doors.warn(e));
    doors.leave(at.app);
    doors.note(at.app);
};
