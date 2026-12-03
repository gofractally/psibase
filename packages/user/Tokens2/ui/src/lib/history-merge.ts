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
