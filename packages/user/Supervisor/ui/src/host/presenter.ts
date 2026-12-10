// THE PRESENTER: the small part of the supervisor that differs between its
// two entry pages (gofractally/psibase#2444; packages/user/Home/
// SESSION-MODEL.md, Part E).
//
// THE CORE is everything else and is ONE: the broker, the plugins, the
// signing rules, the session, the link to the vault (host.ts and what it
// uses). It never draws and never asks which page it is running under. For
// the few things a person has to SEE or ANSWER it asks its presenter:
//
//   1. another app's approval page is to be shown for a call that waits
//      (`showsFor`, `showApproval`, `endApproval`);
//   2. the first time an app's transaction would be signed, the person is
//      asked (`askFirstWrite`);
//   3. a transaction was sent: the person is told (`transaction`);
//   4. who the account is, said to an app's page (`account`).
//
// TWO PRESENTERS are meant, one for each entry page, and the entry page is
// what decides which: never a parameter, never a message.
//   - HEADLESS (this file, `headlessPresenter`): for the supervisor's frame
//     under an app's own page (`/host.html`). It draws nothing. An approval
//     is not shown here: the app's page is told that the request needs the
//     user and goes to the owning app's page itself (host.ts `offer`,
//     `proceed`).
//   - THE DOCK's (not built): for the dock's page, which is to be a page of
//     this origin and draws the approval page on top, the question, the
//     notifications.
//
// The same cases run against every presenter (presenter-cases.ts): what
// the core does around a presenter is the same whichever one it has.
//
// WHAT IS CALLED TODAY: (1) only. (2), (3) and (4) are the interface the
// owner's rule needs (SESSION-MODEL.md, Part C) and are not called by the
// core yet: the headless answers are given here so that the day they are
// called an app on its own host behaves as it does now.

/** A page's channel, as much of it as a presenter needs: which app, under which of the network's own pages, and the way to tell it something. */
export type Shown = { app: string; shell?: string; docked?: boolean; send(payload: never): void };

/** A transaction the supervisor sent for a page of `app`, and how it ended. */
export type Told = { app: string; id: string; block: number; error?: string };

export interface Presenter {
    /**
     * Whether a call made on `channel` is one for which ANOTHER app's approval page can be shown to the person
     * while the call waits. The core asks the broker to hold such a call (`callShown`); any other is answered
     * at once with the owning plugin's `needs-user`.
     */
    showsFor(channel: Shown): boolean;
    /**
     * `app`'s plugin needs the person's decision on its own request `request`, for the call that waits on
     * `asked`. `app` is the broker's stamp, `request` that plugin's id, in the form of one: nothing of the
     * asking page's. True: it is being shown, and the call stays held until `endApproval`, or until the
     * presenter's side says the person closed it (host.ts `undecided`). False: nothing is shown; the core
     * answers as for a channel `showsFor` refuses.
     */
    showApproval(asked: Shown, app: string, request: string, session: number): boolean;
    /** That request is decided (its plugin said so): what was shown for it is taken away. Only ever for one `showApproval` answered true. */
    endApproval(asked: Shown, app: string, request: string, session: number): void;
    /**
     * THE FIRST-WRITE QUESTION (not called yet): may `app` publish transactions as `user`? "not-asked": this
     * presenter has nobody to ask, and the core goes by its rules alone.
     */
    askFirstWrite(asked: Shown, app: string, user: string): Promise<"once" | "always" | "no" | "not-asked">;
    /** A transaction was sent (not called yet): the person is told. */
    transaction(asked: Shown, told: Told): void;
    /** WHO THE ACCOUNT IS, for a page of `app` (not called yet). Undefined: this presenter does not say; the page asks its own host. */
    account(app: string, user: string): string | undefined;
}

/**
 * Whether a channel is of AN APP'S PAGE IN A FRAME OF THE DOCK. The mark is set by the frame code of the dock's
 * entry page on every channel it makes (frame.ts: the entry page says it once, when the core is made), never by a
 * message and never by a page. Not the terminal page's channels there: a screen in the terminal that needs another
 * app's approval is told so, and the person decides it in that app.
 */
export const isDocked = (channel: { shell?: string; docked?: boolean }) => channel.docked === true && channel.shell === undefined;

type DockPayload = { kind: "dock-present" | "dock-dismiss"; session: number; app: string; request: string };
const tell = (asked: Shown, payload: DockPayload) => (asked.send as (payload: DockPayload) => void)(payload);

/** THE HEADLESS PRESENTER: draws nothing, shows nothing, asks nobody. */
export const headlessPresenter: Presenter = {
    showsFor: () => false,
    showApproval: () => false,
    endApproval: () => undefined,
    askFirstWrite: async () => "not-asked",
    transaction: () => undefined,
    account: () => undefined,
};

/**
 * THE DOCK'S PRESENTER, the core's side of it. The dock's page draws; the core (which may run in a worker shared by
 * the user's tabs) tells it what, on the asking page's own channel: whose approval page to put on top
 * (`dock-present`) and when to take it down (`dock-dismiss`). The dock's entry takes those two before they reach
 * any app's frame (frame.ts `present`), so no app's page is ever sent them. The other three are declared and not
 * built (SESSION-MODEL.md, Part C).
 */
export const dockPresenter: Presenter = {
    showsFor: (channel) => isDocked(channel),
    showApproval(asked, app, request, session) {
        if (!isDocked(asked)) return false;
        tell(asked, { kind: "dock-present", session, app, request });
        return true;
    },
    endApproval(asked, app, request, session) {
        if (isDocked(asked)) tell(asked, { kind: "dock-dismiss", session, app, request });
    },
    askFirstWrite: async () => "not-asked",
    transaction: () => undefined,
    account: () => undefined,
};

/** Which presenter a channel has: the dock's for a channel the dock's entry page made, the headless one for every other. */
export const presenterFor = (channel: { shell?: string; docked?: boolean }): Presenter => (channel.docked === true ? dockPresenter : headlessPresenter);
