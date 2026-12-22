// THE ADDS UNDER WAY IN THE STORE'S LIST (main.ts `storeRow`; the mock: launcher-mock.tsx).
//
// "Add" is the store's own action, sent by its plugin as the account: a transaction the person's key signs, which
// takes its time. THE PAGE DOES NOT WAIT FOR IT. The row of an app whose add is under way says so (a line that moves,
// and a ring that turns where the word "Add" was), and EVERY OTHER ROW'S "Add" STAYS A PRESS: several adds are under
// way at once, and each ends by itself. TO A SCREEN READER IT IS SAID ONCE: the press is called "Adding" and the
// app's name (it holds the keyboard, so it is what stays); the line and the ring are drawings only.
//
// THEY ARE SENT ONE AT A TIME, IN THE ORDER PRESSED. The supervisor signs and sends one transaction of a tab at a
// time, and the dock's way to a plugin gives each call twenty seconds from the moment it is asked (carry.ts
// `ASK_WAIT_MS`): an add asked while another is being signed and applied would spend its time waiting behind it, and
// be said to have had no answer while it was still on its way. So the next is asked when the one before has its
// answer. An add that waits its turn is under way to the person, and its row says so from the press.
//
// AN ADD THAT WAS REFUSED: its row is "Add" again at once. Where it was the only add under way and the person is
// still looking at the store's list, the app's page in the store is shown, which can send the add itself (`alone`).
// Otherwise nobody is taken from what they are doing: the row says "Not added", after the app's name, in its words,
// which are the way to that page already. It says so until the person has seen it and gone elsewhere (`looked`,
// `away`), presses "Add" there again, or has the app.
//
// NOTHING IS KNOWN BETWEEN THE PRESS AND THE ANSWER: the plugin's call answers once. So the line claims no amount.
//
// ANOTHER ACCOUNT, OR NOBODY: nothing of the one before is kept, the adds that waited their turn are not sent, and the
// answer to the one that was on its way is nobody's. The adds are those of whoever was signed in when they were
// pressed (`who`): whatever is asked of them under another account finds none. And `clear` says so outright (the same
// person signing out and in again is the same account).
//
// WHAT WAITS ITS TURN IS SENT ONLY AS IT WAS PRESSED. An add that waits is NEVER SENT once a role is entered or left
// (`role`: the person pressed "Add" as one account, and it would go out as another), or once the dock holds what is
// sent (`held`, roles-core.ts `sendHold`: a role's confirmation under way, or the notice of a role that was left not
// acknowledged yet). Its row says "Not added". THE ADD ALREADY HANDED ON goes on as it would: it is the supervisor's
// by then. Held against all three at whatever is asked of the adds, at each turn, and whenever the dock draws
// (`check`); a press while the dock holds what is sent is not sent either.
//
// WHILE A ROLE IS IN USE THE LIST ADDS NOTHING ITSELF (`can`): what the dock's own page sends is not sent as a role, and
// the supervisor's frame would refuse it. The row's press is then "View", the way to the app's page in the store,
// where adding as the role works. "Add" stands only where the press from the list can itself add.
//
// NO ROW CHANGES ITS HEIGHT OR ITS PLACE BECAUSE OF AN ADD (`rowPress`, `addParts`, `nameLine`; dock.css): a row ends
// with one press of one box whatever it shows, and what is said of an add stands where it takes room from nothing
// that wraps.
// NO WORD SAYS THAT AN ADD IS UNDER WAY: a word for it would be wider than every word the press rests on, and the
// width kept for it would cost each row of a narrow screen a part of its words' room. A ring says it, as stores do.
//
// The state touches no page; the row's parts are built with the dock's own `el`, handed in. Tested without a page.
import type { Receipt } from "./hooks";

/**
 * What the row of an app the account does not have says of its add; undefined: nothing ("Add"). (One more may come:
 * an add that waits for the person, `Receipt.state` "needs-user". Nothing is built for it here.)
 */
export type AddState = "adding" | "not-added";

export type AddsDeps = {
    /** Who is signed in; undefined: nobody. */
    who(): string | undefined;
    /** The role in use, as one word (the accounts acted as, outermost first); "": none. */
    role(): string;
    /** Why the dock sends nothing now, in its words; null: it does. */
    held(): string | null;
    /** The store's own action, as the account (the dock's hooks: `addApp`). */
    send(app: string): Promise<Receipt>;
    /** A row says something else than it did: the list is drawn again. */
    draw(): void;
    /** An add was not applied, in the plugin's words where it gave some: said where somebody looking can read it. */
    refused(app: string, words: string | undefined): void;
    /**
     * An add was refused that was the only one under way. Where the person is still looking at the store's list the
     * app's page in the store is shown, and this says true. False: they are elsewhere, and nothing was shown.
     */
    alone(app: string): boolean;
};

