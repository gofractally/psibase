// HOME · THE LAUNCHER ON ONE DEVICE: what fits, where a place is, and what a pointer or an arrow key over the screen
// asks of the layout. Pure functions over the model (launcher-layout.ts): no DOM, no clock, no storage. The view
// (launcher.tsx) measures the screen, hands the numbers here, and draws what comes back.
//
// NOTHING HERE IS STORED. The layout is the person's (an order); the columns and rows are this device's, worked out
// anew whenever its screen changes.
import { type Item, type Layout, type Place, dropOnApp, dropOnFolder, find, isFolder, keyOf, moveInFolder, moveItem, screenOf, screens, takeOut, tidy } from "./launcher-layout";

/**
 * THE TIMINGS, in milliseconds, in one place so that they can be tuned.
 *   long    a press held still this long is a long-press: edit mode
 *   onto    an app held over the middle of another this long would go INTO it
 *   edge    a dragged icon held at the left or right edge this long turns the screen
 *   out     a dragged icon held outside the open folder this long closes the folder
 *   tip     a mouse resting on an icon this long shows its tip
 *   land    the longest the dropped icon takes to settle in its place
 *   swallow the click that follows a long-press or a drag, within this long, is not a press
 */
export const LAUNCHER_TIMES = { long: 500, onto: 350, edge: 650, out: 350, tip: 350, land: 260, swallow: 400 } as const;
/** How far a pointer may stray, in px, before a press is no longer "held still": a mouse, and a finger or pen. */
export const LAUNCHER_SLOP = { still: 8, mouse: 4, touch: 8 } as const;

/** What fits on this device's screen: columns, rows, how many icons (`cap`), a cell's size, and where the grid starts. */
export type Geo = { W: number; H: number; cols: number; rows: number; cap: number; cw: number; rh: number; left: number; top: number; edge: number };
/** An open folder's grid. */
export type FolderGeo = { cols: number; cw: number; rh: number };

const within = (value: number, low: number, high: number): number => Math.min(high, Math.max(low, value));
const isFolderKey = (key: string): boolean => key.includes(":");
/** The item that stands on a page under `key` (not an app inside a folder). */
export const itemOf = (state: Layout, key: string): Item | undefined => {
    const at = find(state, key);
    return at && !at.folder ? at.item : undefined;
};

/**
 * WHAT FITS in a pager `W` by `H` px. Columns follow the width (four on a phone, eight at most), rows the height; a
 * cell is never larger than the largest that still reads as a grid. Undefined: the pager has no size yet.
 */
export function measure(W: number, H: number, narrow: boolean): Geo | undefined {
    if (!(W > 0) || !(H > 0)) return undefined;
    const side = narrow ? 12 : 24;
    const top = narrow ? 4 : 8;
    const cols = within(Math.floor((W - 2 * side) / (narrow ? 80 : 104)), 4, 8);
    const cw = Math.min(narrow ? 104 : 136, (W - 2 * side) / cols);
    const least = narrow ? 96 : 108;
    const rows = Math.max(1, Math.floor((H - top) / least));
    const rh = Math.max(least, Math.min(narrow ? 112 : 132, (H - top) / rows));
    return { W, H, cols, rows, cap: cols * rows, cw, rh, left: (W - cols * cw) / 2, top, edge: narrow ? 28 : 56 };
}
export const folderGeo = (narrow: boolean): FolderGeo => (narrow ? { cols: 3, cw: 92, rh: 100 } : { cols: 4, cw: 112, rh: 112 });

/** Where the `slot`-th icon of screen `n` stands in the pager's track, in px. Worked out from the ORDER, never stored. */
export const cellAt = (geo: Geo, n: number, slot: number): { x: number; y: number } => ({ x: n * geo.W + geo.left + (slot % geo.cols) * geo.cw, y: geo.top + Math.floor(slot / geo.cols) * geo.rh });
/** Where the `slot`-th app of an open folder stands in the folder's grid. */
export const folderCellAt = (fgeo: FolderGeo, slot: number): { x: number; y: number } => ({ x: (slot % fgeo.cols) * fgeo.cw, y: Math.floor(slot / fgeo.cols) * fgeo.rh });
/** How tall an open folder's grid is: two rows at least. */
export const folderHeight = (fgeo: FolderGeo, apps: number): number => Math.max(2, Math.ceil(apps / fgeo.cols)) * fgeo.rh;

