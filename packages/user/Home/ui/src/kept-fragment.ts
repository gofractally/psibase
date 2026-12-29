// THE PRIVATE PART OF A LINK STAYS IN THIS TAB. An address of the dock's may end in a fragment
// (`/@forum/c/x#<an invitation's secret>`): a browser never sends a fragment to a server. When the dock sends the tab
// away and expects it back at the same place (sign-in, sign-up, switching the account, "Account & keys"), the place
// goes in the other page's ADDRESS, which IS sent. So the place is given WITHOUT its fragment, and the fragment is
// kept here, on the dock's own origin, until the tab is back:
//
//   - under the EXACT place it belongs to (path and query), and given back only at that place;
//   - for TEN MINUTES;
//   - ONCE: taking it removes it;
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
 * the fragment that address came with, nothing of an account; it is given back only at that exact place, in this
 * tab, within ten minutes; and it must be read BEFORE anything reads the address, which is before the chain's id is in.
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

/**
 * THE PLACE TO GIVE A PAGE THE TAB IS SENT TO: `here` without its fragment. The place and its fragment (a bare `#`
 * is none) are kept for the way back, in the room of whatever was kept before. One too long is not kept.
 */
export const placeForRound = (keeper: Keeper | undefined, here: string, now: number): string => {
    const split = withoutFragment(here);
    const place = split.place;
    const fragment = split.fragment.length < 2 ? "" : split.fragment;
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

/** The person signed out, or the kept place is no longer wanted: nothing is kept. */
export const forgetFragment = (keeper: Keeper | undefined) => void (keeper && drop(keeper));
