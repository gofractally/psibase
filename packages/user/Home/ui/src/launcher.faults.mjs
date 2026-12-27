// Plants faults in the launcher's pure parts, one at a time, and says which tests each turns red: the layout model
// (launcher-layout.ts), what a device's screen, a pointer and an arrow key make of it (launcher-geometry.ts), and what
// is taken of a layout that was kept (launcher-kept.ts).
//
//   node src/launcher.faults.mjs        (from packages/user/Home/ui; Node 22, offline)
//
// A fault here is what a careless edit makes: the functions keep their names and what they take, and do the wrong
// thing. Each part and its tests are copied to a scratch folder of this run's own, inside this package (so that the
// tests' imports resolve) and outside `src` (so that no other run of the suite meets them); each fault is put into
// a copy of its own, ONE run of the tests goes over all the copies (four at a time at most), and the folder is
// removed when the run ends, however it ends. A fault that leaves every test green is a hole in the tests, and a
// test no fault turns red shows nothing: either is printed and the run fails.
import { spawnSync } from "node:child_process";
import { copyFileSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const here = path.dirname(fileURLToPath(import.meta.url));
const pkg = path.resolve(here, "..");

/** [what goes wrong, the text as it is (it must be there exactly once), the text with the fault]. */
const LAYOUT_FAULTS = [
    ["a move loses the item", "const next = { pages: withAt(pages, taken as Item, to) };", "const next = { pages };"],
    ["a move doubles the item (it stays where it was, too)", "const next = { pages: withAt(pages, taken as Item, to) };", "const next = { pages: withAt(state.pages, taken as Item, to) };"],
    ["a move cannot put an item last", "items.splice(within(whole(to?.index, items.length), 0, items.length), 0, item);", "items.splice(within(whole(to?.index, items.length), 0, items.length - 1), 0, item);"],
    ["a move to a new page lands in the last page", "const page = within(whole(to?.page, pages.length), 0, pages.length);", "const page = within(whole(to?.page, pages.length), 0, pages.length - 1);"],
    ["the page a move emptied stays", "return options?.tidy === false ? next : tidy(next);", "return next;"],
    ["a move tidies though asked not to (the page under the pointer goes)", "return options?.tidy === false ? next : tidy(next);", "return tidy(next);"],
    ["moveItem takes an app out of a folder without being asked", "if (!at || at.folder) return state;\n    return placed(state, key, to, options);", "if (!at) return state;\n    return placed(state, key, to, options);"],
    ["takeOut moves an app that stands on a page", "if (!at || !at.folder) return state;\n    return placed(state, app, to, options);", "if (!at) return state;\n    return placed(state, app, to, options);"],
    ["takeOut stands an app that is nowhere on a page", "if (!at || !at.folder) return state;\n    return placed(state, app, to, options);", "if (at && !at.folder) return state;\n    return placed(state, app, to, options);"],
    ["renaming an app answers with a new layout, not the one it was given", "if (!at || !isFolder(at.item)) return state;", "if (!at) return state;"],
    ["renaming a folder that is not there answers with a new layout", "if (!at || !isFolder(at.item)) return state;", "if (at && !isFolder(at.item)) return state;"],
    ["a folder made of one app", "apps: [target, app] };", "apps: [app] };"],
    ["a new folder holds its two the wrong way round", "apps: [target, app] };", "apps: [app, target] };"],
    ["a new folder has no name", "name: DEFAULT_FOLDER_NAME, apps: [target, app]", 'name: "", apps: [target, app]'],
    ["an app in two places after a drop onto an app", "const { pages } = without(state, app);\n    return tidy({ pages: pages.map((items) => items.map((item) => (item === target", "const { pages } = state;\n    return tidy({ pages: pages.map((items) => items.map((item) => (item === target"],
    ["an app dropped onto itself is taken (lost)", "if (!from || !onto || app === target) return state;", "if (!from || !onto) return state;"],
    ["an app dropped onto an app inside a folder is taken (lost)", "if (isFolder(from.item) || isFolder(onto.item) || onto.folder) return state;", "if (isFolder(from.item) || isFolder(onto.item)) return state;"],
    ["a folder dropped onto an app goes into a folder", "if (isFolder(from.item) || isFolder(onto.item) || onto.folder) return state;", "if (isFolder(onto.item) || onto.folder) return state;"],
    ["a new folder takes an id that is in use", "return `f:${top + 1}`;", 'return "f:1";'],
    ["an app in two places after a drop onto a folder", "const { pages } = without(state, app);\n    return tidy({ pages: pages.map((items) => items.map((item) => (isFolder(item) && item.id === folderId ? { ...item, apps: [...item.apps, app] }", "const { pages } = state;\n    return tidy({ pages: pages.map((items) => items.map((item) => (isFolder(item) && item.id === folderId ? { ...item, apps: [...item.apps, app] }"],
    ["a drop onto a folder puts the app first", "apps: [...item.apps, app] }", "apps: [app, ...item.apps] }"],
    ["an app dropped onto the folder it is in is put there twice over", " || from.folder === folderId) return state;", ") return state;"],
    ["a folder dropped onto a folder goes inside it", "if (!from || !onto || isFolder(from.item) || !isFolder(onto.item)", "if (!from || !onto || !isFolder(onto.item)"],
    ["a rename puts the folder's apps in the alphabet's order", "{ ...item, name: nameOf(name) }", "{ ...item, name: nameOf(name), apps: [...item.apps].sort() }"],
    ["a rename keeps an empty name", ".trim() || DEFAULT_FOLDER_NAME;", ".trim();"],
    ["a rename turns what was typed to small letters", 'String(name ?? "").trim()]', 'String(name ?? "").trim().toLowerCase()]'],
    ["a rename does not cut a long name", ".slice(0, MAX_FOLDER_NAME).join", ".join"],
    ["a rename counts code units, cutting a sign in two", '[...String(name ?? "").trim()].slice(0, MAX_FOLDER_NAME).join("")', 'String(name ?? "").trim().slice(0, MAX_FOLDER_NAME)'],
    ["an app is lost when its folder is left with one", "item.apps.length > 0)).filter", "item.apps.length > 1)).filter"],
    ["taking an app out changes the folder it was given (the state is not left as it was)", "kept.push({ ...item, apps: item.apps.filter((app) => app !== key) });", "(item.apps as string[]).splice(item.apps.indexOf(key), 1);\n                kept.push(item);"],
    ["moving inside a folder doubles the app", "const apps = item.apps.filter((other) => other !== app);", "const apps = item.apps.slice();"],
    ["moving inside a folder reorders every folder", "if (!isFolder(item) || item.id !== at.folder) return item;", "if (!isFolder(item)) return item;"],
    ["removing the last app of a folder leaves the empty folder", "return tidy({ pages: without(state, app).pages });", "return { pages: without(state, app).pages };"],
    ["removeApp removes a whole folder", "if (!at || isFolder(at.item)) return state;\n    return tidy({ pages: without(state, app).pages });", "if (!at) return state;\n    return tidy({ pages: without(state, app).pages });"],
    ["an added app that is already held is held twice", "if (!isApp(app) || find(state, app)) return state;", "if (!isApp(app)) return state;"],
    ["an added app goes to the first page", "const last = state.pages.length - 1;", "const last = 0;"],
    ["an added app goes to the front of the last page", "at === last ? [...items, app] : items", "at === last ? [app, ...items] : items"],
    ["screens drops the overflow", "const parts = Math.max(1, Math.ceil(items.length / room));", "const parts = 1;"],
    ["screens changes the order", "items.slice(part * room, (part + 1) * room) });", "items.slice(part * room, (part + 1) * room).reverse() });"],
    ["screens drops the item at each cut", "items.slice(part * room, (part + 1) * room) });", "items.slice(part * room, (part + 1) * room - 1) });"],
    ["screens shows no screen for an empty page", "const parts = Math.max(1, Math.ceil(items.length / room));", "const parts = Math.ceil(items.length / room);"],
    ["screens says the wrong place for a screen's first item", "out.push({ page, offset: part * room,", "out.push({ page, offset: part,"],
    ["screenOf is one off at a cut", "at.index >= screen.offset && at.index < screen.offset + screen.items.length", "at.index > screen.offset && at.index <= screen.offset + screen.items.length"],
    ["find says the wrong place inside a folder", "return { page, index, item: key, folder: item.id, slot };", "return { page, index, item: key, folder: item.id, slot: index };"],
    ["appsOf leaves out the apps in folders", "(isFolder(item) ? item.apps : [item])", "(isFolder(item) ? [] : [item])"],
    ["tidy keeps empty pages", ".filter((items) => items.length > 0);\n    return { pages: pages.length ? pages : [[]] };\n}\n\n/** The pages without", ";\n    return { pages: pages.length ? pages : [[]] };\n}\n\n/** The pages without"],
    ["a stored layout keeps an app named twice", "const fresh = (app: unknown): app is string => isApp(app) && !seen.has(app) && Boolean(seen.add(app));", "const fresh = (app: unknown): app is string => isApp(app);"],
    ["a stored layout keeps two folders with one id", "&& !ids.has(raw.id)) ids.add((folder.id = raw.id));", ") ids.add((folder.id = raw.id));"],
    ["a stored layout keeps what is not an app", 'const isApp = (value: unknown): value is string => typeof value === "string" && value.length > 0 && !value.includes(":");', "const isApp = (value: unknown): value is string => Boolean(value) || value === 0;"],
    ["reconcile keeps apps the person no longer has", "for (const app of appsOf(state)) if (!had.has(app)) next = removeApp(next, app);", ""],
    ["reconcile forgets the apps the layout has not seen", "for (const app of apps) next = addApp(next, app);", ""],
];

const GEOMETRY_FAULTS = [
    ["a wide window shows six across at most", "(narrow ? 80 : 104)), 4, 8);", "(narrow ? 80 : 104)), 4, 6);"],
    ["a cell grows with the window, past the largest", "const cw = Math.min(narrow ? 104 : 136, (W - 2 * side) / cols);", "const cw = (W - 2 * side) / cols;"],
    ["a low screen shows no row at all", "const rows = Math.max(1, Math.floor((H - top) / least));", "const rows = Math.floor((H - top) / least);"],
    ["a pager with no height is measured", "if (!(W > 0) || !(H > 0)) return undefined;", "if (!(W > 0)) return undefined;"],
    ["the rows spread over a high screen", "const rh = Math.max(least, Math.min(narrow ? 112 : 132, (H - top) / rows));", "const rh = Math.max(least, (H - top) / rows);"],
    ["a folder shows four across on a phone", "{ cols: 3, cw: 92, rh: 100 }", "{ cols: 4, cw: 92, rh: 100 }"],
    ["every screen's icons stand on the first screen", "x: n * geo.W + geo.left + (slot % geo.cols) * geo.cw", "x: geo.left + (slot % geo.cols) * geo.cw"],
    ["an icon's row is counted by the screen's rows, not its columns", "y: geo.top + Math.floor(slot / geo.cols) * geo.rh", "y: geo.top + Math.floor(slot / geo.rows) * geo.rh"],
    ["a folder's rows are as high as its cells are wide", "y: Math.floor(slot / fgeo.cols) * fgeo.rh });", "y: Math.floor(slot / fgeo.cols) * fgeo.cw });"],
    ["an open folder with one row is one row high", "Math.max(2, Math.ceil(apps / fgeo.cols)) * fgeo.rh", "Math.max(1, Math.ceil(apps / fgeo.cols)) * fgeo.rh"],
    ["there is no left edge", "(x < geo.edge ? -1 : x > geo.W - geo.edge ? 1 : 0)", "(x > geo.W - geo.edge ? 1 : 0)"],
    ["the right edge reaches twice as far", "x > geo.W - geo.edge ? 1 : 0)", "x > geo.W - 2 * geo.edge ? 1 : 0)"],
    ["an app held over the middle of another never goes into it", "if (side === 0 && app) return { wish: keyOf(under) };", ""],
    ["a folder in the air would go into what it is held over", "if (side === 0 && app) return { wish: keyOf(under) };", "if (side === 0) return { wish: keyOf(under) };"],
    ["the side that faces the gap takes the gap (the icons flicker under a pointer on its way to the middle)", "const facing = sameRow && (", "const facing = false && sameRow && ("],
    ["a side counts as facing the gap from another row", "const sameRow = gap >= 0 && gap < geo.cap && Math.floor(gap / geo.cols) === row;", "const sameRow = gap >= 0;"],
    ["a place on a later screen is said from the page's front", "!app ? { to: { page: screen.page, index: screen.offset + at }, wish: null }", "!app ? { to: { page: screen.page, index: at }, wish: null }"],
    ["a place is said on the page of the screen's number", "!app ? { to: { page: screen.page, index: screen.offset + at }, wish: null }", "!app ? { to: { page: front, index: screen.offset + at }, wish: null }"],
    ["over an empty cell nothing moves", "if (under === undefined) return { to: { page: screen.page, index: screen.offset + at }, wish: null };", "if (under === undefined) return { wish: null };"],
    ["an icon held over its own gap would go into itself", "if (keyOf(under) === dragged) return { wish: null };", ""],
    ["a pointer left of the grid is in a column that is not there", "const col = within(Math.floor(x / geo.cw), 0, geo.cols - 1);\n    const row = within(", "const col = Math.floor(x / geo.cw);\n    const row = within("],
    ["a pointer below the grid is in a row that is not there", "const row = within(Math.floor(y / geo.rh), 0, geo.rows - 1);", "const row = Math.floor(y / geo.rh);"],
    ["an item that is not in the layout is hovered like any other", "if (!screen || !from) return { wish: null };", "if (!screen) return { wish: null };\n    if (!from) return { wish: screen.items[0] === undefined ? null : keyOf(screen.items[0]) };"],
    ["an app out of a folder is taken to have a gap where its folder stands", "const gap = !from.folder && from.page === screen.page ? from.index - screen.offset : -1;", "const gap = from.page === screen.page ? from.index - screen.offset : -1;"],
    ["the preview is tidied under the pointer (the screens change their numbers)", "(preview, dragged, to, { tidy: false });", "(preview, dragged, to);"],
    ["a preview that moved nothing is a new one all the same", "if (!now || (!from.folder && now.page === from.page && now.index === from.index)) return preview;", "if (!now) return preview;"],
    ["an app dragged out of its folder stays in it", "const next = (from.folder ? takeOut : moveItem)(preview, dragged, to, { tidy: false });", "const next = moveItem(preview, dragged, to, { tidy: false });"],
    ["the same screen is looked for by its page alone", "screen.page === was.page && screen.offset === was.offset)", "screen.page === was.page)"],
    ["an edge turns to a screen before the first", "if (front + side < 0) return undefined;", ""],
    ["held at the last screen's edge, no page is made", "if (front + side < count) return { preview, to: front + side };", "if (front + side <= count) return { preview, to: front + side };"],
    ["a new page is made for an item that is all its page holds", "if (alone || pages[pages.length - 1].length === 0) return undefined;", "if (pages[pages.length - 1].length === 0) return undefined;"],
    ["a second empty page is made behind an empty one", "if (alone || pages[pages.length - 1].length === 0) return undefined;", "if (alone) return undefined;"],
    ["the new page's making tidies the preview", "{ page: pages.length, index: 0 }, { tidy: false }), to: front + side };", "{ page: pages.length, index: 0 }), to: front + side };"],
    ["an app out of its folder goes past the end of a full screen (onto the next)", "index: screen.offset + Math.min(screen.items.length, cap - 1) }, { tidy: false });", "index: screen.offset + screen.items.length }, { tidy: false });"],
    ["an app out of its folder goes to the page's front screen", "index: screen.offset + Math.min(screen.items.length, cap - 1) }, { tidy: false });", "index: Math.min(screen.items.length, cap - 1) }, { tidy: false });"],
    ["the folder an app left closes for good while the app is in the air", "Math.min(screen.items.length, cap - 1) }, { tidy: false });", "Math.min(screen.items.length, cap - 1) });"],
    ["in a folder, the row under the pointer counts as one place", "const to = Math.min(row * fgeo.cols + col, folder.apps.length - 1);", "const to = Math.min(row + col, folder.apps.length - 1);"],
    ["in a folder, a pointer right of the grid is in a column that is not there", "const col = within(Math.floor(x / fgeo.cw), 0, fgeo.cols - 1);", "const col = Math.max(0, Math.floor(x / fgeo.cw));"],
    ["a pointer over a folder moves an app of another folder", "if (!isFolder(folder) || !folder.apps.includes(dragged)) return preview;", "if (!isFolder(folder)) return preview;"],
    ["a pointer over the app's own place in a folder makes a new preview", "return folder.apps[to] === dragged ? preview : moveInFolder(preview, dragged, to);", "return moveInFolder(preview, dragged, to);"],
    ["what is let go is left untidied (an empty page, an empty folder stay)", "return { next: tidy(preview) };", "return { next: preview };"],
    ["a drop into a folder says a folder was made (it opens, its name ready to type)", "...(isFolder(target) ? {} : { made: into }) };", "made: into };"],
    ["a drop onto an app does not say a folder was made", "...(isFolder(target) ? {} : { made: into }) };", "};"],
    ["a drop into a folder does not say into which", "if (into) return { next: tried, into, ...", "if (into) return { next: tried, ..."],
    ["an app let go over the folder it was dragged out of goes back in, and the folder opens", "const into = tried !== layout ? find(tried, dragged)?.folder : undefined;", "const into = find(tried, dragged)?.folder;"],
    ["a drop onto a folder is made in the preview, not in the layout as it was", "dropOnFolder(layout, dragged, onto)", "dropOnFolder(preview, dragged, onto)"],
    ["a drop onto an app goes nowhere", "if (onto && target !== undefined) {", "if (onto && isFolder(target)) {"],
    ["right from a row's end goes to the next row", "return at % cols < cols - 1 && at + 1 < count ? at + 1 : undefined;", "return at + 1 < count ? at + 1 : undefined;"],
    ["left from a row's front goes to the row before", "return at % cols > 0 ? at - 1 : undefined;", "return at > 0 ? at - 1 : undefined;"],
    ["down over a short last row goes nowhere", "at + cols < count ? at + cols : row < Math.floor((count - 1) / cols) ? count - 1 : undefined;", "at + cols < count ? at + cols : undefined;"],
    ["down from the last row goes to the last icon", "row < Math.floor((count - 1) / cols) ? count - 1 : undefined;", "count - 1;"],
    ["up never reaches the first icon", "return at - cols >= 0 ? at - cols : undefined;", "return at - cols > 0 ? at - cols : undefined;"],
    ["focus past a screen's side goes to the next screen's first icon, whatever the row", "keyOf(next[Math.min(row * geo.cols, next.length - 1)]), turn: n + 1 };", "keyOf(next[0]), turn: n + 1 };"],
    ["focus back past a screen's side goes to the row's front, not its end", "Math.min(row * geo.cols + geo.cols - 1, last.length - 1)", "Math.min(row * geo.cols, last.length - 1)"],
    ["focus on the next screen does not say that the screen turns", "next.length - 1)]), turn: n + 1 };", "next.length - 1)]) };"],
    ["focus back says the wrong screen", "last.length - 1)]), turn: n - 1 };", "last.length - 1)]), turn: n };"],
    ["focus stays on a screen though the icon beside is there", "if (inside !== undefined) return { key: keyOf(list[inside]) };", ""],
    ["a picked-up icon's step tidies the preview", "return to ? moveItem(preview, key, to, { tidy: false }) : undefined;", "return to ? moveItem(preview, key, to) : undefined;"],
    ["a picked-up icon past a screen's side jumps to the page's front", "to = all[n + 1].page === at.page ? { page: at.page, index: at.index + 1 } : { page: all[n + 1].page, index: 0 };", "to = { page: all[n + 1].page, index: 0 };"],
    ["a picked-up icon that is all its page holds gets a new page", "else if (preview.pages[at.page].length > 1) to = { page: preview.pages.length, index: 0 };", "else to = { page: preview.pages.length, index: 0 };"],
    ["a picked-up icon never gets a new page", "else if (preview.pages[at.page].length > 1) to = { page: preview.pages.length, index: 0 };", ""],
    ["a picked-up icon back past a page's front goes to the front of the page before", "{ page: all[n - 1].page, index: all[n - 1].offset + all[n - 1].items.length };", "{ page: all[n - 1].page, index: 0 };"],
    ["a picked-up icon back past a screen's front on the same page jumps a page", "to = all[n - 1].page === at.page ? { page: at.page, index: at.index - 1 } : ", "to = "],
    ["a picked-up icon cannot go down onto a short last row", "else if (Math.floor(slot / geo.cols) < Math.floor((count - 1) / geo.cols)) to = { page: at.page, index: screen.offset + count - 1 };", ""],
    ["a picked-up icon cannot go up to the first place", "} else if (slot - geo.cols >= 0) to = { page: at.page, index: at.index - geo.cols };", "} else if (slot - geo.cols > 0) to = { page: at.page, index: at.index - geo.cols };"],
    ["a picked-up icon steps two to the right", "if (slot + 1 < count) to = { page: at.page, index: at.index + 1 };", "if (slot + 1 < count) to = { page: at.page, index: at.index + 2 };"],
    ["a picked-up icon in a folder steps as on a page (out of the folder's reach)", "if (at.folder) return undefined;\n    const all", "const all"],
    ["a picked-up app at a folder's end is moved all the same", "[arrow], 0, inside.apps.length - 1);", "[arrow], -1, inside.apps.length);"],
    ["in a folder, down is one place", "ArrowDown: fgeo.cols, ArrowUp: -fgeo.cols", "ArrowDown: 1, ArrowUp: -fgeo.cols"],
    ["in a folder, up is one place", "ArrowDown: fgeo.cols, ArrowUp: -fgeo.cols", "ArrowDown: fgeo.cols, ArrowUp: -1"],
    ["an app on a page is moved as one in a folder", "if (!isFolder(inside) || at.slot === undefined) return undefined;", "if (!isFolder(inside) || at.slot === undefined) return moveItem(preview, key, { page: at.page, index: at.index + 1 }, { tidy: false });"],
    ["what is typed is looked for with its spaces", "typed.trim().toLowerCase()", "typed.toLowerCase()"],
    ["what is typed is looked for with its capitals", "typed.trim().toLowerCase()", "typed.trim()"],
    ["an app is found by its account, not by the name a person reads", "nameOf(app).toLowerCase().includes(query)", "app.includes(query)"],
    ["a name's capitals hide it from the search", "nameOf(app).toLowerCase().includes(query)", "nameOf(app).includes(query)"],
    ["nothing typed finds every app", "(query ? apps.filter((app) => nameOf(app).toLowerCase().includes(query)) : [])", "apps.filter((app) => nameOf(app).toLowerCase().includes(query))"],
    ["an app inside a folder counts as an item on a page", "return at && !at.folder ? at.item : undefined;", "return at ? at.item : undefined;"],
    ["a long-press takes 0.3 s", "long: 500,", "long: 300,"],
    ["an app goes into another at once", "onto: 350,", "onto: 0,"],
    ["an edge turns the screen after 0.2 s", "edge: 650,", "edge: 200,"],
];

const KEPT_FAULTS = [
    ["anything that was kept is taken as a layout", "if (!value || typeof value !== \"object\" || !Array.isArray((value as { pages?: unknown }).pages)) return undefined;", "if (!value) return undefined;"],
    ["a kept layout is never taken", "return appsOf(layout).length > MAX_KEPT_APPS ? undefined : layout;", "return appsOf(layout).length >= 0 ? undefined : layout;"],
    ["what was kept is taken as it is, unchecked", "let layout = normalize(value);", "let layout = value as Layout;"],
    ["a name that cannot be an app's is kept", "if (!isApp(app)) layout = removeApp(layout, app);", "if (!isApp(app)) layout = removeApp(layout, \"\");"],
    ["every app named is taken out", "if (!isApp(app)) layout = removeApp(layout, app);", "layout = removeApp(layout, app);"],
    ["no bound on the apps a kept layout names", "return appsOf(layout).length > MAX_KEPT_APPS ? undefined : layout;", "return layout;"],
    ["the bound counts the items of the pages, not the apps", "return appsOf(layout).length > MAX_KEPT_APPS ? undefined : layout;", "return layout.pages.flat().length > MAX_KEPT_APPS ? undefined : layout;"],
    ["the bound is one too low", "return appsOf(layout).length > MAX_KEPT_APPS ? undefined : layout;", "return appsOf(layout).length >= MAX_KEPT_APPS ? undefined : layout;"],
];

/** The parts: the file the faults go into, its tests, and what else the copy needs beside it. */
const SETS = [
    { name: "layout", model: "launcher-layout.ts", tests: "launcher-layout.test.ts", beside: [], faults: LAYOUT_FAULTS },
    { name: "geometry", model: "launcher-geometry.ts", tests: "launcher-geometry.test.ts", beside: ["launcher-layout.ts"], faults: GEOMETRY_FAULTS },
    { name: "kept", model: "launcher-kept.ts", tests: "launcher-kept.test.ts", beside: ["launcher-layout.ts"], faults: KEPT_FAULTS },
];
/** `node src/launcher.faults.mjs geometry`: one part only. */
const only = process.argv[2];
const sets = SETS.filter((set) => !only || set.name === only);
if (!sets.length) throw new Error(`no such part: ${only} (${SETS.map((set) => set.name).join(", ")})`);

mkdirSync(path.join(pkg, ".tmp"), { recursive: true });
const PREFIX = path.join(pkg, ".tmp", "launcher-faults-");
const scratch = mkdtempSync(PREFIX);
const clean = () => {
    // (Only this run's own folder, made above.)
    if (scratch.startsWith(PREFIX) && scratch.length > PREFIX.length) rmSync(scratch, { recursive: true, force: true });
};
for (const signal of ["SIGINT", "SIGTERM", "SIGHUP"]) process.on(signal, () => (clean(), process.exit(130)));

const tag = (set, n) => `${set.name}-${String(n).padStart(3, "0")}`;
let holes = 0;
/** The tests no planted fault has turned red: a test that stays here shows nothing. */
const idle = [];
try {
    for (const set of sets) {
        const source = readFileSync(path.join(here, set.model), "utf8");
        // (Copy 000 is the part as it is: every test must be green there.)
        const copies = [source, ...set.faults.map(([what, as, faulty]) => {
            const times = source.split(as).length - 1;
            if (times !== 1) throw new Error(`"${what}": the text to change is in ${set.model} ${times} times, not once:\n${as}`);
            return source.replace(as, () => faulty);
        })];
        copies.forEach((model, n) => {
            // (Under `src`, where this package's own configuration of the tests looks for them.)
            const dir = path.join(scratch, "src", tag(set, n));
            mkdirSync(dir, { recursive: true });
            writeFileSync(path.join(dir, set.model), model);
            for (const file of [set.tests, ...set.beside]) copyFileSync(path.join(here, file), path.join(dir, file));
        });
    }
    const report = path.join(scratch, "report.json");
    const run = spawnSync("yarn", ["vitest", "run", "--root", scratch, "--maxWorkers=4", "--minWorkers=1", "--reporter=json", `--outputFile=${report}`], { cwd: pkg, encoding: "utf8", timeout: 600_000, env: { ...process.env, YARN_ENABLE_NETWORK: "0" } });
    if (run.error) throw run.error;
    let results;
    try {
        results = JSON.parse(readFileSync(report, "utf8")).testResults;
    } catch {
        throw new Error(`the tests did not run:\n${run.stdout}\n${run.stderr}`);
    }
    for (const set of sets) {
        /** The names of the tests of copy `n`: all of them, and the failed ones. */
        const of = (n) => {
            const file = results.find((one) => path.basename(path.dirname(one.name)) === tag(set, n));
            if (!file || !file.assertionResults.length) throw new Error(`copy ${tag(set, n)} was not run:\n${file?.message ?? run.stderr}`);
            return { every: file.assertionResults.map((test) => test.title), failed: file.assertionResults.filter((test) => test.status !== "passed").map((test) => test.title) };
        };
        const sound = of(0);
        if (sound.failed.length) throw new Error(`${set.tests} is red before any fault is planted: ${sound.failed.join("; ")}`);
        console.log(`\n${set.model}\nno fault planted: every test green\n`);
        let left = sound.every.slice();
        set.faults.forEach(([what], at) => {
            const { failed } = of(at + 1);
            if (!failed.length) holes++;
            left = left.filter((name) => !failed.includes(name));
            console.log(`${failed.length ? "RED  " : "GREEN"} ${what}`);
            for (const name of failed) console.log(`        -> ${name}`);
        });
        idle.push(...left.map((name) => `${set.tests}: ${name}`));
    }
} finally {
    clean();
}
console.log(holes ? `\n${holes} FAULT(S) NO TEST SAW` : "\nevery planted fault turned a test red");
console.log(idle.length ? `${idle.length} TEST(S) NO PLANTED FAULT TURNED RED:\n${idle.map((name) => `        ${name}`).join("\n")}` : "every test was turned red by a planted fault");
process.exit(holes || idle.length ? 1 : 0);
