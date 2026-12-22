// THE MAKING FORM of the app's first page ("New account"), and what the page keeps of the accounts it was asked to
// make (`makingsOf`). A view of its hooks (hooks.ts) and of nothing else, as page.ts is.
//
// THE FORM, one primary action on it ("Create account"):
//   the name first, and BESIDE IT THE IMAGE THE ACCOUNT OF THAT NAME WOULD HAVE, drawn anew at each key (the
//   library's `namePreview`, common-lib `name-preview.ts`: worked out on the device from the name alone, as every
//   page draws that account). Its place is a square of the form's own that is there from the start and never
//   changes, so nothing moves as the person types; with nothing typed it is drawn empty. It has no caption. (The
//   robot inside the rim is drawn where the build hands over the robots' parts, `drawn.robots`; without them the
//   rim alone.) THE IMAGE IS THE WAY TO ITS GUIDE (account-image.ts): its tip is the guide's question, and choosing
//   it, by a press or from the keyboard, opens why every account has an image of its own (as far as that is so on
//   the network the page is on: `drawn.paid`), with the credit for the robots' drawings. THE FORM IS ONE GRID: a column of faces (that image, and under it each owner's) and a column
//   of what is written, so both field boxes are one width
//   under the name WHAT THE NAME COSTS and nothing else. NO LIST OF WHAT A NAME MUST BE STANDS
//   UNDER IT: the field keeps to the rule by itself as the person types (below). WHERE THE RULE HAS NO SHORTEST
//   LENGTH (names are bought by their length: a short one is dear, not forbidden) a short name's only gate is its
//   price against what the person has
//   then THE OWNERS, a group that is there from the start: its first row is whoever makes the account (their
//   face, which is their account's image as the name's is; their handle, "You", and no remove), and in the group is the way to add another ("Add owner"). Somebody
//   added is the next row of the same kind, with a remove: so the shape says that they own it together.
//   THE PLAIN CASE, an account of the person's own, needs nothing more than the name
//   ONCE THERE ARE TWO OWNERS the group also has "Approvals needed N of M". With the last added one removed that
//   is folded away again: it is the plain case as before.
//
// WHAT THE NAME COSTS is what the hooks say for the name as it stands (`making.watchQuote`), asked anew at each key:
// the figure, with its thousands commas, and the token by its coin and its name. The form holds no rule of prices.
// BESIDE THE PRICE IS A "?" (`PRICE_GUIDE`): it opens what makes a name dear, as one line and a few names that show
// it, each with what it costs BY THE SAME HOOKS (asked while the guide is open, and no longer). THE GUIDE LIES OVER
// THE OWNERS, EXACTLY, AND MOVES NOTHING: "Create account" stays where it is, and no row is cut through. It closes
// at the same press, at a press anywhere outside it, and at Escape (the person is then at the "?" again). Where
// names have no price there is no price and no "?": the line's place stays, empty, and nothing else moves for it.
//
// NOTHING TYPED IS THE PERSON'S TO FIX: a name is made into what a name may be as it is typed or pasted (the
// library's `cleanName`, common-lib `typed-name.ts`, and `cleanPerson` of page.ts for somebody added, by the facts
// of the rule the hooks answer: a capital is its small letter, a character no name has is not taken, nothing past
// the longest is taken), AND THE CARET STAYS WHERE THE PERSON IS (the library's `keepTyped`). What a field cannot
// mend by itself (a name too short to be made, one that ends in a hyphen, one the person has) is said once, at the
// button, and only when it is so.
//
// "CREATE ACCOUNT" IS OFF WHERE THE PAGE KNOWS THE PRESS WOULD BE REFUSED, AND THE REASON IS SAID AT THE BUTTON
// (`offOf`): one short line right above it, which the button is described by. (At the button, and not under a
// field: a list a browser draws under a field covers nothing the person has to read.) A price the person cannot
// pay is also red where it stands. A NAME THAT KEEPS TO THE RULE AND WOULD STILL BE REFUSED BEFORE ANYTHING IS ASKED
// OF THE NETWORK is known the same way where the hooks can say it (`making.refusal`, asked for the name as it stands
// at each key): the button is off with the hooks' own sentence. While that is not answered for the name as it
// stands the page does not know, and the button is not off for it. What the page cannot know (a name somebody else
// has) is the network's to refuse: the account's row on the list then says so.
//
// THE FIELDS ARE NOBODY'S SIGN-IN (quiet.ts, and the library's `quiet-field.ts` behind it): what the account is to
// be called is of no account yet, and somebody added is somebody else. They say nothing a password manager takes
// for a sign-in's (no `name`, an example for a placeholder, none of a manager's words), and the one the person is
// in is left as the view changes.
//
// UNDER THE FORM, QUIETLY, IS THE SECOND WAY: a link to "A separate account, with its own passkey" (separate.ts),
// for somebody who wants an account that is not tied to the one they are in. A link and never a second button of
// the form's weight: the form has one action. Where the hooks have no such way there is no link.
//
// AFTER THE PRESS THE PERSON IS BACK ON THE LIST AT ONCE (`leave`): the account is a row there, being made. The form
// waits for nothing, and another account can be started while that one is on its way.
import { namePreview } from "../../../../../user/CommonApi/common/packages/common-lib/src/name-preview";
import type { FieldWords } from "../../../../../user/CommonApi/common/packages/common-lib/src/quiet-field";
import type { RobotParts } from "../../../../../user/CommonApi/common/packages/common-lib/src/robot-parts";
import { cleanName, keepTyped } from "../../../../../user/CommonApi/common/packages/common-lib/src/typed-name";

