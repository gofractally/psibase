// Tests of what the launcher makes of a device's screen and of a pointer or an arrow key over it
// (launcher-geometry.ts). As for the model: every layout handed in is FROZEN all the way down, and results are
// compared whole. `launcher.faults.mjs` plants faults here too and says which test each turns red.
import assert from "node:assert/strict";
import { test } from "vitest";

import * as G from "./launcher-geometry";
import type { Folder, Item, Layout } from "./launcher-layout";

const frozen = <T>(value: T): T => {
    if (value && typeof value === "object") {
        Object.values(value).forEach(frozen);
        Object.freeze(value);
    }
    return value;
};
const F = (id: string, name: string, ...apps: string[]): Folder => ({ id, name, apps });
const S = (...pages: Item[][]): Layout => frozen({ pages });
/** A screen four icons across and two down, each cell 100 by 100, the grid starting 10 from the left and 5 from the top. */
const GEO: G.Geo = { W: 420, H: 205, cols: 4, rows: 2, cap: 8, cw: 100, rh: 100, left: 10, top: 5, edge: 56 };
/** The same, one row: four icons to a screen. */
const ROW: G.Geo = { ...GEO, rows: 1, cap: 4 };
const FGEO: G.FolderGeo = { cols: 3, cw: 90, rh: 100 };
/** The middle of the `slot`-th cell of a screen, moved sideways by `part` of a cell (-0.4: its left quarter; 0.4: its right quarter). */
const over = (slot: number, part = 0) => ({ x: (slot % 4) * 100 + 50 + part * 100, y: Math.floor(slot / 4) * 100 + 50 });

test("measure: a phone shows four across, a wide window eight at most, and a cell is never larger than the largest", () => {
    assert.deepEqual(G.measure(390, 700, true), { W: 390, H: 700, cols: 4, rows: 7, cap: 28, cw: 91.5, rh: 696 / 7, left: 12, top: 4, edge: 28 });
    assert.deepEqual(G.measure(1280, 760, false), { W: 1280, H: 760, cols: 8, rows: 6, cap: 48, cw: 136, rh: 752 / 6, left: 96, top: 8, edge: 56 });
    // (Between the two: as many columns as fit at 104 each, the cells sharing the width.)
    assert.deepEqual(G.measure(700, 400, false), { W: 700, H: 400, cols: 6, rows: 3, cap: 18, cw: 652 / 6, rh: 392 / 3, left: 24, top: 8, edge: 56 });
});

test("measure: a screen too low for one row still shows one, at the least height; a pager with no size is not measured", () => {
    const low = G.measure(390, 60, true);
    assert.equal(low?.rows, 1);
    assert.equal(low?.rh, 96);
    assert.equal(low?.cap, 4);
    assert.equal(G.measure(0, 500, false), undefined);
    assert.equal(G.measure(500, 0, false), undefined);
});

test("a tall row is not taller than the tallest: the rows do not spread over a high screen", () => {
    assert.equal(G.measure(1280, 300, false)?.rh, 132);
    assert.equal(G.measure(390, 150, true)?.rh, 112);
});

test("folderGeo: three across on a phone, four on a wide window", () => {
    assert.deepEqual(G.folderGeo(true), { cols: 3, cw: 92, rh: 100 });
    assert.deepEqual(G.folderGeo(false), { cols: 4, cw: 112, rh: 112 });
});

test("cellAt places an icon from its place in the order: across, then down, a screen's width for each screen before", () => {
    assert.deepEqual(G.cellAt(GEO, 0, 0), { x: 10, y: 5 });
    assert.deepEqual(G.cellAt(GEO, 0, 3), { x: 310, y: 5 });
    assert.deepEqual(G.cellAt(GEO, 0, 4), { x: 10, y: 105 });
    assert.deepEqual(G.cellAt(GEO, 2, 6), { x: 2 * 420 + 10 + 200, y: 105 });
    assert.deepEqual(G.folderCellAt(FGEO, 4), { x: 90, y: 100 });
    assert.equal(G.folderHeight(FGEO, 2), 200);
    assert.equal(G.folderHeight(FGEO, 7), 300);
});

