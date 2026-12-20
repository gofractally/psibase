// HOME · WHAT THE DOCK ITSELF ASKS A PERSON TO APPROVE, AND WHAT IT SAYS WHERE A SEND WAS REFUSED (issue 2701).
//
// ONE RULE, the one of the question about background transactions (background-core.ts): THE DOCK SAYS IN ITS OWN
// FIXED WORDS WHAT IS APPROVED. Whatever an app, a service or a page of one supplied (the name of an action, a
// reason) is shown as text only, SET APART AS ITS OWN (`.app-said`, background.css), under a line of the dock's that
// says whose it is, and never stands in a sentence or a title of the dock's. An app is named as every sentence of
// the dock's names one (arrive.ts `namedApp`: the account first, what its listing calls it after, in the dock's
// quotation marks).
//
//   - A HOST, FOR FILES OR TO CONTACT (`hostQuestion`): who asks, by its account; the host; WHAT THE HOSTS REGISTRY
//     KNOWS OF IT AND NOTHING MORE (the person's own host; registered by others; nobody registered it); and WHAT
//     ALLOWING MEANS (outside.ts `ALLOWING_MEANS`), in the question itself and not behind a press.
//   - A SEND IN A ROLE, THE DOCK'S OWN SHEET (`approvalBody`; the words: roles-core.ts `approvalOf`): what "Approve"
//     does, in a sentence over the list; the actions, named as the app that asked named them, set apart.
//   - A SEND IN A ROLE, A LAYER'S OWN PAGE (`layerWords`): the title bar says whose page follows and what it asks about.
//   - A SEND IN A ROLE THAT WAS REFUSED (`refusedBy`, `notAsked`, `refusalSaid`): the title is the dock's; the reason
//     the account's service or its page gave is under it, set apart, with who gave it.
//
// Nothing here touches the page: a builder is given the page's own maker of elements (main.ts `el`) and answers nodes.
import { namedApp } from "./arrive";
import { plainWords } from "./background-wire";
import { type HostKind, MAX_CLAIMANTS, nameOf, underRoot } from "./hosts-core";
import { ALLOWING_MEANS } from "./outside";
import type { ApprovalSheet } from "./roles-core";

type El = <K extends keyof HTMLElementTagNameMap>(tag: K, attrs?: Record<string, string>, ...kids: (Node | string)[]) => HTMLElementTagNameMap[K];

// ---------------------------------------------------------------------
// A HOST: FOR AN APP'S FILES, OR A SERVER IT WANTS TO CONTACT

/**
 * What is asked: the app (its account, and its listing's name); for the person's FILES at their own host or to CONTACT
 * a server (hosts-core.ts `hostVerdict`); the host as the app asked about it, its port with it; the accounts that
 * registered its name (none: nobody did); and the network's name where the host is outside it.
 */
export interface HostAsked {
    app: string;
    name: string;
    kind: HostKind;
    domain: string;
    claimants: readonly string[];
    outside?: string;
}
/**
 * WHAT THE BAR IS HANDED FOR A QUESTION (main.ts `fillBar`). `listed`: the name the app's listing gives it, if it has
 * one; `where`: the dock's own address; `network`: the network's name, if it has one ("this network" where it has
 * none). A host under the network's own root is asked about like any, and is not said to be outside.
 */
export const hostAsked = (want: { app: string; kind: HostKind; host: string; claimants: readonly string[] }, at: { listed: string | undefined; where: { host: string }; network: string | undefined }): HostAsked => ({
    app: want.app,
    name: at.listed ?? "",
    kind: want.kind,
    domain: want.host,
    claimants: want.claimants,
    ...(underRoot(nameOf(want.host), at.where) ? {} : { outside: at.network ?? "this network" }),
});
/** The dock's words of the question that are not its sentence: the two answers, and where and how long the answer holds. */
export const HOST_WORDS = { allow: "Allow", deny: "Don't allow", kept: "This is for this device and browser. You can take it back in Settings." };
/** What its two answers are pressed by (`data-do`). */
export const HOST_YES = "host-yes";
export const HOST_NO = "host-no";
/**
 * THE QUESTION, as the bar's children: the dock's sentence (the app by its account first), WHAT THE HOSTS REGISTRY
 * KNOWS OF THE HOST AND NOTHING MORE, WHAT ALLOWING MEANS, in sight, and the two answers. `held`: neither takes a
 * press yet (main.ts `answerHost`). The sentence:
 *   - the person's own registered host: "keep and read your files at H? Registered as a host by A.";
 *   - registered by others: "contact H? Registered as a host by A." (nothing is called the person's);
 *   - the same for a host with a port: "contact H:P? H is registered as a host by A." (the registry keeps no port);
 *   - nobody registered it: "contact H? It is a server outside N. Nobody here vouches for it."
 * A host under the network's own root is asked about like any, and is not said to be outside.
 */
export const hostQuestion = (el: El, at: HostAsked, held: boolean): Node[] => {
    const hold: Record<string, string> = held ? { disabled: "" } : {};
    const name = nameOf(at.domain);
    const outside = at.outside === undefined ? "" : ` It is outside ${at.outside}.`;
    const registrants = [...at.claimants.slice(0, MAX_CLAIMANTS).flatMap((account, i) => [i ? ", " : "", el("b", {}, account)]), at.claimants.length > MAX_CLAIMANTS ? ` and ${at.claimants.length - MAX_CLAIMANTS} more.` : "."];
    const known: (Node | string)[] =
        at.kind === "contact" && !at.claimants.length
            ? [at.outside === undefined ? "? Nobody here vouches for it." : `? It is a server outside ${at.outside}. Nobody here vouches for it.`]
            : at.kind === "contact" && name !== at.domain
              ? [`?${outside} `, el("b", {}, name), " is registered as a host by ", ...registrants]
              : [`?${outside} Registered as a host by `, ...registrants];
    return [
        el(
            "span",
            { class: "grow", id: "host-ask" },
            "Let ",
            el("b", {}, namedApp(at.app, at.name)),
            at.kind === "files" ? " keep and read your files at " : " contact ",
            el("b", {}, at.domain),
            ...known,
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
