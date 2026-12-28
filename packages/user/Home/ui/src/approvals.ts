// HOME · WHAT THE DOCK ITSELF ASKS A PERSON TO APPROVE, AND WHAT IT SAYS WHERE A SEND WAS REFUSED (issue 2701).
//
// ONE RULE, the one of the question about background transactions (background-core.ts): THE DOCK SAYS IN ITS OWN
// FIXED WORDS WHAT IS APPROVED. Whatever an app, a service or a page of one supplied (the name of an action, a
// reason) is shown as text only, SET APART AS ITS OWN (`.app-said`, background.css), under a line of the dock's that
// says whose it is, and never stands in a sentence or a title of the dock's. An app is named as every sentence of
// the dock's names one (arrive.ts `namedApp`: the account first, what its listing calls it after, in the dock's
// quotation marks).
//
//   - A HOST FOR FILES (`hostQuestion`): who asks, by its account; the host; who registered it; and WHAT ALLOWING
//     MEANS (outside.ts `ALLOWING_MEANS`), in the question itself and not behind a press.
//   - A SEND IN A ROLE, THE DOCK'S OWN SHEET (`approvalBody`; the words: roles-core.ts `approvalOf`): what "Approve"
//     does, in a sentence over the list; the actions, named as the app that asked named them, set apart.
//   - A SEND IN A ROLE, A LAYER'S OWN PAGE (`layerWords`): the title bar says whose page follows and what it asks about.
//     Under it (`layerBody`): why the service asks, where its plugin said so, set apart as its own; then its page.
//   - A SEND IN A ROLE THAT WAS REFUSED (`refusedBy`, `notAsked`, `refusalSaid`): the title is the dock's; the reason
//     the account's service or its page gave is under it, set apart, with who gave it.
//
// Nothing here touches the page: a builder is given the page's own maker of elements (main.ts `el`) and answers nodes.
import { namedApp } from "./arrive";
import { plainWords } from "./background-wire";
import { MAX_CLAIMANTS } from "./hosts-core";
import { ALLOWING_MEANS } from "./outside";
import type { ApprovalSheet } from "./roles-core";

type El = <K extends keyof HTMLElementTagNameMap>(tag: K, attrs?: Record<string, string>, ...kids: (Node | string)[]) => HTMLElementTagNameMap[K];

// ---------------------------------------------------------------------
// A HOST FOR FILES

/** What is asked: the app (its account, and its listing's name), the host's domain, the accounts that registered it, and the network's name where the host is outside it. */
export interface HostAsked {
    app: string;
    name: string;
    domain: string;
    claimants: readonly string[];
    outside?: string;
}
/** The dock's words of the question that are not its sentence: the two answers, and where and how long the answer holds. */
export const HOST_WORDS = { allow: "Allow", deny: "Don't allow", kept: "This is for this device and browser. You can take it back in Settings." };
/** What its two answers are pressed by (`data-do`). */
export const HOST_YES = "host-yes";
export const HOST_NO = "host-no";
/**
 * THE QUESTION, as the bar's children: the dock's sentence (the app by its account first), who registered the domain
 * (from the Hosts registry and from nowhere else), WHAT ALLOWING MEANS, in sight, and the two answers. `held`:
 * neither takes a press yet (main.ts `answerHost`).
 */
export const hostQuestion = (el: El, at: HostAsked, held: boolean): Node[] => {
    const hold: Record<string, string> = held ? { disabled: "" } : {};
    return [
        el(
            "span",
            { class: "grow", id: "host-ask" },
            "Let ",
            el("b", {}, namedApp(at.app, at.name)),
            " keep and read your files at ",
            el("b", {}, at.domain),
            // (A host under the network's own root is asked about like any, and is not said to be outside.)
            at.outside === undefined ? "? Registered as a host by " : `? It is outside ${at.outside}. Registered as a host by `,
            ...at.claimants.slice(0, MAX_CLAIMANTS).flatMap((account, i) => [i ? ", " : "", el("b", {}, account)]),
            at.claimants.length > MAX_CLAIMANTS ? ` and ${at.claimants.length - MAX_CLAIMANTS} more.` : ".",
            el("small", { id: "host-means" }, `${ALLOWING_MEANS} ${HOST_WORDS.kept}`),
        ),
        el("button", { class: "press", type: "button", "data-do": HOST_YES, ...hold }, HOST_WORDS.allow),
        el("button", { class: "press quiet", type: "button", "data-do": HOST_NO, ...hold }, HOST_WORDS.deny),
    ];
};

// ---------------------------------------------------------------------
// A SEND IN A ROLE: THE DOCK'S OWN SHEET

/**
 * THE SHEET'S BODY: the dock's sentence of what "Approve" does, its line that says whose naming the list is, and the
 * list: every action on a line set apart as the app's own, its argument behind a closed "Details". UNDER AN ACTION
 * ANOTHER APP'S PLUGIN ADDED: the dock's own line of who added it (`added`), which is not the app's and not set apart.
 */
