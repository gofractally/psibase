// THE "NEW SHARED ACCOUNT" PAGE: a name, the people, how many of them must
// approve, one button; and the shared accounts the person is in.
//
// A view of its hooks (hooks.ts) and of nothing else: `mount` draws what
// they hand it and tells them what the person did. The same code is the
// live page, the mock and what the unit tests press.
//
// WHAT IS SHOWN IS WATCHED: the rule of a name and the person's shared
// accounts are each a watch, drawn again at every answer. The page asks for
// nothing twice, reads nothing after a press and waits on no clock; what it
// keeps of its own is what is typed, who was added, the number chosen and
// which screen is up.
//
// THE SCREENS, one primary action in each:
//   waiting   who is signed in, or the rule of a name, is not known yet
//   out       nobody is signed in                                   [Sign in]
//   form      the name; the people (the person first), each with a
//             remove; "Approvals needed: N of M"                    [Create shared account]
//   done      the account that was made                             [Switch to it]
//             (where the hooks cannot ask the dock for that: the account, and no button)
//   none      the hooks can make none: the title, and no form
// and under each, where the hooks watch them: the shared accounts the person
// is invited to, each with [Accept] and Decline; and the person's shared
// accounts, each with its people, who is invited (a chip), its N of M and a
// notice of what waits in it, with [Review].
//
// THIS PAGE TAKES NO APPROVAL AND SENDS NOTHING. What waits is shown as a
// notice: what it waits for (approval; or, with the approvals it needs, to
// be sent), who proposed it and how many approved. [Review] opens the
// account's own page, where the proposal is shown as its service describes
// it, approved and sent. The proposer's reason is theirs, not the page's:
// quoted under their name, never the notice's own line.
//
// WHAT WAITS FOR THE PERSON'S OWN PRESS COMES FIRST. When something in the
// person's shared accounts is theirs to approve, or has its approvals and
// is theirs to send, the list is before the form, in the window as the page
// opens, and stays there while the page is up. In an account, what only the
// person can do next (their approval) comes before what is theirs to send,
// and both before what waits for others; the [Review] of each is marked.
// Which those are is the hooks' to say (`Waiting.yours`, `.sendable`).
//
// WHILE THE PAGE IS UP the form is moved from under the person by one thing
// only: something that comes to be approved by them (it waits until they
// answer). What comes to have its approvals while the page is up is marked
// where the list is and moves nothing: most often the press that gave the
// last approval sends it too, and its notice is gone again at once.
//
// NOTHING TYPED IS THE PERSON'S TO FIX: a name is made into what a name may
// be as it is typed (`cleanName`, `cleanPerson`), by the facts of the rule
// the hooks answer and by no number or letter of this file's own.
//
// A BUTTON THAT IS OFF SAYS WHY, AT THE BUTTON: while a name is typed and
// the account cannot be made, one short line stands right above "Create
// shared account" with the first thing that is in the way (`reasonOf`), and
// the button is described by it. Nothing typed: the button is just off, and
// no line.
//
// ONE PRESS, ONE TRANSACTION: `create` and an answer to an invitation are
// each asked once per press, and not again while one is on its way.
//
// THE TWO FIELDS ARE NOBODY'S SIGN-IN (quiet.ts): the account's name is of
// no account yet, and a person added is somebody else. They say nothing a
// password manager takes for a sign-in's, and the one the person is in is
// left as the view changes: at a press that sends or opens something, and
// as another screen is drawn.
//
// Words: a person reads "shared account", "people", "approvals needed".
// What a thing is made of is said only inside Details.
import { type Draft, type Group, type NameRule, type Invite, type Session, type SharedHooks, type Waiting, why } from "./hooks";
import { CALLED_WORDS, NEEDS_ID, PERSON_WORDS, leaveField, quietField } from "./quiet";

/** The list of what a name still needs, and the field somebody is added in. */
const NEEDS = `#${NEEDS_ID}`;
const ADDING = `#${PERSON_WORDS.id}`;