export type Adds = {
    /** The press from the list can itself add: somebody is signed in, and no role is in use. */
    can(): boolean;
    /** "Add" was pressed beside `app`. True: its add is under way now. False: it was already, or nothing is sent now. */
    add(app: string): boolean;
    /** What the row of `app` says of its add. */
    of(app: string): AddState | undefined;
    /** The apps whose add is under way, in the order pressed. */
    underWay(): string[];
    /** Who is signed in, the role in use or the dock's hold may be another: where a row says something else for it, the list is drawn again. */
    check(): void;
    /** The store's list is in front of the person as it is now: what it says they have seen. */
    looked(): void;
    /** The person is elsewhere: what they saw of an add that was refused is said no longer. True: a row said it that does not now. */
    away(): boolean;
    /** The account's apps were said: an app it has is not said to be "not added". */
    has(mine: (app: string) => boolean): void;
    /** Another account, or nobody. */
    clear(): void;
};

/** Why an add that waited was not sent, where the role in use is another than it was pressed under. */
export const ROLE_IS_ANOTHER = "The account you act as is not the one you pressed Add as";
/** Why a press is not sent while a role is in use. */
export const ROLE_IN_USE = "You are acting as another account: it is added from the app's page in the store";

export const storeAdds = (deps: AddsDeps): Adds => {
    /** The apps whose add is under way, in the order pressed. The first is the one that was sent, where one was (`sent`). */
    let under: string[] = [];
    let sent = false;
    /** The apps whose add was refused, each with whether the person has seen the row say so. */
    const refused = new Map<string, boolean>();
    /** Whose adds these are: the account, and another number after every `clear`; and the role they were pressed under. */
    let whose = deps.who();
    let turn = 0;
    let role = deps.role();

    const clear = () => {
        turn++;
        under = [];
        sent = false;
        refused.clear();
    };
    /** What waits its turn is not sent any more, for `why`: each of those rows says "Not added". The add handed on stays. True: there were some. */
    const drop = (why: string) => {
        const waiting = sent ? under.slice(1) : under;
        under = sent ? under.slice(0, 1) : [];
        for (const app of waiting) {
            refused.set(app, false);
            deps.refused(app, why);
        }
        return waiting.length > 0;
    };
    /** Whether a row says something else since the list was last told (`check`). */
    let stale = false;
    /**
     * The adds are held against who is signed in, the role in use and the dock's hold, as they are now: another
     * account's are dropped whole, and what waited under another role, or waits while nothing is sent, is not sent.
     * False: nobody is signed in.
     */
    const mine = () => {
        const now = deps.who();
        if (now !== whose) {
            clear();
            whose = now;
            role = deps.role();
        }
        if (now === undefined) return false;
        const as = deps.role();
        const held = deps.held();
        if (as !== role) {
            role = as;
            stale = drop(ROLE_IS_ANOTHER) || stale;
        } else if (held !== null) stale = drop(held) || stale;
        return true;
    };

    /** The first add that waits is sent, where none is on its way. */
    const next = () => {
        if (sent || !under.length) return;
        sent = true;
        const app = under[0];
        const asked = turn;
        const over = (receipt: Receipt) => {
            // (Another account's, or nobody's, by now: the answer is nobody's.)
            mine();
            if (asked !== turn) return;
            sent = false;
            under = under.filter((one) => one !== app);
            if (receipt.state !== "applied") {
                deps.refused(app, receipt.refused);
                // (With others under way the person is adding: nothing is put in front of them.)
                if (under.length || !deps.alone(app)) refused.set(app, false);
            }
            stale = false;
            deps.draw();
            next();
        };
        deps.send(app).then(over, (why: unknown) => over({ state: "refused", refused: String((why as Error | null)?.message ?? why) }));
    };

    return {
        can: () => mine() && role === "",
        add(app) {
            if (!mine() || under.includes(app)) return false;
            refused.delete(app);
            // (Nothing is sent now, or nothing of the list's is sent as a role: neither is this.)
            const not = deps.held() ?? (role === "" ? null : ROLE_IN_USE);
            if (not !== null) {
                refused.set(app, false);
                deps.refused(app, not);
            } else under.push(app);
            stale = false;
            deps.draw();
            next();
            return not === null;
        },
        of: (app) => (!mine() ? undefined : under.includes(app) ? "adding" : refused.has(app) ? "not-added" : undefined),
        underWay: () => (mine() ? [...under] : []),
        check() {
            mine();
            if (!stale) return;
            stale = false;
            deps.draw();
        },
        looked() {
            mine();
            for (const app of refused.keys()) refused.set(app, true);
        },
        away() {
            mine();
            const seen = [...refused].filter(([, saw]) => saw).map(([app]) => app);
            for (const app of seen) refused.delete(app);
            return seen.length > 0;
        },
        has(theirs) {
            mine();
            for (const app of [...refused.keys()]) if (theirs(app)) refused.delete(app);
        },
        clear,
    };
};