export const approvalBody = (el: El, sheet: ApprovalSheet): Node[] => [
    el("p", { id: "ask-approve-says" }, sheet.says),
    el("small", { id: "ask-approve-named" }, sheet.named),
    el(
        "ol",
        { id: "ask-approve-list", "aria-label": "What is sent" },
        ...sheet.actions.map((action) =>
            el("li", {}, el("span", { class: "what app-said" }, action.line), ...(action.added ? [el("small", { class: "added-by" }, action.added)] : []), el("details", {}, el("summary", {}, "Details"), el("code", {}, action.details))),
        ),
    ),
];

// ---------------------------------------------------------------------
// A SEND IN A ROLE: A LAYER'S OWN PAGE

/**
 * THE TITLE BAR over the page of an account's own sign-in service: the service by its account first; then, in the
 * dock's sentence, that what follows is that service's own page, for whom it asks, and what about: what the app
 * that asked wants to send. `path`: the path in use, as the window names it (roles-core.ts `pathWords`).
 */
export const layerWords = (at: { service: string; name: string; forWhom: string; asker: { app: string; name: string }; path: string }): { app: string; why: string } => ({
    app: namedApp(at.service, at.name),
    why: `What follows is @${at.service}'s own page. It asks for ${at.forWhom} about what ${namedApp(at.asker.app, at.asker.name)} wants to send · ${at.path}`,
});

/**
 * WHAT STANDS UNDER THAT TITLE BAR: the service's own page, in a frame of its own. WHERE ITS PLUGIN SAID WHY IT ASKS
 * (supervisor:roles `ask-page.reason`: what of the account's own keys it could not read, so that the send goes by
 * proposal), THOSE WORDS STAND OVER THE PAGE: the plugin's own and no word of the dock's, as text, set apart as
 * theirs. The title bar's sentence over them has said whose page follows. A reason that cannot be shown (`shownReason`)
 * is not drawn. `name`: the account as the dock names it.
 */
export const layerBody = (el: El, at: { account: string; service: string; name: string; reason?: string | undefined }): Node[] => {
    const why = shownReason(at.reason);
    return [
        ...(why === undefined ? [] : [el("blockquote", { class: "app-said", id: "ask-layer-reason" }, why)]),
        el("iframe", { id: "ask-layer", title: `${at.service} asks for ${at.name}`, "data-account": at.account, "data-service": at.service }),
    ];
};

// ---------------------------------------------------------------------
// A SEND IN A ROLE THAT WAS REFUSED

/** The most of a reason that is shown. */
export const MAX_REASON = 200;
export interface RoleRefusal {
    /** THE DOCK'S OWN WORDS, for the title bar: what happened. Nothing a service or a page wrote is in them. */
    title: string;
    /** What the account's service, or its page, gave as its reason: `by`, the dock's line of who gave it; `text`, the reason, shown set apart. */
    said?: { by: string; text: string };
    /** What the app that asked is answered. */
    told: string;
}
/** A reason as it may be shown: plain words (background-wire.ts `plainWords`), the first `MAX_REASON` characters of them. Undefined: none of it is. */
const shownReason = (reason: unknown): string | undefined => {
    if (typeof reason !== "string") return undefined;
    const characters = [...reason.trim()];
    return plainWords(characters.length > MAX_REASON ? `${characters.slice(0, MAX_REASON - 1).join("")}…` : characters.join(""), MAX_REASON);
};
/**
 * THE ACCOUNT'S OWN SIGN-IN SERVICE SAID NO: on its page (`from` "page") or as its plugin's answer ("service").
 * `name`: the account as the dock names it. The reason it gave, if it gave one that can be shown, is its own and is
 * set apart; the app that asked is answered as before (the reason, or the dock's line where none was given).
 */
export const refusedBy = (name: string, reason: unknown, from: "page" | "service"): RoleRefusal => {
    const title = `Nothing was sent: ${name} said no`;
    const text = shownReason(reason);
    const given = typeof reason === "string" && reason !== "";
    return {
        title,
        ...(text === undefined ? {} : { said: { by: `${name}'s sign-in service gave this reason:`, text } }),
        told: !given ? title : from === "page" ? reason : `${name}: ${reason}`,
    };
};
/** THE ACCOUNT'S SERVICE COULD NOT BE ASKED how it sends: the dock's line; what came back instead of an answer is set apart. */
export const notAsked = (name: string, came: string): RoleRefusal => {
    const title = `Nothing was sent: ${name} could not be asked how it sends`;
    const text = shownReason(came.slice(0, 120));
    return { title, ...(text === undefined ? {} : { said: { by: "What came back instead of an answer:", text } }), told: `${title} (${came.slice(0, 120)})` };
};
/** A refusal that is the dock's own, whole: nothing of anybody else's is in it. */
export const refusedPlainly = (title: string): RoleRefusal => ({ title, told: title });
/** THE REASON THAT WAS GIVEN, as it is drawn under the title: the dock's line of who gave it, and the reason set apart as theirs. */
export const refusalSaid = (el: El, said: NonNullable<RoleRefusal["said"]>): Node => el("div", { id: "ask-said" }, el("small", { id: "ask-said-by" }, said.by), el("blockquote", { class: "app-said", id: "ask-said-text" }, said.text));

