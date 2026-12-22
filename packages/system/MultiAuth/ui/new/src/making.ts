// THE MAKING FORM of the app's first page ("New account"), and what the page keeps of the accounts it was asked to
// make (`makingsOf`). A view of its hooks (hooks.ts) and of nothing else, as page.ts is.
//
// THE FORM, one primary action on it ("Create account"):
//   the name first, and under it what a name may be (`needsOf`: its characters, how long it may be) and WHAT THE
//   NAME COSTS. WHERE THE RULE HAS NO SHORTEST LENGTH (names are bought by their length: a short one is dear, not
//   forbidden) NO SHORTEST LENGTH IS DRAWN, and a short name's only gate is its price against what the person has
//   then THE OWNERS, a group that is there from the start: its first row is whoever makes the account (their
//   face, their handle, "You", and no remove), and in the group is the way to add another ("Add owner"). Somebody
//   added is the next row of the same kind, with a remove: so the shape says that they own it together.
//   THE PLAIN CASE, an account of the person's own, needs nothing more than the name
//   ONCE THERE ARE TWO OWNERS the group also has "Approvals needed N of M". With the last added one removed that
//   is folded away again: it is the plain case as before.
//
// WHAT THE NAME COSTS is what the hooks say for the name as it stands (`making.watchQuote`), asked anew at each key:
// the figure, with its thousands commas, and the token by its coin and its name. The form holds no rule of prices.
//
// NOTHING TYPED IS THE PERSON'S TO FIX: a name is made into what a name may be as it is typed (`cleanName`,
// `cleanPerson` of page.ts, by the facts of the rule the hooks answer).
//
// "CREATE ACCOUNT" IS OFF WHERE THE PAGE KNOWS THE PRESS WOULD BE REFUSED, AND THE REASON IS SAID AT THE BUTTON
// (`offOf`): one short line right above it, which the button is described by. (At the button, and not under a
// field: a list a browser draws under a field covers nothing the person has to read.) A price the person cannot
// pay is also red where it stands. What the page cannot know (a name somebody else has) is the network's to refuse:
// the account's row on the list then says so.
//
// THE FIELDS ARE NOBODY'S SIGN-IN (quiet.ts, and the library's `quiet-field.ts` behind it): what the account is to
// be called is of no account yet, and somebody added is somebody else. They say nothing a password manager takes
// for a sign-in's (no `name`, an example for a placeholder, none of a manager's words), and the one the person is
// in is left as the view changes.
//
// AFTER THE PRESS THE PERSON IS BACK ON THE LIST AT ONCE (`leave`): the account is a row there, being made. The form
// waits for nothing, and another account can be started while that one is on its way.
import type { FieldWords } from "../../../../../user/CommonApi/common/packages/common-lib/src/quiet-field";

import { type Amount, type Draft, type NameRule, type SharedHooks, why } from "./hooks";
import { CHECK, CROSS, type Child, PEOPLE, avatar, clampNeeded, cleanName, cleanPerson, el, fits, handle, icon, majority, reasonOf } from "./page";
import { CALLED_WORDS, NEEDS_ID, PERSON_WORDS, leaveField, quietField } from "./quiet";
import { type Making, answered, isMaking, removed, started } from "./welcome-core";
import { MORE, PERSON } from "./welcome-words";

// ---------------------------------------------------------------- what the page was asked to make

/**
 * The accounts the page was asked to make and the network has not answered for, or refused: kept for as long as
 * the page is up, whichever of its views is drawn.
 */
export type Makings = {
    /** In the order asked; a refused one keeps its place. */
    list(): Making[];
    /**
     * ONE PRESS, ONE TRANSACTION: `draft` is asked of the network once, and is on its way from now. `replaces`:
     * the refused one it is sent again in place of. A name that is on its way already is not asked for again.
     */
    start(draft: Draft, replaces?: string): void;
    /** The person takes a refused one off the list. */
    remove(name: string): void;
    /** Told at each change. Returns the stop. */
    watch(onChange: () => void): () => void;
};

