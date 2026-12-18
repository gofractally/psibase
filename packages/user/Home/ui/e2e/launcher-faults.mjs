// THE LAUNCHER'S VIEW, WITH FAULTS PLANTED: does the walk of the dummy-hooks page (launcher-mock.mjs) turn red?
//
//   node e2e/launcher-faults.mjs <chromium|webkit> [a word of one fault's name]
//
// One fault at a time is planted in a COPY of the page's sources (launcher-mock.html and src/, in a scratch folder
// inside this package's .tmp, so that the packages they import are found as they are from here), the page is built
// from the copy (vite.mock.config.mts, HOME_MOCK_ROOT), and the walk is run on that page with WALK_STOP=1: each of
// its parts ends at its first failed check. Nothing here changes a signature: a fault is a line of the
// implementation that does the wrong thing. The scratch folder is removed when the run ends, however it ends.
//
// Says, for every fault, the checks it turned red (GREEN: the walk did not see it), and at the end which of the
// walk's checks no fault here turned red. ONE ENGINE A RUN, one build and one walk at a time.
import { spawnSync } from "node:child_process";
import { cpSync, existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const here = path.dirname(fileURLToPath(import.meta.url));
const pkg = path.join(here, "..");
const [engine, only] = process.argv.slice(2);
if (engine !== "chromium" && engine !== "webkit") {
    console.error("usage: node e2e/launcher-faults.mjs <chromium|webkit> [a word of one fault's name]");
    process.exit(2);
}

const TSX = "src/launcher.tsx";
const CSS = "src/launcher.css";
/** `find` stands exactly once in `file`; `put` takes its place. */
const FAULTS = [
    // ---- a press, a long-press, edit mode ----
    { name: "a long-press does not start edit mode", file: TSX, find: "                swallow = true;\n                enterEdit();", put: "                swallow = true;" },
    { name: "a long-press is taken after a twentieth of a second", file: TSX, find: "            }, T.long);", put: "            }, 50);" },
    { name: "a press that moves is still a long-press", file: TSX, find: "if (far > G.LAUNCHER_SLOP.still) {", put: "if (far > 99999) {" },
    { name: "the click that ends a long-press opens the app", file: TSX, find: "        if (swallow) {\n            swallow = false;\n            event.preventDefault();\n            return;\n        }", put: "        swallow = false;" },
    { name: "in edit mode a press on an app opens it", file: TSX, find: `else if (view.mode !== "edit" && key) {`, put: "else if (key) {" },
    { name: "a press on an app opens nothing", file: TSX, find: "                hideTip();\n                props.onOpen(key);", put: "                hideTip();" },
    { name: "a press on empty space does not end edit mode", file: TSX, find: `if (view.mode === "edit" && target.closest("#pager, #folder-panel")) leaveEdit();`, put: "" },
    { name: "a press that slips over an icon's edge is a press on empty space", file: TSX, find: " ?? (event.detail > 0 && down?.isConnected ? down : null);", put: ";" },
    { name: "the second button does not start edit mode", file: TSX, find: "        event.preventDefault();\n        enterEdit();\n    };\n    const onClick", put: "        event.preventDefault();\n    };\n    const onClick" },
    { name: `"Done" does not end edit mode`, file: TSX, find: `if (target.closest("#done")) return leaveEdit();`, put: `if (target.closest("#done")) return;` },
    { name: `"Done" is shown outside edit mode`, file: TSX, find: `<button id="done" className="press" type="button" hidden={!edit}>`, put: `<button id="done" className="press" type="button">` },
    // ---- what is kept, and when ----
    { name: "ending edit mode keeps nothing", file: TSX, find: `        set({ mode: "normal", ask: null });\n        keep();`, put: `        set({ mode: "normal", ask: null });` },
    { name: "every drop is handed to be kept", file: TSX, find: "        land(f, air.key, made.into ?? null);", put: "        land(f, air.key, made.into ?? null);\n        dirty = false;\n        props.onKeep(layout());" },
    { name: "ending edit mode keeps the layout though nothing was arranged", file: TSX, find: "        if (!dirty) return;\n        dirty = false;\n        const now = layout();\n        if (textOf(now) !== keptText) props.onKeep(now);", put: "        dirty = false;\n        props.onKeep(layout());" },
    { name: "the kept layout is not what is shown at the start", file: TSX, find: "let view: View = { base: first.kept ?? L.blank(),", put: "let view: View = { base: L.blank()," },
    // ---- an icon in the air ----
    { name: "a drag never starts", file: TSX, find: "far > (press.type === \"mouse\" ? G.LAUNCHER_SLOP.mouse : G.LAUNCHER_SLOP.touch)) startDrag();", put: "far > (press.type === \"mouse\" ? G.LAUNCHER_SLOP.mouse : G.LAUNCHER_SLOP.touch)) void 0;" },
    { name: "the others do not make room under the icon in the air", file: TSX, find: "        if (over.to) preview(over.to);", put: "" },
    { name: "a drop keeps the layout as it was", file: TSX, find: "        commit(made.next, air.key, { air: null, gone: null });", put: "        commit(layout(), air.key, { air: null, gone: null });" },
    { name: "the copy of a dropped icon stays on the screen", file: TSX, find: "        const over = () => {\n            ghost.remove();", put: "        const over = () => {" },
    { name: "Escape drops the icon in the air where it is", file: TSX, find: "                press.dead = true;\n            }\n            cancelDrag();\n        } else if", put: "                press.dead = true;\n            }\n            drop();\n        } else if" },
    { name: "an app held over another is never shown as going into it", file: TSX, find: "            set({ air: { ...view.air, onto: key } });", put: "" },
    { name: "an app dropped onto another goes beside it", file: TSX, find: "G.dropped(layout(), air.preview, air.key, air.onto);", put: "G.dropped(layout(), air.preview, air.key, null);" },
    { name: "held at the edge, the next screen does not come", file: TSX, find: "            goTo(turn.to);\n        }, T.edge);", put: "        }, T.edge);" },
    { name: "held at the last screen's edge, no new page is made", file: TSX, find: "            if (turn.preview !== view.air.preview) {\n                wishOnto(null);\n                set({ air: { ...view.air, preview: turn.preview } });\n            }", put: "" },
    { name: "a long-press that goes on into a drag lets the page scroll under the finger", file: TSX, find: "if (press && press.spent && event.cancelable) event.preventDefault();", put: "" },
    // ---- folders ----
    { name: "a press on a folder does not open it", file: TSX, find: "if (isFolderKey(key)) openFolder(key);", put: "if (isFolderKey(key)) void 0;" },
    { name: "a folder just made does not open", file: TSX, find: "        if (made.made) openFolder(made.made, true);", put: "" },
    { name: "a folder just made opens without its name ready", file: TSX, find: "        if (made.made) openFolder(made.made, true);", put: "        if (made.made) openFolder(made.made);" },
    { name: "a name typed for a folder is not taken", file: TSX, find: "        commit(L.renameFolder(layout(), view.folder, els.name.value));", put: "" },
    { name: "a press beside the open folder does not close it", file: TSX, find: "if (target === els.scrim) return closeFolder();", put: "if (target === els.scrim) return;" },
    { name: "Escape does not close a folder", file: TSX, find: "        else if (view.folder) closeFolder();\n", put: "" },
    { name: "an app held outside its folder stays in it", file: TSX, find: "else if (!flight.outTimer) flight.outTimer = window.setTimeout(leaveFolder, T.out);", put: "" },
    { name: "a folder's icon shows no marks", file: TSX, find: "{item.apps.slice(0, 4).map((app) => (", put: "{item.apps.slice(0, 0).map((app) => (" },
    // ---- the keyboard ----
    { name: "Space on an icon does not pick it up", file: TSX, find: "            noKeyClick = true;\n            hold(icon);", put: "            noKeyClick = true;" },
    { name: "the arrows do not move an icon that is held", file: TSX, find: "                heldMove(event.key);", put: "" },
    { name: "an icon held inside a folder is moved on the screen", file: TSX, find: `where: els.grid.contains(icon) ? "folder" : "screen", preview: layout(), onto: null } });`, put: `where: "screen", preview: layout(), onto: null } });` },
    { name: "the Space bar that picks an icon up also presses it", file: TSX, find: "            event.preventDefault();\n            noKeyClick = true;\n            hold(icon);", put: "            hold(icon);" },
    { name: "the Space bar that puts an icon down also presses it", file: TSX, find: "                event.preventDefault();\n                noKeyClick = true;\n                dropHeld();", put: "                dropHeld();" },
    // (NOT SEEN, AS SAID: Chromium and WebKit make no click when the key's press was taken, which the two above undo.
    // `noKeyClick` alone is for an engine that makes the click all the same when the key is let go; none such is walked.)
    { name: "the click an engine makes when the Space bar is let go is taken as a press", unseen: "no engine walked here makes that click", file: TSX, find: "        if (noKeyClick && event.detail === 0) return;\n", put: "" },
    { name: "the arrows do not go from icon to icon", file: TSX, find: "            focusMove(icon, event.key);", put: "" },
    { name: "the arrows do not turn the screens", file: TSX, find: `goTo(current() + (event.key === "ArrowLeft" ? -1 : 1));`, put: "" },
    { name: "Escape does not end edit mode", file: TSX, find: `        else if (view.mode === "edit") leaveEdit();\n`, put: "" },
    // ---- the screens ----
    { name: "a dot does not bring its screen", file: TSX, find: "if (dot) return goTo(Number(dot.dataset.n));", put: "if (dot) return;" },
    { name: "the dots always show the first screen", file: TSX, find: `aria-current={n === view.front ? "true" : "false"}`, put: `aria-current={n === 0 ? "true" : "false"}` },
    { name: "every icon of a screen stands in its first cell", file: TSX, find: "{ item, ...G.cellAt(geo, n, slot) }", put: "{ item, ...G.cellAt(geo, n, 0) }" },
    { name: "the icons are in the document in the reverse of the layout's order", file: TSX, find: "const onScreens = [...order.filter((key) => places.has(key)),", put: "const onScreens = [...order.filter((key) => places.has(key)).reverse()," },
    { name: "the screens do not snap", file: CSS, find: "scroll-snap-type: x mandatory;", put: "" },
    { name: "a finger on the screens does not page", file: CSS, find: "scrollbar-width: none; touch-action: pan-x;", put: "scrollbar-width: none; touch-action: none;" },
    // (NOT SEEN, AS SAID: the injected finger's drag is also held by the `touchmove` listener, the fault above this one's
    // neighbour; the rule is the browser's own way to the same, for a real finger, which no walk here has.)
    { name: "in edit mode a finger on an icon scrolls the page", unseen: "the touchmove listener holds the injected finger's drag as well", file: CSS, find: `#launcher[data-mode="edit"] .slot { touch-action: none; }`, put: "" },
    // ---- the tip, the search ----
    { name: "no tip is shown", file: TSX, find: "        tipTimer = window.setTimeout(() => showTip(icon), T.tip);", put: "" },
    { name: "what is typed is not searched for", file: TSX, find: "        set({ typed });", put: `        set({ typed: "" });` },
    { name: "Enter in the search field opens nothing", file: TSX, find: `else if (target === els.find) els.found.querySelector<HTMLElement>(".launch")?.click();`, put: "" },
    { name: "Enter in the search field is also a press on what has the keyboard next", file: TSX, find: "            event.preventDefault();\n            if (target === els.name) target.blur();", put: "            if (target === els.name) target.blur();" },
    { name: "Escape does not clear the search", file: TSX, find: `            els.find.value = "";\n            search();`, put: "" },
    // ---- the apps as they are now; "Remove" ----
    { name: "an app that came is not shown until the page is loaded again", file: TSX, find: "memo.base === v.base && memo.apps === said && memo.removing === v.removing", put: "memo.base === v.base && memo.removing === v.removing" },
    { name: "the way to every other app has a badge", file: TSX, find: "hidden={folder || key === props.store || !props.offer}", put: "hidden={folder || !props.offer}" },
    { name: "a folder has a badge", file: TSX, find: "hidden={folder || key === props.store || !props.offer}", put: "hidden={key === props.store || !props.offer}" },
    { name: `"Remove" is offered with no network`, file: TSX, find: "hidden={folder || key === props.store || !props.offer}", put: "hidden={folder || key === props.store}" },
    { name: "a badge removes the app without asking", file: TSX, find: "        set({ ask: key });\n        const box = els.root.getBoundingClientRect();", put: "        set({ ask: key });\n        if (key) return removeAsked();\n        const box = els.root.getBoundingClientRect();" },
    { name: `a press elsewhere leaves "Remove" asked`, file: TSX, find: `        if (view.ask && !target.closest("#confirm")) set({ ask: null });`, put: "" },
    { name: `"Remove" takes the icon away and asks nobody`, file: TSX, find: "        void props.onRemove(app).then((removed) => (removed ? undefined : back()), back);", put: "        void back;" },
    { name: `"Remove" asks and the icon stays`, file: TSX, find: "        commit(L.removeApp(layout(), app), undefined, { ask: null, removing: [...view.removing, app] });", put: "        set({ ask: null });" },
    // ---- how it looks ----
    { name: "neighbours wiggle in step", file: CSS, find: `#launcher[data-mode="edit"] .slot:nth-child(2n) .wig { animation-name: lx-wiggle-b; animation-duration: .155s; }\n#launcher[data-mode="edit"] .slot:nth-child(3n) .wig { animation-delay: -.06s; }`, put: "" },
    { name: "an icon is called by its account, not its name", file: TSX, find: "        const name = folder ? item.name : appOf(item).name;", put: "        const name = folder ? item.name : appOf(item).app;" },
    { name: "the tip stays when the mouse leaves", file: TSX, find: "        if (icon && !(event.relatedTarget instanceof Node && icon.contains(event.relatedTarget))) hideTip();", put: "        void icon;" },
    { name: "in edit mode nothing wiggles", file: CSS, find: `#launcher[data-mode="edit"] .wig { animation: lx-wiggle-a .14s ease-in-out infinite alternate;`, put: `#launcher[data-mode="edit"] .wig {` },
    { name: "the icons wiggle on a device set to reduce motion", file: CSS, find: "    :is(#launcher, .lx-air) .wig { animation: none !important; }", put: "" },
    { name: "an icon's name has the ground's colour", file: CSS, find: "border: 0; border-radius: 16px; background: none; color: var(--text);", put: "border: 0; border-radius: 16px; background: none; color: var(--bg);" },
    { name: "a name runs over two lines", file: CSS, find: "overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }", put: "white-space: normal; overflow-wrap: anywhere; width: 40px; }" },
];

// (Several parts of names: "a|b".)
const chosen = only ? FAULTS.filter((fault) => only.split("|").some((part) => fault.name.includes(part))) : FAULTS;
if (!chosen.length) {
    console.error(`no fault is called "${only}"`);
    process.exit(2);
}

mkdirSync(path.join(pkg, ".tmp"), { recursive: true });
const scratch = mkdtempSync(path.join(pkg, ".tmp", "launcher-view-faults-"));
const clean = () => rmSync(scratch, { recursive: true, force: true });
for (const signal of ["SIGINT", "SIGTERM", "SIGHUP"]) process.on(signal, () => (clean(), process.exit(130)));

const root = path.join(scratch, "case");
const page = path.join(scratch, "page", "index.html");
/** A check's words without what it measured (the numbers in brackets at its end). */
const plain = (line) => line.replace(/\s*\([^()]*\)\s*$/, "").replace(/\s+/g, " ").trim();
const build = () => {
    const made = spawnSync("yarn", ["vite", "build", "--config", "vite.mock.config.mts", "--logLevel", "error"], { cwd: pkg, encoding: "utf8", env: { ...process.env, HOME_MOCK_ROOT: root, HOME_MOCK_OUT: path.dirname(page) } });
    return made.status === 0 ? null : `${made.stdout}${made.stderr}`.trim().split("\n").slice(-6).join(" | ");
};
const walk = () => {
    const ran = spawnSync(process.execPath, [path.join(here, "launcher-mock.mjs"), engine, page, "none"], { cwd: pkg, encoding: "utf8", env: { ...process.env, WALK_STOP: "1" }, timeout: 320_000 });
    const lines = `${ran.stdout}`.split("\n");
    return { ok: lines.filter((line) => line.startsWith("ok  ")).map((line) => plain(line.slice(5))), red: lines.filter((line) => line.startsWith("FAIL ")).map((line) => plain(line.slice(5))), status: ran.status };
};

let wrong = 0;
try {
    cpSync(path.join(pkg, "launcher-mock.html"), path.join(root, "launcher-mock.html"));
    cpSync(path.join(pkg, "src"), path.join(root, "src"), { recursive: true });
    // ---- no fault planted: every check is green ----
    let failed = build();
    if (failed) throw new Error(`the page could not be built from the copy: ${failed}`);
    const whole = walk();
    console.log(whole.red.length || whole.status !== 0 ? `no fault planted: NOT GREEN\n   ${whole.red.join("\n   ")}` : `no fault planted: every check green (${whole.ok.length})`);
    if (whole.red.length || whole.status !== 0) throw new Error("the walk is not green with no fault planted: nothing below would say anything");
    const reddened = new Set();
    for (const fault of chosen) {
        const file = path.join(root, fault.file);
        // (The copy's own text: what is worked on in the package meanwhile is not in this run.)
        const text = readFileSync(file, "utf8");
        const times = text.split(fault.find).length - 1;
        if (times !== 1) {
            wrong++;
            console.log(`CANNOT PLANT  ${fault.name}: its line stands ${times} times in ${fault.file}`);
            continue;
        }
        writeFileSync(file, text.replace(fault.find, () => fault.put));
        try {
            failed = build();
            if (failed) {
                wrong++;
                console.log(`NOT BUILT     ${fault.name}: ${failed}`);
                continue;
            }
            const got = walk();
            if (fault.unseen) {
                console.log(`${got.red.length ? "RED          " : "NOT SEEN     "} ${fault.name} (said to be unseen here: ${fault.unseen})${got.red.length ? `\n   ${got.red.join("\n   ")}` : ""}`);
                got.red.forEach((line) => reddened.add(line));
                continue;
            }
            if (!got.red.length) {
                wrong++;
                console.log(`GREEN         ${fault.name}`);
                continue;
            }
            got.red.forEach((line) => reddened.add(line));
            console.log(`RED           ${fault.name}\n   ${got.red.join("\n   ")}`);
        } finally {
            writeFileSync(file, text);
        }
    }
    if (!only) {
        const never = whole.ok.filter((line) => !reddened.has(line));
        console.log(never.length ? `\nchecks that no fault here turned red (${never.length} of ${whole.ok.length}):\n   ${never.join("\n   ")}` : `\nevery check of the walk was turned red by a planted fault (${whole.ok.length})`);
    }
    console.log(wrong ? `\n${wrong} of ${chosen.length} faults were NOT seen by the walk` : `\nevery planted fault turned a check red (${chosen.length})`);
} catch (error) {
    wrong++;
    console.log(`\nFAIL ${String(error?.message ?? error)}`);
} finally {
    clean();
}
if (existsSync(scratch)) console.log(`NOT REMOVED: ${scratch}`);
process.exit(wrong ? 1 : 0);
