// THE HOSTS A FRAME IS ON: one for each (user, told) a page of the frame is entered as, AND NO OTHER.
//
// A change of the account in front (person to role, role to role, back to the person, sign-out) is a change of
// host: every plugin is started anew for the account now in front, and what ran for the one before ENDS. So a host
// is kept here exactly as long as a page of this frame is on it. When its last page leaves (it was closed, or it
// follows another account), the entry is deleted and the host is let go (`release`: for a shared worker the frame
// says `bye`, its port is closed and its lock given up, so the worker, with every plugin instance it started, ends
// once every frame has left it so: remote.ts). Entering that account again later is a new start of its plugins;
// what they saved is in their store, not in memory.
//
// It is kept apart from frame.ts so that it can be held to that rule without a browser (host-set.test.ts).

export type HostSet<H, P> = {
    /**
     * `page` is on the host of `key` from now on (and on no other: it leaves the one it was on). The host is made
     * if the frame has none for `key`. A host that could not be made is nobody's: the page is on none.
     */
    enter(key: string, page: P, make: () => Promise<H>): Promise<H>;
    /** `page` is on no host any more. A host left by its last page is forgotten and let go. */
    leave(page: P): void;
    /** The key of the host `page` is on; undefined: none. */
    keyOf(page: P): string | undefined;
    /** The keys of the hosts kept now. */
    keys(): string[];
};

/**
 * ONE PAGE FOR EACH HOST the pages are on: the first found of each. A page that is on no host (it is being entered)
 * is nobody's. For what a frame says once to a host, whichever of its pages it concerns (frame.ts: the window came
 * to the front).
 */
export const onePageEach = <P extends { host?: unknown }>(pages: Iterable<P>): P[] => {
    const hosts = new Set<unknown>();
    const firsts: P[] = [];
    for (const page of pages) {
        if (!page.host || hosts.has(page.host)) continue;
        hosts.add(page.host);
        firsts.push(page);
    }
    return firsts;
};

export const hostSet = <H, P>(release: (host: H) => void): HostSet<H, P> => {
    const hosts = new Map<string, { made: Promise<H>; pages: Set<P> }>();
    const on = new Map<P, string>();
    const leave = (page: P) => {
        const key = on.get(page);
        if (key === undefined) return;
        on.delete(page);
        const entry = hosts.get(key);
        if (!entry) return;
        entry.pages.delete(page);
        if (entry.pages.size > 0) return;
        hosts.delete(key);
        void entry.made.then(release, () => undefined);
    };
    return {
        enter(key, page, make) {
            if (on.get(page) !== key) leave(page);
            let entry = hosts.get(key);
            if (!entry) hosts.set(key, (entry = { made: make(), pages: new Set() }));
            entry.pages.add(page);
            on.set(page, key);
            const mine = entry;
            // (A host that could not be made is not kept: the next page that asks has it made again.)
            mine.made.catch(() => {
                if (hosts.get(key) === mine) hosts.delete(key);
                for (const one of mine.pages) if (on.get(one) === key) on.delete(one);
            });
            return mine.made;
        },
        leave,
        keyOf: (page) => on.get(page),
        keys: () => [...hosts.keys()],
    };
};
