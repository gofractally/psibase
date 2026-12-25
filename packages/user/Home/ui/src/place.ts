// THE TAB'S ADDRESS AND ITS HISTORY: READ AND WRITTEN HERE, AND NOWHERE ELSE IN HOME'S PAGE.
//
// THE RULE (the owner, 2026-12-21): the address decides the view. Every view a person can be at has its own address,
// and loading that address shows that view; a person's move adds ONE entry to the tab's history, so that Back returns
// to where they were; only a correction of the same place takes the entry's address without adding one. That holds by
// construction only if the address is read in one way and the history is written in one way:
//
//   here(), at()      where the tab is: the address as text, and in its three parts for desk.ts `parse`
//   carried()         what this entry of the history carries (below)
//   moved(url)        A PERSON'S MOVE: one new entry. Nothing where the tab is at `url` already.
//   corrected(url)    THE SAME PLACE under another address (the canonical path, a redirect, a page that tidied its own
//                     address): this entry's address, and no new entry
//   followed(url)     AN APP'S PAGE SAID ITS PLACE (the library's "pushed" and "route"; the dock loaded what the page
//                     asked for): an entry or a correction as the page's word was, WITHIN A BUDGET (below). A move
//                     to the address the tab is at already is no entry.
//   back()            the browser's own Back, for a row of the dock that is one
//   stepped(heard)    the browser's Back or Forward came to another entry: `heard` reads the address again
//   leave(href)       the whole tab goes to another document (sign-in, a page that is never framed)
//
// eslint.config.mjs of this package refuses `history.pushState`, `history.replaceState`, `history.back`,
// `history.state` and the address's parts anywhere else in the page's sources.
//
// WHAT AN ENTRY CARRIES is small and the dock's own: `load` and `n`, which frame of an app the entry was made with and
// the number of the place in that frame's own memory (common-lib dock.ts, "The tab's history is the dock's"), and
// `settingsList`, that the entry before is the list of Settings on a phone. NOTHING OF A PAGE'S OWN is ever put in.
//
// A BROWSER REFUSES TOO MANY WRITES OF THE HISTORY IN A SHORT TIME, and counts corrections with new entries (WebKit
// throws after a hundred, and counts the writes of EVERY frame of the tab together; Chromium drops them without a
// word after two hundred in ten seconds, each frame counted by itself). A page that floods must not break the dock:
//   - every write is in a `try`, and a new entry that was refused is tried as a correction;
//   - A WRITE THE BROWSER REFUSED IS OWED: it is tried again every `RETRY_MS`, `RETRIES` times at most, so that the
//     address comes to say what is in front as soon as the browser allows. ONE TIMER, WHICH IS THERE ONLY WHILE
//     SOMETHING IS OWED: it ends when the browser takes the write, when the place changes again (the newer place
//     wins), or when the tries are used up; with nothing owed nothing runs;
//   - WHAT IS WRITTEN FOR APPS' PAGES HAS A BUDGET OF ITS OWN (`PAGE_WRITES` in `WINDOW_MS`), well below what a
//     browser allows, so that the dock never spends on a page's moves what it needs for the person's own. A page
//     over its budget loses only ITS OWN entries: what it said beyond the budget is owed, and the last of it is
//     written, as a correction of the entry the tab is at, when the budget allows again. THE DOCK'S OWN WRITES (an
//     app brought forward, the home screen, Settings) are never held back by a page's budget.
// NOTHING IS OWED FOR A PLACE THE PERSON LEFT: any later write, and the browser's Back or Forward, lets it go.
//
// WHAT THIS CANNOT DO: in a browser that counts the whole tab together (WebKit), a page can use up the tab's writes by
// writing its own frame's history directly; the dock's own move is then refused until the browser's window is over.
// The view changes at once all the same, and the address follows when the browser takes the write.

/** What the dock's own entry of the history carries. */
export interface Carries {
    /** Which frame of the app this entry was made with: the dock's own name for it, made anew with each frame. */
    load?: string;
    /** The number of this place in that frame's own memory (common-lib dock.ts). */
    n?: number;
    /** On a phone: the entry before this one is the list of Settings. */
    settingsList?: boolean;
}
/** The address in its three parts, as desk.ts `parse` reads it. */
export interface At {
    pathname: string;
    search: string;
    hash: string;
}

/** How many writes of the history are made for apps' pages in `WINDOW_MS`. */
export const PAGE_WRITES = 60;
export const WINDOW_MS = 30_000;
/** How long after the browser refused a write it is tried again, and how many times at most (a minute: a browser's own window is ten to thirty seconds). */
export const RETRY_MS = 1000;
export const RETRIES = 60;

