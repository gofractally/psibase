// Putting a freshly read first page of history in front of what is
// already shown, without reading the later pages again.

/**
 * A page of a list read newest first. A page may say more of itself (the
 * block it was read at), which is kept.
 */
type Page = { items: { cursor: string }[]; next: string };
type Pages<P> = { pages: P[]; pageParams: string[] };

export function mergeHead<P extends Page>(
    old: Pages<P> | undefined,
    fresh: P,
): Pages<P> {
    if (!old || old.pages.length === 0) {
        return { pages: [fresh], pageParams: [""] };
    }
    const known = new Set(
        old.pages.flatMap((page) => page.items.map((item) => item.cursor)),
    );
    const added = fresh.items.filter((item) => !known.has(item.cursor));
    if (added.length === 0) return old;
    // A whole page of entries nobody has seen, and more behind it: what is
    // shown no longer joins up with the newest, so it starts over.
    if (added.length === fresh.items.length && fresh.next !== "") {
        return { pages: [fresh], pageParams: [""] };
    }
    const [first, ...rest] = old.pages;
    return {
        // What the fresh page says of itself, with the entries joined and
        // the older page's way on to what follows it.
        pages: [
            { ...fresh, items: [...added, ...first.items], next: first.next },
            ...rest,
        ],
        pageParams: old.pageParams,
    };
}

type ActivityState = {
    /** The block the view was read at by a query. */
    since: number;
    /** Movements naming the user that the view has taken since then. */
    moves: number;
};

/**
 * Whether history has moved between two wallets of one user: the view
 * took a movement that names them (each is an entry in their history,
 * whether or not it changed anything the wallet shows: funds moved between
 * two holdings of one trustee change no figure), or the view was read
 * anew, after which anything may have happened in between. What the user
 * chose to do with a token (accept, ask, refuse) is a setting, not
 * history, and is not counted.
 *
 * (It used to be inferred from what the wallet shows having changed,
 * which missed every movement that left those figures equal.)
 */
export function activityChanged(a: ActivityState, b: ActivityState): boolean {
    return a.since !== b.since || a.moves !== b.moves;
}

/**
 * Reads a list until its answer is as of `block`: `read` reads once and
 * says which block its answer was read at (`undefined`: there was nothing
 * to read), and this reads again, after each of `waits` in turn, while
 * that is before `block`. `current` says whether this is still the newest
 * attempt (a later one takes over). Returns how many reads it made.
 *
 * What it is for: an event of block N reaches a page while N is still
 * being built, and what a query answers includes N once N is the head. So
 * a read made because of the event is usually a block short, and is known
 * to be, since the answer says which block it was read at.
 */
export async function readUntilAt(
    read: () => Promise<number | undefined>,
    block: number,
    current: () => boolean,
    waits: readonly number[],
    sleep: (ms: number) => Promise<void> = (ms) =>
        new Promise((resolve) => setTimeout(resolve, ms)),
): Promise<number> {
    let reads = 0;
    for (const wait of [0, ...waits]) {
        if (wait) await sleep(wait);
        if (!current()) return reads;
        reads++;
        const at = await read();
        if (at === undefined || at >= block) return reads;
    }
    return reads;
}
