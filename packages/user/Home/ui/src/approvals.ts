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
//   - AN APP THAT ASKED AGAIN AT ONCE (`blockOffer`): the dock's offer to block it; where a block could not be kept,
//     the line that says why and the press that leads to Settings.
//   - A SEND IN A ROLE, THE DOCK'S OWN SHEET (`approvalBody`; the words: roles-core.ts `approvalOf`): what "Approve"
//     does, in a sentence over the list; the actions, named as the app that asked named them, set apart.
//   - A SEND IN A ROLE, A LAYER'S OWN PAGE (`layerWords`): the title bar says whose page follows and what it asks about.
//   - A SEND IN A ROLE THAT WAS REFUSED (`refusedBy`, `notAsked`, `refusalSaid`): the title is the dock's; the reason
//     the account's service or its page gave is under it, set apart, with who gave it.
//
// Nothing here touches the page: a builder is given the page's own maker of elements (main.ts `el`) and answers nodes.
import { blockWords, namedApp } from "./arrive";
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
 * neither takes a press yet (main.ts `answerHost`). `unkept`: a "Don't allow" cannot be kept now (the account's
 * settings cannot be changed, settings-kept.ts `offWords`): the line that says so stands in the question, before the
 * press. The answer itself is taken as ever.
 */
export const hostQuestion = (el: El, at: HostAsked, held: boolean, unkept?: string): Node[] => {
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
            ...(unkept === undefined ? [] : [el("small", { id: "host-unkept" }, unkept)]),
        ),
        el("button", { class: "press", type: "button", "data-do": HOST_YES, ...hold }, HOST_WORDS.allow),
        el("button", { class: "press quiet", type: "button", "data-do": HOST_NO, ...hold }, HOST_WORDS.deny),
    ];
};

// ---------------------------------------------------------------------
// AN APP THAT ASKED AGAIN AT ONCE: THE DOCK'S OFFER TO BLOCK IT

/** What the offer's presses are pressed by (`data-do`); `BLOCK_GO`: the press that leads to Settings, General, where a block could not be kept. */
export const BLOCK_YES = "block-yes";
export const BLOCK_NO = "block-no";
export const BLOCK_GO = "block-go";
/**
 * THE OFFER, as the bar's children (the words: arrive.ts `blockWords`): the dock's question, "Block", and "Not now"
 * (on a phone: a close control). `off`: a block could not be kept now (the account's settings cannot be changed,
 * settings-kept.ts `offWords`): there is no "Block" to press; the line says why, and its one press leads to
 * Settings, General.
 */
export const blockOffer = (el: El, asker: { app: string; name: string }, narrow: boolean, off?: { said: (who: string) => string; then: string; go: string }): Node[] => {
    const words = blockWords(asker, narrow);
    const [said, then] = off ? [off.said(narrow ? `@${asker.app}` : namedApp(asker.app, asker.name)), off.then] : [words.said, words.then];
    return [
        el("span", { class: "grow", id: "block-offer", ...(off ? { role: "status" } : {}) }, el("b", {}, said), " ", then),
        off ? el("button", { class: "press", type: "button", "data-do": BLOCK_GO }, off.go) : el("button", { class: "press", type: "button", "data-do": BLOCK_YES }, words.block),
        // (A phone has no room for the words: "Not now" is a close control of 44.)
        narrow ? el("button", { class: "bar-x", type: "button", "data-do": BLOCK_NO, "aria-label": words.no, title: words.no }, "×") : el("button", { class: "press quiet", type: "button", "data-do": BLOCK_NO }, words.no),
    ];
};

// ---------------------------------------------------------------------
// A SEND IN A ROLE: THE DOCK'S OWN SHEET

/**
 * THE SHEET'S BODY: the dock's sentence of what "Approve" does, its line that says whose naming the list is, and the
 * list: every action on a line set apart as the app's own, its argument behind a closed "Details".
 */
export const approvalBody = (el: El, sheet: ApprovalSheet): Node[] => [
    el("p", { id: "ask-approve-says" }, sheet.says),
    el("small", { id: "ask-approve-named" }, sheet.named),
    el("ol", { id: "ask-approve-list", "aria-label": "What is sent" }, ...sheet.actions.map((action) => el("li", {}, el("span", { class: "what app-said" }, action.line), el("details", {}, el("summary", {}, "Details"), el("code", {}, action.details))))),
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
