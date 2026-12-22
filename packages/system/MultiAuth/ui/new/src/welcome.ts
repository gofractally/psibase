// THE APP'S FIRST PAGE, where no account is named in the address: THE ONE PLACE WHERE A PERSON MAKES AN ACCOUNT AND
// SEES THE ACCOUNTS THEY CONTROL, one that only they run included. (With an account in the address the page is that
// account's own: ../../site. This is not that page and changes nothing of it.)
//
// A view of its hooks and of nothing else, as page.ts is: `mount` draws what the two watches hand it (the person's
// accounts, and the accounts they are invited to: hooks.ts) and what the page was asked to make (`Makings`:
// making.ts), and tells the hooks an answer to an invitation. WHAT IS DRAWN FOR EACH ANSWER IS welcome-core.ts'S TO
// SAY; every sentence is welcome-words.ts's.
//
// THE SCREEN, one primary action on it ("New account", which leads to the making form: making.ts):
//   none yet     THE WELCOME, WHOLE: the title and the one line, the key points (an icon and a title each, and an
//                "i" that opens at the most two sentences), the action, and the link to "How it works"
//   some         the invitations to the person (Accept, Decline), then "YOUR ACCOUNTS" with the action in its
//                heading's line (in the window however long the list is), one row each: the account, who runs it
//                ("Only you"; "2 of 3"), and what waits there for this person as counts; the row leads to the
//                account's own page. Then the welcome as A SLIM STRIP: the title and the line, an "i" that opens
//                the key points, the link
//   invited only the invitations, then the welcome whole
// EVERY ACCOUNT AND EVERY PERSON DRAWN HAS ITS FACE: the image every page draws for that account (account-image.ts
// `face`), a row's at the row's size and small beside a handle among several. A plain picture, not a control: a row
// is the way to its account.
//   not known    the list's place is held (loading), or says "Not available" with Refresh (it could not be read:
//                never drawn as "none"); the welcome is the slim strip
//
// AN ACCOUNT THAT IS BEING MADE is a row at once, first in the list, with a bar that moves along its bottom edge:
// the row leads nowhere until the account is made, and nothing else on the page waits for it (another can be started
// meanwhile; each row has its own bar). ONE THE NETWORK REFUSED says so in its own place, with why, and with what
// the person can do: Edit (the making form, filled in as it was asked for) and Remove. It is never drawn as made.
//
// THIS PAGE TAKES NO APPROVAL AND SENDS NOTHING BUT AN ANSWER TO AN INVITATION: one press, one answer, and not again
// while it is on its way. Refresh opens the two watches anew; nothing is read on a clock.
//
// "HOW IT WORKS" is `guide`: A FEW CASES A PERSON RECOGNISES, each a card with its own drawing and colour, a title,
// THE THING ITSELF (the row as the list draws it: `rowParts`, the same for both) and ONE line; what is longer is
// behind the card's "i". No running text. The way back first; one link to the long text (`details`) and the same
// one action at its end.
import type { RobotParts } from "../../../../../user/CommonApi/common/packages/common-lib/src/robot-parts";

import { type Drawn, face, guideSection, partsOf, redrawFaces } from "./account-image";
import { type Group, type Invite, type SharedHooks, why } from "./hooks";
import type { Makings } from "./making";
import { CHECK, type Child, el, handle, icon } from "./page";
import { type Known, LOADING, type Page, type Row, type Runs, after, pageOf, runsWords, waitsOf, welcomeOf } from "./welcome-core";
import { CASES, CHEVRON, type Case, DETAILS_TITLE, GUIDE, GUIDE_TITLE, KEY, LINE, MORE, PERSON, POINTS, SEPARATE, TITLE } from "./welcome-words";

/** What the page watches and may answer: who is signed in, and the two of hooks.ts that list the person's accounts. */
export type WelcomeHooks = Required<Pick<SharedHooks, "session" | "watchShared" | "invites">>;

/** Where the page's links lead. */
export type Ways = {
    /** The making form ("New account"). */
    making: string;
    /** The making form, filled in with the refused one of this name. */
    edit(name: string): string;
    /** "How it works". */
    guide: string;
    /** An account's own page, at one of its tabs. */
    account(name: string, tab: "people" | "waiting"): string;
};

export type Mounted = { stop(): void };