import { type Drawn, face, networkOf, opensImageGuide, partsOf, redrawFaces } from "./account-image";
import { type Amount, type Draft, type NameRule, type SharedHooks, why } from "./hooks";
import { CROSS, type Child, clampNeeded, cleanPerson, el, fits, handle, icon, majority, reasonOf } from "./page";
import { CALLED_WORDS, PERSON_WORDS, leaveField, quietField } from "./quiet";
import { type Making, answered, isMaking, removed, started } from "./welcome-core";
import { CHEVRON, MORE, SEPARATE } from "./welcome-words";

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

/** An amount as it is drawn: the token's coin, the figure (`id`: the figure's own), the token's name. */
export const amountParts = (of: Amount, id?: string): Child[] => [of.token.coin ? el("img", { class: "coin", src: of.token.coin, alt: "" }) : null, el("span", { id }, figure(of)), ` ${of.token.name}`];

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
/** Under the field: what the name costs. The field is described by it. */
const FACTS_ID = `${CALLED.id}-facts`;
/** Beside the field: the image the account of that name would have. Its place's id, and its side in pixels. */
export const NAME_IMAGE = { id: `${CALLED.id}-image`, size: 64 } as const;
/** What the build hands the form to draw with (account-image.ts): the robots' parts, or the promise of them. */
export type { Drawn };

// ---------------------------------------------------------------- what makes a name dear, by example

/**
 * WHAT THE "?" AT THE PRICE OPENS: one line, and names that show it, dearest first: a short everyday word, a longer
 * one, as many letters that are no word, and a long name that is no word. What each costs is not written here: the
 * hooks say it, as they say what the typed name costs.
 */
export const PRICE_GUIDE = { title: "Shorter, more common names cost more", examples: ["house", "sunshine", "kq7xw2zp", "x7kq2zvw9jp4"] } as const;

// ---------------------------------------------------------------- whether it can be sent

/** What is asked for, as the form stands. `adding`: what is typed in "add a person" and not added. */
export type Asked = { name: string; people: string[]; adding: string; needed: number };
/**
 * What the page knows: the person's accounts, the names on their way, what the name costs and what the person has;
 * and `refused`: the sentence the name as it stands would be refused with before anything is asked of the network
 * (null: none, or not known).
 */
