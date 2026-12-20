// HOME · THE LAUNCHER'S LAYOUT (the model). Pure functions, no DOM, no clock, no storage.
//
// WHAT IS STORED is one value for all of a person's devices (one of the account's settings, desk.ts `HomeSettings`):
// { pages: Item[][] }. A page is an ORDERED list; nothing here knows a pixel, a column or a row.
//     Item   = an app, named by its account ("tokens"), or a folder { id, name, apps }.
//     folder = { id: "f:<n>", name: what the person called it, apps: accounts in order }.
// A folder holds apps only (no folder in a folder). Its id is what the view keys it by while it is renamed, moved
// and filled; it has a ":" in it, which no account name has, so one string names any item: `keyOf`.
//
// A DEVICE SHOWS SCREENS. `screens(state, capacity)` cuts each page into as many screens as a device that shows
// `capacity` icons needs: a phone shows more screens of the same layout than a tablet does. A screen says which page
// it shows and from which index (`offset`), so a place on a screen is the place { page, index: offset + slot }.
//
// EVERY OPERATION returns a new state and leaves the one it was given as it was. One that cannot be done (an item
// that is not there, a folder onto a folder, an app onto itself) returns THE SAME state object, so `next === state`
// says nothing happened. Places are where the item IS AFTERWARDS: `moveItem(s, k, { page: 0, index: 2 })` leaves k
// third on the first page, wherever it was. `page: pages.length` (or more) is a new page at the end; an index past
// the end is the end.
//
// WHAT IS LEFT EMPTY GOES: a folder with no app, a page with no item (one empty page stands for "no apps at all").
// A folder left with ONE app stays a folder, with its name: the person may be half way through rearranging it.
// While an item is still in the air the view asks for `{ tidy: false }`: the page or folder it left stays, empty,
// so that no screen changes its number under the pointer; `tidy` is then called once, at the drop.
//
// NOT HERE, and the dock's to say: which apps the person has. `reconcile(state, apps)` fits a stored layout to that
// list (an app no longer had is dropped; one the layout has not seen goes to the end of the last page).

/** A folder of apps: its id ("f:<n>"), the name the person gave it, and the accounts of its apps in order. */
export type Folder = { readonly id: string; readonly name: string; readonly apps: readonly string[] };
/** What stands on a page: an app (its account) or a folder. */
export type Item = string | Folder;
/** The person's layout: pages, each an ordered list of items. */
export type Layout = { readonly pages: readonly (readonly Item[])[] };
/** A place on a page. */
export type Place = { page: number; index: number };
/** Where an item was found (`find`). */
export type Found = { page: number; index: number; item: Item; folder?: string; slot?: number };
/** One screen of a device: which page it shows, from which index, and the items. */
export type Screen = { page: number; offset: number; items: readonly Item[] };
/** `tidy: false`: what the move leaves empty stays (an item is still in the air). */
export type MoveOptions = { tidy?: boolean };

/** What a folder is called until the person names it, and what an emptied name falls back to. */
export const DEFAULT_FOLDER_NAME = "Folder";
/** The longest name a folder keeps, in characters as a person counts them. */
export const MAX_FOLDER_NAME = 30;

export const isFolder = (item: unknown): item is Folder => typeof item === "object" && item !== null;
/** The one string that names an item: an app's account, a folder's id. */
export const keyOf = (item: Item): string => (isFolder(item) ? item.id : item);

const isApp = (value: unknown): value is string => typeof value === "string" && value.length > 0 && !value.includes(":");
const whole = (value: unknown, otherwise: number): number => (typeof value === "number" && Number.isFinite(value) ? Math.trunc(value) : otherwise);
const within = (value: number, low: number, high: number): number => Math.min(high, Math.max(low, value));
const nameOf = (name: unknown): string => [...String(name ?? "").trim()].slice(0, MAX_FOLDER_NAME).join("").trim() || DEFAULT_FOLDER_NAME;

/** No apps at all. */
export const blank = (): Layout => ({ pages: [[]] });

/** Every app, in the order a person meets them: page by page, a folder's apps where the folder stands. */
export const appsOf = (state: Layout): string[] => state.pages.flatMap((items) => items.flatMap((item) => (isFolder(item) ? item.apps : [item])));

/**
 * Where an item is: `{ page, index, item }`. For an app inside a folder, `page` and `index` are the folder's,
 * `folder` is its id and `slot` the app's place in it. `undefined` when the layout does not hold it.
 */
