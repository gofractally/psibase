// ONE HOST FOR ALL OF A PERSON'S TABS, OR NO ACCOUNT IN THIS BROWSER (gofractally/psibase#3352).
//
// The host of client plugins runs in a SharedWorker of the supervisor's origin (remote.ts, PLAN A): every tab of an
// account talks to that one host, with one start of each plugin, one event socket and one floor. A browser without
// SharedWorker (or without the locks by which that host learns that a frame is gone) could only be given a host in
// each tab's own frame: each tab with plugins, a socket and a floor of its own, and what one tab did known to another
// only when its own events say so. That was done, with no word to anybody. For an ACCOUNT it is not done any more:
//
//   - THE SIGN-IN PAGE says so on its screen "This browser can't sign in yet", and nothing else of the page runs
//     (`signInOrRefuse`; sign-in/main.ts `start`): no account is taken up, no round goes on, no passkey is asked for.
//   - THE SUPERVISOR'S FRAME makes no host for an account (`hostWay`; frame.ts `makeHost`, the one place where a host
//     comes to act for anybody). The page is told that the host could not start, with the words below as the reason,
//     and nothing is asked of a plugin for the account. So an app's page that is reached without the sign-in page
//     (this browser's records name an account from an earlier day) is answered the same.
//   - A GUEST KEEPS READING: nobody's host does run in the tab's own frame, as before. It acts for no account.
//   - `?host=frame` asks for a host in the frame for anybody, as before: the suites' way.
//
// A BROWSER THAT HAS THE WORKER AND WILL NOT MAKE ONE (the constructor throws: some private windows, a policy) is the
// same thing to the person, and is refused too, in words of its own: "update" would be untrue there (`afterFailure`).
// Only the frame can know of it, by making the worker; the sign-in page goes by the test alone.
//
// THE ONE TEST is `sharesHost`. The sign-in page and the frame ask this one function, so that the two cannot part.

/** What the test reads: a window, or what stands in for one. */
export type Scope = { SharedWorker?: unknown; navigator?: { locks?: { request?: unknown } | null } | null };

/** THE ONE TEST: whether this browser gives a person's tabs one host. A SharedWorker, and the locks a frame holds for it (remote.ts). */
export const sharesHost = (scope: Scope = globalThis): boolean => typeof scope.SharedWorker !== "undefined" && !!scope.navigator?.locks?.request;

const NOT_AT_ALL = "cannot keep your open tabs in step. Update your browser. If this page opened inside another app, open it in your browser instead.";
const NOT_IN_THIS_WINDOW = "cannot keep your open tabs in step in this window. Try a window that is not private, or another browser.";

/** The sign-in page's words, under its title "This browser can't sign in yet". No word of workers. */
export const SIGN_IN_WORDS = `It ${NOT_AT_ALL}`;
/** The frame's reason where the browser has no such worker. (No title stands above a reason: the subject is named.) */
export const NOT_SHARED = `This browser ${NOT_AT_ALL}`;
/** The frame's reason where the browser has the worker and would not make one. */
export const NOT_SHARED_HERE = `This browser ${NOT_IN_THIS_WINDOW}`;

/**
 * THE SIGN-IN PAGE'S START. Where this browser cannot give a person's tabs one host, the page says so (`refuse`: its
 * screen, with these words) and NOTHING ELSE OF IT RUNS: `goOn` is everything of the page that takes up an account,
 * goes on with a round or leads to a passkey.
 */
export const signInOrRefuse = async (scope: Scope, page: { refuse(words: string): void; goOn(): Promise<void> }): Promise<void> => {
    if (!sharesHost(scope)) return page.refuse(SIGN_IN_WORDS);
    await page.goOn();
};

/** Where the host of `user` runs: in the worker the user's tabs share, in this frame, or nowhere. */
export type HostWay = "shared" | "frame" | "refused";

/**
 * WHERE THE HOST OF `user` RUNS ("": a guest), asked in the one place where a host is made (frame.ts `makeHost`).
 * `shares`: this browser's answer to THE ONE TEST. `askedInFrame`: the frame's address says `?host=frame`.
 * An ACCOUNT without the shared worker gets no host: a host of the tab's own is a guest's, or the suites'.
 */
export const hostWay = (user: string, shares: boolean, askedInFrame: boolean): HostWay => (askedInFrame ? "frame" : shares ? "shared" : user ? "refused" : "frame");

/** A SharedWorker that this browser has and would not make: told apart from every other failure of a host's start. */
export class NoWorkerHere extends Error {
    constructor(readonly thrown: unknown) {
        super(`no shared worker here: ${(thrown as Error | undefined)?.message ?? String(thrown)}`);
        this.name = "NoWorkerHere";
    }
}

/** What `make` gives; what it throws is thrown on as `NoWorkerHere`. Around the worker's making and nothing else (frame.ts `shared`). */
export const madeHere = <T>(make: () => T): T => {
    try {
        return make();
    } catch (e) {
        throw new NoWorkerHere(e);
    }
};

/**
 * WHAT IS DONE WHERE THE SHARED HOST COULD NOT BE STARTED (`failure`). undefined: A GUEST's host runs in the frame,
 * whatever failed, as before. AN ACCOUNT gets none, and the error to end with is given: where the browser would not
 * make the worker, the words for that; any other failure (the network's id could not be read, say) is told as
 * itself, never as the browser's doing.
 */
export const afterFailure = (user: string, failure: unknown): Error | undefined =>
    !user ? undefined : failure instanceof NoWorkerHere ? new Error(NOT_SHARED_HERE) : failure instanceof Error ? failure : new Error(String(failure));