export type Knows = { yours: string[]; making: string[]; cost: Amount | null; has: Amount | null; refused?: string | null };
/** Why "Create account" is off, and the line that says so at the button ("": nothing is typed yet, and nothing is said). */
export type Off = { why: "name" | "refused" | "price" | "yours" | "making" | "taken" | "typed"; words: string };

/** Why the press would be refused, as far as the page knows; null: it can be pressed. */
export const offOf = (rule: NameRule, asked: Asked, knows: Knows): Off | null => {
    const { name } = asked;
    if (!fits(rule, name)) return { why: "name", words: reasonOf(rule, { name, people: asked.people, needed: asked.needed }) };
    // (In the words it would be refused with: they are the hooks', and this page writes none for it.)
    if (knows.refused) return { why: "refused", words: knows.refused };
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
 * `to.list`: the way back. `to.leave`: called once the account is asked for. `to.separate`: this page's view of the
 * second way (separate.ts); the link to it is drawn where the hooks have such a way. `edit`: the refused one the
 * form opens with, filled in as it was asked for (none of that name: an empty form). `drawn`: what the image beside
 * the name is drawn with.
 */
export const mountMaking = (root: HTMLElement, hooks: MakingHooks, makings: Makings, to: { list: string; leave(): void; separate?: string }, edit = "", drawn: Drawn = {}): Mounted => {
    const me = hooks.session().user;
    let rule: NameRule | null = null;
    let unread = false;
    let yours: string[] = [];
    let elsewhere: string[] = [];
    let has: Amount | null = null;
    /** The last answer of what a name costs, and the name it is for. */
    let quote: { name: string; total: Amount } | null = null;
    /** The last answer of whether a name would be refused before anything is asked of the network, and the name it is for. */
    let refusal: { name: string; words: string | null } | null = null;
    let stopped = false;
    let stopQuote = () => {};
    let stopRule = () => {};
    /** The "?" at the price: whether its guide is open, and what each of its names costs (null: it could not be read). */
    let guide = false;
    const examples = new Map<string, Amount | null>();
    let stopExamples = () => {};
    /** The image beside the name is drawn for the field of the form as it was last built: that one's end. */
    let stopImage = () => {};
    /** The image is the way to its guide: the end of that, for the image as it was last built. */
    let stopGuide = () => {};
    const card = el("div", { id: "card" });
    /**
     * The robots' parts once they are here: what the owners' faces and the guide's examples are drawn with. They
     * arrive while the form is up: each face is drawn anew in its own place, and the form is not. (They could not
     * be fetched: each image is its rim alone, here as beside the name.)
     */
    let parts: RobotParts | undefined = partsOf(drawn, (arrived) => {
        parts = arrived;
        redrawFaces(card, arrived);
    });

    const again = makings.list().find((one) => one.refused !== null && one.draft.name === edit)?.draft;
    let at: Form = again
        ? { name: again.name, people: [me, ...again.people.filter((person) => person !== me)], adding: "", open: false, needed: again.needed, chosen: true }
        : { name: "", people: [me], adding: "", open: false, needed: 1, chosen: false };

    root.replaceChildren(
        el("a", { class: "back", id: "back", href: to.list }, "‹ Your accounts"),
        card,
        // THE SECOND WAY, under the form and not of it: a link, quiet beside the form's one action.
        ...(hooks.making.separate && to.separate ? [el("a", { class: "other-way", id: "separate-link", href: to.separate }, SEPARATE.link, icon(CHEVRON, "chevron"))] : []),
    );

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
    const off = (now: NameRule) =>
        offOf(now, at, { yours, making: [...makings.list().filter((one) => one.refused === null).map((one) => one.draft.name), ...elsewhere], cost: cost(), has, refused: refusal && refusal.name === at.name ? refusal.words : null });

    /**
     * The name as it stands is asked whether it would be refused before anything is asked of the network: once
     * for a name, and only one that keeps to the rule (what does not is the form's own to say). The answer for a
     * name no longer typed is not taken; one that could not be had leaves the page not knowing, and nothing is said.
     */
    const askRefusal = () => {
        const name = at.name;
        if (!hooks.making.refusal || !rule || !fits(rule, name) || refusal?.name === name) return;
        hooks.making.refusal(name).then(
            (words) => {
                if (stopped || at.name !== name) return;
                refusal = { name, words };
                refresh();
            },
            () => {},
        );
    };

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

    /** While the guide is open it lies over the form: a press anywhere outside it and its "?" closes it, and so does Escape. */
    const pressedOutside = (event: Event) => {
        if (event.target instanceof Element && event.target.closest("#price-guide, #price-help")) return;
        showGuide(false);
    };
    const escaped = (event: KeyboardEvent) => {
        if (event.key !== "Escape") return;
        showGuide(false);
        // (The person is at the "?" again: where the guide is opened.)
        card.querySelector<HTMLElement>("#price-help")?.focus();
    };
    const heedOutside = (open: boolean) => {
        document.removeEventListener("pointerdown", pressedOutside);
        document.removeEventListener("keydown", escaped);
        if (!open) return;
        document.addEventListener("pointerdown", pressedOutside);
        document.addEventListener("keydown", escaped);
    };

    /** The guide at the price is opened or closed. Its names are asked their price while it is open, and no longer. */
    const showGuide = (open: boolean) => {
        stopExamples();
        stopExamples = () => {};
        examples.clear();
        guide = open;
        heedOutside(open);
        const quoted = hooks.making.watchQuote;
        if (open && quoted) {
            const stops = PRICE_GUIDE.examples.map((name) =>
                quoted(name, (item) => {
                    if (item.data) examples.set(name, item.data.total);
                    // (Not read, and nothing known of it yet: that is said, never drawn as a name that costs nothing.
                    // Not answered yet is neither: its line waits.)
                    else if (!item.pending && !examples.get(name)) examples.set(name, null);
                    refresh();
                }),
            );
            stopExamples = () => stops.forEach((end) => end());
        }
        refresh();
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

    /** What the "?" opens: the one line, and each name with what it costs (or that this could not be read). */
    const guidePanel = () =>
        el(
            "div",
            { class: "price-guide", id: "price-guide", role: "region", "aria-labelledby": "price-guide-title" },
            el("div", { class: "price-guide-title", id: "price-guide-title" }, PRICE_GUIDE.title),
            ...PRICE_GUIDE.examples.map((name) => {
                const costs = examples.get(name);
                return el(
                    "div",
                    { class: "price-example", "data-example": name },
                    handle(name),
                    costs ? el("span", { class: "cost" }, ...amountParts(costs)) : costs === null ? el("small", { class: "state" }, "Not available") : el("span", { class: "cost", "aria-busy": "true" }, "…"),
                );
            }),
        );

    /** Under the name: what it costs, with the "?" beside it, and nothing else. */
    const facts = () => {
        const total = at.name ? quote?.total : undefined;
        const short = lacks(cost(), has);
        const help = el("button", { class: "info ask", id: "price-help", type: "button", "aria-expanded": String(guide), "aria-controls": "price-guide", "aria-label": "About the price" }, el("span", { "aria-hidden": "true" }, "?"));
        help.addEventListener("click", () => showGuide(!guide));
        return el(
            "div",
            // (The line has its height from the start, and where names have no price too: nothing moves at the
            // first key, and the rest of the form stands where it does with a price. Empty, it says nothing.)
            { class: "name-facts", id: FACTS_ID },
            total
                ? el(
                      "div",
                      { class: "priced-line" },
                      el(
                          "div",
                          // (Not yet answered for the name as it stands: the last figure stays, marked, and nothing flashes.)
                          { class: `price${short ? " short" : ""}`, id: "price", "data-short": String(short), "aria-busy": String(!cost()) },
                          el("span", { class: "cost" }, el("span", { class: "sr" }, "Price "), ...amountParts(total, "price-figure")),
                      ),
                      help,
                  )
                : null,
        );
    };

    /**
     * WHERE THE GUIDE LIES WHILE IT IS OPEN: over the owners, and exactly over them. So it moves nothing, it cuts
     * through no row, and it covers nothing of the form's one action, however many owners there are. (Empty while
     * the guide is closed: with the name taken out it was closed.)
     */
    const guidePlace = () => el("div", { class: "guide-place", id: "price-guide-place" }, guide ? guidePanel() : null);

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
        swap(facts());
        swap(guidePlace());
        swap(foot(rule));
    }

    const form = (now: NameRule) => {
        const shared = at.people.length > 1;
        // (Nobody's sign-in, either of them: an example for a placeholder, no `name`, and what else the library has
        // such a field say.)
        // (The longest a name may be is the field's own: a key past it is not taken.)
        const input = quietField(el("input", { enterkeyhint: "done", "aria-describedby": FACTS_ID, maxlength: String(now.max) }), CALLED);
        input.value = at.name;
        const adding = quietField(el("input", { enterkeyhint: "done" }), ADDED);
        adding.value = at.adding;
        const add = button("Add", "add", addPerson, "in-field", !at.adding);
        // (The image's place: the form's own, of one size whatever is drawn in it. A button: it opens the image's
        // guide, and is called by the guide's question. The name it is of is in the field beside it.)
        const image = el("button", { class: "name-image", id: NAME_IMAGE.id, type: "button" });
        const made = el(
            "form",
            { class: "card", id: "new-account", novalidate: true, "data-shared": String(shared) },
            el("h1", {}, "New account"),
            image,
            el("label", { class: "name-field", for: CALLED.id }, el("span", { class: "at", "aria-hidden": "true" }, "@"), input),
            facts(),
            // UNDER THE NAME'S LINES: the owners, and over them, exactly, the guide of the "?" while it is open.
            el(
                "div",
                { class: "under-name" },
                // THE OWNERS, from the start: whoever makes it first, then each one added, a row of the same kind.
                el(
                    "div",
                    { class: "people owners", id: "owners", role: "group", "aria-labelledby": "owners-title" },
                    el("h2", { id: "owners-title" }, "Owners"),
                    ...at.people.map((person) =>
                        el(
                            "div",
                            { class: "person", "data-owner": person },
                            face(person, "row", parts),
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
                guidePlace(),
            ),
            foot(now),
        );
        input.addEventListener("input", () => {
            const name = keepTyped(input, (typed) => cleanName(now, typed));
            at = { ...at, name };
            ask();
            askRefusal();
            // (No name, no price, and no "?" to close its guide with: it goes with them.)
            if (!name && guide) return showGuide(false);
            refresh();
        });
        adding.addEventListener("input", () => {
            const name = keepTyped(adding, (typed) => cleanPerson(now, typed));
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
        // THE IMAGE OF THE NAME, drawn now and anew at each key. (It listens after the form's own listener above: the
        // image is of the name as the field holds it once it is kept to the rule, never of what was typed.)
        stopImage();
        stopImage = namePreview(input, image, { size: NAME_IMAGE.size, robots: drawn.robots }).stop;
        stopGuide();
        stopGuide = opensImageGuide(image, root, () => parts, networkOf(drawn));
        return made;
    };

    const draw = () => {
        // (The title stands where the form has it, from the start: nothing moves as the rule of a name is answered.)
        const waiting = () => el("section", { class: "card waiting", id: "waiting", "aria-busy": "true" }, el("h1", {}, "New account"));
        // (The rule of a name could not be read: that is said, never drawn as a form that takes any name.)
        const notRead = () => el("section", { class: "card", id: "unread-rule" }, el("h1", {}, "New account"), el("div", { class: "unread", role: "status" }, el("span", { class: "grow" }, "Not available"), button("Refresh", "refresh", watchRule, "small")));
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
            // (A form that opens with a name, Edit: asked as soon as the rule it must keep to is known.)
            askRefusal();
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
            stopped = true;
            // (Another view takes the form's place: the field the person was in is left.)
            leaveField();
            stops.forEach((end) => end?.());
            stopRule();
            stopQuote();
            stopExamples();
            stopImage();
            stopGuide();
            heedOutside(false);
        },
    };
};