test("edgeOf: a pointer within the edge's reach of the pager's left or right side is at that edge", () => {
    assert.equal(G.edgeOf(GEO, 55), -1);
    assert.equal(G.edgeOf(GEO, 57), 0);
    assert.equal(G.edgeOf(GEO, 363), 0);
    assert.equal(G.edgeOf(GEO, 365), 1);
});

test("hoverScreen: over the middle of another item an app would go INTO it; nothing moves", () => {
    const state = S(["a", "b", "c", "d", "e"]);
    assert.deepEqual(G.hoverScreen(state, GEO, 0, over(2).x, over(2).y, "a"), { wish: "c" });
    assert.deepEqual(G.hoverScreen(S(["a", F("f:1", "Pair", "x", "y"), "c"]), GEO, 0, over(1).x, over(1).y, "a"), { wish: "f:1" });
});

test("hoverScreen: over an item's side the gap comes there, but not over the side that faces the gap in the gap's own row", () => {
    const state = S(["a", "b", "c", "d", "e"]);
    // ("a" is first. Over "c": its far side takes the gap; its near side, which faces the gap, does nothing.)
    assert.deepEqual(G.hoverScreen(state, GEO, 0, over(2, 0.4).x, over(2).y, "a"), { to: { page: 0, index: 2 }, wish: null });
    assert.deepEqual(G.hoverScreen(state, GEO, 0, over(2, -0.4).x, over(2).y, "a"), { wish: null });
    // ("d" is fourth. Over "b": its left side takes the gap; its right side faces the gap.)
    assert.deepEqual(G.hoverScreen(state, GEO, 0, over(1, -0.4).x, over(1).y, "d"), { to: { page: 0, index: 1 }, wish: null });
    assert.deepEqual(G.hoverScreen(state, GEO, 0, over(1, 0.4).x, over(1).y, "d"), { wish: null });
    // ("e" is in the second row: no side of an item of the first row faces its gap.)
    assert.deepEqual(G.hoverScreen(state, GEO, 0, over(1, 0.4).x, over(1).y, "e"), { to: { page: 0, index: 1 }, wish: null });
    assert.deepEqual(G.hoverScreen(state, GEO, 0, over(1, -0.4).x, over(1).y, "e"), { to: { page: 0, index: 1 }, wish: null });
});

test("hoverScreen: over an empty cell the gap goes there (the model makes that the end); over its own gap, nothing", () => {
    const state = S(["a", "b", "c"]);
    assert.deepEqual(G.hoverScreen(state, GEO, 0, over(6).x, over(6).y, "a"), { to: { page: 0, index: 6 }, wish: null });
    assert.deepEqual(G.hoverScreen(state, GEO, 0, over(0).x, over(0).y, "a"), { wish: null });
});

test("hoverScreen: a folder in the air never goes into anything: the middle of an item is a place", () => {
    const state = S([F("f:1", "Pair", "x", "y"), "b", "c"]);
    assert.deepEqual(G.hoverScreen(state, GEO, 0, over(2).x, over(2).y, "f:1"), { to: { page: 0, index: 2 }, wish: null });
    // (And the side that would face the gap is a place too, for a folder.)
    assert.deepEqual(G.hoverScreen(state, GEO, 0, over(2, -0.4).x, over(2).y, "f:1"), { to: { page: 0, index: 2 }, wish: null });
});

test("hoverScreen: on a later screen of the same page a place is the page's index, from the screen's offset", () => {
    const state = S(["a", "b", "c", "d", "e", "f"], ["g"]);
    // (Four to a screen: the second screen shows "e" and "f", the page's fifth and sixth.)
    assert.deepEqual(G.hoverScreen(state, ROW, 1, over(0, 0.4).x, 50, "a"), { to: { page: 0, index: 4 }, wish: null });
    assert.deepEqual(G.hoverScreen(state, ROW, 1, over(1).x, 50, "a"), { wish: "f" });
    // (The third screen is the second page.)
    assert.deepEqual(G.hoverScreen(state, ROW, 2, over(2).x, 50, "a"), { to: { page: 1, index: 2 }, wish: null });
});

