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
