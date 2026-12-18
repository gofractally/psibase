// Tests of the launcher's layout model (launcher-layout.ts).
//
// Every state handed to the model here is FROZEN, all the way down: an operation that changes what it was given
// throws, and its test fails. Results are compared whole (every page, every item, in order), so an item lost,
// doubled or out of place cannot pass. `launcher-layout.faults.mjs` plants the faults a careless edit makes and says
// which of these tests each one turns red.
import assert from "node:assert/strict";
import { test } from "vitest";

import * as L from "./launcher-layout";

const frozen = <T>(value: T): T => {
    if (value && typeof value === "object") {
        Object.values(value).forEach(frozen);
        Object.freeze(value);
    }
    return value;
};
const F = (id: string, name: string, ...apps: string[]): L.Folder => ({ id, name, apps });
const S = (...pages: L.Item[][]): L.Layout => frozen({ pages });
/** Three pages: four apps; an app, a folder of two, an app; one app. */
const base = () => S(["a", "b", "c", "d"], ["e", F("f:1", "Pair", "g", "h"), "i"], ["j"]);
const PAIR = F("f:1", "Pair", "g", "h");

test("moveItem within a page leaves the item at the asked index, forward and back", () => {
    assert.deepEqual(L.moveItem(base(), "a", { page: 0, index: 2 }).pages[0], ["b", "c", "a", "d"]);
    assert.deepEqual(L.moveItem(base(), "d", { page: 0, index: 1 }).pages[0], ["a", "d", "b", "c"]);
    assert.deepEqual(L.moveItem(base(), "b", { page: 0, index: 1 }).pages, base().pages);
});

test("moveItem to another page takes the item from the one and puts it in the other, nothing else moved", () => {
    assert.deepEqual(L.moveItem(base(), "b", { page: 1, index: 1 }).pages, [["a", "c", "d"], ["e", "b", PAIR, "i"], ["j"]]);
    assert.deepEqual(L.moveItem(base(), "i", { page: 0, index: 0 }).pages, [["i", "a", "b", "c", "d"], ["e", PAIR], ["j"]]);
});

test("moveItem to a page past the last makes a new last page of that item alone", () => {
    assert.deepEqual(L.moveItem(base(), "c", { page: 3, index: 0 }).pages, [["a", "b", "d"], ["e", PAIR, "i"], ["j"], ["c"]]);
    assert.deepEqual(L.moveItem(base(), "c", { page: 99, index: 7 }).pages, [["a", "b", "d"], ["e", PAIR, "i"], ["j"], ["c"]]);
});

test("moveItem: the page it emptied goes; asked not to tidy, the page stays, empty", () => {
    assert.deepEqual(L.moveItem(base(), "j", { page: 0, index: 0 }).pages, [["j", "a", "b", "c", "d"], ["e", PAIR, "i"]]);
    assert.deepEqual(L.moveItem(base(), "j", { page: 0, index: 0 }, { tidy: false }).pages, [["j", "a", "b", "c", "d"], ["e", PAIR, "i"], []]);
    // (The only item of the last page, sent to "a new page", is where it was.)
    assert.deepEqual(L.moveItem(base(), "j", { page: 3, index: 0 }).pages, base().pages);
});

test("moveItem moves a folder whole: its id, its name, its apps in their order", () => {
    assert.deepEqual(L.moveItem(base(), "f:1", { page: 0, index: 0 }).pages, [[PAIR, "a", "b", "c", "d"], ["e", "i"], ["j"]]);
});

test("moveItem: an index past the end is the end, one before the start is the start", () => {
    assert.deepEqual(L.moveItem(base(), "a", { page: 0, index: 99 }).pages[0], ["b", "c", "d", "a"]);
    assert.deepEqual(L.moveItem(base(), "c", { page: 0, index: -5 }).pages[0], ["c", "a", "b", "d"]);
    assert.deepEqual(L.moveItem(base(), "a", { page: 1, index: 99 }).pages[1], ["e", PAIR, "i", "a"]);
});

test("moveItem refuses what does not stand on a page: the same state comes back", () => {
    const state = base();
    assert.equal(L.moveItem(state, "nobody", { page: 0, index: 0 }), state);
    assert.equal(L.moveItem(state, "g", { page: 0, index: 0 }), state);
});

