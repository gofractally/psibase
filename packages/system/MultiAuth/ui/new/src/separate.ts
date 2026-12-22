// "A SEPARATE ACCOUNT": the second way from the making form, for somebody who wants an account that is NOT tied to
// the one they are in: a passkey of its own, signing in by itself, and nothing the account they are in can act for.
// A view of its hooks (hooks.ts `making.separate`) and of nothing else.
//
// THIS PAGE MAKES NO SUCH ACCOUNT. One is made by an invitation the person sends themselves, on the page of the app
// that makes invitations: there the amounts are chosen, and from its link the name is chosen and the passkey made.
// So this view says only WHAT DIFFERS from an account the person owns (three lines, each with its drawing), WHAT THE
// NETWORK TAKES for it (the hooks' figure: never a number of this page's), and LEADS THERE: its one action is a link
// to that page. There is no second form for it here, and no copy of that page's.
//
// WHAT THE NETWORK TAKES is drawn as the hooks answer it: the figure with its coin and the token's name; a mark
// while it is not answered; "Not available" where it could not be read (never a fee of nothing). Where the hooks
// cannot be told it (no `watchFee`) nothing of what it costs is drawn: the other page says it.
import type { Amount, SharedHooks } from "./hooks";
import { type Mounted, amountParts } from "./making";
import { el, icon } from "./page";
import { KEY, SEPARATE } from "./welcome-words";

/** What the view asks: who is signed in, and the way to the other page with what the network takes there. */
export type SeparateHooks = { session: SharedHooks["session"]; making: { separate: NonNullable<NonNullable<SharedHooks["making"]>["separate"]> } };

/** `to.form`: the way back, to the making form. */
export const mountSeparate = (root: HTMLElement, hooks: SeparateHooks, to: { form: string }): Mounted => {
    const me = hooks.session().user;
    const way = hooks.making.separate;
    /** What the network takes: undefined until that is answered, null where it could not be read. */
    let fee: Amount | null | undefined;
    const figure = el("span", { class: "cost", id: "separate-fee" });
    const drawFee = () => {
        figure.setAttribute("aria-busy", String(fee === undefined));
        figure.replaceChildren(...(fee ? amountParts(fee).filter((part): part is Node | string => !!part) : [fee === null ? el("small", { class: "state" }, "Not available") : "…"]));
    };
    drawFee();
    root.replaceChildren(
        el("a", { class: "back", id: "back", href: to.form }, "‹ New account"),
        el(
            "section",
            { class: "card separate", id: "separate" },
            el("div", { class: "hero" }, icon(KEY, "big")),
            el("h1", {}, SEPARATE.title),
            el("ul", { class: "facts", id: "separate-facts" }, ...SEPARATE.facts.map((fact) => el("li", { "data-fact": fact.id }, icon(fact.drawing, "fact-icon"), el("span", {}, fact.words(me))))),
            ...(way.watchFee ? [el("div", { class: "fee", id: "separate-cost" }, el("span", { class: "label" }, SEPARATE.fee), figure), el("p", { class: "plus" }, SEPARATE.plus)] : []),
            // THE ONE ACTION: the other page itself. (A link: it is another page's address, and reads so to a browser.)
            el("a", { class: "button primary wide", id: "continue", href: way.href }, SEPARATE.go),
        ),
    );
    const stop = way.watchFee?.((item) => {
        if (item.data) fee = item.data;
        // (Not read, and nothing known of it: that is said. Not answered yet is neither.)
        else if (!item.pending && !fee) fee = null;
        // (In place: nothing is taken from under the person.)
        drawFee();
    });
    return { stop: () => stop?.() };
};
