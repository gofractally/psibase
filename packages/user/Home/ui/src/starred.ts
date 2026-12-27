// HOME · THE STARS OF BEFORE. Until 2026-12-20 the network's panel listed the person's "favourite" apps: starred in a
// list of every app, and kept as one of the account's settings (`favourites`: the accounts, in the order they were
// starred; absent: the list was never edited). The panel now lists the OPEN apps (open-apps.ts, net-panel.ts), and
// the home screen is where a person's apps are and are arranged (the owner, 2026-12-20: "Home screen order can be
// seeded by any favorites the user may have"). WHAT IS LEFT OF THE STARS, all of it here:
//
//   - A HOME SCREEN THAT WAS NEVER ARRANGED starts with the apps the person had starred, in their starred order, and
//     then the rest in the order they always had (`seeded`). Worked out each time the home screen is shown, from the
//     apps and the old value alone: nothing is written for it. ONCE THE PERSON ARRANGES THE HOME SCREEN their layout
//     is kept (launcher-kept.ts) and rules: the old value is not read again.
//   - NOTHING WRITES THE VALUE ANY MORE (`withoutStars`: every write of the settings a press causes is passed through
//     it, main.ts `putSettings`), AND NOTHING DELETES IT: what an account's settings hold of it stays as it is.
//
// This file imports nothing.

/** What is read of the account's settings (desk.ts `HomeSettings`): the home screen as the person arranged it, if they ever did; and the stars of before. */
export type Starred = { launcher?: object; favourites?: readonly string[] };

/**
 * THE APPS IN THE ORDER THE HOME SCREEN IS GIVEN THEM (launcher.tsx: with no layout kept, that order is the home
 * screen's; with one, it is only the order in which apps the layout has not seen join its end). `apps`: the person's
 * apps, in the dock's order. Never arranged, and the person had starred some: those first, in their starred order
 * (one that is no longer the person's is left out; one named twice stands once), then the others as they were.
 * Arranged, or no stars: `apps` as they are.
 */
export const seeded = <A extends { app: string }>(apps: readonly A[], settings: Starred | undefined): A[] => {
    const starred = settings && settings.launcher === undefined ? settings.favourites : undefined;
    if (!starred) return [...apps];
    const first = [...new Set(starred)].flatMap((name) => apps.filter((app) => app.app === name).slice(0, 1));
    return [...first, ...apps.filter((app) => !first.includes(app))];
};

/** WHAT A WRITE OF THE SETTINGS CARRIES: the keys it was handed, and never `favourites`, whoever handed it (a copy of the person's own settings into a role's holds it). */
export const withoutStars = <T extends object>(values: T): Omit<T, "favourites"> =>
    Object.fromEntries(Object.entries(values).filter(([key]) => key !== "favourites")) as Omit<T, "favourites">;
