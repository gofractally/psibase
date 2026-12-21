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
//   - A SEND IN A ROLE THAT WAS REFUSED (`refusedBy`, `notAsked`, `refusalSaid`): the title is the dock's; the reason
//     the account's service or its page gave is under it, set apart, with who gave it.
//
// WHAT ANSWERS A QUESTION IS MARKED AS AN ANSWER (answer-hold.ts `ANSWERS`), by the builder that makes it: allowing,
// refusing so that it is kept, opening another network's page or declining to, blocking an app, signing what is
// sent in a role, the OK after which a person's sends go out as themselves again, and choosing who to continue as
// (or signing out) where this browser and this page are entered as two accounts, and following the dock's one link
// to an account's own address. Such a control takes no press
// until it has stood where it is for the moment, and it is that file, not a builder, that holds it and marks it
// held. A close by which nothing is decided is not marked: it is never held.
//
// Nothing here touches the page: a builder is given the page's own maker of elements (main.ts `el`) and answers nodes.
import { ANSWERS } from "./answer-hold";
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
 * (from the Hosts registry and from nowhere else), WHAT ALLOWING MEANS, in sight, and the two answers. BOTH ARE
 * ANSWERS: "Don't allow" is kept, and the app is not heard on that host again until it is taken back in Settings.
 */
export const hostQuestion = (el: El, at: HostAsked): Node[] => [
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
    el("button", { class: "press", type: "button", "data-do": HOST_YES, [ANSWERS]: "" }, HOST_WORDS.allow),
    el("button", { class: "press quiet", type: "button", "data-do": HOST_NO, [ANSWERS]: "" }, HOST_WORDS.deny),
];

// ---------------------------------------------------------------------
// A PAGE OF ANOTHER NETWORK, IN A WINDOW OF ITS OWN

/** What the question's two answers are pressed by (`data-do`). */
export const OUTSIDE_OPEN = "outside-open";
export const OUTSIDE_NO = "outside-no";
/**
 * THE QUESTION, as the bar's children: who wants to open what (arrive.ts `outsideWords`; `host`: the address's
 * host), what that means behind its own mark, and the two answers. BOTH ARE ANSWERS: "Open" opens the window, and
 * "Not now" is what the app that asked is told (the bar has no close of its own).
 */
export const outsideQuestion = (el: El, at: { who: string; opens: string; host: string }): Node[] => [
    el("span", { class: "grow" }, el("b", {}, at.who), at.opens, el("b", {}, at.host), ` in a new window.`),
    el("button", { class: "info", type: "button", "aria-label": "What this means", "data-tip": "That page belongs to another network. You may be asked to sign in there. It can only exchange messages with the app that asked." }),
    el("button", { class: "press", "data-do": OUTSIDE_OPEN, [ANSWERS]: "" }, "Open"),
    el("button", { class: "press quiet", "data-do": OUTSIDE_NO, [ANSWERS]: "" }, "Not now"),
];

// ---------------------------------------------------------------------
// AN APP THAT ASKED AGAIN AT ONCE

/** What the offer's two presses are pressed by (`data-do`). */
export const BLOCK_YES = "block-yes";
export const BLOCK_NO = "block-no";
/**
 * THE OFFER TO BLOCK IT, as the bar's children (the words: arrive.ts `blockWords`). "Block" IS AN ANSWER: the app's
 * requests are refused from there on. "Not now" is the bar's close: nothing is decided by it, nobody is told and
 * nothing is kept. (`narrow`: a phone has no room for the word, and it is a close control of 44.)
 */
export const blockOffer = (el: El, words: { said: string; then: string; block: string; no: string }, narrow: boolean): Node[] => [
    el("span", { class: "grow", id: "block-offer" }, el("b", {}, words.said), " ", words.then),
    el("button", { class: "press", type: "button", "data-do": BLOCK_YES, [ANSWERS]: "" }, words.block),
    narrow ? el("button", { class: "bar-x", type: "button", "data-do": BLOCK_NO, "aria-label": words.no, title: words.no }, "×") : el("button", { class: "press quiet", type: "button", "data-do": BLOCK_NO }, words.no),
];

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
/** The name in the page of the sheet's one answer. */
export const ROLE_APPROVE_ID = "ask-role-approve";
/**
 * THE SHEET'S ONE ANSWER, "Approve" (`word`: roles-core.ts `approvalOf`; pressed by `data-do` "role-approve"): keys
 * are asked for only after it. "Cancel" beside it, and the window's own close, decide nothing: they are not answers.
 */
export const approveAnswer = (el: El, word: string): HTMLElement => el("button", { class: "press", type: "button", "data-do": "role-approve", id: ROLE_APPROVE_ID, [ANSWERS]: "" }, word);

// ---------------------------------------------------------------------
// A ROLE THAT WAS LEFT WITHOUT THE PERSON ASKING

/**
 * THE NOTICE (the words: roles-core.ts `roleLeftWords`), over everything. ITS "OK" IS AN ANSWER (pressed by
 * `data-do` "role-left-ok"): until it nothing goes out as the person, and after it what they send is sent as
 * themselves. `card` is the dock's own place for the keys while "OK" may not have them: it takes them
 * (`tabindex`), and no key does anything there.
 */
export const roleLeftNotice = (el: El, words: string): { note: HTMLElement; card: HTMLElement; ok: HTMLElement } => {
    const ok = el("button", { class: "press", type: "button", "data-do": "role-left-ok", id: "role-left-ok", [ANSWERS]: "" }, "OK");
    const card = el("div", { class: "card", tabindex: "-1" }, el("p", { id: "role-left-words" }, words), ok);
    return { note: el("div", { id: "role-left", role: "alertdialog", "aria-modal": "true", "aria-labelledby": "role-left-words" }, card), card, ok };
};

// ---------------------------------------------------------------------
// THIS BROWSER AND THIS PAGE ARE NOT ENTERED AS THE SAME ACCOUNT

/**
 * THE DOCK'S NOTE over the stage (the words: desk.ts `partedNote`), as the note's children: what is so, what to do,
 * and its presses. EVERY ONE OF THEM IS AN ANSWER: a "Continue as …" (pressed by `data-continue`, the account) starts
 * a round as that account, and "Sign out" ends this page's session. The note comes up by itself (the account was
 * changed in another tab), over whatever the person was doing, and it has no close: nothing else is offered while it
 * is up.
 */
export const partedQuestion = (el: El, words: { said: string; hint: string; presses: { account: string; label: string }[] }): Node[] => [
    el("p", {}, words.said),
    el("p", { class: "hint" }, words.hint),
    el("div", { class: "row" }, ...words.presses.map((press, i) => el("button", { class: `press${i ? " quiet" : ""}`, "data-continue": press.account, [ANSWERS]: "" }, press.label)), el("button", { class: "press quiet", "data-do": "sign-out", [ANSWERS]: "" }, "Sign out")),
];

// ---------------------------------------------------------------------
// AN ADDRESS THAT NAMES AN ACCOUNT THAT IS NOT AN APP

/** The name in the page of the dock's one link to an account's own address (main.ts `drawDesktop`). */
export const STRAY_OPEN_ID = "stray-open";
/**
 * THAT LINK IS AN ANSWER: it opens a tab of its own, outside the dock, at an address that an app's page or whoever
 * sent the person a link chose, and its line comes up at their bidding. `link`, marked as one. (The link itself is
 * made where its address is made, by the page; this marks it, as a builder here marks what it makes.)
 */
export const opensOutside = <T extends { setAttribute(name: string, value: string): void }>(link: T): T => {
    link.setAttribute(ANSWERS, "");
    return link;
};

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
