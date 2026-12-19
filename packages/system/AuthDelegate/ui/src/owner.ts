// THE PAGE OF THE ACCOUNT IN USE at auth-delg (index.html): what Home opens for "Sign-in & security" of an account
// this service answers for. One card: the account, and the account that owns it.
//
//                    (A)
//                 @corner-shop
//      Owned by                 (a) @alice
//      ▸ Details
//
// WHAT IS SHOWN IS WATCHED (hooks.ts `watchOwner`): the page draws the last answer it was handed and asks for
// nothing. It does nothing: there is no button but "Sign in" where nobody is signed in.
import { type Live, type NewAccountHooks, type Ownership, type Session } from "./hooks";
import { avatar, el, handle } from "./page";

export type Mounted = { stop(): void };

export const mountOwner = (root: HTMLElement, hooks: NewAccountHooks): Mounted => {
    let session: Session = hooks.session();
    /** The last answer handed over; none yet. */
    let said: Live<Ownership | null> | undefined;

    const draw = () => {
        if (!session.ready) return root.replaceChildren(el("section", { class: "card waiting", id: "waiting", "aria-busy": "true" }));
        if (!session.user) {
            const signIn = el("button", { class: "primary wide", id: "sign-in", type: "button" }, "Sign in");
            signIn.addEventListener("click", () => hooks.signIn());
            return root.replaceChildren(el("section", { class: "card", id: "signed-out" }, el("h1", {}, "Sign-in & security"), signIn));
        }
        const owner = said?.data?.account === session.user ? said.data.owner : undefined;
        root.replaceChildren(
            el(
                "section",
                { class: "card", id: "account", "data-account": session.user, "data-owner": owner ?? "" },
                el("div", { class: "hero plain" }, avatar(session.user, "large")),
                el("h1", {}, handle(session.user)),
                owner ? el("div", { class: "owner", id: "owner" }, el("span", { class: "label" }, "Owned by"), el("span", { class: "chip" }, avatar(owner), handle(owner))) : null,
                said && said.data === undefined ? el("p", { class: "bad", id: "problem", role: "alert" }, said.error ?? "It could not be read.") : null,
                owner ? el("details", { id: "details" }, el("summary", {}, "Details"), el("dl", {}, el("dt", {}, "Owner"), el("dd", {}, owner), el("dt", {}, "Auth service"), el("dd", {}, "auth-delg"))) : null,
            ),
        );
    };

    const stops = [
        hooks.onSession((next) => {
            // (Another account, or nobody: what was handed over as the one before is not this one's.)
            if (next.user !== session.user) said = undefined;
            session = next;
            draw();
        }),
        hooks.watchOwner?.((item) => {
            said = item;
            draw();
        }),
    ];
    draw();
    return { stop: () => stops.forEach((end) => end?.()) };
};