test("hoverScreen: a pointer outside the grid counts as the nearest column and row; a screen that is not there asks nothing", () => {
    const state = S(["a", "b", "c", "d", "e", "f", "g", "h"]);
    // (Left of the first column is that column's left side: a place, not its middle.)
    assert.deepEqual(G.hoverScreen(state, GEO, 0, -30, -30, "h"), { to: { page: 0, index: 0 }, wish: null });
    assert.deepEqual(G.hoverScreen(state, GEO, 0, 900, 900, "a"), { to: { page: 0, index: 7 }, wish: null });
    assert.deepEqual(G.hoverScreen(state, GEO, 5, 50, 50, "a"), { wish: null });
    assert.deepEqual(G.hoverScreen(state, GEO, 0, 50, 50, "nobody"), { wish: null });
});

test("hoverScreen: an app out of a folder has no gap on the screen: every side of an item is a place", () => {
    const state = S(["a", F("f:1", "Pair", "x", "y"), "c"]);
    assert.deepEqual(G.hoverScreen(state, GEO, 0, over(0, 0.4).x, over(0).y, "x"), { to: { page: 0, index: 0 }, wish: null });
    assert.deepEqual(G.hoverScreen(state, GEO, 0, over(2, -0.4).x, over(2).y, "x"), { to: { page: 0, index: 2 }, wish: null });
});

test("previewAt moves the item with nothing tidied; where it is there already the SAME preview comes back", () => {
    const state = S(["a", "b", "c"], ["d"]);
    assert.deepEqual(G.previewAt(state, "a", { page: 0, index: 2 }).pages, [["b", "c", "a"], ["d"]]);
    assert.deepEqual(G.previewAt(state, "d", { page: 0, index: 0 }).pages, [["d", "a", "b", "c"], []]);
    assert.equal(G.previewAt(state, "b", { page: 0, index: 1 }), state);
    assert.equal(G.previewAt(state, "nobody", { page: 0, index: 1 }), state);
});

test("previewAt takes an app out of its folder onto the page; the folder it emptied stays, empty", () => {
    const state = S(["a", F("f:1", "One", "x")]);
    assert.deepEqual(G.previewAt(state, "x", { page: 0, index: 0 }).pages, [["x", "a", F("f:1", "One")]]);
});

test("sameScreen finds the screen that shows the same page from the same index after the screens were renumbered", () => {
    const before = S(["a", "b", "c", "d", "e"], ["f"]);
    // ("e" leaves the first page: its second screen is gone, and the second page's screen is now the second.)
    const next = S(["a", "b", "c", "d"], ["f", "e"]);
    assert.equal(G.sameScreen(before, next, 4, 2), 1);
    assert.equal(G.sameScreen(before, next, 4, 0), 0);
    assert.equal(G.sameScreen(before, next, 4, 1), -1);
    assert.equal(G.sameScreen(before, next, 4, 9), -1);
});

test("edgeTurn: the neighbouring screen comes and nothing moves; before the first there is none", () => {
    const state = S(["a", "b", "c", "d", "e"], ["f"]);
    assert.deepEqual(G.edgeTurn(state, 4, 0, 1, "a"), { preview: state, to: 1 });
    assert.equal(G.edgeTurn(state, 4, 0, 1, "a")?.preview, state);
    assert.deepEqual(G.edgeTurn(state, 4, 2, -1, "a"), { preview: state, to: 1 });
    assert.equal(G.edgeTurn(state, 4, 0, -1, "a"), undefined);
});