test("dropOnApp makes a folder of the two where the second stood, and the dropped app is nowhere else", () => {
    // (Dropped from before its target on the same page.)
    assert.deepEqual(L.dropOnApp(base(), "b", "d").pages, [["a", "c", F("f:2", "Folder", "d", "b")], ["e", PAIR, "i"], ["j"]]);
    // (From after it.)
    assert.deepEqual(L.dropOnApp(base(), "d", "a").pages, [[F("f:2", "Folder", "a", "d"), "b", "c"], ["e", PAIR, "i"], ["j"]]);
    // (From another page, which it leaves empty: the page goes.)
    assert.deepEqual(L.dropOnApp(base(), "j", "c").pages, [["a", "b", F("f:2", "Folder", "c", "j"), "d"], ["e", PAIR, "i"]]);
});

test("dropOnApp takes an app that was inside a folder out of that folder", () => {
    assert.deepEqual(L.dropOnApp(base(), "g", "e").pages, [["a", "b", "c", "d"], [F("f:2", "Folder", "e", "g"), F("f:1", "Pair", "h"), "i"], ["j"]]);
});

test("dropOnApp refuses: onto itself, onto or of a folder, onto an app inside a folder, of or onto what is not there", () => {
    const state = base();
    assert.equal(L.dropOnApp(state, "a", "a"), state);
    assert.equal(L.dropOnApp(state, "a", "f:1"), state);
    assert.equal(L.dropOnApp(state, "f:1", "a"), state);
    assert.equal(L.dropOnApp(state, "a", "g"), state);
    assert.equal(L.dropOnApp(state, "a", "nobody"), state);
    assert.equal(L.dropOnApp(state, "nobody", "a"), state);
});

test("a new folder's id is no other folder's, also after a folder has gone", () => {
    let state = L.dropOnApp(base(), "a", "b");
    state = L.dropOnApp(state, "c", "d");
    assert.deepEqual(state.pages[0], [F("f:2", "Folder", "b", "a"), F("f:3", "Folder", "d", "c")]);
    // (The folder with the lowest number goes; the next one made is not given a number that is in use.)
    state = L.removeApp(L.removeApp(state, "g"), "h");
    state = L.dropOnApp(state, "e", "i");
    const ids = state.pages.flat().filter(L.isFolder).map((folder) => folder.id);
    assert.deepEqual(ids, ["f:2", "f:3", "f:4"]);
});

test("dropOnFolder puts the app last in the folder and nowhere else", () => {
    assert.deepEqual(L.dropOnFolder(base(), "a", "f:1").pages, [["b", "c", "d"], ["e", F("f:1", "Pair", "g", "h", "a"), "i"], ["j"]]);
    assert.deepEqual(L.dropOnFolder(base(), "j", "f:1").pages, [["a", "b", "c", "d"], ["e", F("f:1", "Pair", "g", "h", "j"), "i"]]);
    // (Out of one folder into another; the first, emptied, goes.)
    const two = S(["a", F("f:1", "One", "g"), F("f:2", "Two", "h")]);
    assert.deepEqual(L.dropOnFolder(two, "g", "f:2").pages, [["a", F("f:2", "Two", "h", "g")]]);
});

test("dropOnFolder refuses: an app already in that folder, a folder, what is not a folder, what is not there", () => {
    const state = base();
    assert.equal(L.dropOnFolder(state, "g", "f:1"), state);
    assert.equal(L.dropOnFolder(state, "f:1", "f:1"), state);
    assert.equal(L.dropOnFolder(state, "a", "b"), state);
    assert.equal(L.dropOnFolder(state, "a", "f:9"), state);
    assert.equal(L.dropOnFolder(state, "nobody", "f:1"), state);
    const two = S([F("f:1", "One", "g"), F("f:2", "Two", "h")]);
    assert.equal(L.dropOnFolder(two, "f:1", "f:2"), two);
});

test("takeOut stands the app on the page; the folder keeps the rest, and with one app left is still a folder", () => {
    const one = L.takeOut(base(), "g", { page: 0, index: 1 });
    assert.deepEqual(one.pages, [["a", "g", "b", "c", "d"], ["e", F("f:1", "Pair", "h"), "i"], ["j"]]);
    // (The last one out: the folder goes. Asked not to tidy, it stays, empty.)
    assert.deepEqual(L.takeOut(one, "h", { page: 1, index: 0 }).pages, [["a", "g", "b", "c", "d"], ["h", "e", "i"], ["j"]]);
    assert.deepEqual(L.takeOut(one, "h", { page: 1, index: 0 }, { tidy: false }).pages, [["a", "g", "b", "c", "d"], ["h", "e", F("f:1", "Pair"), "i"], ["j"]]);
    // (To a new page.)
    assert.deepEqual(L.takeOut(base(), "h", { page: 3, index: 0 }).pages, [["a", "b", "c", "d"], ["e", F("f:1", "Pair", "g"), "i"], ["j"], ["h"]]);
});