// ---------------------------------------------------------------------
// THE DOCK'S BAR: ITS OTHER LINES
//
// What the bar is filled with where it is not the question about a host (main.ts `fillBar`), each as the bar's
// children. The page and the dummy-hooks page's pictures (approvals-mock.ts) both make them here: a picture that put
// one together itself would be a copy, and would go on showing what the page no longer draws. The words are the
// dock's own (arrive.ts); what a press does is the page's (its one listener reads `data-do`, and `data-open` with
// `data-path` opens an app's page as any is opened).

/**
 * AN APP ASKS FOR A WINDOW OF ANOTHER NETWORK: who asks, by its account first (arrive.ts `outsideWords`), and which
 * host; what that means, behind its press; and the two answers.
 */
export const outsideQuestion = (el: El, words: { who: string; opens: string }, host: string): Node[] => [
    el("span", { class: "grow" }, el("b", {}, words.who), words.opens, el("b", {}, host), ` in a new window.`),
    el("button", { class: "info", type: "button", "aria-label": "What this means", "data-tip": "That page belongs to another network. You may be asked to sign in there. It can only exchange messages with the app that asked." }),
    el("button", { class: "press", "data-do": "outside-open" }, "Open"),
    el("button", { class: "press quiet", "data-do": "outside-no" }, "Not now"),
];

/**
 * THE OFFER TO BLOCK AN APP THAT ASKED AGAIN AT ONCE (arrive.ts `blockWords`, which has the short sentence for a
 * phone too). `narrow`: a phone has no room for "Not now" beside the sentence: it is a close control of 44 there.
 */
export const blockOffer = (el: El, words: { said: string; then: string; block: string; no: string }, narrow: boolean): Node[] => [
    el("span", { class: "grow", id: "block-offer" }, el("b", {}, words.said), " ", words.then),
    el("button", { class: "press", type: "button", "data-do": "block-yes" }, words.block),
    narrow ? el("button", { class: "bar-x", type: "button", "data-do": "block-no", "aria-label": words.no, title: words.no }, "×") : el("button", { class: "press quiet", type: "button", "data-do": "block-no" }, words.no),
];

/**
 * AN APPROVAL THAT WAS REFUSED, or that the dock could not check (arrive.ts `refusedWords`). `store`: where the
 * press to the app's page in the store leads (the store's account, and the page's path), drawn ONLY where the words
 * have that press: the person's own press, for an app they may add.
 */
export const refusedLine = (el: El, words: { said: string; then: string; store?: string; ok: string }, store: { app: string; path: string }): Node[] => [
    el("span", { class: "grow", id: "refused" }, el("b", {}, words.said), " ", words.then),
    ...(words.store ? [el("button", { class: "press", type: "button", "data-open": store.app, "data-path": store.path }, words.store)] : []),
    el("button", { class: "press quiet", type: "button", "data-do": "refused-ok" }, words.ok),
];

// ---------------------------------------------------------------------
// WHERE THE DOCK'S BAR STANDS (issue 3421)
//
// The bar is fixed under the dock's own top bar, over the stage. A REQUEST WINDOW comes down from the same edge: with
// both up, the bar lay over the window's head: who asks, why, and the "×" that closes it. So WHILE A WINDOW IS UP
// THE BAR STANDS IN THE WINDOW'S OWN COLUMN, OVER ITS HEAD: bar, head, body, each under the other (dock.css
// `#ask > #bar`: not fixed there, and as wide as the window). It takes the room its own lines need (it wraps on a
// phone) and the head begins where it ends: neither covers the other, and no figure for its height is written
// anywhere. Nothing here is counted in time. Its presses are heard where it stands as they were: the page's one
// listener is on the document and reads `data-do`, and a press on its way is heard on the bar's own element.

/** Where the bar stands: in a request window's own column ("window"), or in the page's body, fixed ("body"). */
export type BarPlace = "window" | "body";
/** THE RULE: in the window's column while a request window is up, and only then. */
export const barPlace = (windowUp: boolean): BarPlace => (windowUp ? "window" : "body");

/** One of the two places: the element that holds the bar there, and the child of it the bar stands before (null: after its last). */
export interface BarStand<N> {
    in: { insertBefore(node: N, before: N | null): unknown };
    before: N | null;
}
/**
 * THE BAR, PUT WHERE IT STANDS: MOVED ONLY WHERE ITS PLACE DIFFERS from where it is. It is drawn at every draw of
 * the page, and an element put anew where it already is loses the press that is on its way in it and the caret: so
 * where it stands already, nothing is touched.
 */
export const putBar = <N>(bar: N & { readonly parentNode: unknown }, place: BarPlace, stands: Record<BarPlace, BarStand<N>>): void => {
    const to = stands[place];
    if (bar.parentNode === to.in) return;
    to.in.insertBefore(bar, to.before);
};