test("edgeTurn past the last screen makes a new page for the dragged item, out of its page or out of its folder", () => {
    const state = S(["a", "b"], ["c", F("f:1", "Pair", "x", "y")]);
    assert.deepEqual(G.edgeTurn(state, 4, 1, 1, "a"), { preview: { pages: [["b"], ["c", F("f:1", "Pair", "x", "y")], ["a"]] }, to: 2 });
    assert.deepEqual(G.edgeTurn(state, 4, 1, 1, "x"), { preview: { pages: [["a", "b"], ["c", F("f:1", "Pair", "y")], ["x"]] }, to: 2 });
    // (Nothing is tidied: the page or the folder it left stays, empty, so that no screen changes its number.)
    assert.deepEqual(G.edgeTurn(S(["a"], ["c", "d"]), 4, 1, 1, "a"), { preview: { pages: [[], ["c", "d"], ["a"]] }, to: 2 });
    assert.deepEqual(G.edgeTurn(S([F("f:1", "One", "x")]), 4, 0, 1, "x"), { preview: { pages: [[F("f:1", "One")], ["x"]] }, to: 1 });
});

test("edgeTurn past the last screen does nothing for an item that is all its page holds, or when an empty page is there already", () => {
    assert.equal(G.edgeTurn(S(["a", "b"], ["c"]), 4, 1, 1, "c"), undefined);
    assert.equal(G.edgeTurn(S(["b"], ["c"], []), 4, 2, 1, "b"), undefined);
    assert.equal(G.edgeTurn(S(["a", "b"]), 4, 0, 1, "nobody"), undefined);
});

test("outOfFolder stands the app on the screen in front, after what is there; on a full screen, in its last place", () => {
    const state = S(["a", F("f:1", "Pair", "x", "y")], ["b", "c", "d", "e"]);
    assert.deepEqual(G.outOfFolder(state, 4, 0, "x").pages, [["a", F("f:1", "Pair", "y"), "x"], ["b", "c", "d", "e"]]);
    assert.deepEqual(G.outOfFolder(state, 4, 1, "x").pages, [["a", F("f:1", "Pair", "y")], ["b", "c", "d", "x", "e"]]);
    // (The last app out: the folder stays, empty, until the drop.)
    assert.deepEqual(G.outOfFolder(S([F("f:1", "One", "x")]), 4, 0, "x").pages, [[F("f:1", "One"), "x"]]);
    // (On a later screen of the same page: after what THAT screen shows.)
    assert.deepEqual(G.outOfFolder(S(["a", "b", "c", "d", "e", F("f:1", "Pair", "x", "y")]), 4, 1, "x").pages, [["a", "b", "c", "d", "e", F("f:1", "Pair", "y"), "x"]]);
});

test("hoverFolder puts the app at the cell under the pointer, inside the folder only; the same preview where it is there", () => {
    const state = S(["a", F("f:1", "Five", "v", "w", "x", "y", "z")]);
    assert.deepEqual(G.hoverFolder(state, FGEO, "f:1", 2 * 90 + 45, 50, "v").pages, [["a", F("f:1", "Five", "w", "x", "v", "y", "z")]]);
    // (The second row, first column: the fourth.)
    assert.deepEqual(G.hoverFolder(state, FGEO, "f:1", 45, 150, "v").pages, [["a", F("f:1", "Five", "w", "x", "y", "v", "z")]]);
    // (Past the last app: the last place.)
    assert.deepEqual(G.hoverFolder(state, FGEO, "f:1", 2 * 90 + 45, 950, "v").pages, [["a", F("f:1", "Five", "w", "x", "y", "z", "v")]]);
    // (Right of the grid: the row's last column, not a place further on.)
    assert.deepEqual(G.hoverFolder(state, FGEO, "f:1", 500, 50, "w").pages, [["a", F("f:1", "Five", "v", "x", "w", "y", "z")]]);
    assert.equal(G.hoverFolder(state, FGEO, "f:1", 45, 50, "v"), state);
    assert.equal(G.hoverFolder(state, FGEO, "f:1", 45, 50, "a"), state);
    assert.equal(G.hoverFolder(state, FGEO, "f:9", 45, 50, "v"), state);
    // (An app of another folder is not moved by a pointer over this one.)
    const two = S([F("f:1", "One", "v", "w", "x"), F("f:2", "Two", "p", "q", "r")]);
    assert.equal(G.hoverFolder(two, FGEO, "f:1", 45, 50, "q"), two);
});