export function find(state: Layout, key: string): Found | undefined {
    for (let page = 0; page < state.pages.length; page++) {
        const items = state.pages[page];
        for (let index = 0; index < items.length; index++) {
            const item = items[index];
            if (keyOf(item) === key) return { page, index, item };
            if (isFolder(item)) {
                const slot = item.apps.indexOf(key);
                if (slot >= 0) return { page, index, item: key, folder: item.id, slot };
            }
        }
    }
    return undefined;
}

/** Without what a move left empty: a folder with no app, a page with no item. */
export function tidy(state: Layout): Layout {
    const pages = state.pages.map((items) => items.filter((item) => !isFolder(item) || item.apps.length > 0)).filter((items) => items.length > 0);
    return { pages: pages.length ? pages : [[]] };
}

/** The pages without `key` (an item of a page, or an app in a folder), and what was taken. Nothing is tidied. */
function without(state: Layout, key: string): { pages: Item[][]; taken: Item | undefined } {
    let taken: Item | undefined;
    const pages = state.pages.map((items) => {
        const kept: Item[] = [];
        for (const item of items) {
            if (keyOf(item) === key) taken = item;
            else if (isFolder(item) && item.apps.includes(key)) {
                taken = key;
                kept.push({ ...item, apps: item.apps.filter((app) => app !== key) });
            } else kept.push(item);
        }
        return kept;
    });
    return { pages, taken };
}

/** `pages` with `item` at the place `to` (see the notes at the top for what a place past the end means). */
function withAt(pages: readonly (readonly Item[])[], item: Item, to: Partial<Place> | undefined): (readonly Item[])[] {
    const page = within(whole(to?.page, pages.length), 0, pages.length);
    if (page === pages.length) return [...pages, [item]];
    const items = pages[page].slice();
    items.splice(within(whole(to?.index, items.length), 0, items.length), 0, item);
    return pages.map((old, at) => (at === page ? items : old));
}

const placed = (state: Layout, key: string, to: Partial<Place> | undefined, options: MoveOptions | undefined): Layout => {
    const { pages, taken } = without(state, key);
    const next = { pages: withAt(pages, taken as Item, to) };
    return options?.tidy === false ? next : tidy(next);
};

/** Move an item that stands on a page (an app or a whole folder) to the place `to`. */
export function moveItem(state: Layout, key: string, to: Partial<Place> | undefined, options?: MoveOptions): Layout {
    const at = find(state, key);
    if (!at || at.folder) return state;
    return placed(state, key, to, options);
}

/** Take an app out of its folder and stand it on a page, at the place `to`. */
export function takeOut(state: Layout, app: string, to: Partial<Place> | undefined, options?: MoveOptions): Layout {
    const at = find(state, app);
    if (!at || !at.folder) return state;
    return placed(state, app, to, options);
}

/** Move an app inside its folder: afterwards it is the folder's `index`-th. */
export function moveInFolder(state: Layout, app: string, index: number): Layout {
    const at = find(state, app);
    if (!at || !at.folder) return state;
    return {
        pages: state.pages.map((items) =>
            items.map((item) => {
                if (!isFolder(item) || item.id !== at.folder) return item;
                const apps = item.apps.filter((other) => other !== app);
                apps.splice(within(whole(index, apps.length), 0, apps.length), 0, app);
                return { ...item, apps };
            }),
        ),
    };
}

const nextFolderId = (state: Layout): string => {
    let top = 0;
    for (const items of state.pages) for (const item of items) if (isFolder(item)) top = Math.max(top, Number(/^f:(\d+)$/.exec(item.id)?.[1] ?? 0));
    return `f:${top + 1}`;
};

/**
 * Drop an app onto an app that stands on a page: where the second stood there is now a folder of the two (the one
 * that was there first, then the one dropped), called `DEFAULT_FOLDER_NAME`. The dropped app may come from a page
 * or from inside a folder.
 */
export function dropOnApp(state: Layout, app: string, target: string): Layout {
    const from = find(state, app);
    const onto = find(state, target);
    if (!from || !onto || app === target) return state;
    if (isFolder(from.item) || isFolder(onto.item) || onto.folder) return state;
    const folder: Folder = { id: nextFolderId(state), name: DEFAULT_FOLDER_NAME, apps: [target, app] };
    const { pages } = without(state, app);
    return tidy({ pages: pages.map((items) => items.map((item) => (item === target ? folder : item))) });
}