test("takeOut refuses an app that is not in a folder", () => {
    const state = base();
    assert.equal(L.takeOut(state, "a", { page: 1, index: 0 }), state);
    assert.equal(L.takeOut(state, "nobody", { page: 1, index: 0 }), state);
});

test("moveInFolder reorders inside the folder only", () => {
    const state = S(["a", F("f:1", "Three", "g", "h", "k"), "b"]);
    assert.deepEqual(L.moveInFolder(state, "g", 2).pages, [["a", F("f:1", "Three", "h", "k", "g"), "b"]]);
    assert.deepEqual(L.moveInFolder(state, "k", 0).pages, [["a", F("f:1", "Three", "k", "g", "h"), "b"]]);
    assert.deepEqual(L.moveInFolder(state, "g", 99).pages, [["a", F("f:1", "Three", "h", "k", "g"), "b"]]);
    assert.equal(L.moveInFolder(state, "a", 0), state);
    // (Another folder on the page is left as it is.)
    const two = S([F("f:1", "One", "g", "h"), F("f:2", "Two", "x", "y")]);
    assert.deepEqual(L.moveInFolder(two, "h", 0).pages, [[F("f:1", "One", "h", "g"), F("f:2", "Two", "x", "y")]]);
});

test("renameFolder changes the name and nothing else: the apps keep their order, the folder its place and id", () => {
    // (The apps are deliberately not in the alphabet's order.)
    const state = S(["a", F("f:1", "Folder", "z", "m", "b"), "c"], ["d"]);
    assert.deepEqual(L.renameFolder(state, "f:1", "Money").pages, [["a", F("f:1", "Money", "z", "m", "b"), "c"], ["d"]]);
});

test("renameFolder keeps what was typed, less the spaces around it, cut at the longest name", () => {
    const state = S([F("f:1", "Folder", "a", "b")]);
    const named = (name: string) => (L.renameFolder(state, "f:1", name).pages[0][0] as L.Folder).name;
    assert.equal(named("  Money  "), "Money");
    assert.equal(named("my OWN  things"), "my OWN  things");
    assert.equal(named("x".repeat(40)), "x".repeat(30));
    // (Thirty as a person counts: a sign that takes two code units is one.)
    assert.equal(named("😀".repeat(31)), "😀".repeat(30));
});

test("renameFolder: an empty name is the default name", () => {
    const state = S([F("f:1", "Money", "a", "b")]);
    assert.equal((L.renameFolder(state, "f:1", "").pages[0][0] as L.Folder).name, "Folder");
    assert.equal((L.renameFolder(state, "f:1", "   ").pages[0][0] as L.Folder).name, "Folder");
    assert.equal(L.DEFAULT_FOLDER_NAME, "Folder");
});

test("renameFolder refuses what is not a folder", () => {
    const state = base();
    assert.equal(L.renameFolder(state, "a", "Money"), state);
    assert.equal(L.renameFolder(state, "f:9", "Money"), state);
});

test("removeApp takes the app away, from a page or from inside a folder, and what it left empty goes", () => {
    assert.deepEqual(L.removeApp(base(), "b").pages, [["a", "c", "d"], ["e", PAIR, "i"], ["j"]]);
    assert.deepEqual(L.removeApp(base(), "g").pages, [["a", "b", "c", "d"], ["e", F("f:1", "Pair", "h"), "i"], ["j"]]);
    assert.deepEqual(L.removeApp(L.removeApp(base(), "g"), "h").pages, [["a", "b", "c", "d"], ["e", "i"], ["j"]]);
    assert.deepEqual(L.removeApp(base(), "j").pages, [["a", "b", "c", "d"], ["e", PAIR, "i"]]);
    // (The last app of all: one empty page is left.)
    assert.deepEqual(L.removeApp(S(["a"]), "a").pages, [[]]);
});

test("removeApp refuses a folder and what is not there", () => {
    const state = base();
    assert.equal(L.removeApp(state, "f:1"), state);
    assert.equal(L.removeApp(state, "nobody"), state);
});

