// THE APP'S FIRST PAGE, PUT TOGETHER: which of its views the address asks for, and who it is drawn for. The views
// are welcome.ts (the list, "How it works", the long text), making.ts (the making form) and separate.ts ("A separate
// account"). This file draws none of them and has no words of its own: the real page (live.ts) and the mock
// (welcome-mock.ts) are both this, with their own hooks.
//
// THE ADDRESS DECIDES THE VIEW, and nothing else does. The fragment is read when the page opens and at each change
// of it; a view's link is a fragment; Back and Forward are the browser's.
//   (none), #          the list
//   #new               the making form
//   #new/<name>        the making form, filled in with the refused one of that name (Edit)
//   #how               "How it works"
//   #details           the long text behind it
//   #separate          "A separate account", where the hooks have such a way
//   anything else      the list (first: a view of the build's own, where it has one for that address: `Env.other`)
// Once an account is asked for, the form leads to the list by the address too (`AT.list`).
//
// WHO IT IS FOR. Nothing is drawn until it is known who is signed in.
//   NOBODY, as the page opens: THE PAGE DRAWS NOTHING AND SAYS NOTHING. It starts the sign-in round (`hooks.signIn`)
//     ONCE, and the round brings the person back to this address, its fragment included. However often it is told
//     again that nobody is signed in, it starts no second round.
//   SOMEBODY: the view the address asks for, drawn for them.
//   ANOTHER ACCOUNT than the views were drawn for: what one account asked to make is not another's, so that is let
//     go, and the view is drawn anew for the account that is there now.
//   NOBODY ANY MORE, while the page is up (the person signed out somewhere): what was drawn is taken away, and no
//     round is started: signing out was the person's own doing, and where they go next is not this page's to choose.
import type { Drawn } from "./account-image";
import type { Session, SharedHooks } from "./hooks";
import { type Makings, type Mounted, makingsOf, mountMaking } from "./making";
import { mountSeparate } from "./separate";
import { type Ways, details, guide, mount as mountWelcome } from "./welcome";

/** What the page asks of its hooks: who is signed in and the way to sign in, the making, and the two lists. */
export type AppHooks = Required<Pick<SharedHooks, "session" | "onSession" | "signIn" | "making" | "watchShared" | "invites">>;

/** The views' own addresses. */
export const AT = { list: "#", form: "#new", edit: (name: string) => `#new/${name}`, guide: "#how", details: "#details", separate: "#separate" } as const;

/** Which view an address asks for. */
export type View = { at: "list" | "guide" | "details" | "separate" } | { at: "form"; edit: string };

const FORM = /^#new(?:\/([a-z0-9-]+))?$/;

/** The view the fragment `hash` asks for. `separate`: the hooks have the second way; without it its address is the list's. */
export const viewOf = (hash: string, separate: boolean): View => {
    const form = FORM.exec(hash);
    if (form) return { at: "form", edit: form[1] ?? "" };
    if (hash === AT.guide) return { at: "guide" };
    if (hash === AT.details) return { at: "details" };
    if (hash === AT.separate && separate) return { at: "separate" };
    return { at: "list" };
};

/** What differs between the builds that have this page. */
export type Env = {
    /** An account's own page, at one of its tabs. */
    account: Ways["account"];
    /** What is being made as the page opens (a mock's states); not said: nothing is. Never another account's. */
    makings?: Makings;
    /** A view of the build's own for an address that is none of this page's (a mock's notes of where a link leads); null: it has none. */
    other?: (hash: string) => HTMLElement | null;
};

/**
 * `drawn`: what accounts' images are drawn with, and what the image's guide may say (account-image.ts). Where it is
 * something to ask for, it is asked for when a view that draws an image is drawn, and anew for each such view: a
 * page that draws nothing asks for nothing, and what could not be had for one view is asked for again at the next.
 */
export const mountApp = (page: HTMLElement, hooks: AppHooks, drawn: Drawn | (() => Drawn), env: Env): Mounted => {
    const images = () => (typeof drawn === "function" ? drawn() : drawn);
    const ways: Ways = { making: AT.form, edit: AT.edit, guide: AT.guide, account: env.account };
    /** Who the views are drawn for; undefined: not known yet; "": nobody. */
    let user: string | undefined;
    let makings = env.makings ?? makingsOf(hooks.making.create);
    let shown: Mounted | undefined;

    const draw = () => {
        shown?.stop();
        shown = undefined;
        // (What the list says of itself on the page's own element is the list's: another view has none of it.)
        delete page.dataset.at;
        delete page.dataset.welcome;
        if (!user) {
            delete document.body.dataset.view;
            return page.replaceChildren();
        }
        const hash = window.location.hash;
        window.scrollTo(0, 0);
        const other = env.other?.(hash);
        if (other) {
            document.body.dataset.view = "other";
            return page.replaceChildren(other);
        }
        const view = viewOf(hash, !!hooks.making.separate);
        if (view.at === "guide") {
            document.body.dataset.view = "guide";
            page.replaceChildren(guide({ back: AT.list, making: AT.form, details: AT.details }, images()));
        } else if (view.at === "details") {
            document.body.dataset.view = "guide";
            page.replaceChildren(details({ back: AT.guide }, images()));
        } else if (view.at === "separate" && hooks.making.separate) {
            document.body.dataset.view = "form";
            shown = mountSeparate(page, { session: hooks.session, making: { separate: hooks.making.separate } }, { form: AT.form });
        } else if (view.at === "form") {
            document.body.dataset.view = "form";
            shown = mountMaking(page, hooks, makings, { list: AT.list, leave: () => void (window.location.hash = ""), separate: AT.separate }, view.edit, images());
        } else {
            document.body.dataset.view = "welcome";
            shown = mountWelcome(page, hooks, ways, makings, images());
        }
    };

    const follow = (session: Session) => {
        if (!session.ready || session.user === user) return;
        const arrived = user === undefined;
        // (Another account than before: what was being made was that one's.)
        if (user) makings = makingsOf(hooks.making.create);
        user = session.user;
        draw();
        if (arrived && !user) hooks.signIn();
    };
    window.addEventListener("hashchange", draw);
    const stop = hooks.onSession(follow);
    // (Hooks that tell of a session only when it changes are asked who is there now.)
    follow(hooks.session());
    return {
        stop: () => {
            stop();
            window.removeEventListener("hashchange", draw);
            shown?.stop();
            shown = undefined;
        },
    };
};
