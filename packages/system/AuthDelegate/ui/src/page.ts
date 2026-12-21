// THE "NEW ACCOUNT" PAGE: a name, who owns it, one button.
//
// A view of its hooks (hooks.ts) and of nothing else: `mount` draws what
// they hand it and tells them what the person did. The same code is the
// live page, the mock and what the unit tests press.
//
// WHAT IS SHOWN IS WATCHED: the rule of a name and the accounts the person
// owns are each a watch, drawn again at every answer. The page asks for
// nothing twice, reads nothing after a press and waits on no clock; what it
// keeps of its own is what is typed and which screen is up.
//
// THE SCREENS, one primary action in each:
//   waiting   who is signed in, or the rule of a name, is not known yet
//   out       nobody is signed in                                 [Sign in]
//   form      the name; "Owned by @<you>" (a fact, not a field)   [Create account]
//   done      the account that was made                           [Switch to it]
//             (where the hooks cannot ask the dock for that: the account, and no button)
// and under each, where the hooks watch them: the accounts the person owns,
// one being made among them, marked so until the network has it.
//
// THE NAME IS NEVER THE PERSON'S TO FIX: what is typed is made into what a
// name may be as it is typed (`cleanName`), by the facts of the rule the
// hooks answer (`NameRule`) and by no number or letter of this file's own.
// What is still missing is shown as marks beside the field (`marksOf`).
//
// A BUTTON THAT IS OFF SAYS WHY, AT THE BUTTON: while a name is typed that
// cannot be sent, one short line stands right above "Create account" with
// the first thing the name still needs (`reasonOf`), and the button is
// described by it. Nothing typed: the button is just off, and no line.
//
// ONE PRESS, ONE TRANSACTION: `create` is asked once per press, and not
// again while it is on its way.
//
// THE NAME'S FIELD IS NOBODY'S SIGN-IN (quiet.ts): no account of that name
// exists yet. It says nothing a password manager takes for a sign-in's, and
// it is left as the view changes: at the press, and as another screen is drawn.
//
// Words: a person reads "account", "name", "owned by". What a thing is made
// of is said only inside Details.
import { type NameRule, type NewAccountHooks, type Owned, type Session, why } from "./hooks";
import { CALLED_WORDS, NEEDS_ID, leaveField, quietField } from "./quiet";

/** The name's field, and the list of what a name still needs. */
const FIELD = `#${CALLED_WORDS.id}`;
const NEEDS = `#${NEEDS_ID}`;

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
/**
 * WHY A NAME THAT IS TYPED CANNOT BE SENT, in one short line for the button it keeps off: the first thing it still
 * needs, by the facts of the rule. "": nothing is typed (the button is just off), or the name can be sent.
 */
export const reasonOf = (rule: NameRule, name: string): string => {
    if (!name || fits(rule, name)) return "";
    const missing = marksOf(rule, name).find((mark) => !mark.met);
    if (missing?.id === "length") return [...name].length < rule.min ? `Name too short: ${rule.min} characters at least` : `Name too long: ${rule.max} characters at most`;
    if (missing?.id === "digit") return "Name needs a digit";
    if (missing?.id === "end") return "Name cannot end with a hyphen";
    // (Every mark is met, and it is still not what typing leaves: the rule changed under what was typed.)
    return "Name cannot be written this way";
};
/** The id of that line, which the button is described by while it is there. */
export const WHY_ID = "create-why";

type Child = Node | string | null | undefined | false;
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
const PERSON_PLUS = "M10 12a4 4 0 1 0 0-8 4 4 0 0 0 0 8Zm0 2c-3.3 0-7 1.7-7 4v2h14v-2c0-2.3-3.7-4-7-4Zm9-7V4h-2v3h-3v2h3v3h2V9h3V7h-3Z";
const CHECK = "M9.2 16.6 4.9 12.3l-1.5 1.5 5.8 5.8L21 7.8l-1.5-1.5L9.2 16.6Z";
/** An account's picture where it has none: its first letter. */
export const avatar = (name: string, size = "") => el("span", { class: `avatar ${size}`.trim(), "aria-hidden": "true" }, name.slice(0, 1).toUpperCase());
export const handle = (name: string) => el("span", { class: "account-name" }, `@${name}`);

type Screen = { at: "form"; name: string; busy: boolean; problem: string } | { at: "done"; account: string; owner: string; busy: boolean; problem: string };

export type Mounted = { stop(): void };

