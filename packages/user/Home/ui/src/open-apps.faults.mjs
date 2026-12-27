// Plants faults, one at a time, in what makes the network's panel list the open apps, and says which tests each turns
// red: which apps are open and what a close takes away (open-apps.ts), the panel as drawn (net-panel.ts), what is left
// of the stars of before (starred.ts), and how the dock's page uses the three (main.ts, read by
// open-apps-wiring.test.ts).
//
//   node src/open-apps.faults.mjs [open-apps|net-panel|starred|wiring]      (from packages/user/Home/ui; Node 22, offline)
//
// A fault here is what a careless edit makes: every function keeps its name and what it takes, and does the wrong
// thing. Each part and its tests are copied to a scratch folder of this run's own, inside this package (so that the
// tests' imports resolve) and outside `src` (so that no other run of the suite meets them); each fault is put into a
// copy of its own, ONE run of the tests goes over all the copies (two at a time at most), and the folder is removed
// when the run ends, however it ends. The files in `src` are never changed. A fault that leaves every test green is a
// hole in the tests, and a test no fault turns red shows nothing: either is printed and the run fails.
import { spawnSync } from "node:child_process";
import { copyFileSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const here = path.dirname(fileURLToPath(import.meta.url));
const pkg = path.resolve(here, "..");

const LIST = "return [...recent.filter((app) => deps.books.frames.has(app)), ...framed.filter((app) => !recent.includes(app))];";
const SEEN = "recent = [front, ...recent.filter((other) => other !== front)];";
const SAME = "if (front === undefined || recent[0] === front) return;";
const ENDS = "if (wasFront) deps.home();\n            else deps.draw();";

/** [what goes wrong, the text as it is (it must be there exactly once), the text with the fault]. */
const OPEN_FAULTS = [
    ["the list shows an app that has no frame (it was in front once)", LIST, "return [...recent, ...framed.filter((app) => !recent.includes(app))];"],
    ["an app that has a frame is missing from the list (it was never in front)", LIST, "return recent.filter((app) => deps.books.frames.has(app));"],
    ["the order is the order the frames were made, not the most recent first", LIST, "return framed;"],
    ["the apps that were never in front come before those that were", LIST, "return [...framed.filter((app) => !recent.includes(app)), ...recent.filter((app) => deps.books.frames.has(app))];"],
    ["an app brought to the front again keeps its old place", SEEN, "if (!recent.includes(front)) recent = [front, ...recent];"],
    ["an app brought to the front again stands twice", SEEN, "recent = [front, ...recent];"],
    ["the app in front goes last", SEEN, "recent = [...recent.filter((other) => other !== front), front];"],
    ["going to the dock's own page forgets the order", SAME, "if (front === undefined) return void (recent = []);\n            if (recent[0] === front) return;"],
    ["a draw with the same app in front moves it to the end", SAME, "if (front === undefined) return;\n            if (recent[0] === front) return void (recent = [...recent.slice(1), front]);"],
    ["a change of account keeps the order of before", "clear() {\n            recent = [];", "clear() {"],
    ["close leaves the frame in the document", "            frame.remove();\n", ""],
    ["close leaves the frame in the dock's record of frames", "            frames.delete(app);\n", ""],
    ["close does not close what the frame's page had open", "            deps.forget(frame);\n", ""],
    ["the frame is taken out of the document before its page is forgotten", "            deps.forget(frame);\n            frame.remove();", "            frame.remove();\n            deps.forget(frame);"],
    ["close leaves the page's title behind", "        titles.delete(app);\n", ""],
    ["close leaves the page's height behind", "        heights.delete(app);\n", ""],
    ["close leaves the page's hello behind (greeted)", "        greeted.delete(app);\n", ""],
    ["close leaves behind that the page did not come up (silent)", "        silent.delete(app);\n", ""],
    ["close leaves the slot's word behind", "        slots.delete(app);\n", ""],
    ["close leaves behind that the page went elsewhere (left)", "        left.delete(app);\n", ""],
    ["close takes the titles of every app", "        titles.delete(app);\n", "        titles.clear();\n"],
    ["close takes every app's frame out of the record", "            frames.delete(app);\n", "            frames.clear();\n"],
    ["the closed app keeps its place in the order (opened again, it is where it was)", "        recent = recent.filter((other) => other !== app);\n", ""],
    ["close of the app in front leaves the stage as it is: the home screen is not shown", ENDS, "deps.draw();"],
    ["close of an app behind shows the home screen", ENDS, "deps.home();"],
    ["close of the app in front draws nothing and shows nothing", ENDS, "if (!wasFront) deps.draw();"],
    ["whether the app was in front is asked after it is gone, of the home screen", "const wasFront = deps.front() === app;", "const wasFront = deps.front() === undefined;"],
    ["what is on top of the stage for the app stays", "            deps.onTop(app);\n", ""],
    ["what is on top of the stage goes after the frame, not before", "            deps.onTop(app);\n            drop(app);", "            drop(app);\n            deps.onTop(app);"],
    ["the desk keeps the closed app's place", "            deps.unkept(app);\n", ""],
    ["closing an app that is not open does everything a close does", "            if (!deps.books.frames.has(app)) return false;\n", ""],
    ["a close answers that nothing was closed", "            else deps.draw();\n            return true;", "            else deps.draw();\n            return false;"],
];

const ROWS = `...panel.open.map((app) => el("div", { class: "open-row" }, opens(app, "item", el("span", { class: "name" }, app.name)), close(app)))`;
const CELLS = `...panel.open.map((app) => el("div", { class: "open-cell" }, opens(app, "cell", el("span", {}, app.name)), close(app)))`;
const NONE = "const apps = !panel.open.length\n        ? [homeRow()]";
const STORE_ROW = `        el("button", { class: "item", type: "button", id: "net-store", "data-do": "net-store", title: "Find apps and add them" }, el("span", { class: "mark plain", "aria-hidden": "true" }, "＋"), el("span", { class: "name" }, "Get more apps")),\n`;
const PANEL_FAULTS = [
    ["wide: the open apps are drawn in the opposite order", ROWS, ROWS.replace("...panel.open.map(", "...[...panel.open].reverse().map(")],
    ["a phone: the open apps are drawn in the opposite order", CELLS, CELLS.replace("...panel.open.map(", "...[...panel.open].reverse().map(")],
    ["wide: only the first open app is drawn", ROWS, ROWS.replace("...panel.open.map(", "...panel.open.slice(0, 1).map(")],
    ["a phone: an open app is drawn twice", CELLS, CELLS.replace("...panel.open.map(", "...[...panel.open, ...panel.open].map(")],
    ["wide: a row has no close", ROWS, ROWS.replace(", close(app)))", "))")],
    ["a phone: a cell has no close", CELLS, CELLS.replace(", close(app)))", "))")],
    ["wide: the close comes before the app's own button", ROWS, `...panel.open.map((app) => el("div", { class: "open-row" }, close(app), opens(app, "item", el("span", { class: "name" }, app.name))))`],
    ["the close is not named for its app", `"aria-label": closeLabel(app.name), title: closeLabel(app.name)`, `"aria-label": "Close", title: "Close"`],
    ["the close names the app by its account, not by the name a person reads", `"aria-label": closeLabel(app.name),`, `"aria-label": closeLabel(app.app),`],
    ["the close says which app by its name, not its account (the press closes nothing)", "[NET_CLOSE]: app.app,", "[NET_CLOSE]: app.name,"],
    ["every close closes the first open app", "[NET_CLOSE]: app.app,", "[NET_CLOSE]: panel.open[0].app,"],
    ["the × is read out as the close's name", `el("span", { "aria-hidden": "true" }, "×"));`, `"×");`],
    ["the close is not a button", `el("button", { class: "close", type: "button", [NET_CLOSE]`, `el("span", { class: "close", [NET_CLOSE]`],
    ["the app in front is not marked", `class: \`\${cls}\${inFront(app) ? " on" : ""}\`, type: "button", "data-open"`, `class: cls, type: "button", "data-open"`],
    ["the app in front is not said to be the current one", `...(inFront(app) ? { "aria-current": "true" } : {}) }`, "}"],
    ["every open app is marked as the one in front", "const inFront = (app: PanelApp) => app.app === panel.front;", "const inFront = (_app: PanelApp) => true;"],
    ["Home is marked while an app is in front", `\${panel.front === undefined ? " on" : ""}`, " on"],
    ["Home is never marked", `\${panel.front === undefined ? " on" : ""}`, ""],
    ["a row's press names the app by its name, not its account", `"data-open": app.app, title: app.about`, `"data-open": app.name, title: app.about`],
    ["an app's mark is another's", "mark(app.app, app.name), name);", "mark(panel.open[0].app, panel.open[0].name), name);"],
    ["an app's name stands before its mark", "mark(app.app, app.name), name);", "name, mark(app.app, app.name));"],
    ["with no app open a sentence is drawn", NONE, `const apps = !panel.open.length\n        ? [el("p", { class: "said" }, "No apps are open."), homeRow()]`],
    ["with no app open the empty list and its rule are drawn", NONE, "const apps = false\n        ? [homeRow()]"],
    ["with no app open Home is not there either", NONE, "const apps = !panel.open.length\n        ? []"],
    ["a wide window gets the grid, a phone the list", "        : panel.narrow\n", "        : !panel.narrow\n"],
    ["a phone: Home is the grid's last cell", `home("cell", el("span", {}, "Home")), ${CELLS})]`, `${CELLS}, home("cell", el("span", {}, "Home")))]`],
    ["a phone: Home is not in the grid", `home("cell", el("span", {}, "Home")), ${CELLS})]`, `${CELLS})]`],
    ["wide: Home's row stands over the open apps", `, el("div", { class: "rule" }), homeRow()];`, `];\n    if (panel.open.length && !panel.narrow) apps.unshift(homeRow(), el("div", { class: "rule" }));`],
    ["wide: no rule between the open apps and Home", `, el("div", { class: "rule" }), homeRow()];`, `, homeRow()];`],
    ["\"Get more apps\" is not there", STORE_ROW, ""],
    ["\"Get more apps\" is there twice", STORE_ROW, STORE_ROW + STORE_ROW],
    ["the website is not the panel's last row", `        ...panel.first,\n        ...apps,`, `        ...panel.first,\n        el("a", { class: "item dim", href: panel.website.href, target: "_top" }, panel.website.label),\n        ...apps,`],
    ["the website's row leads somewhere else", "href: panel.website.href, target", `href: "/", target`],
    ["the website opens inside the frame, not in the tab", `href: panel.website.href, target: "_top" }`, "href: panel.website.href }"],
    ["the rows of the installed app come last", `        ...panel.first,\n        ...apps,`, `        ...apps,\n        ...panel.first,`],
    ["the rows of the installed app are not drawn", `        ...panel.first,\n`, ""],
];

const STARRED = "const starred = settings && settings.launcher === undefined ? settings.favourites : undefined;";
const FIRST = "const first = [...new Set(starred)].flatMap((name) => apps.filter((app) => app.app === name).slice(0, 1));";
const BOTH = "return [...first, ...apps.filter((app) => !first.includes(app))];";
const WITHOUT = `Object.fromEntries(Object.entries(values).filter(([key]) => key !== "favourites")) as Omit<T, "favourites">;`;
const STARRED_FAULTS = [
    ["the seeding is applied to a home screen the person arranged", STARRED, "const starred = settings ? settings.favourites : undefined;"],
    ["a home screen arranged with nothing on it counts as never arranged", STARRED, "const starred = settings && (settings.launcher === undefined || !((settings.launcher as { pages?: unknown[][] }).pages ?? []).flat().length) ? settings.favourites : undefined;"],
    ["the seeding ignores the starred order (the starred first, in the dock's order)", FIRST, "const first = apps.filter((app) => starred.includes(app.app));"],
    ["the starred apps come in the opposite of their starred order", FIRST, "const first = [...new Set(starred)].reverse().flatMap((name) => apps.filter((app) => app.app === name).slice(0, 1));"],
    ["an app starred twice stands twice", FIRST, "const first = starred.flatMap((name) => apps.filter((app) => app.app === name).slice(0, 1));"],
    ["a star for an app the person no longer has makes an app of it", FIRST, "const first = [...new Set(starred)].map((name) => apps.find((app) => app.app === name) ?? ({ ...apps[0], app: name } as A));"],
    ["the starred apps come last", BOTH, "return [...apps.filter((app) => !first.includes(app)), ...first];"],
    ["the starred apps stand twice: first, and where they were", BOTH, "return [...first, ...apps];"],
    ["the apps that were not starred are lost", BOTH, "return first;"],
    ["the rest comes in the alphabet's order, not the dock's", BOTH, "return [...first, ...apps.filter((app) => !first.includes(app)).sort((a, b) => a.app.localeCompare(b.app))];"],
    ["with every star taken away the apps are turned round", "if (!starred) return [...apps];", "if (!starred) return [...apps];\n    if (!starred.length) return [...apps].reverse();"],
    ["with no stars the apps come back in the alphabet's order", "if (!starred) return [...apps];", "if (!starred) return [...apps].sort((a, b) => a.app.localeCompare(b.app));"],
    ["what was handed in is put in order itself", "if (!starred) return [...apps];", "if (!starred) return [...apps];\n    (apps as A[]).sort((a, b) => starred.indexOf(b.app) - starred.indexOf(a.app));"],
    ["a write of the settings carries the stars", WITHOUT, `Object.fromEntries(Object.entries(values)) as Omit<T, "favourites">;`],
    ["a write of the settings carries the stars as nothing (the kept ones are taken away)", WITHOUT, `Object.fromEntries(Object.entries(values).map(([key, value]) => [key, key === "favourites" ? undefined : value])) as Omit<T, "favourites">;`],
    ["a write of the settings carries its first key only", WITHOUT, `Object.fromEntries(Object.entries(values).filter(([key]) => key !== "favourites").slice(0, 1)) as Omit<T, "favourites">;`],
    ["the stars are taken out of what was handed in", `export const withoutStars = <T extends object>(values: T): Omit<T, "favourites"> =>\n    `, `export const withoutStars = <T extends object>(values: T): Omit<T, "favourites"> =>\n    (delete (values as { favourites?: unknown }).favourites, values) &&\n    `],
];

const GO_HOME = "    storeUp = false;\n    drawDesktop();\n    showDesktop(true);\n";
const WIRING_FAULTS = [
    ["the list is made of a copy of the dock's frames, taken once", "books: { frames, titles, heights, greeted, silent, slots, left },", "books: { frames: new Map(frames), titles, heights, greeted, silent, slots, left },"],
    ["a closed app's page keeps what it had open through the dock", "    forget: (frame) => forget(frame),\n", "    forget: () => undefined,\n"],
    ["the dock never says which app is in front (the order is the frames')", "    // (The open apps are listed by which was in front last: open-apps.ts.)\n    opens.seen(active);\n", ""],
    ["which app is in front is said after the panels are drawn (the panel is one draw behind)", "    opens.seen(active);\n    drawTop();\n    drawPanels();\n", "    drawTop();\n    drawPanels();\n    opens.seen(active);\n"],
    // (The line stands twice in main.ts, the other in what the key round is handed, `keys`: found with the line before it, which is the open apps' own.)
    ["a close never knows that the app was in front", "    forget: (frame) => forget(frame),\n    front: () => active,\n", "    forget: (frame) => forget(frame),\n    front: () => undefined,\n"],
    ["the panel lists every app the account has, open or not", "open: opens.list().map((app) => ({", "open: apps.map((one) => one.app).map((app) => ({"],
    ["the panel is not told which app is in front", "        front: active,\n        website,", "        front: undefined,\n        website,"],
    ["the panel is a list on a phone too", `narrow: document.body.dataset.width === "narrow",\n        // (In a tab`, "narrow: false,\n        // (In a tab"],
    ["after a change of account the order of before is kept", "    left.clear();\n    opens.clear();\n", "    left.clear();\n"],
    ["a press on a close does nothing", `    if (t.hasAttribute(NET_CLOSE)) return closeApp(t.getAttribute(NET_CLOSE) ?? "", event.detail === 0);\n`, ""],
    ["a press on a close is not heard (it only closes the panel's own focus)", "[data-role-enter],[data-role-return],[${NET_CLOSE}],[data-open]", "[data-role-enter],[data-role-return],[data-open]"],
    ["a close takes the app out of the list and leaves its frame", "    if (!opens.close(app) || !byKey) return;", "    if (!frames.delete(app) || !byKey) return;"],
    ["what is on top of the stage for a closed app stays", "        dropOnTop((other) => other === app);\n", ""],
    ["what is on top of the stage for an app that left the list stays", "    dropOnTop((app) => goes.onTop.includes(app));\n", ""],
    ["an approval the app asked for stays up when the app goes", "    if (asking && (gone(asking.app) || gone(asking.askerApp))) endAsking(true);\n", ""],
    ["an approval stays up when the app it was asked FOR goes", "if (asking && (gone(asking.app) || gone(asking.askerApp))) endAsking(true);", "if (asking && gone(asking.askerApp)) endAsking(true);"],
    ["a window opened for the app stays open when the app goes", "    if ((wanted && gone(wanted.app)) || (outside && gone(outside.app))) closeOutside();\n", ""],
    ["the app's question about another site stays up when the app goes", "    if (hostWanted && gone(hostWanted.app)) dropHost();\n", ""],
    ["the desk keeps where a closed app was (it opens there again)", "    unkept: (app) => {\n        closed(desk, app);\n        save();", "    unkept: () => {\n        save();"],
    ["the app in front closed: the stage is left empty", "    home: () => goHome(),\n", "    home: () => draw(),\n"],
    ["the way home leaves the app in front", GO_HOME, "    storeUp = false;\n    drawDesktop();\n"],
    ["the way home leaves the store's list up", GO_HOME, "    drawDesktop();\n    showDesktop(true);\n"],
    ["the panel's Home has a way of its own (not the one a close uses)", "            return goHome();", "            return showDesktop(true);"],
    // (Twice in main.ts too, the other in what a request for an approval is handed, `asks`: found with the open apps' line before it.)
    ["an app behind closed: nothing is drawn again", "    home: () => goHome(),\n    draw: () => draw(),\n});", "    home: () => goHome(),\n    draw: () => undefined,\n});"],
    ["an app that left the list is taken away by a copy that forgets less", "    for (const app of goes.frames) opens.drop(app);\n", "    for (const app of goes.frames) {\n        frames.get(app)?.remove();\n        frames.delete(app);\n    }\n"],
    ["a write of the settings still carries the stars", "settings.set(withoutStars({ ...riding, ...values }));", "settings.set({ ...riding, ...values });"],
    ["the stars a device kept are still moved into the settings", "    dropped.read();\n", "    if (desk.favs !== undefined) mine.set({ favourites: desk.favs });\n    dropped.read();\n"],
    ["a star is still written, by a write of its own", "    dropped.read();\n", "    mine.set({ appearance: mine.get().appearance });\n    dropped.read();\n"],
    ["the list of every app is still in the page", `        case "close-panel":\n            return closePanel();`, `        case "close-panel":\n            return closePanel();\n        case "net-all":\n            return openPanel("net");`],
    ["the home screen is not seeded", "apps: seeded([...apps, ...(store && !inDock(STORE_APP) ? [store] : [])].map(pictured), settings?.get()),", "apps: [...apps, ...(store && !inDock(STORE_APP) ? [store] : [])].map(pictured),"],
    ["the seeding is not told whether the home screen was arranged", ".map(pictured), settings?.get()),", ".map(pictured), { favourites: settings?.get().favourites }),"],
];

/** The parts: the file the faults go into, and its tests. */
const SETS = [
    { name: "open-apps", model: "open-apps.ts", tests: "open-apps.test.ts", faults: OPEN_FAULTS },
    { name: "net-panel", model: "net-panel.ts", tests: "net-panel.test.ts", faults: PANEL_FAULTS },
    { name: "starred", model: "starred.ts", tests: "starred.test.ts", faults: STARRED_FAULTS },
    // (main.ts is read by its tests, not loaded: its copy is a text beside them.)
    { name: "wiring", model: "main.ts", tests: "open-apps-wiring.test.ts", faults: WIRING_FAULTS },
];
/** `node src/open-apps.faults.mjs starred`: one part only. */
const only = process.argv[2];
const sets = SETS.filter((set) => !only || set.name === only);
if (!sets.length) throw new Error(`no such part: ${only} (${SETS.map((set) => set.name).join(", ")})`);

mkdirSync(path.join(pkg, ".tmp"), { recursive: true });
const PREFIX = path.join(pkg, ".tmp", "open-apps-faults-");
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
            copyFileSync(path.join(here, set.tests), path.join(dir, set.tests));
        });
    }
    const report = path.join(scratch, "report.json");
    const run = spawnSync("yarn", ["vitest", "run", "--root", scratch, "--maxWorkers=2", "--minWorkers=1", "--reporter=json", `--outputFile=${report}`], { cwd: pkg, encoding: "utf8", timeout: 600_000, maxBuffer: 64 * 1024 * 1024 });
    if (run.error) throw run.error;
    let results;
    try {
        results = JSON.parse(readFileSync(report, "utf8")).testResults;
    } catch {
        throw new Error(`the tests did not run:\n${run.stdout}\n${run.stderr}`);
    }
    for (const set of sets) {
        /** The tests of copy `n`, each by its whole name (a name is said twice in a file where a wide window and a phone are held to the same thing): all of them, and the failed ones. */
        const of = (n) => {
            const file = results.find((one) => path.basename(path.dirname(one.name)) === tag(set, n));
            // (A fault that keeps the file from loading turns every test of it red: that is said as such.)
            if (!file) throw new Error(`copy ${tag(set, n)} was not run:\n${run.stderr}`);
            if (!file.assertionResults.length) return { every: [], failed: ["(the file did not load)"], broken: file.message ?? "" };
            return { every: file.assertionResults.map((test) => test.fullName), failed: file.assertionResults.filter((test) => test.status !== "passed").map((test) => test.fullName) };
        };
        const sound = of(0);
        if (sound.broken !== undefined) throw new Error(`${set.tests} does not load before any fault is planted:\n${sound.broken}`);
        if (sound.failed.length) throw new Error(`${set.tests} is red before any fault is planted: ${sound.failed.join("; ")}`);
        console.log(`\n${set.model}  (${set.tests})\nno fault planted: every test green\n`);
        let left = sound.every.slice();
        set.faults.forEach(([what], at) => {
            const { failed, broken } = of(at + 1);
            // (A copy that does not load is not a fault a test saw: the fault is badly made.)
            if (broken !== undefined) throw new Error(`"${what}": the copy with this fault does not load:\n${broken}`);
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
