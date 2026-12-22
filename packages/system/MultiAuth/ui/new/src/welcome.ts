// THE APP'S FIRST PAGE, where no account is named in the address: a welcome to shared accounts, and the place where
// a person sees their shared accounts and goes on to each. (With an account in the address the page is that
// account's own, People and Waiting: ../../site. This is not that page and changes nothing of it.)
//
// A view of its hooks and of nothing else, as page.ts is: `mount` draws what the two watches hand it (the person's
// shared accounts, and the shared accounts they are invited to: hooks.ts) and tells the hooks an answer to an
// invitation. WHAT IS DRAWN FOR EACH ANSWER IS welcome-core.ts'S TO SAY; every sentence is welcome-words.ts's.
//
// THE SCREEN, one primary action on it ("New shared account", which leads to the making form):
//   in none      THE WELCOME, WHOLE: the one line, the key points (an icon and a title each, and an "i" that opens
//                at the most two sentences), the action, and the link to the write-up
//   in some      the invitations to the person (Accept, Decline), then THEIR SHARED ACCOUNTS, one row each: the
//                account, its "N of M", and what waits there for this person as counts; the row leads to the
//                account's own page. Then the action, and the welcome as A SLIM STRIP: the line, an "i" that opens
//                the key points, the link
//   invited only the invitations, then the welcome whole
//   not known    the list's place is held (loading), or says "Not available" with Refresh (it could not be read:
//                never drawn as "in none"); the welcome is the slim strip
//
// THIS PAGE TAKES NO APPROVAL AND SENDS NOTHING BUT AN ANSWER TO AN INVITATION: one press, one answer, and not again
// while it is on its way. Refresh opens the two watches anew; nothing is read on a clock.
//
// THE WRITE-UP ("How shared accounts work") is `guide`: the long text, in sections, with the way back and the same
// one action at its end.
import { type Group, type Invite, type SharedHooks, why } from "./hooks";
import { CHECK, type Child, PEOPLE, avatar, el, handle, icon } from "./page";
import { type Known, LOADING, type Page, type Row, after, pageOf, waitsOf, welcomeOf } from "./welcome-core";
import { GUIDE, GUIDE_TITLE, LINE, POINTS } from "./welcome-words";

/** What the page watches and may answer: the two of hooks.ts that list the person's shared accounts. */
export type WelcomeHooks = Required<Pick<SharedHooks, "watchShared" | "invites">>;

/** Where the page's links lead. */
export type Ways = {
    /** The making form ("New shared account"). */
    making: string;
    /** The write-up. */
    guide: string;
    /** An account's own page, at one of its tabs. */
    account(name: string, tab: "people" | "waiting"): string;
};

const CHEVRON = "M9 5l7 7-7 7-1.4-1.4 5.6-5.6-5.6-5.6L9 5Z";

export type Mounted = { stop(): void };

const action = (to: string) => el("a", { class: "button primary wide", id: "new", href: to }, "New shared account");
const rule = (needed: number, of: number) => el("span", { class: "chip count", "data-needed": String(needed), "data-of": String(of) }, icon(CHECK, "tick"), `${needed} of ${of}`, el("span", { class: "sr" }, " must approve"));

export const mount = (root: HTMLElement, hooks: WelcomeHooks, ways: Ways): Mounted => {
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

    const whole = () => el("section", { class: "card welcome", id: "welcome" }, el("div", { class: "hero" }, icon(PEOPLE, "big")), el("h1", {}, "Shared accounts"), el("p", { class: "lead" }, LINE), points(), action(ways.making), guideLink());
    const slim = () => el("section", { class: "strip", id: "welcome" }, icon(PEOPLE, "strip-icon"), el("p", { class: "lead" }, LINE), info("points", "shared accounts"), open.has("points") ? points() : null, guideLink());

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

    /** The shared accounts the person is invited to. Each: the account, its N of M, who invited, who is in it, [Accept] and Decline. */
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
                        avatar(invite.account, "large"),
                        el(
                            "div",
                            { class: "who" },
                            el("div", { class: "line" }, handle(invite.account), invite.approvers ? rule(invite.needed, invite.approvers) : null),
                            el("small", {}, "Invited by ", handle(invite.by)),
                            invite.people.length ? el("span", { class: "faces" }, ...invite.people.map((person) => el("span", { class: "face", "data-face": person }, avatar(person), handle(person)))) : null,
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

    /** One of the person's shared accounts: the account, its N of M, what waits there for them; it leads to the account's page. */
    const accountRow = (row: Row) => {
        const cells: Child[] = [
            avatar(row.account, "large"),
            el("span", { class: "name" }, handle(row.account)),
            row.of ? rule(row.needed, row.of) : el("span", { class: "no-rule" }),
            row.making ? el("small", { class: "waits state" }, "Creating…") : el("span", { class: "waits" }, ...waitsOf(row).map((one) => el("span", { class: "wait", "data-wait": one.kind }, one.words))),
        ];
        return el(
            "li",
            {},
            row.making
                ? el("div", { class: "account-row pending", "data-account": row.account, "data-pending": "true" }, ...cells)
                : el("a", { class: "account-row", href: ways.account(row.account, row.tab), "data-account": row.account, "data-tab": row.tab }, ...cells, icon(CHEVRON, "chevron")),
        );
    };

    /** The place of the person's shared accounts: the rows, or that they are not known yet, or that they could not be read. */
    const list = (page: Exclude<Page, { at: "none" }>) =>
        el(
            "section",
            { class: "shared", id: "list", "aria-labelledby": "list-title" },
            el("div", { class: "line" }, el("h2", { id: "list-title", class: "grow" }, "Your shared accounts"), page.at === "some" && !page.live ? el("small", { class: "state", id: "not-live" }, "Not live") : null),
            page.at === "some"
                ? el("ul", { class: "accounts", id: "accounts" }, ...page.rows.map(accountRow))
                : page.at === "unread"
                  ? el("div", { class: "group unread", id: "unread", role: "status" }, el("span", { class: "grow" }, "Not available"), button("Refresh", watch, "small"))
                  : el("div", { class: "group skeleton", id: "loading", "aria-busy": "true", "aria-label": "Loading" }, ...[0, 1].map(() => el("div", { class: "bone" }, el("span", { class: "avatar large" }), el("span", { class: "bar" })))),
            action(ways.making),
        );

    const draw = () => {
        const page = pageOf(shared, invites);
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
    watch();
    return { stop: () => stops.forEach((end) => end()) };
};

/** THE WRITE-UP: the long text, in sections; the way back first, the page's one action last. */
export const guide = (ways: { back: string; making: string }): HTMLElement =>
    el(
        "article",
        { class: "guide", id: "guide" },
        el("a", { class: "back", id: "back", href: ways.back }, "‹ Shared accounts"),
        el("h1", {}, GUIDE_TITLE),
        ...GUIDE.map((section) =>
            el(
                "section",
                { "data-section": section.id },
                el("h2", {}, section.title),
                ...section.parts.map((part) => (typeof part === "string" ? el("p", {}, part) : el("dl", {}, ...part.terms.flatMap(([term, means]) => [el("dt", {}, term), el("dd", {}, means)])))),
            ),
        ),
        action(ways.making),
    );