/** The one action. `wide`: it is the last thing of a card; else it stands in the heading's line, in the window however long the list is. */
const action = (to: string, wide = true) => el("a", { class: `button primary${wide ? " wide" : ""}`, id: "new", href: to }, "New account");
/** Who runs an account: one person as that person, several as "N of M". */
const runs = (by: Runs) => {
    const words = runsWords(by);
    if (!words) return el("span", { class: "no-rule" });
    return el("span", { class: "chip count", "data-runs": by.by }, icon(by.by === "some" ? CHECK : PERSON, "tick"), words, by.by === "some" ? el("span", { class: "sr" }, " must approve") : null);
};

/** What a row says, as the list draws it: the account's face and handle, who runs it, and what waits there for the person. */
const rowParts = (row: Row, robots?: RobotParts): Child[] => [
    face(row.account, "row", robots),
    el("span", { class: "name" }, handle(row.account)),
    runs(row.runs),
    el("span", { class: "waits" }, ...waitsOf(row).map((one) => el("span", { class: "wait", "data-wait": one.kind }, one.words))),
];

/** `drawn`: what the faces are drawn with (the robots' parts, or the promise of them). */
export const mount = (root: HTMLElement, hooks: WelcomeHooks, ways: Ways, makings: Makings, drawn: Drawn = {}): Mounted => {
    let stopped = false;
    /** The robots' parts once they are here. They arrive while the page is up: each face is drawn anew in its own place. */
    let parts: RobotParts | undefined = partsOf(drawn, (arrived) => {
        parts = arrived;
        if (!stopped) redrawFaces(root, arrived);
    });
    let shared: Known<Group[]> = LOADING;
    let invites: Known<Invite[]> = LOADING;
    /** Why an answer to an invitation was not taken, by account; and the ones on their way. */
    const answerProblem = new Map<string, string>();
    const answering = new Set<string>();
    /** Which "i" are open: a point's, or the strip's ("points"). */
    const open = new Set<string>();
    let stops: (() => void)[] = [];

    const button = (words: string, press: () => void, kind: string, label?: string) => {
        const made = el("button", { class: kind, type: "button", "aria-label": label }, words);
        made.addEventListener("click", press);
        return made;
    };

    /** The "i" of `id`: opens and closes what is under it. `about`: what a reader is told it is about. */
    const info = (id: string, about: string) => {
        const made = el("button", { class: "info", id: `info-${id}`, type: "button", "aria-expanded": String(open.has(id)), "aria-controls": `more-${id}`, "aria-label": `About: ${about}` }, el("span", { "aria-hidden": "true" }, "i"));
        made.addEventListener("click", () => {
            if (!open.delete(id)) open.add(id);
            draw();
        });
        return made;
    };

    const points = () =>
        el(
            "ul",
            { class: "points", id: "more-points" },
            ...POINTS.map((point) =>
                el("li", { class: "point", "data-point": point.id }, icon(point.drawing, "point-icon"), el("span", { class: "point-title" }, point.title), info(point.id, point.title), open.has(point.id) ? el("p", { class: "more", id: `more-${point.id}` }, point.more) : null),
            ),
        );
    const guideLink = () => el("a", { class: "guide-link", id: "guide-link", href: ways.guide }, GUIDE_TITLE, icon(CHEVRON, "chevron"));

    const whole = () => el("section", { class: "card welcome", id: "welcome" }, el("div", { class: "hero" }, icon(MORE, "big")), el("h1", {}, TITLE), el("p", { class: "lead" }, LINE), points(), action(ways.making), guideLink());
    const slim = () => el("section", { class: "strip", id: "welcome" }, icon(MORE, "strip-icon"), el("p", { class: "lead" }, el("strong", {}, TITLE), el("span", {}, LINE)), info("points", TITLE), open.has("points") ? points() : null, guideLink());

    const answer = (account: string, accept: boolean) => {
        if (answering.has(account)) return;
        answering.add(account);
        answerProblem.delete(account);
        draw();
        (accept ? hooks.invites.accept(account) : hooks.invites.decline(account)).then(
            () => {
                answering.delete(account);
                draw();
            },
            (e) => {
                answering.delete(account);
                answerProblem.set(account, why(e));
                draw();
            },
        );
    };

    /** The accounts the person is invited to. Each: the account, its N of M, who invited, who is in it, [Accept] and Decline. */
    const invitations = (list: Invite[]) =>
        el(
            "section",
            { class: "shared", id: "invites", "aria-labelledby": "invites-title" },
            el("h2", { id: "invites-title" }, "Invitations"),
            ...list.map((invite) => {
                const busy = invite.pending !== "" || answering.has(invite.account);
                return el(
                    "div",
                    { class: `group invite${busy ? " pending" : ""}`, "data-invite": invite.account, "data-pending": invite.pending },
                    el(
                        "div",
                        { class: "invite-row" },
                        face(invite.account, "row", parts),
                        el(
                            "div",
                            { class: "who" },
                            el("div", { class: "line" }, handle(invite.account), invite.approvers > 1 ? runs({ by: "some", needed: invite.needed, of: invite.approvers }) : null),
                            el("small", {}, "Invited by ", handle(invite.by)),
                            invite.people.length ? el("span", { class: "faces" }, ...invite.people.map((person) => el("span", { class: "face", "data-face": person }, face(person, "small", parts), handle(person)))) : null,
                        ),
                        busy
                            ? el("small", { class: "state" }, invite.pending === "declining" ? "Declining…" : "Joining…")
                            : el(
                                  "div",
                                  { class: "answers" },
                                  button("Accept", () => answer(invite.account, true), "small accept", `Accept @${invite.account}`),
                                  button("Decline", () => answer(invite.account, false), "small quiet", `Decline @${invite.account}`),
                              ),
                    ),
                    answerProblem.has(invite.account) ? el("p", { class: "bad", role: "alert" }, answerProblem.get(invite.account)) : null,
                );
            }),
        );

    /** One of the person's accounts: the account, who runs it, what waits there for them; made, it leads to the account's page. */
    const accountRow = (row: Row) => {
        const start: Child[] = [face(row.account, "row", parts), el("span", { class: "name" }, handle(row.account))];
        if (row.state === "refused")
            return el(
                "li",
                {},
                el(
                    "div",
                    { class: "account-row refused", "data-account": row.account, "data-state": "refused" },
                    ...start,
                    el("span", { class: "chip count not" }, "Not created"),
                    row.why ? el("p", { class: "why", role: "alert" }, row.why) : null,
                    el("div", { class: "fix" }, el("a", { class: "button small", href: ways.edit(row.account), "aria-label": `Edit @${row.account}` }, "Edit"), button("Remove", () => makings.remove(row.account), "small quiet", `Remove @${row.account}`)),
                ),
            );
        if (row.state === "making")
            return el(
                "li",
                { class: "has-bar" },
                el("div", { class: "account-row making two", "data-account": row.account, "data-state": "making" }, ...start, runs(row.runs), el("small", { class: "waits state" }, "Creating…")),
                // (How long the network takes is not known: the bar says that it is on its way, not how far.)
                el("span", { class: "progress", role: "progressbar", "aria-label": `Creating @${row.account}` }),
            );
        const waits = waitsOf(row);
        return el(
            "li",
            {},
            el(
                "a",
                // ("two": the row has a second line where the window is narrow.)
                { class: `account-row${waits.length ? " two" : ""}`, href: ways.account(row.account, row.tab), "data-account": row.account, "data-state": "made", "data-tab": row.tab },
                ...rowParts(row, parts),
                icon(CHEVRON, "chevron"),
            ),
        );
    };

    /** The place of the person's accounts: the rows, and where the list is not known, that it is not known yet or could not be read. */
    const list = (page: Exclude<Page, { at: "none" }>) =>
        el(
            "section",
            { class: "shared", id: "list", "aria-labelledby": "list-title" },
            el("div", { class: "line head" }, el("h2", { id: "list-title", class: "grow" }, "Your accounts"), page.at === "some" && !page.live ? el("small", { class: "state", id: "not-live" }, "Not live") : null, action(ways.making, false)),
            page.rows.length ? el("ul", { class: "accounts", id: "accounts" }, ...page.rows.map(accountRow)) : null,
            page.at === "unread" ? el("div", { class: "group unread", id: "unread", role: "status" }, el("span", { class: "grow" }, "Not available"), button("Refresh", watch, "small")) : null,
            page.at === "loading" ? el("div", { class: "group skeleton", id: "loading", "aria-busy": "true", "aria-label": "Loading" }, ...[0, 1].map(() => el("div", { class: "bone" }, el("span", { class: "avatar large" }), el("span", { class: "bar" })))) : null,
        );

    const draw = () => {
        const page = pageOf(shared, invites, makings.list(), hooks.session().user);
        const size = welcomeOf(page);
        root.dataset.at = page.at;
        root.dataset.welcome = size;
        const focused = root.contains(document.activeElement) ? (document.activeElement as HTMLElement).id : "";
        root.replaceChildren(
            ...[page.at === "some" && page.invites.length ? invitations(page.invites) : null, size === "slim" && page.at !== "none" ? list(page) : null, size === "whole" ? whole() : slim()].filter((part): part is HTMLElement => part !== null),
        );
        if (focused) root.querySelector<HTMLElement>(`#${focused}`)?.focus();
    };

    /** The two watches are opened, anew where they were open: what was known is not known until they answer. */
    function watch() {
        stops.forEach((end) => end());
        stops = [];
        shared = LOADING;
        invites = LOADING;
        answerProblem.clear();
        draw();
        stops = [
            hooks.watchShared((item) => {
                shared = after(shared, item);
                draw();
            }),
            hooks.invites.watch((item) => {
                invites = after(invites, item);
                draw();
            }),
        ];
    }
    const stopMakings = makings.watch(draw);
    watch();
    return {
        stop: () => {
            stopped = true;
            stops.forEach((end) => end());
            stopMakings();
        },
    };
};

