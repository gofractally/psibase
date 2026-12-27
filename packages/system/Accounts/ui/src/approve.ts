// ACCOUNTS' APPROVAL PAGE (approve.html): the ONE request of another app that waits under the id in the page's
// address, and the person's answer to it (gofractally/psibase#3419).
//
// WHERE IT IS SHOWN. Home frames it in its window when an app asks through the accounts plugin
// (`/approve.html?request=<id>&user=<account>`: Home makes that address, and nothing a page said is in it); an
// app at its own address sends the tab to the same address, at the top (the supervisor's hop). It is the one
// page of Accounts that stays at its own address.
//
// WHAT IT SHOWS is the sheet the Accounts page draws for a request that waits (request-sheet.ts: one drawing for
// both), for that one request and nothing else. Every word of the question is the plugin's. Like the Accounts
// page it is a VIEW of the plugin through the one contract (hooks.ts): the request is WATCHED by its id, the
// answer is an intent, and nothing is read.
//
// WHAT THE ADDRESS IS TRUSTED WITH: an id to ask the plugin for, and a hint of the account the request was made
// as. The hint can only make the page refuse: where it names another account than the one signed in, the plugin
// is not asked. Who asks, for which account and for what is the plugin's row.
//
// A WAY ON (sign in, choose the account, Accounts, back to the app that asked) is drawn only where the page is
// the top of its tab. In Home's window there is none: a frame moves no tab, and Home takes its window away when
// the plugin says the request is decided.
import { isAccountName } from "../../../../shared-ui/lib/account-form.ts";
import { type AccountsHooks, type Session, type Stop, type Waiting, why } from "./hooks";
import { requestSheet, tools } from "./request-sheet";

export type MountedApprove = {
    /** Everything the page started has come to rest. */
    idle(): Promise<void>;
    stop(): void;
};

/**
 * What the address says: the request's id ("": it has none in the form of one) and the account the request was
 * made as ("": it names none in the form of an account's name).
 */
export const askedBy = (search: string): { id: string; hint: string } => {
    const query = new URLSearchParams(search);
    const id = query.get("request") ?? "";
    const user = query.get("user") ?? "";
    return { id: /^[A-Za-z0-9_-]{1,64}$/.test(id) ? id : "", hint: isAccountName(user) ? user : "" };
};