/** What is typed, as a name the rule allows so far. Typing can only add to the end: nothing here asks for more. */
export const cleanName = (rule: NameRule, typed: string): string => {
    const may = (c: string) => rule.allowed.includes(c);
    let name = [...typed.toLowerCase()]
        // (A space or an underscore is how a person writes a hyphen.)
        .map((c) => (!may(c) && (c === " " || c === "_") && may("-") ? "-" : c))
        .filter(may)
        .join("");
    if (!rule.doubleHyphen) name = name.replace(/-{2,}/g, "-");
    for (let again = true; again; ) {
        again = false;
        if (rule.firstLetter && name && !/^[a-z]/.test(name)) {
            name = name.replace(/^[^a-z]+/, "");
            again = true;
        }
        // (What a name may not start with: the character that would complete it is the one dropped.)
        const start = rule.reserved.find((prefix) => prefix && name.startsWith(prefix));
        if (start) {
            name = start.slice(0, -1) + name.slice(start.length);
            again = true;
        }
    }
    return [...name].slice(0, rule.max).join("");
};

export type Mark = { id: "length" | "digit" | "end"; label: string; met: boolean };
/** What a name must have that typing alone cannot give it, each with whether `name` has it. */
export const marksOf = (rule: NameRule, name: string): Mark[] => {
    const length = [...name].length;
    const marks: Mark[] = [{ id: "length", label: rule.min === rule.max ? `${rule.min} characters` : `${rule.min}–${rule.max} characters`, met: length >= rule.min && length <= rule.max }];
    if (rule.digit) marks.push({ id: "digit", label: "a digit", met: /[0-9]/.test(name) });
    // (Shown only when it is so: a name being typed passes through it.)
    if (!rule.lastHyphen && name.endsWith("-")) marks.push({ id: "end", label: "ends with a letter or digit", met: false });
    return marks;
};
/** Whether `name` can be sent: it is what `cleanName` leaves, and every mark is met. */
export const fits = (rule: NameRule, name: string): boolean => !!name && cleanName(rule, name) === name && marksOf(rule, name).every((mark) => mark.met);

export type Child = Node | string | null | undefined | false;
export const el = <K extends keyof HTMLElementTagNameMap>(tag: K, attrs: Record<string, string | boolean | undefined> = {}, ...children: Child[]): HTMLElementTagNameMap[K] => {
    const made = document.createElement(tag);
    for (const [name, value] of Object.entries(attrs)) {
        if (value === undefined || value === false) continue;
        made.setAttribute(name, value === true ? "" : value);
    }
    made.append(...children.filter((child): child is Node | string => child !== null && child !== undefined && child !== false));
    return made;
};
const SVG = "http://www.w3.org/2000/svg";
/** A drawing: one path, in the ink of where it stands. */
export const icon = (path: string, name: string): SVGElement => {
    const made = document.createElementNS(SVG, "svg");
    made.setAttribute("viewBox", "0 0 24 24");
    made.setAttribute("aria-hidden", "true");
    made.setAttribute("class", `icon ${name}`);
    const drawn = document.createElementNS(SVG, "path");
    drawn.setAttribute("d", path);
    made.append(drawn);
    return made;
};
export const PEOPLE = "M16 11a3 3 0 1 0 0-6 3 3 0 0 0 0 6Zm-8 0a3 3 0 1 0 0-6 3 3 0 0 0 0 6Zm0 2c-2.3 0-7 1.2-7 3.5V19h14v-2.5C15 14.2 10.3 13 8 13Zm8 0c-.3 0-.6 0-1 .1 1.2.8 2 2 2 3.4V19h6v-2.5c0-2.3-4.7-3.5-7-3.5Z";
export const CROSS = "M18.3 7.1 16.9 5.7 12 10.6 7.1 5.7 5.7 7.1l4.9 4.9-4.9 4.9 1.4 1.4 4.9-4.9 4.9 4.9 1.4-1.4-4.9-4.9 4.9-4.9Z";
export const CHECK = "M9.2 16.6 4.9 12.3l-1.5 1.5 5.8 5.8L21 7.8l-1.5-1.5L9.2 16.6Z";
/** An account's picture where it has none: its first letter. */
export const avatar = (name: string, size = "") => el("span", { class: `avatar ${size}`.trim(), "aria-hidden": "true" }, name.slice(0, 1).toUpperCase());
export const handle = (name: string) => el("span", { class: "account-name" }, `@${name}`);