/** Which side of the pager a pointer at `x` (px from the pager's left) is held at: -1, 1, or 0 (neither). */
export const edgeOf = (geo: Geo, x: number): -1 | 0 | 1 => (x < geo.edge ? -1 : x > geo.W - geo.edge ? 1 : 0);

/**
 * AN ICON IN THE AIR OVER A SCREEN. `x`, `y`: the pointer, in px from where the grid of the screen in front starts.
 * The cell under the pointer holds another item, the dragged one's own gap, or nothing:
 *   the middle of another item    -> an app would go INTO it (`wish`; shown after a while, made at the drop)
 *   its side                      -> the gap comes here, the others make room (`to`)
 *   nothing                       -> the gap goes to the end of this screen (`to`)
 * In the gap's own row, the side of an item that faces the gap does nothing: the pointer is on its way to the middle.
 * A folder in the air never goes into anything: the middle of an item is a place like its sides.
 */
export function hoverScreen(preview: Layout, geo: Geo, front: number, x: number, y: number, dragged: string): { to?: Place; wish: string | null } {
    const screen = screens(preview, geo.cap)[front];
    const from = find(preview, dragged);
    if (!screen || !from) return { wish: null };
    const col = within(Math.floor(x / geo.cw), 0, geo.cols - 1);
    const row = within(Math.floor(y / geo.rh), 0, geo.rows - 1);
    const at = row * geo.cols + col;
    const under = screen.items[at];
    const app = !isFolderKey(dragged);
    if (under === undefined) return { to: { page: screen.page, index: screen.offset + at }, wish: null };
    if (keyOf(under) === dragged) return { wish: null };
    const part = (x - col * geo.cw) / geo.cw;
    const side = part < 0.25 ? -1 : part > 0.75 ? 1 : 0;
    if (side === 0 && app) return { wish: keyOf(under) };
    const gap = !from.folder && from.page === screen.page ? from.index - screen.offset : -1;
    const sameRow = gap >= 0 && gap < geo.cap && Math.floor(gap / geo.cols) === row;
    const facing = sameRow && ((gap < at && side === -1) || (gap > at && side === 1));
    return !facing || !app ? { to: { page: screen.page, index: screen.offset + at }, wish: null } : { wish: null };
}

/**
 * THE PREVIEW with the dragged item at `to`: made with the model's own moves, nothing tidied (the page or folder it
 * left stays, empty, so that no screen changes its number under the pointer). The same preview where the item is
 * there already.
 */
export function previewAt(preview: Layout, dragged: string, to: Place): Layout {
    const from = find(preview, dragged);
    if (!from) return preview;
    const next = (from.folder ? takeOut : moveItem)(preview, dragged, to, { tidy: false });
    const now = find(next, dragged);
    if (!now || (!from.folder && now.page === from.page && now.index === from.index)) return preview;
    return next;
}

/** The screen of `next` that shows what screen `front` of `before` showed (the same page from the same index); -1: none does. */
export function sameScreen(before: Layout, next: Layout, cap: number, front: number): number {
    const was = screens(before, cap)[front];
    return was ? screens(next, cap).findIndex((screen) => screen.page === was.page && screen.offset === was.offset) : -1;
}

/**
 * HELD AT AN EDGE: the neighbouring screen comes (`to`); past the last one, a new page is made for the dragged item
 * (`preview`), unless it is all its page holds or an empty page is there already. Undefined: nothing turns.
 */