// ---------------------------------------------------------------------------------------------------------
// THE ROW'S PARTS.

type El = <K extends keyof HTMLElementTagNameMap>(tag: K, attrs?: Record<string, string>, ...kids: (Node | string)[]) => HTMLElementTagNameMap[K];

/** A row of the store's list names its app with this attribute (main.ts `storeRow`). */
export const STORE_ROW = "data-store-app";
/**
 * THE WORDS A ROW'S PRESS RESTS ON: "Add"; "Open", beside an app the account has; "View", where the list cannot add
 * itself. THEY ARE WRITTEN HERE AND NOWHERE ELSE: `rowPress` shows one of them, and lays them all in every press.
 */
export const PRESS_WORDS = { add: "Add", open: "Open", view: "View" };
/** What a row says of an add that was refused. (An add under way has no word: `addingLabel` is what its press is called.) */
export const NOT_ADDED = "Not added";
/** What the press of an add under way is called, for an app called `name`. */
export const addingLabel = (name: string): string => `Adding ${name}`;
/** The id of the words "Not added" in the row of `app` (an app's account is letters, digits and dashes). */
export const notAddedId = (app: string): string => `not-added-${app}`;
/** The app's page in the store, as a link of the dock's: its address, and the app and the path the dock's own press on a link reads. */
export type StorePage = { href: string; app: string; path: string };

/**
 * A PRESS OF A ROW of the store's list: a link or a button with `attrs`, which shows one of the words a press rests
 * on, or THE RING of an add under way ("ring").
 * EVERY PRESS HOLDS EVERY WORD A PRESS RESTS ON, whatever it shows (`.press-words`): unseen, of no height, kept from
 * a screen reader, one word under the other. dock.css draws them from what is named here, and writes no word itself.
 * So a press is as wide as the widest of them through "Add", the ring, "Open" and "View", and a word changed or added
 * in `PRESS_WORDS` is held by every press: none can be forgotten. (They are held as what the holder names, not as
 * words of the press: what a press reads, to the page and to whoever reads the page, is the word it shows.)
 */
export const rowPress = <K extends "a" | "button">(el: El, tag: K, attrs: Record<string, string>, shows: keyof typeof PRESS_WORDS | "ring"): HTMLElementTagNameMap[K] =>
    el(tag, attrs, shows === "ring" ? el("span", { class: "add-ring", "aria-hidden": "true" }) : PRESS_WORDS[shows], el("span", { class: "press-words", "aria-hidden": "true", "data-words": Object.values(PRESS_WORDS).join("\n") }));

/**
 * WHAT THE ROW OF AN APP THE ACCOUNT DOES NOT HAVE ENDS WITH (`parts`), what the row itself says (`row`: its
 * attributes), and what stands after the app's name (`said`: handed to `nameLine`).
 *   nothing under way   "Add"
 *   under way           THE RING where the word was, in the same press, which is off (pressed again it would do
 *                       nothing; it keeps the keyboard, so that the next row is one Tab away) and is called "Adding"
 *                       and the app's name; and THE LINE, a drawing only: it has no role and no name, so that the add
 *                       is said once to a screen reader, by the press. The row says it is busy.
 *   refused             "Add" again, and after the app's name "Not added", by which the press is described.
 * `view`: THE LIST CANNOT ADD ITSELF (a role is in use, `Adds.can`): where "Add" would stand, "View" does, a link to
 * the app's page in the store. An add that is still under way is said as ever.
 *
 * THE ROW ENDS WITH ONE PRESS, whatever is said, and the line (which lies along the row's edge and takes no room):
 * the press has one box through "Add", "Open", "View" and the ring (`rowPress` lays those words in it, and the ring
 * is no bigger than a word), so the row's words keep the room they have. "Not added" is not put beside the press,
 * where it would take that room and wrap the words onto another line.
 */
