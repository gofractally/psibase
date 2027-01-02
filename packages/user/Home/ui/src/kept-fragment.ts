// THE PRIVATE PART OF A LINK STAYS IN THIS TAB. An address of the dock's may end in a fragment
// (`/@forum/c/x#<an invitation's secret>`): a browser never sends a fragment to a server. When the dock sends the tab
// away and expects it back at the same place (sign-in, sign-up, switching the account, "Account & keys"), the place
// goes in the other page's ADDRESS, which IS sent. So the place is given WITHOUT its fragment, and the fragment is
// kept here, on the dock's own origin, until the tab is back:
//
//   - under the EXACT place it belongs to (path and query), and given back only at that place;
//   - for TEN MINUTES;
//   - ONCE: taking it removes it;
//   - AS THE PLACE'S PAGE HAS IT NOW (`fragmentNow`), whether that page is in front or not: at the kept place, a
//     fragment the page takes out of its own address is taken out here too, and another it puts there is the one
//     kept. That is how an app takes back a fragment it has used: it is not given back from here at a later load of
//     the place. The place stays kept, within the bounds below and unless the storage refuses the write (then
//     nothing is kept), and its ten minutes are not started again;
//   - ONE record at most, of bounded size (a longer fragment is not kept: the place then opens without it);
//   - never in a request: nothing here builds an address or sends anything.
//
// THE PLACE ITSELF IS KEPT TOO, fragment or none (`keptPlaceOf`): somebody NEW who was on their way there and comes
// back with an account they just made, by an invitation that knows nothing of where they were going, is taken there
// (main.ts, the welcome's arrival). The same record, the same bounds.
//
// Nothing here touches the page: the storage is handed in, so that it is tested without a browser.

/**
 * Where the one record is kept. NOT FILED BY NETWORK (by-network.ts): it holds a place of this tab's own address and
 * a fragment for it (the one the address had when the place was kept, or the one a page said at that place since),
 * nothing of an account; it is given back only at that exact place, in this tab, within ten minutes; and it must be
 * read BEFORE anything reads the address, which is before the chain's id is in.
 */
export const FRAGMENT_KEY = "psibase-home-fragment";
/** How long it is kept. */
export const FRAGMENT_MS = 10 * 60 * 1000;
/** The most of a fragment (with its `#`) and of a place that is kept. */
export const MAX_FRAGMENT = 2048;
export const MAX_PLACE = 2048;

/** What is needed of a storage. */
export type Keeper = Pick<Storage, "getItem" | "setItem" | "removeItem">;

type Kept = { place: string; fragment: string; at: number };

/** A place as the dock's address has it (`<path>?<query>#<fragment>`): the part that may go in a request, and the fragment (with its `#`; "": none). */
export const withoutFragment = (here: string): { place: string; fragment: string } => {
    const at = here.indexOf("#");
    return at < 0 ? { place: here, fragment: "" } : { place: here.slice(0, at), fragment: here.slice(at) };
};

const read = (keeper: Keeper): Kept | undefined => {
    try {
        const kept = JSON.parse(keeper.getItem(FRAGMENT_KEY) ?? "null") as Partial<Kept> | null;
        if (!kept || typeof kept.place !== "string" || typeof kept.fragment !== "string" || typeof kept.at !== "number") return undefined;
        if (kept.fragment !== "" && (!kept.fragment.startsWith("#") || kept.fragment.length < 2)) return undefined;
        if (kept.fragment.length > MAX_FRAGMENT || kept.place.length > MAX_PLACE || kept.place.includes("#")) return undefined;
        return { place: kept.place, fragment: kept.fragment, at: kept.at };
    } catch {
        return undefined;
    }
};

const drop = (keeper: Keeper) => {
    try {
        keeper.removeItem(FRAGMENT_KEY);
    } catch {
        // No such storage: nothing was kept.
    }
};