/** What of a window this file uses (a test hands in its own). */
export interface PlaceWindow {
    location: At & { assign(href: string): void };
    history: { state: unknown; pushState(state: unknown, unused: string, url: string): void; replaceState(state: unknown, unused: string, url: string): void; back(): void };
    addEventListener(type: "popstate", heard: () => void): void;
    setTimeout(work: () => void, ms: number): unknown;
    clearTimeout(timer: never): void;
}

const sameCarries = (a: Carries | null, b: Carries | null) => (a?.load ?? "") === (b?.load ?? "") && (a?.n ?? -1) === (b?.n ?? -1) && !!a?.settingsList === !!b?.settingsList;

export const placeOn = (win: PlaceWindow, now: () => number = () => Date.now()) => {
    const here = () => `${win.location.pathname}${win.location.search}${win.location.hash}`;
    const carried = (): Carries => {
        const state = win.history.state as Carries | null;
        return state && typeof state === "object" ? state : {};
    };
    /** When each write for an app's page was made, within the last `WINDOW_MS`. */
    const spent: number[] = [];
    /** What the address is still to say (the header): written when its time comes, let go by `settled`. */
    let owed: { url: string; carries: Carries | null; adds: boolean; page: boolean; tries: number } | undefined;
    let timer: unknown;
    const settled = () => {
        owed = undefined;
        if (timer !== undefined) win.clearTimeout(timer as never);
        timer = undefined;
    };
    const owe = (what: NonNullable<typeof owed>, ms: number) => {
        settled();
        owed = what;
        timer = win.setTimeout(() => {
            const due = owed;
            settled();
            if (!due) return;
            if (due.page) followed(due.url, due.carries, false);
            else write(due.url, due.carries, due.adds, due.tries);
        }, ms);
    };
    /**
     * ONE WRITE: a new entry (`adds`) or this entry's address, with what it carries. A new entry the browser refuses is
     * tried as a correction; what the browser refuses altogether is owed (`tries`: how often it was tried before).
     * Whether an entry was added.
     */
    const write = (url: string, carries: Carries | null, adds: boolean, tries = 0): boolean => {
        // (A correction that changes nothing is not written: it would count with the browser all the same.)
        if (!adds && url === here() && sameCarries(carries, carried())) return false;
        const before = here();
        for (const entry of adds ? [true, false] : [false]) {
            try {
                if (entry) win.history.pushState(carries, "", url);
                else win.history.replaceState(carries, "", url);
            } catch {
                // Refused, as WebKit says it: the next way, or owed.
                continue;
            }
            // (A browser that drops a write without a word leaves the address as it was.)
            if (here() === url && (url !== before || sameCarries(carries, carried()))) return entry;
        }
        if (tries < RETRIES) owe({ url, carries, adds, page: false, tries: tries + 1 }, RETRY_MS);
        return false;
    };
    const followed = (url: string, carries: Carries | null, adds: boolean): void => {
        const t = now();
        while (spent.length && t - (spent[0] ?? 0) >= WINDOW_MS) spent.shift();
        if (!adds && url === here() && sameCarries(carries, carried())) return settled();
        // OVER THE BUDGET: owed, as a correction, and written when the oldest write is old enough.
        if (spent.length >= PAGE_WRITES) return owe({ url, carries, adds: false, page: true, tries: 0 }, (spent[0] ?? t) + WINDOW_MS - t);
        settled();
        spent.push(t);
        // (A PAGE'S MOVE TO THE ADDRESS THE TAB IS AT IS NO NEW ENTRY: the entry takes what the page says it carries.
        // A page that is told its place, by Back or by the dock's own entry for it, and goes there by its own "go
        // to", pushes that very address, in the same turn or a moment later: one place, one entry.)
        write(url, carries, adds && url !== here());
    };

    return {
        here,
        at: (): At => ({ pathname: win.location.pathname, search: win.location.search, hash: win.location.hash }),
        carried,
        /** A PERSON'S MOVE to `url`: one new entry, which carries `carries`. Nothing where the tab is there already. Whether an entry was added. */
        moved: (url: string, carries: Carries | null = null): boolean => {
            settled();
            return url !== here() && write(url, carries, true);
        },
        /** THE SAME PLACE under `url`: this entry's address, and no new entry. It carries what it carried, unless `carries` says otherwise. */
        corrected: (url: string, carries: Carries | null = win.history.state as Carries | null): void => {
            settled();
            write(url, carries, false);
        },
        followed,
        back: () => win.history.back(),
        /** The browser's Back or Forward came to another entry: nothing is owed for the one that was left. */
        stepped: (heard: () => void) =>
            win.addEventListener("popstate", () => {
                settled();
                heard();
            }),
        leave: (href: string) => win.location.assign(href),
    };
};

export type Place = ReturnType<typeof placeOn>;

/** THE PAGE'S OWN, which every file of the page uses. (Where a test reads this file there is no window: it makes its own with `placeOn`.) */
export const place: Place = typeof window === "undefined" ? (undefined as never) : placeOn(window);