test("dropped: let go over nothing, the layout is the preview, tidied", () => {
    const layout = S(["a", "b"], ["c"]);
    const preview = S(["c", "a", "b"], []);
    assert.deepEqual(G.dropped(layout, preview, "c", null), { next: { pages: [["c", "a", "b"]] } });
});

test("dropped onto an app: a folder of the two is made in the layout AS IT WAS, and is said to be new", () => {
    const layout = S(["a", "b", "c"]);
    // (The preview had moved "a" on its way: that move is not kept.)
    const preview = S(["b", "a", "c"]);
    assert.deepEqual(G.dropped(layout, preview, "a", "c"), { next: { pages: [["b", F("f:1", "Folder", "c", "a")]] }, into: "f:1", made: "f:1" });
});

test("dropped onto a folder: the app is its last, and no folder is said to be new", () => {
    const layout = S(["a", F("f:1", "Pair", "x", "y")]);
    assert.deepEqual(G.dropped(layout, layout, "a", "f:1"), { next: { pages: [[F("f:1", "Pair", "x", "y", "a")]] }, into: "f:1" });
});

test("dropped onto what cannot take it (a folder onto an app, an item that has gone): the preview, tidied", () => {
    const layout = S([F("f:1", "Pair", "x", "y"), "b"]);
    const preview = S(["b", F("f:1", "Pair", "x", "y")]);
    assert.deepEqual(G.dropped(layout, preview, "f:1", "b"), { next: { pages: [["b", F("f:1", "Pair", "x", "y")]] } });
    assert.deepEqual(G.dropped(layout, preview, "b", "nobody"), { next: { pages: [["b", F("f:1", "Pair", "x", "y")]] } });
    // (The only app of a folder, dragged out and let go over the folder it left: the folder was its own, so it is where the preview put it.)
    assert.deepEqual(G.dropped(S(["a", F("f:1", "One", "x")]), S(["a", F("f:1", "One"), "x"]), "x", "f:1"), { next: { pages: [["a", "x"]] } });
});

test("gridStep: beside, above and below in a grid; down from a row over a short last row goes to its last icon", () => {
    // (Seven icons, three across: rows of 3, 3 and 1.)
    assert.equal(G.gridStep(7, 3, 0, "ArrowRight"), 1);
    assert.equal(G.gridStep(7, 3, 2, "ArrowRight"), undefined);
    assert.equal(G.gridStep(7, 3, 6, "ArrowRight"), undefined);
    assert.equal(G.gridStep(7, 3, 4, "ArrowLeft"), 3);
    assert.equal(G.gridStep(7, 3, 3, "ArrowLeft"), undefined);
    assert.equal(G.gridStep(7, 3, 1, "ArrowDown"), 4);
    assert.equal(G.gridStep(7, 3, 4, "ArrowDown"), 6);
    assert.equal(G.gridStep(7, 3, 6, "ArrowDown"), undefined);
    assert.equal(G.gridStep(7, 3, 5, "ArrowUp"), 2);
    assert.equal(G.gridStep(7, 3, 3, "ArrowUp"), 0);
    assert.equal(G.gridStep(7, 3, 1, "ArrowUp"), undefined);
});