/** What is kept for an address: its place, and its fragment (a bare `#` is none). */
const keptFor = (here: string): { place: string; fragment: string } => {
    const split = withoutFragment(here);
    return { place: split.place, fragment: split.fragment.length < 2 ? "" : split.fragment };
};

/**
 * THE PLACE TO GIVE A PAGE THE TAB IS SENT TO: `here` without its fragment. The place and its fragment (a bare `#`
 * is none) are kept for the way back, in the room of whatever was kept before. One too long is not kept.
 */
export const placeForRound = (keeper: Keeper | undefined, here: string, now: number): string => {
    const { place, fragment } = keptFor(here);
    if (!keeper) return place;
    drop(keeper);
    if (fragment.length > MAX_FRAGMENT || place.length > MAX_PLACE) return place;
    try {
        keeper.setItem(FRAGMENT_KEY, JSON.stringify({ place, fragment, at: now } satisfies Kept));
    } catch {
        // No room, or no such storage: the place opens without its fragment.
    }
    return place;
};

/**
 * THE TAB IS AT `place` (path and query, no fragment): the fragment kept for exactly that place, ONCE, or "". What
 * is kept for another place stays for that place; what is older than ten minutes, or not a record, is removed.
 */
export const takeFragment = (keeper: Keeper | undefined, place: string, now: number): string => {
    if (!keeper) return "";
    let raw: string | null;
    try {
        raw = keeper.getItem(FRAGMENT_KEY);
    } catch {
        return "";
    }
    if (raw === null) return "";
    const kept = read(keeper);
    if (!kept || now - kept.at > FRAGMENT_MS || now < kept.at) return drop(keeper), "";
    if (kept.place !== place) return "";
    drop(keeper);
    return kept.fragment;
};

/**
 * THE PLACE THE TAB WAS LAST SENT AWAY FROM, if that was within ten minutes: read, NOT taken (its fragment is taken
 * by `takeFragment`, at that place). What is older, or not a record, is removed.
 */
export const keptPlaceOf = (keeper: Keeper | undefined, now: number): string | undefined => {
    if (!keeper) return undefined;
    try {
        if (keeper.getItem(FRAGMENT_KEY) === null) return undefined;
    } catch {
        return undefined;
    }
    const kept = read(keeper);
    if (!kept || now - kept.at > FRAGMENT_MS || now < kept.at) return drop(keeper), undefined;
    return kept.place;
};

/**
 * A PAGE SAID ITS ADDRESS, IN FRONT OR NOT (`here`: the dock's address for it: path, query, and a fragment or none).
 * AT THE KEPT PLACE THE KEPT FRAGMENT IS THE ONE THAT ADDRESS HAS NOW: an app takes a fragment it has used out of its
 * own address, and it is then not given back from here at a later load of the place. Said with the kept fragment (a
 * bare `#` is none), nothing is written. Said with another, or with none, the record becomes what `placeForRound`
 * keeps for that address (the place with that fragment or with none; for a fragment too long to keep, or where the
 * storage refuses the write, nothing), WITH THE TIME IT HAD: what a page says does not start the ten minutes again.
 * Said at another place, the record stays as it is, for its place. What is older than ten minutes, from a later
 * time, or not a record, is removed. A storage that refuses to be read is left as it is.
 */
export const fragmentNow = (keeper: Keeper | undefined, here: string, now: number): void => {
    if (!keeper) return;
    try {
        if (keeper.getItem(FRAGMENT_KEY) === null) return;
    } catch {
        return;
    }
    const kept = read(keeper);
    if (!kept || now - kept.at > FRAGMENT_MS || now < kept.at) return drop(keeper);
    const said = keptFor(here);
    if (said.place !== kept.place || said.fragment === kept.fragment) return;
    placeForRound(keeper, here, kept.at);
};

/** The person signed out, or the kept place is no longer wanted: nothing is kept. */
export const forgetFragment = (keeper: Keeper | undefined) => void (keeper && drop(keeper));
