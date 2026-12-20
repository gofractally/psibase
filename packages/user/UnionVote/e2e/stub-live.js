// DUMMY LIVE QUERIES for the pages' walk (pages-walk.mjs): what `/live.js` gives a page (`watch`, `check`), answered
// by the walk instead of the app's client plugin. Not shipped: the walk serves this file in the place of the site's
// own `/live.js`, which goes to the real plugin with prepared queries.
//
// IT PLAYS THE PLUGIN'S HOLDING, and nothing more:
//   - What was read is HELD, by query and variables. A watch is answered from what is held; what is not held is
//     read (the walk is asked, `/__walk/live`) when a query first selects it.
//   - `check` reads again everything held, and what an open query selects that is not held (its read failed), and
//     then answers every open query.
//   - `window.__membersChanged(account)` is the walk saying "the chain told the plugin that this union's members
//     changed". The chain tells a reader only of its own unions (the walk says whether: `/__walk/told`). If told,
//     everything held is read again and the open queries are answered, with nothing pressed. If not, nothing
//     happens. It answers whether the reader was told.
//   - `window.__motionSaid(account)` is the walk saying "the chain told the plugin of a motion of this union" (one
//     was opened, voted on or ended). It is told to the same readers. The real plugin brings what it holds up to
//     what was said and reads nothing; this stub, which holds only answers, asks the walk for them again ("told").
//     What a page is handed is the same. To somebody who is not told, nothing happens.
//   - NOTHING ELSE reads: no timer, no event of the window. To somebody who is not a member, another's vote is
//     seen after `check`.
//   - An answer that failed (`{ error }`) is handed to the open queries and is NOT kept: what was held stays held.
//   - `window.__ended(why)` is the walk saying "the open queries ended": see there.
//
// THE REAL PLUGIN OUTLIVES A PAGE (it lives in a shared worker); a page load is a new copy of this file. So what
// is held is kept in sessionStorage, by who is signed in: after a navigation a watch is answered with what was
// held before, and the page's own `check` at its opening is what makes it current. The walk starts the plugin
// again (it then holds nothing) by raising the run number it says with `/__walk/who`: what was kept under another
// run is dropped.
//
// FOR THE WALK'S WAITING: `window.__walk.busy` counts what is under way here and in the other stub (asked of the
// walk and not yet handed to the page); `window.__walk.checks` counts how often this page said `check`.
import { account } from "/common/common-lib.js";

const walk = (window.__walk ??= { busy: 0, checks: 0 });
const user = account.current ?? null;
const said = async (path, body) => (await fetch(path, { method: "POST", body: JSON.stringify(body) })).json();
/** Counted as under way until `run` is over, whatever it handed to the page meanwhile. */
const busy = async (run) => {
    walk.busy++;
    try {
        return await run();
    } finally {
        walk.busy--;
    }
};

/** What is held: by `${name}:${JSON.stringify(variables)}`, the query and the last item the walk gave for it. */
const held = new Map();
const PLACE = `uvwalk-held:${user ?? ""}`;
const { run } = await said("/__walk/who", {});
try {
    const kept = JSON.parse(sessionStorage.getItem(PLACE) ?? "null");
    if (kept?.run === run) for (const [key, entry] of kept.held) held.set(key, entry);
} catch {
    // (No storage here, or nothing readable in it: nothing is held.)
}
const keep = () => {
    try {
        sessionStorage.setItem(PLACE, JSON.stringify({ run, held: [...held] }));
    } catch {
        // (No storage here: what is held lasts as long as this page.)
    }
};

/** The open queries. */
const watches = new Set();
/** The keys whose first read is under way, with how many watches wait for it. */
const first = new Map();
const hand = (w, item) => void (w.open && w.onItem(item));

/** Asks the walk for `key`. `why`: "first" (a query selected what is not held), "check" or "told". */
const read = async (key, { name, variables }, why) => {
    let item;
    try {
        item = await said("/__walk/live", { name, variables, user, why });
    } catch {
        item = { error: "It could not be read.", followed: false };
    }
    if (!item.error) held.set(key, { name, variables, item }), keep();
    return item;
};

/** Reads again everything held (and what an open query waits for in vain), then answers the open queries. */
const again = async (why) => {
    const keys = new Map([...held].map(([key, { name, variables }]) => [key, { name, variables }]));
    for (const w of watches) if (!keys.has(w.key) && !first.has(w.key)) keys.set(w.key, { name: w.name, variables: w.variables });
    const items = new Map(await Promise.all([...keys].map(async ([key, of]) => [key, await read(key, of, why)])));
    for (const w of [...watches]) if (items.has(w.key)) hand(w, items.get(w.key));
};

/** As the site's `/live.js`: keeps the query `name` open with `variables`; `onItem` is handed each answer, never before this returns. Returns the function that stops it. */
export const watch = (name, variables, onItem) => {
    const key = `${name}:${JSON.stringify(variables)}`;
    const w = { key, name, variables, onItem, open: true };
    watches.add(w);
    walk.watched = (walk.watched ?? 0) + 1;
    void busy(async () => {
        if (held.has(key)) {
            await null;
            return hand(w, held.get(key).item);
        }
        first.set(key, (first.get(key) ?? 0) + 1);
        let item;
        try {
            item = await read(key, w, "first");
        } finally {
            if (first.get(key) > 1) first.set(key, first.get(key) - 1);
            else first.delete(key);
        }
        hand(w, item);
    });
    return () => {
        w.open = false;
        watches.delete(w);
    };
};

/** As the site's `/live.js`: has the plugin read again what it holds. It is over when the open queries were answered. */
export const check = () => {
    walk.checks++;
    return busy(() => again("check")).catch(() => undefined);
};

/**
 * The walk saying "every open query ENDED" (the plugin was stopped under the page): each is handed what the site's
 * `/live.js` hands a page then (`ended`), and nothing arrives on it any more, whatever is read. It answers how
 * many ended. A page that wants an answer again opens a query anew (`walk.watched` counts every `watch`).
 */
window.__ended = (why) => {
    const open = [...watches];
    for (const w of open) {
        hand(w, { error: why, followed: false, ended: true });
        w.open = false;
        watches.delete(w);
    }
    return open.length;
};

window.__membersChanged = (union) =>
    busy(async () => {
        const { told } = await said("/__walk/told", { account: union, user });
        if (told) await again("told");
        return told;
    });
window.__motionSaid = window.__membersChanged;