test("focusStep: the icon beside, above or below; past a screen's side, the icon of the next screen in the same row", () => {
    const state = S(["a", "b", "c", "d", "e", "f", "g", "h", "i", "j"], ["k"]);
    assert.deepEqual(G.focusStep(state, GEO, "a", "ArrowRight"), { key: "b" });
    assert.deepEqual(G.focusStep(state, GEO, "b", "ArrowDown"), { key: "f" });
    assert.deepEqual(G.focusStep(state, GEO, "f", "ArrowUp"), { key: "b" });
    // ("d" ends the first row of the first screen: the second screen shows "i" and "j", one row.)
    assert.deepEqual(G.focusStep(state, GEO, "d", "ArrowRight"), { key: "i", turn: 1 });
    // ("h" ends the second row: the next screen has no second row, so its last icon.)
    assert.deepEqual(G.focusStep(state, GEO, "h", "ArrowRight"), { key: "j", turn: 1 });
    // (Back: the end of that row on the screen before.)
    assert.deepEqual(G.focusStep(state, GEO, "i", "ArrowLeft"), { key: "d", turn: 0 });
    assert.deepEqual(G.focusStep(state, GEO, "j", "ArrowRight"), { key: "k", turn: 2 });
    assert.equal(G.focusStep(state, GEO, "a", "ArrowLeft"), undefined);
    assert.equal(G.focusStep(state, GEO, "k", "ArrowRight"), undefined);
    assert.equal(G.focusStep(state, GEO, "nobody", "ArrowRight"), undefined);
});

test("heldStep moves a picked-up icon one place on its screen, with nothing tidied", () => {
    const state = S(["a", "b", "c", "d", "e", "f"]);
    assert.deepEqual(G.heldStep(state, GEO, FGEO, "a", "ArrowRight", false)?.pages, [["b", "a", "c", "d", "e", "f"]]);
    assert.deepEqual(G.heldStep(state, GEO, FGEO, "c", "ArrowLeft", false)?.pages, [["a", "c", "b", "d", "e", "f"]]);
    assert.deepEqual(G.heldStep(state, GEO, FGEO, "b", "ArrowDown", false)?.pages, [["a", "c", "d", "e", "f", "b"]]);
    assert.deepEqual(G.heldStep(state, GEO, FGEO, "f", "ArrowUp", false)?.pages, [["a", "f", "b", "c", "d", "e"]]);
    assert.deepEqual(G.heldStep(state, GEO, FGEO, "e", "ArrowUp", false)?.pages, [["e", "a", "b", "c", "d", "f"]]);
    // (Down from over a short last row: its last place. Up from the first row, left from the first place: nowhere.)
    assert.deepEqual(G.heldStep(state, GEO, FGEO, "d", "ArrowDown", false)?.pages, [["a", "b", "c", "e", "f", "d"]]);
    assert.equal(G.heldStep(state, GEO, FGEO, "b", "ArrowUp", false), undefined);
    assert.equal(G.heldStep(state, GEO, FGEO, "a", "ArrowLeft", false), undefined);
    assert.equal(G.heldStep(state, GEO, FGEO, "e", "ArrowDown", false), undefined);
});

test("heldStep past a screen's side: onto the next screen of the same page, onto the next page, and past the last a new page", () => {
    const state = S(["a", "b", "c", "d", "e"], ["f", "g"]);
    // (Four to a screen. "d" ends the first screen; the second screen is the same page.)
    assert.deepEqual(G.heldStep(state, ROW, FGEO, "d", "ArrowRight", false)?.pages, [["a", "b", "c", "e", "d"], ["f", "g"]]);
    // ("e" is the last of its page: the next screen is the next page, and it goes to its front; its own page is not tidied away.)
    assert.deepEqual(G.heldStep(state, ROW, FGEO, "e", "ArrowRight", false)?.pages, [["a", "b", "c", "d"], ["e", "f", "g"]]);
    assert.deepEqual(G.heldStep(S(["a"], ["f", "g"]), ROW, FGEO, "a", "ArrowRight", false)?.pages, [[], ["a", "f", "g"]]);
    // ("g" is the last of all: a new page. An item that is all its page holds has nowhere further to go.)
    assert.deepEqual(G.heldStep(state, ROW, FGEO, "g", "ArrowRight", false)?.pages, [["a", "b", "c", "d", "e"], ["f"], ["g"]]);
    assert.equal(G.heldStep(S(["a", "b"], ["g"]), ROW, FGEO, "g", "ArrowRight", false), undefined);
    // (Back: from the front of a page to the end of the page before; from the front of a screen to the screen before on the same page.)
    assert.deepEqual(G.heldStep(state, ROW, FGEO, "f", "ArrowLeft", false)?.pages, [["a", "b", "c", "d", "e", "f"], ["g"]]);
    assert.deepEqual(G.heldStep(state, ROW, FGEO, "e", "ArrowLeft", false)?.pages, [["a", "b", "c", "e", "d"], ["f", "g"]]);
});