/**
 * One case: its drawing and colour, its title and its "i", the row as the list draws it (and its owners' faces), and
 * its one line. THE CASE THAT IS NO ROW OF THE LIST (an account apart, `one.apart`) IS DRAWN AS NONE: a face and a
 * handle in a box of its own outline, and where a row says who runs it, that it has its own passkey.
 */
const caseCard = (one: Case, robots?: RobotParts): HTMLElement => {
    const more = el("p", { class: "more", id: `more-case-${one.id}`, hidden: true }, one.more);
    const info = el("button", { class: "info", id: `info-case-${one.id}`, type: "button", "aria-expanded": "false", "aria-controls": more.id, "aria-label": `About: ${one.title}` }, el("span", { "aria-hidden": "true" }, "i"));
    info.addEventListener("click", () => {
        const opens = more.hidden;
        more.hidden = !opens;
        info.setAttribute("aria-expanded", String(opens));
    });
    return el(
        "section",
        { class: `case ${one.hue}`, "data-case": one.id },
        el("div", { class: "case-head" }, icon(one.drawing, "case-icon"), el("h2", {}, one.title), info),
        // THE THING ITSELF: the list's own box and row, so that the example and the real list look alike.
        one.row ? el("ul", { class: "accounts example" }, el("li", {}, el("div", { class: `account-row${waitsOf(one.row).length ? " two" : ""}`, "data-account": one.row.account }, ...rowParts(one.row, robots)))) : null,
        one.apart
            ? el("div", { class: "apart-row", "data-apart": one.apart }, face(one.apart, "row", robots), el("span", { class: "name" }, handle(one.apart)), el("span", { class: "chip count" }, icon(KEY, "tick"), SEPARATE.has))
            : null,
        one.owners.length ? el("span", { class: "faces" }, ...one.owners.map((person) => el("span", { class: "face", "data-face": person }, face(person, "small", robots), handle(person)))) : null,
        el("p", { class: "case-line" }, one.line),
        more,
    );
};