/** Somebody's name as it is typed: an account that exists may be shorter than a new one may be, so only the characters are the rule's. */
export const cleanPerson = (rule: NameRule, typed: string): string =>
    [...typed.toLowerCase().replace(/^@+/, "")]
        .map((c) => (!rule.allowed.includes(c) && (c === " " || c === "_") && rule.allowed.includes("-") ? "-" : c))
        .filter((c) => rule.allowed.includes(c))
        .join("");
/** How many approve where the person has not said: more than half. */
export const majority = (people: number): number => (people ? Math.floor(people / 2) + 1 : 0);
/** N kept inside 1..M (0 of nobody). */
export const clampNeeded = (needed: number, people: number): number => Math.max(Math.min(needed, people), Math.min(1, people));
/** Whether the draft can be sent. */
/** (That whoever makes it is among its people is the page's: its row has no remove.) */
export const sendable = (rule: NameRule, draft: Draft): boolean =>
    fits(rule, draft.name) && draft.people.length >= 1 && new Set(draft.people).size === draft.people.length && !draft.people.includes(draft.name) && Number.isInteger(draft.needed) && draft.needed >= 1 && draft.needed <= draft.people.length;

/**
 * WHY A DRAFT WITH A NAME TYPED CANNOT BE SENT, in one short line for the button it keeps off: the first thing in
 * the way, the name's own by the facts of the rule. "": no name is typed (the button is just off), or it can be sent.
 */
export const reasonOf = (rule: NameRule, draft: Draft): string => {
    const name = draft.name;
    if (!name || sendable(rule, draft)) return "";
    if (!fits(rule, name)) {
        const missing = marksOf(rule, name).find((mark) => !mark.met);
        if (missing?.id === "length") return [...name].length < rule.min ? `Name too short: ${rule.min} characters at least` : `Name too long: ${rule.max} characters at most`;
        if (missing?.id === "digit") return "Name needs a digit";
        if (missing?.id === "end") return "Name cannot end with a hyphen";
        // (Every mark is met, and it is still not what typing leaves: the rule changed under what was typed.)
        return "Name cannot be written this way";
    }
    if (draft.people.includes(name)) return "The account cannot be one of its own people";
    if (new Set(draft.people).size !== draft.people.length) return "Somebody is named twice";
    if (!draft.people.length) return "Nobody is in it";
    return `Approvals needed: 1 to ${draft.people.length}`;
};
/** The id of that line, which the button is described by while it is there. */
export const WHY_ID = "create-why";

type Form = { at: "form"; name: string; people: string[]; adding: string; needed: number; chosen: boolean; busy: boolean; problem: string };
type Done = { at: "done"; draft: Draft; busy: boolean; problem: string };
type Screen = Form | Done;

export type Mounted = { stop(): void };