/** Drop an app onto a folder: it becomes the folder's last. From a page or from another folder. */
export function dropOnFolder(state: Layout, app: string, folderId: string): Layout {
    const from = find(state, app);
    const onto = find(state, folderId);
    if (!from || !onto || isFolder(from.item) || !isFolder(onto.item) || from.folder === folderId) return state;
    const { pages } = without(state, app);
    return tidy({ pages: pages.map((items) => items.map((item) => (isFolder(item) && item.id === folderId ? { ...item, apps: [...item.apps, app] } : item))) });
}

/** Call a folder `name`: as typed, without the spaces around it, cut at MAX_FOLDER_NAME; nothing left is the default. */
export function renameFolder(state: Layout, folderId: string, name: string): Layout {
    const at = find(state, folderId);
    if (!at || !isFolder(at.item)) return state;
    return { pages: state.pages.map((items) => items.map((item) => (isFolder(item) && item.id === folderId ? { ...item, name: nameOf(name) } : item))) };
}

/** Take an app off the layout, wherever it is. */
export function removeApp(state: Layout, app: string): Layout {
    const at = find(state, app);
    if (!at || isFolder(at.item)) return state;
    return tidy({ pages: without(state, app).pages });
}

/** A new app goes to the end of the last page. One the layout already holds stays where it is. */
export function addApp(state: Layout, app: string): Layout {
    if (!isApp(app) || find(state, app)) return state;
    const last = state.pages.length - 1;
    return { pages: state.pages.map((items, at) => (at === last ? [...items, app] : items)) };
}

/** Fit a layout to the apps the person has, given in the order Home lists them. */
export function reconcile(state: Layout, apps: readonly string[]): Layout {
    const had = new Set(apps);
    let next = state;
    for (const app of appsOf(state)) if (!had.has(app)) next = removeApp(next, app);
    for (const app of apps) next = addApp(next, app);
    return next;
}

/**
 * What a device shows: each page as one screen or more of at most `capacity` items, in the page's order.
 * `[{ page, offset, items }]`: screen n shows `items`, which are the page's from `offset` on. An empty page is one
 * empty screen.
 */
export function screens(state: Layout, capacity: number): Screen[] {
    const room = Math.max(1, whole(capacity, 1));
    const out: Screen[] = [];
    state.pages.forEach((items, page) => {
        const parts = Math.max(1, Math.ceil(items.length / room));
        for (let part = 0; part < parts; part++) out.push({ page, offset: part * room, items: items.slice(part * room, (part + 1) * room) });
    });
    return out;
}

/** Which screen shows an item (an app in a folder: its folder's). -1 when the layout does not hold it. */
export function screenOf(state: Layout, capacity: number, key: string): number {
    const at = find(state, key);
    if (!at) return -1;
    return screens(state, capacity).findIndex((screen) => screen.page === at.page && at.index >= screen.offset && at.index < screen.offset + screen.items.length);
}

/**
 * A layout out of anything that was stored: what is not an app or a folder of apps is left out, an app named twice
 * stands where it was named first, a folder gets an id of its own and a name.
 */
export function normalize(value: unknown): Layout {
    const seen = new Set<string>();
    const ids = new Set<string>();
    const fresh = (app: unknown): app is string => isApp(app) && !seen.has(app) && Boolean(seen.add(app));
    const pages: Item[][] = [];
    const unnamed: { id: string | undefined; name: string; apps: string[] }[] = [];
    const stored = (value as { pages?: unknown } | null | undefined)?.pages;
    for (const page of Array.isArray(stored) ? stored : []) {
        const items: Item[] = [];
        for (const raw of Array.isArray(page) ? (page as unknown[]) : []) {
            if (fresh(raw)) items.push(raw);
            else if (isFolder(raw) && Array.isArray(raw.apps)) {
                const apps = (raw.apps as unknown[]).filter(fresh);
                if (!apps.length) continue;
                const folder: { id: string | undefined; name: string; apps: string[] } = { id: undefined, name: nameOf(raw.name), apps };
                if (typeof raw.id === "string" && /^f:\d+$/.test(raw.id) && !ids.has(raw.id)) ids.add((folder.id = raw.id));
                else unnamed.push(folder);
                items.push(folder as Folder);
            }
        }
        if (items.length) pages.push(items);
    }
    const state: Layout = { pages: pages.length ? pages : [[]] };
    for (const folder of unnamed) folder.id = nextFolderId(state);
    return state;
}