export const makingsOf = (create: (draft: Draft) => Promise<void>): Makings => {
    let list: Making[] = [];
    const watchers = new Set<() => void>();
    const set = (next: Making[]) => {
        list = next;
        for (const tell of [...watchers]) tell();
    };
    return {
        list: () => list,
        start: (draft, replaces = "") => {
            if (isMaking(list, draft.name)) return;
            set(started(list, draft, replaces));
            create(draft).then(
                () => set(answered(list, draft.name, null)),
                (e) => set(answered(list, draft.name, why(e))),
            );
        },
        remove: (name) => set(removed(list, name)),
        watch: (onChange) => {
            watchers.add(onChange);
            return () => void watchers.delete(onChange);
        },
    };
};

// ---------------------------------------------------------------- an amount, as it is written

/** An amount's figure: thousands commas, and no zeros after the last digit that says something. */
export const figure = ({ units, precision }: Amount): string => {
    const digits = String(Math.abs(Math.trunc(units))).padStart(precision + 1, "0");
    const whole = digits.slice(0, digits.length - precision).replace(/\B(?=(\d{3})+$)/g, ",");
    const part = digits.slice(digits.length - precision).replace(/0+$/, "");
    return `${units < 0 ? "-" : ""}${whole}${part ? `.${part}` : ""}`;
};

/** An amount as it is said: its figure and the token's name. */
export const said = (amount: Amount): string => `${figure(amount)} ${amount.token.name}`;

/** Whether the person is KNOWN to have less than `cost`. Where either is not known, they are not. */
export const lacks = (cost: Amount | null, has: Amount | null): boolean => {
    if (!cost || !has) return false;
    const precision = Math.max(cost.precision, has.precision);
    const at = (amount: Amount) => amount.units * 10 ** (precision - amount.precision);
    return at(has) < at(cost);
};

// ---------------------------------------------------------------- what the fields say to a browser

/**
 * What the new account is to be called: the id its label points at and what a screen reader says, as "New shared
 * account" has them (quiet.ts); the example is an account of one's own.
 */
export const CALLED = { ...CALLED_WORDS, example: "savings7" } as const satisfies FieldWords;
/** Another owner to add to it: an example of somebody, the field's id, and what a screen reader says. */
export const ADDED = { example: PERSON_WORDS.example, id: "add-owner", label: "Add an owner" } as const satisfies FieldWords;
/** Under the field: what a name must have, and what it costs. The field is described by it. */
const FACTS_ID = `${CALLED.id}-facts`;

// ---------------------------------------------------------------- what a name may be

/** One thing a name may or must be, as the marks under the name say it. */
export type Need = { id: "characters" | "length" | "digit" | "end"; label: string; met: boolean };

/** The characters a name may have, in a person's words: "a–z, 0–9, hyphen". */
const charactersOf = (allowed: string): string => [/[a-z]/.test(allowed) ? "a–z" : "", /[0-9]/.test(allowed) ? "0–9" : "", allowed.includes("-") ? "hyphen" : ""].filter(Boolean).join(", ");

/**
 * WHAT A NAME MAY BE, by the facts of the rule the hooks answer: the characters it may have, and how long it may
 * be. A rule with no shortest length says only the longest ("up to 24 characters"): no floor is drawn where there
 * is none. One that has a shortest says both.
 */
export const needsOf = (rule: NameRule, name: string): Need[] => {
    const length = [...name].length;
    const needs: Need[] = [
        { id: "characters", label: charactersOf(rule.allowed), met: !!name },
        { id: "length", label: rule.min <= 1 ? `up to ${rule.max} characters` : rule.min === rule.max ? `${rule.min} characters` : `${rule.min}–${rule.max} characters`, met: length >= rule.min && length <= rule.max },
    ];
    if (rule.digit) needs.push({ id: "digit", label: "a digit", met: /[0-9]/.test(name) });
    // (Shown only when it is so: a name being typed passes through it.)
    if (!rule.lastHyphen && name.endsWith("-")) needs.push({ id: "end", label: "ends with a letter or digit", met: false });
    return needs;
};

// ---------------------------------------------------------------- whether it can be sent