export const mount = (root: HTMLElement, hooks: SharedHooks): Mounted => {
    let session: Session = hooks.session();
    let rule: NameRule | null = null;
    let ruleProblem = "";
    let groups: Group[] = [];
    /** Changes made elsewhere arrive by themselves, as the last answer said. */
    let followed = true;
    let invites: Invite[] = [];
    /** Why an answer to an invitation was not taken, by account; and the ones on their way. */
    const answerProblem = new Map<string, string>();
    /** Why what waits was not opened, by what waits: said at its notice until the next press. */
    const reviewProblem = new Map<number, string>();
    const answering = new Set<string>();
    const card = el("div", { id: "card" });
    const invitations = el("div", { id: "invites" });
    const list = el("div", { id: "shared" });
    /** The list is drawn before the form: something in it waited for the person's own press. */
    let listFirst = false;
    /** The person's shared accounts were drawn: the page has opened, and what comes into them now comes while it is up. */
    let listDrawn = false;
    // An invitation waits for the person's answer: it comes first, in the window as the page opens, not under the form.
    root.replaceChildren(invitations, card, list);

    const fresh = (): Form => ({ at: "form", name: "", people: session.user ? [session.user] : [], adding: "", needed: session.user ? 1 : 0, chosen: false, busy: false, problem: "" });
    let screen: Screen = fresh();
    const draftOf = (form: Form): Draft => ({ name: form.name, people: [...form.people], needed: form.needed });

    const button = (words: Child | Child[], id: string, press: () => void, kind: string, disabled = false, label?: string) => {
        const made = el("button", { class: kind, id: id || undefined, type: "button", disabled, "aria-label": label }, ...(Array.isArray(words) ? words : [words]));
        made.addEventListener("click", press);
        return made;
    };

    const create = () => {
        if (screen.at !== "form" || screen.busy || !rule || !hooks.making || !sendable(rule, draftOf(screen))) return;
        const form = screen;
        const draft = draftOf(form);
        screen = { ...form, busy: true, problem: "" };
        // (The person goes on to what the press opened: the field they were in is left.)
        leaveField();
        draw();
        hooks.making.create(draft).then(
            () => {
                screen = { at: "done", draft, busy: false, problem: "" };
                draw();
            },
            (e) => {
                screen = { ...form, busy: false, problem: why(e) };
                draw();
            },
        );
    };

    const setPeople = (form: Form, people: string[]) => {
        screen = { ...form, people, adding: "", problem: "", needed: form.chosen ? clampNeeded(form.needed, people.length) : majority(people.length) };
        draw();
        card.querySelector<HTMLInputElement>(ADDING)?.focus();
    };
    const addPerson = () => {
        if (screen.at !== "form" || screen.busy || !rule) return;
        const name = cleanPerson(rule, screen.adding);
        setPeople(screen, !name || screen.people.includes(name) ? screen.people : [...screen.people, name]);
    };
    const step = (by: number) => {
        if (screen.at !== "form" || screen.busy) return;
        screen = { ...screen, needed: clampNeeded(screen.needed + by, screen.people.length), chosen: true };
        draw();
    };

    const mayAskSwitch = (account: string) => !!hooks.switchTo && (hooks.switchable?.(account) ?? true);
    const switchTo = (account: string) => {
        if (!hooks.switchTo) return;
        // (The dock goes on as another account: the field the person was in is left.)
        leaveField();
        const before = screen;
        if (before.at === "done") {
            screen = { ...before, busy: true, problem: "" };
            draw();
        }
        hooks.switchTo(account).then(
            // (Asked. Where the dock goes on as it, this page is loaded anew; where it does not, nothing changed.)
            () => {
                if (before.at !== "done" || screen.at !== "done") return;
                screen = { ...before, busy: false, problem: "" };
                draw();
            },
            (e) => {
                if (before.at !== "done" || screen.at !== "done") return;
                screen = { ...before, busy: false, problem: why(e) };
                draw();
            },
        );
    };

    /** [Review]: the proposal's own page is asked for. Opened, this page is gone; not opened, the notice says why. */
    const review = (account: string, id: number) => {
        if (!hooks.review) return;
        // (Another page is opened in place of this one: the field the person was in is left.)
        leaveField();
        if (reviewProblem.delete(id)) drawShared();
        hooks.review(account, id).catch((e) => {
            reviewProblem.set(id, why(e));
            drawShared();
        });
    };

    const answer = (account: string, accept: boolean) => {
        if (!hooks.invites || answering.has(account)) return;
        // (The person goes on to what the press opened: the field they were in is left.)
        leaveField();
        answering.add(account);
        answerProblem.delete(account);
        drawInvites();
        (accept ? hooks.invites.accept(account) : hooks.invites.decline(account)).then(
            () => {
                answering.delete(account);
                drawInvites();
            },
            (e) => {
                answering.delete(account);
                answerProblem.set(account, why(e));
                drawInvites();
            },
        );
    };

    const marks = (now: NameRule, name: string) =>
        el(
            "ul",
            { class: "marks", id: NEEDS_ID },
            ...marksOf(now, name).map((mark) => el("li", { class: mark.met ? "met" : "", "data-mark": mark.id, "data-met": String(mark.met) }, icon(CHECK, "tick"), mark.label)),
        );

    const form = (now: NameRule, at: Form) => {
        // (Nobody's sign-in, either of them: an example for a placeholder, no `name`, and what else the library has
        // such a field say.)
        const input = quietField(el("input", { enterkeyhint: "next", "aria-describedby": NEEDS_ID, disabled: at.busy }), CALLED_WORDS);
        input.value = at.name;
        const adding = quietField(el("input", { enterkeyhint: "done", disabled: at.busy }), PERSON_WORDS);
        adding.value = at.adding;
        const add = button("Add", "add", addPerson, "", at.busy || !at.adding);
        const send = el("button", { class: "primary wide", id: "create", type: "submit", disabled: at.busy || !sendable(now, draftOf(at)) }, at.busy ? "Creating…" : "Create shared account");
        const made = el(
            "form",
            { class: "card", id: "new-shared", novalidate: true },
            el("div", { class: "hero" }, icon(PEOPLE, "big")),
            el("h1", {}, "New shared account"),
            el("label", { class: "name-field", for: CALLED_WORDS.id }, el("span", { class: "at", "aria-hidden": "true" }, "@"), input),
            marks(now, at.name),
            el(
                "div",
                { class: "people", id: "people", role: "group", "aria-labelledby": "people-title" },
                el("h2", { id: "people-title" }, "People"),
                ...at.people.map((person) =>
                    el(
                        "div",
                        { class: "person", "data-person": person },
                        avatar(person, "large"),
                        el("span", { class: "grow" }, handle(person), person === session.user ? el("span", { class: "badge" }, "You") : null),
                        // (Whoever makes it is in it: theirs is the one row with no remove.)
                        person === session.user ? null : button(icon(CROSS, "cross"), "", () => screen.at === "form" && !screen.busy && setPeople(screen, screen.people.filter((one) => one !== person)), "icon-only", at.busy, `Remove @${person}`),
                    ),
                ),
                el("div", { class: "add" }, el("label", { class: "name-field", for: PERSON_WORDS.id }, el("span", { class: "at", "aria-hidden": "true" }, "@"), adding), add),
            ),
            el(
                "div",
                { class: "needed", id: "needed", role: "group", "aria-labelledby": "needed-title" },
                el("span", { class: "label", id: "needed-title" }, "Approvals needed"),
                el(
                    "span",
                    { class: "stepper" },
                    button("−", "fewer", () => step(-1), "icon-only", at.busy || at.needed <= 1, "Fewer approvals"),
                    el("output", { id: "needed-count", "aria-live": "polite", "data-needed": String(at.needed), "data-of": String(at.people.length) }, `${at.needed} of ${at.people.length}`),
                    button("+", "more", () => step(1), "icon-only", at.busy || at.needed >= at.people.length, "More approvals"),
                ),
            ),
            at.problem ? el("p", { class: "bad", id: "problem", role: "alert" }, at.problem) : null,
            send,
            el(
                "details",
                { id: "details" },
                el("summary", {}, "Details"),
                el(
                    "dl",
                    {},
                    el("dt", {}, "Auth service"),
                    el("dd", {}, "auth-multi"),
                    el("dt", {}, "You"),
                    el("dd", {}, "the only member at first, at level approve"),
                    el("dt", {}, "Each other person"),
                    el("dd", {}, "invited at level approve; a member once they accept"),
                    el("dt", {}, "Record"),
                    el("dd", {}, `needed ${at.needed}, control ${at.needed}, as far as accepted members allow; not public`),
                    el("dt", {}, "Sends"),
                    el("dd", {}, "one transaction of yours"),
                ),
            ),
        );
        /** The line at the button: there, right above it, while a name is typed and `draft` cannot be sent; and the button described by it. */
        const explain = (draft: Draft) => {
            const reason = reasonOf(now, draft);
            made.querySelector(`#${WHY_ID}`)?.remove();
            if (reason) send.before(el("p", { class: "why", id: WHY_ID }, reason));
            if (reason) send.setAttribute("aria-describedby", WHY_ID);
            else send.removeAttribute("aria-describedby");
        };
        explain(draftOf(at));
        input.addEventListener("input", () => {
            if (screen.at !== "form") return;
            const name = cleanName(now, input.value);
            if (input.value !== name) input.value = name;
            screen = { ...screen, name, problem: "" };
            made.querySelector(NEEDS)?.replaceWith(marks(now, name));
            made.querySelector("#problem")?.remove();
            send.disabled = !sendable(now, draftOf(screen));
            explain(draftOf(screen));
        });
        adding.addEventListener("input", () => {
            if (screen.at !== "form") return;
            const name = cleanPerson(now, adding.value);
            if (adding.value !== name) adding.value = name;
            screen = { ...screen, adding: name };
            add.disabled = !name;
        });
        // (Enter in "add a person" adds the person; it is not the form's press.)
        adding.addEventListener("keydown", (event) => {
            if (event.key !== "Enter") return;
            event.preventDefault();
            addPerson();
        });
        made.addEventListener("submit", (event) => {
            event.preventDefault();
            create();
        });
        return made;
    };

    const ruleOf = (needed: number, of: number) => el("span", { class: "chip count" }, `${needed} of ${of}`);
    /** The people who are in it, then those invited, each of these with the chip that says so. */
    const faces = (people: string[], invited: string[] = []) =>
        el(
            "span",
            { class: "faces" },
            ...people.map((person) => el("span", { class: "face", "data-face": person }, avatar(person), handle(person))),
            ...invited.map((person) => el("span", { class: "face invited", "data-invited": person }, avatar(person), handle(person), el("span", { class: "badge" }, "Invited"))),
        );
    /** The account just made as it stands: as the watched list has it, or (not there yet) the maker alone. */
    const standing = (draft: Draft) => {
        const group = groups.find((one) => one.account === draft.name && !one.pending);
        if (group) return { people: group.people, invited: group.invited, needed: group.needed, approvers: group.approvers };
        const people = draft.people.filter((person) => person === session.user);
        return { people, invited: draft.people.filter((person) => person !== session.user), needed: Math.min(draft.needed, people.length), approvers: people.length };
    };

    const done = (at: Done) => {
        const now = standing(at.draft);
        return el(
            "section",
            { class: "card", id: "created" },
            el("div", { class: "hero good" }, icon(CHECK, "big")),
            el("h1", {}, "Shared account created"),
            el(
                "div",
                { class: "row tall", id: "created-row", "data-account": at.draft.name },
                avatar(at.draft.name, "large"),
                el("div", { class: "grow" }, el("div", { class: "line" }, handle(at.draft.name), ruleOf(now.needed, now.approvers)), faces(now.people, now.invited)),
            ),
            at.problem ? el("p", { class: "bad", id: "problem", role: "alert" }, at.problem) : null,
            mayAskSwitch(at.draft.name) ? button(at.busy ? "Switching…" : "Switch to it", "switch", () => switchTo(at.draft.name), "primary wide", at.busy) : null,
            button(
                "＋ New shared account",
                "another",
                () => {
                    screen = fresh();
                    draw();
                },
                "quiet wide",
                at.busy,
            ),
        );
    };

    const title = (id: string, ...more: Child[]) => el("section", { class: "card", id }, el("div", { class: "hero" }, icon(PEOPLE, "big")), el("h1", {}, hooks.making ? "New shared account" : "Shared accounts"), ...more);

    /** Which screen is up, by the id of what was drawn. */
    let viewed = "";
    const draw = () => {
        let shown: HTMLElement;
        if (!session.ready) shown = el("section", { class: "card waiting", id: "waiting", "aria-busy": "true" }, el("div", { class: "hero" }, icon(PEOPLE, "big")));
        else if (!session.user) shown = title("signed-out", button("Sign in", "sign-in", () => hooks.signIn(), "primary wide"));
        else if (!hooks.making) shown = title("none");
        else if (screen.at === "done") shown = done(screen);
        else if (ruleProblem && !rule) shown = title("unread", el("p", { class: "bad", role: "alert" }, ruleProblem));
        else if (!rule) shown = el("section", { class: "card waiting", id: "waiting", "aria-busy": "true" }, el("div", { class: "hero" }, icon(PEOPLE, "big")));
        else shown = form(rule, screen);
        // THE SAME SCREEN, DRAWN AGAIN (an answer arrived, somebody was added): the person stays where they are.
        // ANOTHER SCREEN: the field they were in is left before it goes (a list a browser drew over it goes with the focus).
        const same = shown.id === viewed;
        viewed = shown.id;
        const focused = same && card.contains(document.activeElement) ? (document.activeElement as HTMLElement).id : "";
        if (!same) leaveField();
        card.replaceChildren(shown);
        if (focused) card.querySelector<HTMLElement>(`#${focused}`)?.focus();
    };

    /**
     * WHAT WAITS FOR THE PERSON'S OWN PRESS: an approval that is theirs to give, or, of what has its approvals, a
     * send that is theirs to make (or to pay for, where the account cannot). What waits for somebody else does not.
     */
    const mine = (one: Waiting) => one.yours || one.sendable;
    /**
     * IN WHAT ORDER AN ACCOUNT'S NOTICES COME: what only the person can do next (their approval of what is still
     * short of its approvals), then what is theirs to send, which anybody of its people who may could, then what
     * waits for others. Within each, as handed over.
     */
    const rank = (one: Waiting) => (one.sendable ? 1 : one.yours ? 0 : 2);
    const inOrder = (waiting: Waiting[]) => [0, 1, 2].flatMap((place) => waiting.filter((one) => rank(one) === place));
    /**
     * Something that waits in a shared account: A NOTICE. What it waits for (approval; or, with the approvals it
     * needs, to be sent), who proposed it, how many approved, and one control, [Review], which opens its own page
     * on the account's page: there it is said in full, approved and sent, here it is not. The proposer's reason is
     * THEIR words: quoted, under their name, and never the notice's own line.
     */
    const waitingRow = (account: string, one: Waiting) =>
        el(
            "div",
            { class: "waiting-row", "data-waiting": String(one.id), "data-yours": String(one.yours), "data-ready": String(one.ready), "data-sendable": String(one.sendable) },
            el(
                "div",
                { class: "line" },
                el("div", { class: "grow" }, el("span", { class: "what" }, one.ready ? "Ready to send" : "Waiting for approval"), el("small", {}, handle(one.proposer), ` · ${one.approvals} of ${one.needed} approved`)),
                hooks.review ? button("Review", "", () => review(account, one.id), `small${mine(one) ? " accept" : ""}`, false, `Review what waits in @${account}`) : null,
            ),
            reviewProblem.has(one.id) ? el("p", { class: "bad", role: "alert" }, reviewProblem.get(one.id)) : null,
            one.reason ? el("blockquote", { class: "said", "data-said-by": one.proposer }, el("q", {}, one.reason), el("cite", {}, handle(one.proposer))) : null,
        );

    /** The person's shared accounts, as last handed over. Drawn apart from the card: an answer never touches what is being typed. */
    const drawShared = () => {
        if (!session.user || !groups.length) return list.replaceChildren();
        // WHAT WAITS FOR THE PERSON'S OWN PRESS COMES BEFORE THE FORM, in the window. AS THE PAGE OPENS (the first
        // time their accounts are drawn: an answer with none in it is not that yet): what is theirs to approve, and
        // what has its approvals and is theirs to send. WHILE THE PAGE IS UP: what comes to be approved by them, as
        // it arrives. What comes to have its approvals then does not move the form from under the person: it is
        // marked where the list is. The list then stays where it is while the page is up: a row is not taken from
        // under the press that answered it.
        const moves = listDrawn ? (one: Waiting) => one.yours : mine;
        listDrawn = true;
        if (!listFirst && groups.some((group) => group.waiting.some(moves))) {
            listFirst = true;
            list.classList.add("first");
            root.insertBefore(list, card);
        }
        list.replaceChildren(
            el(
                "section",
                { class: "shared", "aria-labelledby": "shared-title" },
                el("div", { class: "line" }, el("h2", { id: "shared-title", class: "grow" }, "Your shared accounts"), followed ? null : el("small", { class: "state", id: "not-live" }, "Not live")),
                ...groups.map((group) =>
                    el(
                        "div",
                        { class: `group${group.pending ? " pending" : ""}`, "data-group": group.account, "data-pending": String(group.pending) },
                        el(
                            "div",
                            { class: "line" },
                            avatar(group.account, "large"),
                            el("div", { class: "grow" }, el("div", { class: "line" }, handle(group.account), group.approvers ? ruleOf(group.needed, group.approvers) : null), group.pending ? el("small", {}, "Creating…") : null),
                            !group.pending && mayAskSwitch(group.account) ? button("Switch", "", () => switchTo(group.account), "small") : null,
                        ),
                        group.people.length || group.invited.length ? faces(group.people, group.invited) : null,
                        ...inOrder(group.waiting).map((one) => waitingRow(group.account, one)),
                    ),
                ),
            ),
        );
    };

    /** The shared accounts the person is invited to. Each row: the account, who is in it, [Accept] and Decline. */
    const drawInvites = () => {
        if (!session.user || !invites.length) return invitations.replaceChildren();
        invitations.replaceChildren(
            el(
                "section",
                { class: "shared", "aria-labelledby": "invites-title" },
                el("h2", { id: "invites-title" }, "Invitations"),
                ...invites.map((invite) => {
                    const busy = invite.pending !== "" || answering.has(invite.account);
                    return el(
                        "div",
                        { class: `group invite${busy ? " pending" : ""}`, "data-invite": invite.account, "data-pending": invite.pending },
                        el(
                            "div",
                            { class: "line" },
                            avatar(invite.account, "large"),
                            el("div", { class: "grow" }, el("div", { class: "line" }, handle(invite.account), invite.approvers ? ruleOf(invite.needed, invite.approvers) : null), el("small", {}, handle(invite.by))),
                        ),
                        invite.people.length ? faces(invite.people) : null,
                        answerProblem.has(invite.account) ? el("p", { class: "bad", role: "alert" }, answerProblem.get(invite.account)) : null,
                        busy
                            ? el("small", { class: "state" }, invite.pending === "declining" ? "Declining…" : "Joining…")
                            : el(
                                  "div",
                                  { class: "line answers" },
                                  button("Accept", "", () => answer(invite.account, true), "small accept grow", false, `Accept @${invite.account}`),
                                  button("Decline", "", () => answer(invite.account, false), "small quiet", false, `Decline @${invite.account}`),
                              ),
                    );
                }),
            ),
        );
    };

    const stops = [
        hooks.onSession((next) => {
            const before = session.user;
            session = next;
            // (Another account, or nobody: what was typed, made and handed over as the one before is not this one's.)
            if (next.user !== before) {
                screen = fresh();
                groups = [];
                invites = [];
                answerProblem.clear();
                reviewProblem.clear();
            }
            draw();
            drawInvites();
            drawShared();
        }),
        hooks.making?.watchRule((item) => {
            if (item.data) rule = item.data;
            ruleProblem = item.data ? "" : (item.error ?? "It could not be read.");
            draw();
        }),
        hooks.watchShared?.((item) => {
            // (An answer that could not be read leaves the last one that could.)
            if (item.data) groups = item.data;
            followed = item.followed;
            drawShared();
            // (The account just made is shown as the list now has it.)
            if (screen.at === "done" && !screen.busy) draw();
        }),
        hooks.invites?.watch((item) => {
            if (item.data) invites = item.data;
            drawInvites();
        }),
    ];
    draw();
    drawInvites();
    drawShared();
    return { stop: () => stops.forEach((end) => end?.()) };
};
