// Where this code runs, as far as storage goes (gofractally/psibase#2376,
// #2334 "keys in each app's partition").
//
// A browser may give this origin, when it is framed under another site's
// page, storage of its own for each top-level site (Safari does): then what
// the vault's own pages wrote is not what a frame finds. Nothing here asks
// which browser it is. The vault's own pages (opened as a tab or by a
// navigation) leave a MARK in the vault's storage; a frame that finds the
// mark is looking at the vault's own storage and works on it directly; a
// frame that does not is in a partition (or in a browser nobody has opened
// the vault's page in yet) and works from what it was given there.
//
// A TEST SWITCH makes a browser that shares storage behave as one that does
// not, so that both ways are tested in one browser: with the switch on, a
// FRAME of this origin keeps everything it stores under a name that has its
// top-level page's origin in it, so it finds nothing the vault's own pages
// or a frame under another site wrote. The switch is an entry in this
// origin's own localStorage (`SWITCH`): only this origin's code can set it,
// and in a browser that really partitions a frame does not see it (and
// needs no switch).

/** localStorage, this origin's: "1" makes frames keep their storage per top-level origin. For tests. */
export const SWITCH = "psibase-vault.test.partitioned";

/** What a worker is told of where its page is (a worker has no window to look at). */
export interface Place {
    /** This code's page is the top-level page: the vault's own. */
    own: boolean;
    /** A suffix for the names of what is stored: empty, or `@<top-level origin>` under the test switch. */
    suffix: string;
}

const look = (): Place => {
    const w = globalThis as unknown as { window?: Window; localStorage?: Storage };
    if (!w.window) return { own: false, suffix: "" }; // (a worker, until it is told: `setPlace`)
    const own = w.window.top === w.window;
    let on = false;
    try {
        on = w.window.localStorage.getItem(SWITCH) === "1";
    } catch {
        // No such storage here: no switch.
    }
    if (own || !on) return { own, suffix: "" };
    const above = w.window.location.ancestorOrigins;
    // The top-level page's origin: the last of the ancestors. Where the
    // browser does not say (it has no `ancestorOrigins`), the switch cannot
    // work, and a name nothing else uses keeps the frame apart from all.
    const top = above && above.length ? above[above.length - 1] : "unknown";
    return { own, suffix: `@${top}` };
};

let place: Place | undefined;

export const here = (): Place => (place ??= look());
/** For a worker: what its page found. */
export const setPlace = (given: Place) => {
    place = { own: given.own === true, suffix: typeof given.suffix === "string" ? given.suffix : "" };
};

/** The name a database of this origin is kept under here. */
export const dbName = (base: string) => base + here().suffix;