/** What is asked for, as the form stands. `adding`: what is typed in "add a person" and not added. */
export type Asked = { name: string; people: string[]; adding: string; needed: number };
/** What the page knows: the person's accounts, the names on their way, what the name costs and what the person has. */
export type Knows = { yours: string[]; making: string[]; cost: Amount | null; has: Amount | null };
/** Why "Create account" is off, and the line that says so at the button ("": nothing is typed yet, and nothing is said). */
export type Off = { why: "name" | "price" | "yours" | "making" | "taken" | "typed"; words: string };

/** Why the press would be refused, as far as the page knows; null: it can be pressed. */
export const offOf = (rule: NameRule, asked: Asked, knows: Knows): Off | null => {
    const { name } = asked;
    if (!fits(rule, name)) return { why: "name", words: reasonOf(rule, { name, people: asked.people, needed: asked.needed }) };
    if (knows.yours.includes(name)) return { why: "yours", words: `You already have @${name}.` };
    if (knows.making.includes(name)) return { why: "making", words: `@${name} is being created.` };
    // (Somebody who is added is an account: a new one cannot have that name.)
    if (asked.people.includes(name)) return { why: "taken", words: `@${name} is taken.` };
    if (knows.has && lacks(knows.cost, knows.has)) return { why: "price", words: `You have ${said(knows.has)}` };
    // (Typed and not added: the account would be made without them.)
    if (asked.adding) return { why: "typed", words: `@${asked.adding} is not added yet.` };
    return null;
};

// ---------------------------------------------------------------- the form

/** What the form watches and asks: who is signed in, the making, and the person's accounts (a name they have is not asked for). */
export type MakingHooks = Required<Pick<SharedHooks, "session" | "making" | "watchShared">>;

type Form = Asked & { open: boolean; chosen: boolean };

export type Mounted = { stop(): void };

/**
 * `to.list`: the way back. `to.leave`: called once the account is asked for. `edit`: the refused one the form opens
 * with, filled in as it was asked for (none of that name: an empty form).
 */
