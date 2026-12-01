// Putting a freshly read first page of history in front of what is
// already shown, without reading the later pages again.

type Page<T> = { items: T[]; next: string };
type Pages<T> = { pages: Page<T>[]; pageParams: string[] };

export function mergeHead<T extends { cursor: string }>(
    old: Pages<T> | undefined,
    fresh: Page<T>,
): Pages<T> {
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
        pages: [{ ...first, items: [...added, ...first.items] }, ...rest],
        pageParams: old.pageParams,
    };
}

type ActivityState = {
    balances: {
        tokenId: number;
        amount: string;
        heldForMe: string;
        heldForOthers: string;
    }[];
    pending: unknown;
    heldForMe: unknown;
};

/**
 * Whether two wallets differ in anything history records: balances,
 * transfers waiting to be accepted, amounts held. What the user chose to
 * do with a token (accept, ask, refuse) is a setting, not history.
 */
export function activityChanged(
    a: ActivityState,
    b: ActivityState,
): boolean {
    const key = (w: ActivityState) =>
        JSON.stringify([
            w.balances.map((x) => [
                x.tokenId,
                x.amount,
                x.heldForMe,
                x.heldForOthers,
            ]),
            w.pending,
            w.heldForMe,
        ]);
    return key(a) !== key(b);
}

/**
 * Reads a list that is behind its source until it has caught up: once
 * for each entry of `waits`, after waiting that many milliseconds, until
 * a read that gains nothing follows one that gained. `read` says whether
 * it gained anything; `current` says whether this is still the newest
 * attempt (a later one takes over). Returns how many reads it made.
 *
 * One read that gains is not the end: what it gained need not be the
 * newest (the events of a block come a transaction at a time, and the
 * history of each is stored a moment after its events are sent). Nor is
 * a read that gains nothing after one that gained, if it comes too soon:
 * the first may have gained an older entry while the newest is not stored
 * yet. So it is not called caught up before `settleAfterMs` have passed
 * since the first read, which is to be longer than the source takes to
 * store what it has announced.
 */
export async function readUntilSettled(
    read: () => Promise<boolean>,
    current: () => boolean,
    waits: readonly number[],
    sleep: (ms: number) => Promise<void> = (ms) =>
        new Promise((resolve) => setTimeout(resolve, ms)),
    settleAfterMs = 0,
): Promise<number> {
    let reads = 0;
    let gained = false;
    let waited = 0;
    for (const wait of waits) {
        if (wait) await sleep(wait);
        waited += wait;
        if (!current()) return reads;
        reads++;
        if (await read()) gained = true;
        else if (gained && waited >= settleAfterMs) return reads;
    }
    return reads;
}
