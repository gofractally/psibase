// THE LAUNCHER'S VIEW, WITH FAULTS PLANTED: which checks of the walk of the dummy-hooks page (launcher-mock.mjs) does
// each fault turn red, and is there a fault for every check? How it is run, and what it says: mock-faults.mjs.
//
//   node e2e/launcher-faults.mjs <chromium|webkit> [a word of a fault's name, or several: "a|b"] [--jobs=N] [--stop] [--json=<file>]
import { faultRun } from "./mock-faults.mjs";

const TSX = "src/launcher.tsx";
const CSS = "src/launcher.css";
const GEO = "src/launcher-geometry.ts";
/** Home's own style sheet, which the page around the launcher is drawn with. */
const DOCK = "src/dock.css";
/** The dummy-hooks page's own: what stands around the launcher there (the way back from an app, the bar's picture). */
const MOCK = "src/launcher-mock.tsx";
/** Why Playwright's WebKit does not see a fault that only a finger shows: the walk has a finger in Chromium alone (an injected one). */
const FINGER = "only a finger's swipe or drag shows it, and the walk has a finger in Chromium alone";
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
    { name: "a press that went far from its icon is still a press on it", file: TSX, find: "        } else if (released && !was.dead) pressed = was.icon;", put: "        } else if (released) pressed = was.icon;" },
    { name: "letting go of a press throws an error after it was taken", file: TSX, find: "    const onUp = (event: PointerEvent) => pressOver(event, true);", put: `    const onUp = (event: PointerEvent) => {\n        pressOver(event, true);\n        throw new Error("planted");\n    };` },
    { name: "the second button does not start edit mode", file: TSX, find: "        event.preventDefault();\n        enterEdit();\n    };\n    const onClick", put: "        event.preventDefault();\n    };\n    const onClick" },
    { name: `"Done" does not end edit mode`, file: TSX, find: `if (target.closest("#done")) return leaveEdit();`, put: `if (target.closest("#done")) return;` },
    { name: `"Done" is shown outside edit mode`, file: TSX, find: `<button id="done" className="press" type="button" hidden={!edit}>`, put: `<button id="done" className="press" type="button">` },
    // ---- what is kept, and when ----
    { name: "ending edit mode keeps nothing", file: TSX, find: `        set({ mode: "normal", ask: null });\n        keep();`, put: `        set({ mode: "normal", ask: null });` },
    { name: "every drop is handed to be kept", file: TSX, find: "        land(f, air.key, made.into ?? null);", put: "        land(f, air.key, made.into ?? null);\n        dirty = false;\n        props.onKeep(layout());" },
    { name: "ending edit mode keeps the layout though nothing was arranged", file: TSX, find: "        if (!dirty) return;\n        dirty = false;\n        const now = layout();\n        if (textOf(now) !== keptText) props.onKeep(now);", put: "        dirty = false;\n        props.onKeep(layout());" },
    { name: "the layout is handed to be kept as soon as it is shown", file: TSX, find: "            if (measure()) emit();\n            return () => {", put: "            if (measure()) emit();\n            props.onKeep(layout());\n            return () => {" },
    { name: "with a kept layout the launcher starts in edit mode", file: TSX, find: `let view: View = { base: first.kept ?? L.blank(), mode: "normal",`, put: `let view: View = { base: first.kept ?? L.blank(), mode: first.kept ? "edit" : "normal",` },
    { name: "the kept layout is not what is shown at the start", file: TSX, find: "let view: View = { base: first.kept ?? L.blank(),", put: "let view: View = { base: L.blank()," },
    // ---- an icon in the air ----
    { name: "a drag never starts", file: TSX, find: "far > (press.type === \"mouse\" ? G.LAUNCHER_SLOP.mouse : G.LAUNCHER_SLOP.touch)) startDrag();", put: "far > (press.type === \"mouse\" ? G.LAUNCHER_SLOP.mouse : G.LAUNCHER_SLOP.touch)) void 0;" },
    { name: "the others do not make room under the icon in the air", file: TSX, find: "        if (over.to) preview(over.to);", put: "" },
    { name: "a drop keeps the layout as it was", file: TSX, find: "        commit(made.next, air.key, { air: null, gone: null });", put: "        commit(layout(), air.key, { air: null, gone: null });" },
    { name: "the copy of a dropped icon stays on the screen", file: TSX, find: "        const over = () => {\n            ghost.remove();", put: "        const over = () => {" },
    { name: "Escape drops the icon in the air where it is", file: TSX, find: "                press.dead = true;\n            }\n            cancelDrag();\n        } else if", put: "                press.dead = true;\n            }\n            drop();\n        } else if" },
    { name: "an app held over another is never shown as going into it", file: TSX, find: "            set({ air: { ...view.air, onto: key } });", put: "" },
    { name: "an app held over a folder is not shown as going into it", file: TSX, find: "            set({ air: { ...view.air, onto: key } });", put: "            if (!isFolderKey(key)) set({ air: { ...view.air, onto: key } });" },
    { name: "while an icon is in the air the last two icons change places in the document", file: TSX, find: "const onScreens = [...order.filter((key) => places.has(key)),", put: "const onScreens = [...(view.air ? [...order.slice(0, -2), ...order.slice(-2).reverse()] : order).filter((key) => places.has(key))," },
    { name: "an app dropped onto another goes beside it", file: TSX, find: "G.dropped(layout(), air.preview, air.key, air.onto);", put: "G.dropped(layout(), air.preview, air.key, null);" },
    { name: "held at the edge, the next screen does not come", file: TSX, find: "            goTo(turn.to);\n        }, T.edge);", put: "        }, T.edge);" },
    { name: "held at the last screen's edge, no new page is made", file: TSX, find: "            if (turn.preview !== view.air.preview) {\n                wishOnto(null);\n                set({ air: { ...view.air, preview: turn.preview } });\n            }", put: "" },
    { name: "a long-press that goes on into a drag lets the page scroll under the finger", unseen: { webkit: FINGER }, file: TSX, find: "if (press && press.spent && event.cancelable) event.preventDefault();", put: "" },
    // ---- folders ----
    { name: "a press on a folder does not open it", file: TSX, find: "if (isFolderKey(key)) openFolder(key);", put: "if (isFolderKey(key)) void 0;" },
    { name: "a folder just made does not open", file: TSX, find: "        if (made.made) openFolder(made.made, true);", put: "" },
    { name: "a folder just made opens without its name ready", file: TSX, find: "        if (made.made) openFolder(made.made, true);", put: "        if (made.made) openFolder(made.made);" },
    { name: "a name typed for a folder is not taken", file: TSX, find: "        commit(L.renameFolder(layout(), view.folder, els.name.value));", put: "" },
    { name: "a press beside the open folder does not close it", file: TSX, find: "if (target === els.scrim) return closeFolder();", put: "if (target === els.scrim) return;" },
    { name: "Escape does not close a folder", file: TSX, find: "        else if (view.folder) closeFolder();\n", put: "" },
    { name: "Escape closes a folder only from its name field", file: TSX, find: "        else if (view.folder) closeFolder();\n", put: "        else if (view.folder && document.activeElement === els.name) closeFolder();\n" },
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
    { name: "an icon put down by the keyboard closes the folder it is in", file: TSX, find: "        commit(L.tidy(air.preview), air.key, { air: null });\n    };\n    const cancelHeld", put: "        commit(L.tidy(air.preview), air.key, { air: null, folder: null });\n    };\n    const cancelHeld" },
    { name: "the arrows do not go from icon to icon", file: TSX, find: "            focusMove(icon, event.key);", put: "" },
    { name: "the arrows do not turn the screens", file: TSX, find: `goTo(current() + (event.key === "ArrowLeft" ? -1 : 1));`, put: "" },
    { name: "the left arrow turns the screens the way the right one does", file: TSX, find: `goTo(current() + (event.key === "ArrowLeft" ? -1 : 1));`, put: "goTo(current() + 1);" },
    { name: "Escape does not end edit mode", file: TSX, find: `        else if (view.mode === "edit") leaveEdit();\n`, put: "" },
    // ---- the screens ----
    { name: "a dot does not bring its screen", file: TSX, find: "if (dot) return goTo(Number(dot.dataset.n));", put: "if (dot) return;" },
    { name: "the dots always show the first screen", file: TSX, find: `aria-current={n === view.front ? "true" : "false"}`, put: `aria-current={n === 0 ? "true" : "false"}` },
    { name: "every icon of a screen stands in its first cell", file: TSX, find: "{ item, ...G.cellAt(geo, n, slot) }", put: "{ item, ...G.cellAt(geo, n, 0) }" },
    { name: "the icons are in the document in the reverse of the layout's order", file: TSX, find: "const onScreens = [...order.filter((key) => places.has(key)),", put: "const onScreens = [...order.filter((key) => places.has(key)).reverse()," },
    { name: "the screens do not snap", file: CSS, find: "scroll-snap-type: x mandatory;", put: "" },
    { name: "the first screen is no place to stop", file: CSS, find: "scroll-snap-align: start; scroll-snap-stop: always; }", put: "scroll-snap-align: start; scroll-snap-stop: always; }\n#launcher .snap:first-child { scroll-snap-align: none; }" },
    { name: "a cell is wider than the largest cell", file: GEO, find: "Math.min(narrow ? 104 : 136,", put: "Math.min(narrow ? 104 : 148," },
    { name: "a finger on the screens does not page", unseen: { webkit: FINGER }, file: CSS, find: "scrollbar-width: none; touch-action: pan-x;", put: "scrollbar-width: none; touch-action: none;" },
    // (NOT SEEN, AS SAID: the injected finger's drag is also held by the `touchmove` listener, the fault above this one's
    // neighbour; the rule is the browser's own way to the same, for a real finger, which no walk here has.)
    { name: "in edit mode a finger on an icon scrolls the page", unseen: "the touchmove listener holds the injected finger's drag as well", file: CSS, find: `#launcher[data-mode="edit"] .slot { touch-action: none; }`, put: "" },
    // (The style and the listener each hold it: the fault a finger's check can see is that neither does.)
    {
        name: "in edit mode neither the style nor the listener keeps a finger's drag on an icon from scrolling the page",
        unseen: { webkit: FINGER },
        file: CSS,
        find: `#launcher[data-mode="edit"] .slot { touch-action: none; }`,
        put: "",
        also: [{ file: TSX, find: "if (press && press.spent && event.cancelable) event.preventDefault();", put: "" }],
    },
    // ---- the tip, the search ----
    { name: "no tip is shown", file: TSX, find: "        tipTimer = window.setTimeout(() => showTip(icon), T.tip);", put: "" },
    { name: "the tip is never taken down", file: TSX, find: "        tipFor = null;\n        els.tip.hidden = true;", put: "        tipFor = null;" },
    { name: "on a narrow screen the search field is not shown", file: CSS, find: `body[data-width="narrow"] #launcher #find-bar { padding: 12px 16px 6px; }`, put: `body[data-width="narrow"] #launcher #find-bar { padding: 12px 16px 6px; }\nbody[data-width="narrow"] #launcher #find-row { display: none; }` },
    { name: "what is typed is not searched for", file: TSX, find: "        set({ typed });", put: `        set({ typed: "" });` },
    { name: "Enter in the search field opens nothing", file: TSX, find: `else if (target === els.find) els.found.querySelector<HTMLElement>(".launch")?.click();`, put: "" },
    { name: "Enter in the search field is also a press on what has the keyboard next", file: TSX, find: "            event.preventDefault();\n            if (target === els.name) target.blur();", put: "            if (target === els.name) target.blur();" },
    { name: "Escape does not clear the search", file: TSX, find: `            els.find.value = "";\n            search();`, put: "" },
    // ---- the apps as they are now; "Remove" ----
    { name: "an app that came is not shown until the page is loaded again", file: TSX, find: "memo.base === v.base && memo.apps === said && memo.removing === v.removing", put: "memo.base === v.base && memo.removing === v.removing" },
    { name: "in edit mode no badge is shown", file: CSS, find: `#launcher[data-mode="edit"] .badge { display: grid; }`, put: "" },
    { name: "a badge stands under its icon, where no press reaches it", file: CSS, find: "#launcher .badge { position: absolute; z-index: 1; top: 0;", put: "#launcher .badge { position: absolute; z-index: -1; top: 0;" },
    { name: "the tip is put at its icon's middle, however near the screen's edge the icon is", file: TSX, find: "        const own = els.tip.getBoundingClientRect();\n        const left = within(at.left + at.width / 2 - own.width / 2, box.left + 8, box.right - own.width - 8);", put: "        const own = els.tip.getBoundingClientRect();\n        const left = at.left + at.width / 2 - own.width / 2;" },
    { name: "a folder that is opened does not take the keyboard", file: TSX, find: `        } else els.grid.querySelector<HTMLElement>(".launch")?.focus({ preventScroll: true });`, put: "        }" },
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
    { name: "the page is dark whatever the device is set to", file: DOCK, find: "@media (prefers-color-scheme: light) {", put: "@media (prefers-color-scheme: light) and (min-width: 99999px) {" },
    { name: "the page is light whatever the device is set to", file: DOCK, find: "@media (prefers-color-scheme: light) {", put: "@media all {" },
    // ---- what a cell is moved by (gofractally/psibase#3408) ----
    { name: "a cell is moved by a transform", file: TSX, find: "style={at ? { left: `${at.x}px`, top: `${at.y}px` } : undefined}", put: "style={at ? { transform: `translate3d(${at.x}px, ${at.y}px, 0)` } : undefined}" },
    { name: "a cell jumps to its new place", file: CSS, find: " transition: left .24s cubic-bezier(.2, .7, .2, 1), top .24s cubic-bezier(.2, .7, .2, 1); }", put: " }" },
    // ---- the dummy-hooks page's own, around the launcher ----
    { name: "the page's way back from an app leaves the app open", file: MOCK, find: `if (target.closest("#store-back, #mock-app-back")) return home();`, put: `if (target.closest("#store-back")) return home();` },
    { name: "the page's bar does not say Home where the launcher is in front", file: MOCK, find: `el("b", {}, "Home")];`, put: `el("b", {}, "Apps")];` },
    { name: "a name runs over two lines", file: CSS, find: "overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }", put: "white-space: normal; overflow-wrap: anywhere; width: 40px; }" },
];

await faultRun({ faults: FAULTS, walk: "launcher-mock.mjs", me: "launcher-faults.mjs", scratchName: "launcher-view-faults" });
