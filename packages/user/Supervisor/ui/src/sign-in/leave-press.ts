// THE PRESS ON THE SIGN-IN PAGE'S LOG-OUT QUESTION (main.ts, the `intent=guest` road): what it does, with what it
// asks of the page as doors, so that it is under test without a page.
//
// AN APP'S "LOG OUT": FOUR THINGS, IN THIS ORDER, for the app the page was opened for:
//   1. the page's key store logs whoever is logged in to the app out of it (host:login `logout-for`);
//   2. the app's host is told to drop its session, whatever the key store knew of it: an app that was entered without
//      this page hearing of it, by a sign-up that arrived at the app, has a session all the same;
//   3. this browser's record says the visitor left the app (device.ts `rememberChoice`);
//   4. the app is noted as left at the person's press (../left-list.ts `noteLeftByPress`: the dock is, for the sign-in
//      probe, as the frame's own sign-out notes it; gofractally/psibase#3405. No other app is).
// Each waits for the one before it. Where the first or the second fails, what it said goes to the console and the
// next is done all the same. It forgets nothing of an account.
//
// THE DOCK'S, WHERE THE PAGE'S RECORD NAMES AN ACCOUNT FOR IT, IS THE PERSON'S SIGN-OUT (`isPersons`): what the dock's
// own "Sign out" is (../host/sign-out.ts, its header), and done by the same function, `signOutOf`, over a sign-in
// page's doors. So the rule is written once: that account's key is forgotten by the vault, the account stays listed
// and is marked as signed out, its session is ended at the dock, at every app the record says is open as it and at
// this host, and the notes are said as the frame says them. The question says so in its own words (`signOutWords`).
// A sign-in page's doors differ from a frame's (../host/sign-out-frame.ts) in three things:
//   - THE KEY STORE'S PART FOR THE DOCK is the first two of the four above, AND EITHER THAT REJECTS IS THE PART NOT
//     DONE: nothing is recorded and nothing noted (`signOutOf`), the answer is "not-done", and the page says so and
//     offers the press again. WHO LEAVES is the account the question named to the person (`who`: the page's record;
//     never a word of the address), also where the record has no entry for the dock and it is open as whoever is in
//     front.
//   - ANOTHER APP'S SESSION AS THAT ACCOUNT is ended by `endSessionAs`, over the page's own reading of who its key
//     store has that app entered as (device.ts `enteredAppAs`): an app the key store has entered as another account is
//     left as it is.
//   - THE VAULT is asked to forget the account (`pk/forget-account`, through the page's one place for it: device.ts
//     `keyForgets`). The vault's frame under a sign-in page takes no `ks/left`.
// WHAT IS LEFT UNDONE IS NOTED, as by the frame: an account whose key the vault did not say it forgot, an app whose
// session was not ended. The answer is then "unfinished", and the page loads its own address again: a sign-in page
// that starts takes those notes up, asks the vault again and ends those sessions (main.ts `begin`; key-stands.ts).
import { isAccountName } from "../../../../../shared-ui/lib/account-form.ts";

import { forgetArrival } from "../arrived-list";
import { DOCK_APP, originOfApp } from "../host/origin";
import { browserDoors, endSessionAs, keyNotes, notes, signOutOf } from "../host/sign-out";
import { forgetKeyStands, forgetLeft, noteAskerLeft, noteKeyStands, noteLeft, noteSignedOut } from "../left-list";
import type { WayBack } from "../opened-by";

import { notSignedOutWords } from "./remove-here";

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
    /** THE PERSON'S SIGN-OUT ONLY: who the page's key store has `app` entered as; nobody: undefined. Rejects where that cannot be read (device.ts `enteredAppAs`). */
    entered(app: string): Promise<string | undefined>;
    /** THE PERSON'S SIGN-OUT ONLY: the vault forgets the key it keeps for `account` (device.ts `keyForgets.forget`). Rejects where it did not say so. */
    forget(account: string): Promise<unknown>;
}

/**
 * Where the press was made: the app the page was opened for, that app's own origin as it is served now, and who the
 * page's record says the app is open as (device.ts `accountFor`; nobody: not given, or the empty name).
 */
export interface LeaveAt {
    app: string;
    origin: string;
    who?: string;
}

/**
 * What became of the press. `done`: all of it. `unfinished` (the person's sign-out only): done but for what is noted,
 * and the page loads its own address again. `not-done` (the person's sign-out only): the key store's part for the dock
 * was not done and nothing else was begun; the page says so, with the press again.
 */
export type Left = "done" | "unfinished" | "not-done";

/** Whether the press at `at` is the person's sign-out: the dock's, where the page's record names an account for it. */
export const isPersons = (at: LeaveAt): at is LeaveAt & { who: string } => at.app === DOCK_APP && typeof at.who === "string" && isAccountName(at.who);

/**
 * THE QUESTION'S WORDS WHERE THE PRESS IS THE PERSON'S SIGN-OUT, of `who`. `way`: the account's way back in on this
 * browser (device.ts `wayBackHere`); where none is known here, its passkey.
 */
export const signOutWords = (who: string, way: WayBack): { title: string; detail: string; go: string } => ({
    title: `Sign out ${who}?`,
    detail: `${who} is signed out of this browser: Home and every app it is open in. Its keys leave this browser; what it saved here stays. ${
        way === "key-file" ? "Its key file" : way === "key" ? "Its secret key" : "Your passkey"
    } brings it back.`,
    go: "Sign out",
});

/**
 * What the page says where the person's sign-out of `who` answered "not-done": the sentence of a sign-out that is not
 * done yet (remove-here.ts), naming where the account is still signed in. `host`: the dock's host, as the page names it.
 */
export const notDoneWords = (who: string, host: string): string => notSignedOutWords([{ account: who, key: false, refused: true, at: [host] }], (at) => at);

/** The person's sign-out, at the dock open as `at.who`. */
const signOut = async (at: LeaveAt & { who: string }, doors: LeaveDoors, mine: string): Promise<Left> => {
    // (The dock's own origin on this document's network: what `signOutOf` reads the dock from. The session is dropped
    // at `at.origin`, where the dock is served now.)
    const dock = originOfApp(DOCK_APP, mine);
    if (!dock) return "not-done";
    let begun = false;
    const done = await signOutOf(
        dock,
        browserDoors(
            async () => {
                await doors.logout(at.app);
                await doors.drop(at.origin);
                begun = true;
                return at.who;
            },
            (app, account) =>
                endSessionAs(
                    app,
                    account,
                    {
                        hostSignOutAs: async () => {
                            const was = await doors.entered(app);
                            if (was === account) await doors.logout(app);
                            return was;
                        },
                    },
                    async (origin) => void (await doors.drop(origin)),
                    mine,
                ),
            forgetLeft,
            async (_app, account) => {
                if (account !== undefined) await doors.forget(account);
            },
            notes(noteLeft, noteSignedOut),
            forgetArrival,
            keyNotes(noteKeyStands, forgetKeyStands),
            noteAskerLeft,
        ),
        mine,
    );
    return done ? "done" : begun ? "unfinished" : "not-done";
};

/** The press. `mine`: this document's origin (given only by tests). */
export const leavePress = async (at: LeaveAt, doors: LeaveDoors, mine: string = window.origin): Promise<Left> => {
    if (isPersons(at)) return signOut(at, doors, mine);
    await doors.logout(at.app).catch((e: unknown) => doors.warn(e));
    await doors.drop(at.origin).catch((e: unknown) => doors.warn(e));
    doors.leave(at.app);
    doors.note(at.app);
    return "done";
};
