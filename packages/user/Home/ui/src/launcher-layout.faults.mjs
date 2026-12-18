// Plants faults in the launcher's layout model, one at a time, and says which tests each turns red.
//
//   node src/launcher-layout.faults.mjs        (from packages/user/Home/ui; Node 22, offline)
//
// A fault here is what a careless edit makes: the functions keep their names and what they take, and do the wrong
// thing. The model and its tests are copied to a scratch folder of this run's own, inside this package (so that the
// tests' imports resolve) and outside `src` (so that no other run of the suite meets them); each fault is put into
// a copy of its own, ONE run of the tests goes over all the copies, and the folder is removed when the run ends,
// however it ends. A fault that leaves every test green is a hole in the tests, and a test no fault turns red shows
// nothing: either is printed and the run fails.
import { spawnSync } from "node:child_process";
import { copyFileSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const here = path.dirname(fileURLToPath(import.meta.url));
const pkg = path.resolve(here, "..");
const MODEL = "launcher-layout.ts";
const TESTS = "launcher-layout.test.ts";
const source = readFileSync(path.join(here, MODEL), "utf8");

/** [what goes wrong, the text as it is (it must be there exactly once), the text with the fault]. */
const FAULTS = [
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

mkdirSync(path.join(pkg, ".tmp"), { recursive: true });
const PREFIX = path.join(pkg, ".tmp", "launcher-layout-faults-");
const scratch = mkdtempSync(PREFIX);
const clean = () => {
    // (Only this run's own folder, made above.)
    if (scratch.startsWith(PREFIX) && scratch.length > PREFIX.length) rmSync(scratch, { recursive: true, force: true });
};
for (const signal of ["SIGINT", "SIGTERM", "SIGHUP"]) process.on(signal, () => (clean(), process.exit(130)));

let holes = 0;
/** The tests no planted fault has turned red: a test that stays here shows nothing. */
let idle = [];
try {
    // (Folder 000 is the model as it is: every test must be green there.)
    const copies = [["no fault planted", source], ...FAULTS.map(([what, as, faulty]) => {
        const times = source.split(as).length - 1;
        if (times !== 1) throw new Error(`"${what}": the text to change is in ${MODEL} ${times} times, not once:\n${as}`);
        return [what, source.replace(as, () => faulty)];
    })];
    copies.forEach(([, model], n) => {
        // (Under `src`, where this package's own configuration of the tests looks for them.)
        const dir = path.join(scratch, "src", String(n).padStart(3, "0"));
        mkdirSync(dir, { recursive: true });
        writeFileSync(path.join(dir, MODEL), model);
        copyFileSync(path.join(here, TESTS), path.join(dir, TESTS));
    });
    const report = path.join(scratch, "report.json");
    const run = spawnSync("yarn", ["vitest", "run", "--root", scratch, "--reporter=json", `--outputFile=${report}`], { cwd: pkg, encoding: "utf8", timeout: 600_000, env: { ...process.env, YARN_ENABLE_NETWORK: "0" } });
    if (run.error) throw run.error;
    let results;
    try {
        results = JSON.parse(readFileSync(report, "utf8")).testResults;
    } catch {
        throw new Error(`the tests did not run:\n${run.stdout}\n${run.stderr}`);
    }
    /** The names of the tests of copy `n`: all of them, and the failed ones. */
    const of = (n) => {
        const file = results.find((one) => path.basename(path.dirname(one.name)) === String(n).padStart(3, "0"));
        if (!file || !file.assertionResults.length) throw new Error(`copy ${n} was not run:\n${file?.message ?? run.stderr}`);
        return { every: file.assertionResults.map((test) => test.title), failed: file.assertionResults.filter((test) => test.status !== "passed").map((test) => test.title) };
    };
    const sound = of(0);
    if (sound.failed.length) throw new Error(`the tests are red before any fault is planted: ${sound.failed.join("; ")}`);
    console.log("no fault planted: every test green\n");
    idle = sound.every.slice();
    FAULTS.forEach(([what], at) => {
        const { failed } = of(at + 1);
        if (!failed.length) holes++;
        idle = idle.filter((name) => !failed.includes(name));
        console.log(`${failed.length ? "RED  " : "GREEN"} ${what}`);
        for (const name of failed) console.log(`        -> ${name}`);
    });
} finally {
    clean();
}
console.log(holes ? `\n${holes} FAULT(S) NO TEST SAW` : "\nevery planted fault turned a test red");
console.log(idle.length ? `${idle.length} TEST(S) NO PLANTED FAULT TURNED RED:\n${idle.map((name) => `        ${name}`).join("\n")}` : "every test was turned red by a planted fault");
process.exit(holes || idle.length ? 1 : 0);