export function edgeTurn(preview: Layout, cap: number, front: number, side: -1 | 1, dragged: string): { preview: Layout; to: number } | undefined {
    const count = screens(preview, cap).length;
    if (front + side < 0) return undefined;
    if (front + side < count) return { preview, to: front + side };
    const pages = preview.pages;
    const from = find(preview, dragged);
    if (!from) return undefined;
    const alone = !from.folder && from.page === pages.length - 1 && pages[from.page].length === 1;
    if (alone || pages[pages.length - 1].length === 0) return undefined;
    return { preview: (from.folder ? takeOut : moveItem)(preview, dragged, { page: pages.length, index: 0 }, { tidy: false }), to: front + side };
}

/** DRAGGED OUT OF ITS OPEN FOLDER: the app stands on the screen in front, after what is there (in its last place where the screen is full), still in the air. */
export function outOfFolder(preview: Layout, cap: number, front: number, dragged: string): Layout {
    const screen = screens(preview, cap)[front];
    if (!screen) return preview;
    return takeOut(preview, dragged, { page: screen.page, index: screen.offset + Math.min(screen.items.length, cap - 1) }, { tidy: false });
}

/** AN APP IN THE AIR INSIDE ITS OPEN FOLDER. `x`, `y`: the pointer, in px from the folder's grid (what it is scrolled by added). The cell under it is where the app would be. */
export function hoverFolder(preview: Layout, fgeo: FolderGeo, folderId: string, x: number, y: number, dragged: string): Layout {
    const folder = itemOf(preview, folderId);
    if (!isFolder(folder) || !folder.apps.includes(dragged)) return preview;
    const col = within(Math.floor(x / fgeo.cw), 0, fgeo.cols - 1);
    const row = Math.max(0, Math.floor(y / fgeo.rh));
    const to = Math.min(row * fgeo.cols + col, folder.apps.length - 1);
    return folder.apps[to] === dragged ? preview : moveInFolder(preview, dragged, to);
}

/**
 * LET GO. The layout is the preview, tidied; or, where the app was held over the middle of another item long enough
 * (`onto`), the layout AS IT WAS with the app dropped onto that item: into the folder (`into`), or a new folder of
 * the two (`made`, to be opened with its name ready to type).
 */
export function dropped(layout: Layout, preview: Layout, dragged: string, onto: string | null): { next: Layout; into?: string; made?: string } {
    const target = onto ? itemOf(layout, onto) : undefined;
    if (onto && target !== undefined) {
        const tried = isFolder(target) ? dropOnFolder(layout, dragged, onto) : dropOnApp(layout, dragged, onto);
        const into = tried !== layout ? find(tried, dragged)?.folder : undefined;
        if (into) return { next: tried, into, ...(isFolder(target) ? {} : { made: into }) };
    }
    return { next: tidy(preview) };
}

export type Arrow = "ArrowLeft" | "ArrowRight" | "ArrowUp" | "ArrowDown";
export const isArrow = (key: string): key is Arrow => key === "ArrowLeft" || key === "ArrowRight" || key === "ArrowUp" || key === "ArrowDown";

/** IN A GRID OF `count` ICONS, `cols` across (an open folder, what a search found): the icon an arrow goes to from the `at`-th; undefined: none. */
export function gridStep(count: number, cols: number, at: number, arrow: Arrow): number | undefined {
    const row = Math.floor(at / cols);
    if (arrow === "ArrowRight") return at % cols < cols - 1 && at + 1 < count ? at + 1 : undefined;
    if (arrow === "ArrowLeft") return at % cols > 0 ? at - 1 : undefined;
    if (arrow === "ArrowDown") return at + cols < count ? at + cols : row < Math.floor((count - 1) / cols) ? count - 1 : undefined;
    return at - cols >= 0 ? at - cols : undefined;
}

/**
 * THE KEYBOARD'S FOCUS ON A SCREEN: the icon beside, above or below `key`; past a screen's side, the icon of the
 * next screen in the same row (`turn`: that screen comes). Undefined: there is none that way.
 */
