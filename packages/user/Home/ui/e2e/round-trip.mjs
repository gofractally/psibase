// THE ROUND TRIP OF A VIEW THAT HAS AN ADDRESS, for any page's browser check (nothing here knows Home, or any app).
//
// THE RULE IT HOLDS A PAGE TO: every view a person can be at has its own address, and nothing but the address (and
// the data) picks the view. So, for a view a person opens by a press:
//
//   the press     the tab's address is the view's own, and the view is what is in front
//   a reload      the same address, loaded by itself, shows the same view
//   Back          the place the person came from: its address, and its view in front (ONE entry was made by the
//                 press: with none the tab would be a place further back, with two it would not have moved)
//   Forward       the view again, at its address
//
// A PLACE is `{ address, what, shown }`: the address as the tab has it (path, query and fragment), a few words for
// what a person sees there, and `shown()`, which answers whether that is what is in front NOW. What "in front" means
// is the caller's to say, from what the page draws; this file reads only the tab's address.
//
//   const trip = roundTrips({ page, check, need });
//   await trip.round("the wallet's icon", { from: home, to: wallet, open: () => page.click("#wallet") });
//
// `check(ok, words)` counts a check and says it; `need(ok, words)` is for what the walk only stands on. Both are the
// caller's, so that the lines read as the caller's other lines do. EACH CHECK'S WORDS BEGIN WITH THE NAME GIVEN, AND NO
// TWO CHECKS OF ONE ROUND HAVE THE SAME WORDS: a planted fault can be held against each.
//
// NO FIXED TIME IS WAITED. A place is asked for again and again until the tab is there, or `wait` is over. It is then
// asked for ONCE MORE AFTER THE PAGE HAS DRAWN TWICE: a tab that was at the place and is sent on by itself (Back that
// bounces forward again) is not at the place.
//
// `round` leaves the tab at `to`. The smaller steps (`at`, `back`, `forward`, `reload`) are there for a walk that
// goes further than one press (a place inside a place, Back twice, Forward twice); `reaches(place)` answers the same
// as `at` and counts no check, for a step the walk only stands on.

/** The tab's address as a person reads it without the host: path, query and fragment. */
export const addressOf = (page) => {
    const at = new URL(page.url());
    return `${at.pathname}${at.search}${at.hash}`;
};

/** Asks `got()` again and again until it answers something or `ms` are over. No fixed time is waited. */
export const until = async (got, ms = 15000) => {
    const end = Date.now() + ms;
    for (;;) {
        const now = await Promise.resolve()
            .then(got)
            .catch(() => undefined);
        if (now) return now;
        if (Date.now() > end) return undefined;
        await new Promise((go) => setTimeout(go, 20));
    }
};

/** `page`: a Playwright page. `check`, `need`: the caller's. `wait`: how long a place may take to be in front. */
export const roundTrips = ({ page, check, need, wait = 15000 }) => {
    const isAt = async (place) => addressOf(page) === place.address && !!(await place.shown());
    /** Whether the tab is at `place` with `place` in front, and still is when the page has drawn twice more. Says what it found where it is not. */
    const arrived = async (place) => {
        const there = await until(() => isAt(place), wait);
        if (there) await page.evaluate(() => new Promise((drawn) => requestAnimationFrame(() => requestAnimationFrame(drawn)))).catch(() => {});
        const ok = !!there && (await isAt(place).catch(() => false));
        if (ok) return { ok, found: "" };
        const shown = await Promise.resolve()
            .then(() => place.shown())
            .catch(() => false);
        return { ok, found: `the address is ${addressOf(page)}; ${place.what} ${shown ? "is" : "is NOT"} in front${there ? "; the tab was there, and did not stay" : ""}` };
    };
    const at = async (words, place) => {
        const got = await arrived(place);
        return check(got.ok, `${words}: the address is ${place.address}, and ${place.what} is in front${got.ok ? "" : ` (${got.found})`}`);
    };
    /**
     * The browser's own Back, Forward and reload. (Back and Forward are not awaited as a load: a move within one document
     * loads nothing. Where one does take the tab to another document, the asking itself may end unanswered: what the
     * tab shows then is the next check's to say.)
     */
    const back = () => page.evaluate(() => void history.back()).catch(() => undefined);
    const forward = () => page.evaluate(() => void history.forward()).catch(() => undefined);
    const reload = () => page.reload({ waitUntil: "domcontentloaded" });
    return {
        at,
        /** Whether the tab comes to `place`, with `place` in front, and stays. NO CHECK: for what a walk only stands on (`need`). */
        reaches: async (place) => (await arrived(place)).ok,
        back,
        forward,
        reload,
        /**
         * ONE ROUND: from `from`, `open()` (the person's press), and the four things above. `reloads: false` leaves the
         * reload out (where a walk reloads at a later step of its own).
         */
        round: async (name, { from, to, open, reloads = true }) => {
            const start = await arrived(from);
            if (!need(start.ok, `${name}: the walk is not where this round starts, ${from.address} with ${from.what} in front (${start.found})`)) return false;
            await open();
            let ok = await at(`${name}, the press`, to);
            if (reloads) {
                await reload();
                ok = (await at(`${name}, loaded by itself (a reload)`, to)) && ok;
            }
            await back();
            ok = (await at(`${name}, then Back`, from)) && ok;
            await forward();
            ok = (await at(`${name}, then Forward`, to)) && ok;
            return ok;
        },
    };
};