export const mountMaking = (root: HTMLElement, hooks: MakingHooks, makings: Makings, to: { list: string; leave(): void }, edit = ""): Mounted => {
    const me = hooks.session().user;
    let rule: NameRule | null = null;
    let unread = false;
    let yours: string[] = [];
    let elsewhere: string[] = [];
    let has: Amount | null = null;
    /** The last answer of what a name costs, and the name it is for. */
    let quote: { name: string; total: Amount } | null = null;
    let stopQuote = () => {};
    let stopRule = () => {};

    const again = makings.list().find((one) => one.refused !== null && one.draft.name === edit)?.draft;
    let at: Form = again
        ? { name: again.name, people: [me, ...again.people.filter((person) => person !== me)], adding: "", open: false, needed: again.needed, chosen: true }
        : { name: "", people: [me], adding: "", open: false, needed: 1, chosen: false };

    const card = el("div", { id: "card" });
    root.replaceChildren(el("a", { class: "back", id: "back", href: to.list }, "‹ Your accounts"), card);

    const button = (words: Child | Child[], id: string, press: () => void, kind: string, disabled = false, label?: string) => {
        const made = el("button", { class: kind, id: id || undefined, type: "button", disabled, "aria-label": label }, ...(Array.isArray(words) ? words : [words]));
        made.addEventListener("click", press);
        return made;
    };
    /** `made` in the place of what has its id, the person's place on the page kept. */
    const swap = (made: HTMLElement) => {
        const old = card.querySelector<HTMLElement>(`#${made.id}`);
        if (!old) return;
        const focused = old.contains(document.activeElement) ? (document.activeElement as HTMLElement).id : "";
        old.replaceWith(made);
        if (focused) card.querySelector<HTMLElement>(`#${focused}`)?.focus();
    };

    /** What the name as it stands costs: null until that is answered for this name. */
    const cost = () => (quote && quote.name === at.name ? quote.total : null);
    const off = (now: NameRule) => offOf(now, at, { yours, making: [...makings.list().filter((one) => one.refused === null).map((one) => one.draft.name), ...elsewhere], cost: cost(), has });

    /** The name is asked its price, anew: the answer for a name no longer typed is not taken. */
    const ask = () => {
        stopQuote();
        stopQuote = () => {};
        const name = at.name;
        if (!name || !hooks.making.watchQuote) return;
        let open = true;
        const stop = hooks.making.watchQuote(name, (item) => {
            if (!open || !item.data) return;
            quote = { name, total: item.data.total };
            refresh();
        });
        stopQuote = () => {
            open = false;
            stop();
        };
    };

    const create = () => {
        if (!rule || off(rule)) return;
        makings.start({ name: at.name, people: [...at.people], needed: at.needed }, again ? edit : "");
        // (The person goes on to the list: the field they were in is left.)
        leaveField();
        to.leave();
    };

    const setPeople = (people: string[]) => {
        // (With the last of them removed it is the plain case again: nothing of people is left open.)
        at = { ...at, people, adding: "", open: people.length > 1, needed: at.chosen ? clampNeeded(at.needed, people.length) : majority(people.length), chosen: at.chosen && people.length > 1 };
        draw();
        card.querySelector<HTMLElement>(people.length > 1 ? `#${ADDED.id}` : "#more-owners")?.focus();
    };
    const addPerson = () => {
        if (!rule) return;
        const name = cleanPerson(rule, at.adding);
        if (name && !at.people.includes(name)) return setPeople([...at.people, name]);
        // (Nobody is held twice: what was typed is cleared, and the field stays.)
        at = { ...at, adding: "" };
        draw();
        card.querySelector<HTMLElement>(`#${ADDED.id}`)?.focus();
    };
    const step = (by: number) => {
        at = { ...at, needed: clampNeeded(at.needed + by, at.people.length), chosen: true };
        draw();
    };

    /** Under the name: what it must have that typing cannot give it, and what it costs. */
    const facts = (now: NameRule) => {
        const total = at.name ? quote?.total : undefined;
        const short = lacks(cost(), has);
        return el(
            "div",
            { class: "name-facts", id: FACTS_ID },
            el("ul", { class: "marks", id: NEEDS_ID }, ...needsOf(now, at.name).map((mark) => el("li", { class: mark.met ? "met" : "", "data-mark": mark.id, "data-met": String(mark.met) }, icon(CHECK, "tick"), mark.label))),
            total
                ? el(
                      "div",
                      // (Not yet answered for the name as it stands: the last figure stays, marked, and nothing flashes.)
                      { class: `price${short ? " short" : ""}`, id: "price", "data-short": String(short), "aria-busy": String(!cost()) },
                      el("span", { class: "cost" }, el("span", { class: "sr" }, "Price "), total.token.coin ? el("img", { class: "coin", src: total.token.coin, alt: "" }) : null, el("span", { id: "price-figure" }, figure(total)), ` ${total.token.name}`),
                  )
                : null,
        );
    };

    /** The one primary action, and right above it the line that says why it is off. */
    const foot = (now: NameRule) => {
        const reason = off(now);
        return el(
            "div",
            { class: "foot", id: "foot" },
            reason?.words ? el("p", { class: "why-off", id: "why-off", "data-why": reason.why, role: "status" }, reason.words) : null,
            el("button", { class: "primary wide", id: "create", type: "submit", disabled: !!reason, "aria-describedby": reason?.words ? "why-off" : undefined }, "Create account"),
        );
    };

    /** What follows from what is typed, drawn in place: nothing is taken from under the person's typing. */
    function refresh() {
        if (!rule || !card.querySelector("#new-account")) return;
        swap(facts(rule));
        swap(foot(rule));
    }

    const form = (now: NameRule) => {
        const shared = at.people.length > 1;
        // (Nobody's sign-in, either of them: an example for a placeholder, no `name`, and what else the library has
        // such a field say.)
        const input = quietField(el("input", { enterkeyhint: "done", "aria-describedby": FACTS_ID }), CALLED);
        input.value = at.name;
        const adding = quietField(el("input", { enterkeyhint: "done" }), ADDED);
        adding.value = at.adding;
        const add = button("Add", "add", addPerson, "in-field", !at.adding);
        const made = el(
            "form",
            { class: "card", id: "new-account", novalidate: true, "data-shared": String(shared) },
            el("div", { class: "hero" }, icon(shared ? PEOPLE : PERSON, "big")),
            el("h1", {}, "New account"),
            el("label", { class: "name-field", for: CALLED.id }, el("span", { class: "at", "aria-hidden": "true" }, "@"), input),
            facts(now),
            // THE OWNERS, from the start: whoever makes it first, then each one added, a row of the same kind.
            el(
                "div",
                { class: "people owners", id: "owners", role: "group", "aria-labelledby": "owners-title" },
                el("h2", { id: "owners-title" }, "Owners"),
                ...at.people.map((person) =>
                    el(
                        "div",
                        { class: "person", "data-owner": person },
                        avatar(person, "large"),
                        el("span", { class: "grow" }, handle(person), person === me ? el("span", { class: "badge" }, "You") : null),
                        // (Whoever makes it owns it: theirs is the one row with no remove.)
                        person === me ? null : button(icon(CROSS, "cross"), "", () => setPeople(at.people.filter((one) => one !== person)), "icon-only", false, `Remove @${person}`),
                    ),
                ),
                shared || at.open
                    ? el("div", { class: "name-field add-field" }, el("span", { class: "at", "aria-hidden": "true" }, "@"), adding, add)
                    : button(
                          [icon(MORE, "tick"), "Add owner"],
                          "more-owners",
                          () => {
                              at = { ...at, open: true };
                              draw();
                              card.querySelector<HTMLElement>(`#${ADDED.id}`)?.focus();
                          },
                          "quiet add-people",
                      ),
                shared
                    ? el(
                          "div",
                          { class: "needed", id: "needed", role: "group", "aria-labelledby": "needed-title" },
                          el("span", { class: "label", id: "needed-title" }, "Approvals needed"),
                          el(
                              "span",
                              { class: "stepper" },
                              button("−", "fewer", () => step(-1), "icon-only", at.needed <= 1, "Fewer approvals"),
                              el("output", { id: "needed-count", "aria-live": "polite", "data-needed": String(at.needed), "data-of": String(at.people.length) }, `${at.needed} of ${at.people.length}`),
                              button("+", "more", () => step(1), "icon-only", at.needed >= at.people.length, "More approvals"),
                          ),
                      )
                    : null,
            ),
            foot(now),
        );
        input.addEventListener("input", () => {
            const name = cleanName(now, input.value);
            if (input.value !== name) input.value = name;
            at = { ...at, name };
            ask();
            refresh();
        });
        adding.addEventListener("input", () => {
            const name = cleanPerson(now, adding.value);
            if (adding.value !== name) adding.value = name;
            at = { ...at, adding: name };
            add.disabled = !name;
            refresh();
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

    const draw = () => {
        const waiting = () => el("section", { class: "card waiting", id: "waiting", "aria-busy": "true" }, el("div", { class: "hero" }, icon(PERSON, "big")));
        // (The rule of a name could not be read: that is said, never drawn as a form that takes any name.)
        const notRead = () => el("section", { class: "card", id: "unread-rule" }, el("div", { class: "hero" }, icon(PERSON, "big")), el("h1", {}, "New account"), el("div", { class: "unread", role: "status" }, el("span", { class: "grow" }, "Not available"), button("Refresh", "refresh", watchRule, "small")));
        const focused = card.contains(document.activeElement) ? (document.activeElement as HTMLElement).id : "";
        card.replaceChildren(rule ? form(rule) : unread ? notRead() : waiting());
        if (focused) card.querySelector<HTMLElement>(`#${focused}`)?.focus();
    };

    function watchRule() {
        stopRule();
        unread = false;
        stopRule = hooks.making.watchRule((item) => {
            if (item.data) rule = item.data;
            unread = !item.data && !rule;
            draw();
        });
        draw();
    }

    const stops = [
        hooks.watchShared((item) => {
            // (An answer that could not be read leaves the last one that could.)
            if (!item.data) return;
            yours = item.data.filter((group) => !group.pending).map((group) => group.account);
            elsewhere = item.data.filter((group) => group.pending).map((group) => group.account);
            refresh();
        }),
        hooks.making.watchFunds?.((item) => {
            if (item.data) has = item.data;
            refresh();
        }),
        makings.watch(refresh),
    ];
    ask();
    watchRule();
    return {
        stop: () => {
            // (Another view takes the form's place: the field the person was in is left.)
            leaveField();
            stops.forEach((end) => end?.());
            stopRule();
            stopQuote();
        },
    };
};