test("addApp puts a new app at the end of the last page; one already held stays where it is", () => {
    assert.deepEqual(L.addApp(base(), "k").pages, [["a", "b", "c", "d"], ["e", PAIR, "i"], ["j", "k"]]);
    assert.deepEqual(L.addApp(L.blank(), "k").pages, [["k"]]);
    const state = base();
    assert.equal(L.addApp(state, "a"), state);
    assert.equal(L.addApp(state, "g"), state);
    assert.equal(L.addApp(state, ""), state);
    assert.equal(L.addApp(state, "f:7"), state);
});

test("screens cuts each page into screens of the device's capacity, every item kept, in order", () => {
    const state = S(["a", "b", "c", "d", "e", "f", "g"], ["h", F("f:1", "Pair", "x", "y")]);
    assert.deepEqual(L.screens(state, 3), [
        { page: 0, offset: 0, items: ["a", "b", "c"] },
        { page: 0, offset: 3, items: ["d", "e", "f"] },
        { page: 0, offset: 6, items: ["g"] },
        { page: 1, offset: 0, items: ["h", F("f:1", "Pair", "x", "y")] },
    ]);
    // (A page that fits exactly is not followed by an empty screen.)
    assert.deepEqual(L.screens(S(["a", "b", "c"]), 3), [{ page: 0, offset: 0, items: ["a", "b", "c"] }]);
});

test("screens: a device with room for a whole page shows it as one screen; the layout itself is the same", () => {
    const state = S(["a", "b", "c", "d", "e", "f", "g"], ["h"]);
    assert.deepEqual(L.screens(state, 24), [
        { page: 0, offset: 0, items: ["a", "b", "c", "d", "e", "f", "g"] },
        { page: 1, offset: 0, items: ["h"] },
    ]);
    assert.deepEqual(state.pages, [["a", "b", "c", "d", "e", "f", "g"], ["h"]]);
});

test("screens: an empty page is one empty screen, and a capacity that is no number of icons counts as one", () => {
    assert.deepEqual(L.screens(L.blank(), 8), [{ page: 0, offset: 0, items: [] }]);
    assert.deepEqual(L.screens(S(["a"], [], ["b"]), 8).map((screen) => screen.items), [["a"], [], ["b"]]);
    assert.deepEqual(L.screens(S(["a", "b"]), 0).map((screen) => screen.items), [["a"], ["b"]]);
});

test("screenOf says which screen shows an item; an app in a folder is where its folder is", () => {
    const state = S(["a", "b", "c", "d", "e"], ["h", F("f:1", "Pair", "x", "y")]);
    assert.equal(L.screenOf(state, 2, "a"), 0);
    assert.equal(L.screenOf(state, 2, "c"), 1);
    assert.equal(L.screenOf(state, 2, "e"), 2);
    assert.equal(L.screenOf(state, 2, "f:1"), 3);
    assert.equal(L.screenOf(state, 2, "y"), 3);
    assert.equal(L.screenOf(state, 2, "nobody"), -1);
});

test("find says where an item is: on a page, or inside a folder with the folder's id and the place in it", () => {
    assert.deepEqual(L.find(base(), "c"), { page: 0, index: 2, item: "c" });
    assert.deepEqual(L.find(base(), "f:1"), { page: 1, index: 1, item: PAIR });
    // (The place in the folder is not the folder's place on its page: "g" is first in a folder that stands second.)
    assert.deepEqual(L.find(base(), "g"), { page: 1, index: 1, item: "g", folder: "f:1", slot: 0 });
    assert.deepEqual(L.find(S(["a", "b", F("f:1", "Pair", "g", "h")]), "h"), { page: 0, index: 2, item: "h", folder: "f:1", slot: 1 });
    assert.equal(L.find(base(), "nobody"), undefined);
});

test("appsOf lists every app once, in the order a person meets them", () => {
    assert.deepEqual(L.appsOf(base()), ["a", "b", "c", "d", "e", "g", "h", "i", "j"]);
    assert.deepEqual(L.appsOf(L.blank()), []);
});

test("tidy takes away empty folders and empty pages, and leaves one page when nothing is left", () => {
    assert.deepEqual(L.tidy(S(["a", F("f:1", "Gone")], [], ["b"])).pages, [["a"], ["b"]]);
    assert.deepEqual(L.tidy(S([F("f:1", "Gone")], [])).pages, [[]]);
});

test("normalize makes a layout of anything stored: what is not an app or a folder of apps is left out", () => {
    assert.deepEqual(L.normalize(undefined).pages, [[]]);
    assert.deepEqual(L.normalize({ pages: "no" }).pages, [[]]);
    const stored = { pages: [["a", 7, null, "", "f:3", { name: "No apps" }, { id: "f:1", name: "Empty", apps: [] }], "no", [], ["b"]] };
    assert.deepEqual(L.normalize(stored).pages, [["a"], ["b"]]);
});