export const mountApprove = (root: HTMLElement, hooks: AccountsHooks, search: string): MountedApprove => {
    const doc = root.ownerDocument;
    const { el, button, link, actions, sentence } = tools(doc);
    const { id, hint } = askedBy(search);

    // ---------------------------------------------------------- the state
    let session: Session = hooks.session();
    /** What the watch said last; undefined: nothing yet. */
    let said: { waiting: Waiting | null } | { error: string } | undefined;
    let stopWatch: Stop | undefined;
    /** Which account's turn this is: what was started for the one before is dropped when it comes back. */
    let turn = 0;
    /** The box, as the person left it. */
    let always = false;
    /** The request whose answer is on its way: its sheet stays as it is, whatever the watch says meanwhile. */
    let answering: Waiting | undefined;
    /** Why the last answer was not taken; "": it was, or none was given. */
    let note = "";
    /** The answer that was taken, and the app that had asked. */
    let done: { allowed: boolean; app: string } | undefined;

    // Work in flight, so that a test knows when the page rests.
    const working = new Set<Promise<unknown>>();
    const run = (work: Promise<unknown>) => {
        const tracked = work.catch((e) => console.error("accounts:", why(e))).finally(() => working.delete(tracked));
        working.add(tracked);
    };
    const idle = async () => {
        while (working.size) await Promise.all([...working]);
    };

    /** The request is this person's to read: somebody is signed in, and the address names no other account. */
    const mayRead = () => session.ready && !!id && !!session.user && (!hint || hint === session.user);

    // ----------------------------------------------------- what is pressed
    const answer = (waiting: Waiting, allow: boolean) => {
        if (answering) return;
        answering = waiting;
        note = "";
        draw();
        const mine = turn;
        run(
            hooks
                // "Always" is a way of allowing: a refusal is never kept as a trust. And it is said only of a request
                // that has words for it.
                .answerRequest(waiting.request.id, allow, allow && always && waiting.request.always !== "")
                .then(
                    () => "",
                    (e) => `Not saved: ${why(e)}`,
                )
                .then((failed) => {
                    // (Another account's turn by now: nothing of this answer is said to it.)
                    if (mine !== turn) return;
                    // TAKEN: the page says so itself. (The plugin's watch says "gone" BEFORE the plugin tells the host
                    // that the request is decided, so what the watch says is not what is drawn from here on.)
                    if (failed) note = failed;
                    else done = { allowed: allow, app: waiting.request.app };
                    answering = undefined;
                    draw();
                }),
        );
    };

    // ----------------------------------------------------------- drawing
    /** A title, a few words, at most one way on. */
    const card = (state: string, title: string, words = "", way?: HTMLElement) => {
        const made = el("section", undefined, undefined, "approve-state");
        made.dataset.state = state;
        made.append(el("h2", title, undefined, "approve-title"));
        if (words) made.append(sentence(words, undefined, "approve-words"));
        if (way) made.append(actions(way));
        return made;
    };
    const nothingWaits = (own: boolean) =>
        card("none", "Nothing is waiting here", "This was answered already, or it waited too long. Go back to the app and try again.", own ? link("Open Accounts", "/", "approve-way") : undefined);
    const sheet = (waiting: Waiting) =>
        requestSheet(doc, waiting, { always, taken: !!answering, note, more: 0 }, { always: (on) => void (always = on), answer: (allow) => answer(waiting, allow) });

    const shown = (): HTMLElement => {
        const own = hooks.own.tab();
        if (done) {
            // (To the asking app's own site, by the app's name in the plugin's row. Its FIRST page: the hop that
            // brought the person here carried no place to go back to.)
            const back = own ? link(`Back to @${done.app}`, hooks.own.siteOf(done.app), "approve-way") : undefined;
            return done.allowed ? card("done", "Allowed", own ? `Go back to @${done.app} and try again.` : "", back) : card("done", "Not allowed", "", back);
        }
        if (!session.ready) return card("wait", "One moment", "Reading what was asked.");
        if (!id) return nothingWaits(own);
        if (!session.user) return card("sign-in", "Sign in to answer this", "", own ? button("Sign in", "approve-way", () => hooks.own.signIn(), true) : undefined);
        if (hint && hint !== session.user)
            return card("other", "This request was made as another account", `Accounts is open as @${session.user}.`, own ? button("Choose the account", "approve-way", () => hooks.own.chooseAccount(), true) : undefined);
        if (answering) return sheet(answering);
        if (!said) return card("wait", "One moment", "Reading what was asked.");
        if ("error" in said) return card("unread", "The request could not be read", said.error);
        return said.waiting ? sheet(said.waiting) : nothingWaits(own);
    };
    const draw = () => root.replaceChildren(shown());

    // ---------------------------------------------------------- watching
    /** The one request is watched while it is this person's to read; what a watch of another turn says is dropped. */
    const watch = () => {
        stopWatch?.();
        stopWatch = undefined;
        if (!mayRead()) return;
        const mine = turn;
        stopWatch = hooks.watchRequest(id, (item) => {
            if (mine !== turn) return;
            // (An error: the question is not offered for a press with no watch behind it. The next answer brings it back.)
            said = item.error !== undefined ? { error: item.error } : item.data !== undefined ? { waiting: item.data } : said;
            draw();
        });
    };

    // ------------------------------------------------------------ wiring
    const stops = [
        () => stopWatch?.(),
        hooks.onSession((next) => {
            const other = next.user !== session.user || next.ready !== session.ready;
            session = next;
            if (!other) return;
            // Another account (or none): nothing shown, ticked, half answered or answered is this one's.
            turn += 1;
            said = undefined;
            always = false;
            answering = undefined;
            note = "";
            done = undefined;
            draw();
            watch();
        }),
    ];
    draw();
    watch();

    return { idle, stop: () => stops.forEach((stop) => stop()) };
};