/**
 * "HOW IT WORKS": the cases; the way back first, one link to the long text and the page's one action last. `drawn`:
 * what the faces in the cards are drawn with.
 */
export const guide = (ways: { back: string; making: string; details: string }, drawn: Drawn = {}): HTMLElement => {
    const cases = el("div", { class: "cases", id: "cases" });
    const robots = partsOf(drawn, (arrived) => redrawFaces(cases, arrived));
    cases.append(...CASES.map((one) => caseCard(one, robots)));
    return el(
        "article",
        { class: "guide", id: "guide" },
        el("a", { class: "back", id: "back", href: ways.back }, "‹ Your accounts"),
        el("h1", {}, GUIDE_TITLE),
        cases,
        el("a", { class: "guide-link", id: "details-link", href: ways.details }, DETAILS_TITLE, icon(CHEVRON, "chevron")),
        action(ways.making),
    );
};

/**
 * THE LONG TEXT, in sections, one link away from the cases; the way back to them first. ITS LAST SECTION IS THE GUIDE
 * OF AN ACCOUNT'S IMAGE (account-image.ts `guideSection`: as far as it is so on the network `drawn` says), with the
 * credit for the robots' drawings: these views show faces and have no image to choose, and the credit is here.
 */
export const details = (ways: { back: string }, drawn: Drawn = {}): HTMLElement =>
    el(
        "article",
        { class: "guide details", id: "details" },
        el("a", { class: "back", id: "back", href: ways.back }, `‹ ${GUIDE_TITLE}`),
        el("h1", {}, DETAILS_TITLE),
        ...GUIDE.map((section) =>
            el(
                "section",
                { "data-section": section.id },
                el("h2", {}, section.title),
                ...section.parts.map((part) => (typeof part === "string" ? el("p", {}, part) : el("dl", {}, ...part.terms.flatMap(([term, means]) => [el("dt", {}, term), el("dd", {}, means)])))),
            ),
        ),
        guideSection(drawn),
    );