export const mount = (root: HTMLElement, hooks: NewAccountHooks): Mounted => {
    let session: Session = hooks.session();
    let rule: NameRule | null = null;
    let ruleProblem = "";
    let owned: Owned[] = [];
    const card = el("div", { id: "card" });
    const list = el("div", { id: "owned" });
    root.replaceChildren(card, list);
    let screen: Screen = { at: "form", name: "", busy: false, problem: "" };

    const create = () => {
        if (screen.at !== "form" || screen.busy || !rule || !fits(rule, screen.name)) return;
        const name = screen.name;
        const owner = session.user;
        screen = { ...screen, busy: true, problem: "" };
        // (The person goes on to what the press opened: the field is left.)
        leaveField();
        draw();
        hooks.create(name).then(
            () => {
                screen = { at: "done", account: name, owner, busy: false, problem: "" };
                draw();
            },
            (e) => {
                screen = { at: "form", name, busy: false, problem: why(e) };
                draw();
                root.querySelector<HTMLInputElement>(FIELD)?.focus();
            },
        );
    };

    const switchTo = () => {
        if (screen.at !== "done" || screen.busy || !hooks.switchTo) return;
        const done = screen;
        const busy = (screen = { ...done, busy: true, problem: "" });
        draw();
        hooks.switchTo(done.account).then(
            // (Asked. Where the dock goes on as the account, the page is the account's from there and starts again
            // (the session changes); where it does not, nothing changed.)
            () => {
                if (screen !== busy) return;
                screen = { ...done, busy: false, problem: "" };
                draw();
            },
            (e) => {
                screen = { ...done, busy: false, problem: why(e) };
                draw();
            },
        );
    };

    const marks = (now: NameRule, name: string) =>
        el(
            "ul",
            { class: "marks", id: NEEDS_ID },
            ...marksOf(now, name).map((mark) => el("li", { class: mark.met ? "met" : "", "data-mark": mark.id, "data-met": String(mark.met) }, icon(CHECK, "tick"), mark.label)),
        );

    const form = (now: NameRule, at: Extract<Screen, { at: "form" }>) => {
        // (Nobody's sign-in: an example for a placeholder, no `name`, and what else the library has such a field say.)
        const input = quietField(
            el("input", {
                inputmode: "text",
                enterkeyhint: "go",
                "aria-describedby": NEEDS_ID,
                "aria-invalid": at.problem ? "true" : undefined,
                disabled: at.busy,
            }),
            CALLED_WORDS,
        );
        input.value = at.name;
        const send = el("button", { class: "primary wide", id: "create", type: "submit", disabled: at.busy || !fits(now, at.name) }, at.busy ? "Creating…" : "Create account");
        const made = el(
            "form",
            { class: "card", id: "new-account", novalidate: true },
            el("div", { class: "hero" }, icon(PERSON_PLUS, "big")),
            el("h1", {}, "New account"),
            el("label", { class: `name-field${at.problem ? " invalid" : ""}`, for: CALLED_WORDS.id }, el("span", { class: "at", "aria-hidden": "true" }, "@"), input),
            marks(now, at.name),
            at.problem ? el("p", { class: "bad", id: "problem", role: "alert" }, at.problem) : null,
            el("div", { class: "owner", id: "owner" }, el("span", { class: "label" }, "Owned by"), el("span", { class: "chip" }, avatar(session.user), handle(session.user))),
            send,
            el(
                "details",
                { id: "details" },
                el("summary", {}, "Details"),
                el(
                    "dl",
                    {},
                    el("dt", {}, "Owner"),
                    el("dd", {}, session.user),
                    el("dt", {}, "Auth service"),
                    el("dd", {}, "auth-delg"),
                    el("dt", {}, "Sends"),
                    el("dd", {}, "one transaction of yours: auth-delg newAccount"),
                ),
            ),
        );
        /** The line at the button: there, right above it, while `name` is typed and cannot be sent; and the button described by it. */
        const explain = (name: string) => {
            const reason = reasonOf(now, name);
            made.querySelector(`#${WHY_ID}`)?.remove();
            if (reason) send.before(el("p", { class: "why", id: WHY_ID }, reason));
            if (reason) send.setAttribute("aria-describedby", WHY_ID);
            else send.removeAttribute("aria-describedby");
        };
        explain(at.name);
        input.addEventListener("input", () => {
            if (screen.at !== "form") return;
            const name = cleanName(now, input.value);
            // (Only what changed is drawn: the field keeps the person's place in it.)
            if (input.value !== name) input.value = name;
            screen = { ...screen, name, problem: "" };
            made.querySelector(NEEDS)?.replaceWith(marks(now, name));
            made.querySelector("#problem")?.remove();
            made.querySelector(".name-field")?.classList.remove("invalid");
            input.removeAttribute("aria-invalid");
            send.disabled = !fits(now, name);
            explain(name);
        });
        made.addEventListener("submit", (event) => {
            event.preventDefault();
            create();
        });
        return made;
    };

    const done = (at: Extract<Screen, { at: "done" }>) =>
        el(
            "section",
            { class: "card", id: "created" },
            el("div", { class: "hero good" }, icon(CHECK, "big")),
            el("h1", {}, "Account created"),
            el("div", { class: "row", id: "created-row", "data-account": at.account }, avatar(at.account, "large"), el("div", { class: "grow" }, handle(at.account), el("small", {}, "Owned by ", handle(at.owner)))),
            at.problem ? el("p", { class: "bad", id: "problem", role: "alert" }, at.problem) : null,
            hooks.switchTo && (hooks.switchable?.(at.account) ?? true) ? button(at.busy ? "Switching…" : "Switch to it", "switch", switchTo, "primary wide", at.busy) : null,
            button(
                "＋ New account",
                "another",
                () => {
                    screen = { at: "form", name: "", busy: false, problem: "" };
                    draw();
                },
                "quiet wide",
                at.busy,
            ),
        );

    const button = (words: string, id: string, press: () => void, kind: string, disabled = false) => {
        const made = el("button", { class: kind, id: id || undefined, type: "button", disabled }, words);
        made.addEventListener("click", press);
        return made;
    };

    /** Which screen is up, by the id of what was drawn. */
    let viewed = "";
    const draw = () => {
        let shown: HTMLElement;
        if (!session.ready) shown = el("section", { class: "card waiting", id: "waiting", "aria-busy": "true" }, el("div", { class: "hero" }, icon(PERSON_PLUS, "big")));
        else if (!session.user) shown = el("section", { class: "card", id: "signed-out" }, el("div", { class: "hero" }, icon(PERSON_PLUS, "big")), el("h1", {}, "New account"), button("Sign in", "sign-in", () => hooks.signIn(), "primary wide"));
        else if (screen.at === "done") shown = done(screen);
        else if (ruleProblem && !rule) shown = el("section", { class: "card", id: "unread" }, el("div", { class: "hero" }, icon(PERSON_PLUS, "big")), el("h1", {}, "New account"), el("p", { class: "bad", role: "alert" }, ruleProblem));
        else if (!rule) shown = el("section", { class: "card waiting", id: "waiting", "aria-busy": "true" }, el("div", { class: "hero" }, icon(PERSON_PLUS, "big")));
        else shown = form(rule, screen);
        // THE SAME SCREEN, DRAWN AGAIN (an answer arrived): the person stays in the field. ANOTHER SCREEN: the field is
        // left before it goes (a list a browser drew over it goes with the focus).
        const same = shown.id === viewed;
        viewed = shown.id;
        const typing = same && document.activeElement === card.querySelector(FIELD);
        if (!same) leaveField();
        card.replaceChildren(shown);
        if (typing) card.querySelector<HTMLInputElement>(FIELD)?.focus();
    };

    /** The accounts the person owns, as last handed over. Drawn apart from the card: an answer never touches what is being typed. */
    const drawOwned = () => {
        if (!session.user || !owned.length) return list.replaceChildren();
        list.replaceChildren(
            el(
                "section",
                { class: "owned", "aria-labelledby": "owned-title" },
                el("h2", { id: "owned-title" }, "Your accounts"),
                ...owned.map((one) =>
                    el(
                        "div",
                        { class: `row${one.pending ? " pending" : ""}`, "data-owned": one.account, "data-pending": String(one.pending) },
                        avatar(one.account, "large"),
                        el("div", { class: "grow" }, handle(one.account), one.pending ? el("small", {}, "Creating…") : null),
                        !one.pending && hooks.switchTo && (hooks.switchable?.(one.account) ?? true)
                            ? button(
                                  "Switch",
                                  "",
                                  () => {
                                      // (The dock goes on as another account: the field is left.)
                                      leaveField();
                                      void hooks.switchTo?.(one.account).catch(() => undefined);
                                  },
                                  "small",
                              )
                            : null,
                    ),
                ),
            ),
        );
    };

    const stops = [
        hooks.onSession((next) => {
            const before = session.user;
            session = next;
            // (Another account, or nobody: what was typed, made and handed over as the one before is not this one's.)
            if (next.user !== before) {
                screen = { at: "form", name: "", busy: false, problem: "" };
                owned = [];
            }
            draw();
            drawOwned();
        }),
        hooks.watchRule((item) => {
            if (item.data) rule = item.data;
            ruleProblem = item.data ? "" : (item.error ?? "It could not be read.");
            draw();
        }),
        hooks.watchOwned?.((item) => {
            // (An answer that could not be read leaves the last one that could.)
            if (item.data) owned = item.data;
            drawOwned();
        }),
    ];
    draw();
    drawOwned();
    const stop = () => stops.forEach((end) => end?.());
    return { stop };
};