test("heldStep in a folder moves the app inside the folder and never out of it", () => {
    const state = S(["a", F("f:1", "Five", "v", "w", "x", "y", "z")]);
    assert.deepEqual(G.heldStep(state, GEO, FGEO, "v", "ArrowRight", true)?.pages, [["a", F("f:1", "Five", "w", "v", "x", "y", "z")]]);
    assert.deepEqual(G.heldStep(state, GEO, FGEO, "w", "ArrowDown", true)?.pages, [["a", F("f:1", "Five", "v", "x", "y", "z", "w")]]);
    assert.deepEqual(G.heldStep(state, GEO, FGEO, "z", "ArrowUp", true)?.pages, [["a", F("f:1", "Five", "v", "z", "w", "x", "y")]]);
    assert.deepEqual(G.heldStep(state, GEO, FGEO, "x", "ArrowLeft", true)?.pages, [["a", F("f:1", "Five", "v", "x", "w", "y", "z")]]);
    // (At the folder's first and last place there is nowhere further.)
    assert.equal(G.heldStep(state, GEO, FGEO, "v", "ArrowLeft", true), undefined);
    assert.equal(G.heldStep(state, GEO, FGEO, "z", "ArrowRight", true), undefined);
    // (An app on a page is not moved as one in a folder, nor one in a folder as one on a page.)
    assert.equal(G.heldStep(state, GEO, FGEO, "a", "ArrowRight", true), undefined);
    assert.equal(G.heldStep(state, GEO, FGEO, "v", "ArrowRight", false), undefined);
});

test("what is typed is looked for without the spaces around it and whatever its capitals; nothing typed finds nothing", () => {
    const names: Record<string, string> = { tokens: "Wallet", contacts: "Contacts", config: "Config", chat: "Chat" };
    const nameOf = (app: string) => names[app];
    assert.equal(G.queryOf("  CoN "), "con");
    assert.deepEqual(G.foundIn(["tokens", "contacts", "chat", "config"], nameOf, G.queryOf(" CoN")), ["contacts", "config"]);
    assert.deepEqual(G.foundIn(["tokens", "contacts"], nameOf, G.queryOf("   ")), []);
    // (By the name a person reads, not by the account.)
    assert.deepEqual(G.foundIn(["tokens", "contacts"], nameOf, "wal"), ["tokens"]);
    assert.deepEqual(G.foundIn(["tokens", "contacts"], nameOf, "tok"), []);
});

test("itemOf is an item that stands on a page: not an app inside a folder, not what is not there", () => {
    const state = S(["a", F("f:1", "Pair", "x", "y")]);
    assert.equal(G.itemOf(state, "a"), "a");
    assert.deepEqual(G.itemOf(state, "f:1"), F("f:1", "Pair", "x", "y"));
    assert.equal(G.itemOf(state, "x"), undefined);
    assert.equal(G.itemOf(state, "nobody"), undefined);
});

test("the timings are the approved ones", () => {
    assert.deepEqual({ long: G.LAUNCHER_TIMES.long, onto: G.LAUNCHER_TIMES.onto, edge: G.LAUNCHER_TIMES.edge }, { long: 500, onto: 350, edge: 650 });
});