export function focusStep(layout: Layout, geo: Geo, key: string, arrow: Arrow): { key: string; turn?: number } | undefined {
    const all = screens(layout, geo.cap);
    const n = screenOf(layout, geo.cap, key);
    if (n < 0) return undefined;
    const list = all[n].items;
    const at = list.findIndex((item) => keyOf(item) === key);
    const inside = gridStep(list.length, geo.cols, at, arrow);
    if (inside !== undefined) return { key: keyOf(list[inside]) };
    const row = Math.floor(at / geo.cols);
    if (arrow === "ArrowRight" && n + 1 < all.length && all[n + 1].items.length) {
        const next = all[n + 1].items;
        return { key: keyOf(next[Math.min(row * geo.cols, next.length - 1)]), turn: n + 1 };
    }
    if (arrow === "ArrowLeft" && n > 0 && all[n - 1].items.length) {
        const last = all[n - 1].items;
        return { key: keyOf(last[Math.min(row * geo.cols + geo.cols - 1, last.length - 1)]), turn: n - 1 };
    }
    return undefined;
}

/**
 * AN ICON PICKED UP BY THE KEYBOARD, moved one step by an arrow: the preview with it there (nothing tidied), or
 * undefined where it cannot go that way. On a screen: beside, above, below; past the screen's side, onto the next
 * screen; past the last screen, a new page (unless the item is all its page holds). `folder`: the app is moved inside
 * the folder it is in, and never out of it.
 */
export function heldStep(preview: Layout, geo: Geo, fgeo: FolderGeo, key: string, arrow: Arrow, folder: boolean): Layout | undefined {
    const at = find(preview, key);
    if (!at) return undefined;
    if (folder) {
        const inside = at.folder ? itemOf(preview, at.folder) : undefined;
        if (!isFolder(inside) || at.slot === undefined) return undefined;
        const to = within(at.slot + { ArrowRight: 1, ArrowLeft: -1, ArrowDown: fgeo.cols, ArrowUp: -fgeo.cols }[arrow], 0, inside.apps.length - 1);
        return to === at.slot ? undefined : moveInFolder(preview, key, to);
    }
    if (at.folder) return undefined;
    const all = screens(preview, geo.cap);
    const n = screenOf(preview, geo.cap, key);
    const screen = all[n];
    if (!screen) return undefined;
    const slot = at.index - screen.offset;
    const count = screen.items.length;
    let to: Place | undefined;
    if (arrow === "ArrowRight") {
        if (slot + 1 < count) to = { page: at.page, index: at.index + 1 };
        else if (n + 1 < all.length) to = all[n + 1].page === at.page ? { page: at.page, index: at.index + 1 } : { page: all[n + 1].page, index: 0 };
        // (Past the last screen: a new page, unless the item is all its page holds.)
        else if (preview.pages[at.page].length > 1) to = { page: preview.pages.length, index: 0 };
    } else if (arrow === "ArrowLeft") {
        if (slot > 0) to = { page: at.page, index: at.index - 1 };
        else if (n > 0) to = all[n - 1].page === at.page ? { page: at.page, index: at.index - 1 } : { page: all[n - 1].page, index: all[n - 1].offset + all[n - 1].items.length };
    } else if (arrow === "ArrowDown") {
        if (slot + geo.cols < count) to = { page: at.page, index: at.index + geo.cols };
        else if (Math.floor(slot / geo.cols) < Math.floor((count - 1) / geo.cols)) to = { page: at.page, index: screen.offset + count - 1 };
    } else if (slot - geo.cols >= 0) to = { page: at.page, index: at.index - geo.cols };
    return to ? moveItem(preview, key, to, { tidy: false }) : undefined;
}

/** What is typed in the search field, as it is looked for: without the spaces around it, in small letters. */
export const queryOf = (typed: string): string => typed.trim().toLowerCase();
/** The apps whose name has what is looked for in it, in the layout's order, whatever page or folder each is in. */
export const foundIn = (apps: readonly string[], nameOf: (app: string) => string, query: string): string[] => (query ? apps.filter((app) => nameOf(app).toLowerCase().includes(query)) : []);