test("normalize: an app named twice stands where it was named first", () => {
    const stored = { pages: [["a", "b", "a"], [{ id: "f:1", name: "Pair", apps: ["b", "c", "c"] }, "c", "d"]] };
    assert.deepEqual(L.normalize(stored).pages, [["a", "b"], [F("f:1", "Pair", "c"), "d"]]);
});

test("normalize: every folder ends with an id of its own and a name", () => {
    const stored = { pages: [[{ id: "f:2", name: "Two", apps: ["a"] }, { id: "f:2", name: "  ", apps: ["b"] }, { apps: ["c"] }, { id: "mine", name: "Kept", apps: ["d"] }]] };
    assert.deepEqual(L.normalize(stored).pages, [[F("f:2", "Two", "a"), F("f:3", "Folder", "b"), F("f:4", "Folder", "c"), F("f:5", "Kept", "d")]]);
});

test("reconcile drops the apps the person no longer has and puts the new ones at the end of the last page", () => {
    const next = L.reconcile(base(), ["a", "c", "d", "e", "h", "i", "j", "k", "m"]);
    assert.deepEqual(next.pages, [["a", "c", "d"], ["e", F("f:1", "Pair", "h"), "i"], ["j", "k", "m"]]);
    // (Nothing to do: the layout is as it was.)
    assert.deepEqual(L.reconcile(base(), L.appsOf(base())).pages, base().pages);
});

test("a long run of operations: every app is always held exactly once, and nothing empty is left", () => {
    const APPS = "abcdefghijklmnop".split("");
    let seed = 20261218;
    const pick = (n: number) => {
        seed = (Math.imul(seed, 1103515245) + 12345) >>> 0;
        return (seed >>> 8) % n;
    };
    const any = <T>(list: readonly T[]): T => list[pick(list.length)];
    let state = S(APPS.slice(0, 7), APPS.slice(7, 12));
    const held = new Set(APPS.slice(0, 12));
    for (let step = 0; step < 1500; step++) {
        const folders = state.pages.flat().filter(L.isFolder).map((folder) => folder.id);
        const keys = [...APPS, ...folders, "nobody"];
        const to = { page: pick(state.pages.length + 2), index: pick(9) };
        const before = state;
        const what = pick(9);
        let next: L.Layout;
        if (what === 0) next = L.moveItem(state, any(keys), to);
        else if (what === 1) next = L.dropOnApp(state, any(keys), any(keys));
        else if (what === 2) next = L.dropOnFolder(state, any(keys), any(keys));
        else if (what === 3) next = L.takeOut(state, any(keys), to);
        else if (what === 4) next = L.moveInFolder(state, any(keys), pick(5));
        else if (what === 5) next = L.renameFolder(state, any(keys), any(["", "Money", " x "]));
        else if (what === 6) {
            const app = any(APPS);
            next = L.removeApp(state, app);
            if (next !== state) held.delete(app);
        } else if (what === 7) {
            const app = any(APPS);
            next = L.addApp(state, app);
            if (next !== state) held.add(app);
        } else next = L.tidy(L.moveItem(state, any(keys), to, { tidy: false }));
        state = frozen(next);
        const where = `step ${step}, operation ${what}, from ${JSON.stringify(before.pages)}`;
        assert.deepEqual([...L.appsOf(state)].sort(), [...held].sort(), `every app exactly once: ${where}`);
        const all = state.pages.flat();
        assert.ok(all.every((item) => (L.isFolder(item) ? item.apps.length > 0 && item.apps.every((app) => typeof app === "string") && item.name.length > 0 : typeof item === "string")), `no empty folder, no folder in a folder: ${where}`);
        assert.ok(state.pages.length === 1 || state.pages.every((items) => items.length > 0), `no empty page: ${where}`);
        const ids = all.filter(L.isFolder).map((folder) => folder.id);
        assert.equal(new Set(ids).size, ids.length, `each folder its own id: ${where}`);
        const capacity = 1 + pick(6);
        const shown = L.screens(state, capacity);
        assert.ok(shown.every((screen) => screen.items.length <= capacity), `no screen over its capacity: ${where}`);
        assert.deepEqual(state.pages.map((_items, page) => shown.filter((screen) => screen.page === page).flatMap((screen) => screen.items)), state.pages, `the screens of a page are the page: ${where}`);
    }
});