export const addParts = (el: El, app: string, name: string, state: AddState | undefined, view?: StorePage): { row: Record<string, string>; said: Node[]; parts: Node[] } => {
    const adding = state === "adding";
    const not = state === "not-added";
    const described: Record<string, string> = not ? { "aria-describedby": notAddedId(app) } : {};
    return {
        row: adding ? { "aria-busy": "true", "data-adding": "" } : {},
        said: not ? [el("span", { class: "add-not", id: notAddedId(app) }, NOT_ADDED)] : [],
        parts: [
            view && !adding
                ? rowPress(el, "a", { class: "app-open", href: view.href, "data-open": view.app, "data-path": view.path, "aria-label": `View ${name}`, ...described }, "view")
                : rowPress(el, "button", { class: "app-open app-add", type: "button", "data-add": app, ...(adding ? { "aria-disabled": "true", "aria-label": addingLabel(name) } : { "aria-label": `Add ${name} to your apps` }), ...described }, adding ? "ring" : "add"),
            ...(adding ? [el("span", { class: "add-bar", "aria-hidden": "true" }, el("i"))] : []),
        ],
    };
};

/**
 * THE LINE OF THE APP'S NAME in a row of the store's list: the name, and after it what is said of an add that was
 * refused (`addParts`: `said`). It is one line: a name too long for what is left of it is cut short, never wrapped.
 */
export const nameLine = (el: El, name: string, said: Node[] = []): Node => el("span", { class: "app-named" }, el("b", {}, name), ...said);

/** The little of a list's element that is used. */
type ListLike = { contains(node: unknown): boolean; querySelectorAll(selector: string): ArrayLike<unknown> };

/** How long the line of an add under way takes to cross its row once (dock.css `.add-bar i` has the same time). */
export const ADD_BAR_MS = 1400;
/**
 * THE LINES MOVE IN STEP, AND GO ON WHERE THEY WERE. Every draw makes the rows again, and a line made again would start
 * from the left: with several adds under way, each answer would make every line jump back. So each line is told how
 * far into its crossing the clock is (`now`, in milliseconds).
 */
export const barsInStep = (list: Pick<ListLike, "querySelectorAll">, now: number): void => {
    const into = `-${Math.round(now % ADD_BAR_MS)}ms`;
    for (const line of Array.from(list.querySelectorAll(".add-bar i") as ArrayLike<{ style: { animationDelay: string } }>)) line.style.animationDelay = into;
};

// ---------------------------------------------------------------------------------------------------------
// THE KEYBOARD STAYS WHERE IT WAS when the list is put anew (every draw makes its rows again): on the same row's press
// ("Add", the ring of its add, then "Open"), or on its words.
type RowLike = { getAttribute(name: string): string | null; querySelector(selector: string): unknown };
type Focusable = { focus(options?: { preventScroll?: boolean }): void; closest?(selector: string): unknown; matches?(selector: string): boolean };

/** A row's press, and its words. */
const PRESS = "[data-add], .app-open";
const WORDS = ".store-about";

/** Where the keyboard is in `list`: the app of the row, and whether it is on the row's press (else on its words). Undefined: it is not in a row of the list. */
export const focusAt = (list: ListLike, active: unknown): { app: string; press: boolean } | undefined => {
    const on = active as Focusable | null;
    if (!on || !list.contains(on) || !on.closest || !on.matches) return undefined;
    const row = on.closest(`[${STORE_ROW}]`) as RowLike | null;
    const app = row?.getAttribute(STORE_ROW);
    return row && app ? { app, press: on.matches(PRESS) } : undefined;
};
/** The keyboard is put back where `at` says, in the rows `list` holds now. A row that is gone: nothing. */
export const focusBack = (list: ListLike, at: { app: string; press: boolean } | undefined): void => {
    if (!at) return;
    const row = Array.from(list.querySelectorAll(`[${STORE_ROW}]`) as ArrayLike<RowLike>).find((one) => one.getAttribute(STORE_ROW) === at.app);
    const to = (row?.querySelector(at.press ? PRESS : WORDS) ?? row?.querySelector(WORDS)) as Focusable | null | undefined;
    to?.focus({ preventScroll: true });
};
