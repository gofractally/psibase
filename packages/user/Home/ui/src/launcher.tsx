// HOME · THE LAUNCHER, the view: the person's apps as a home screen of icons. Screens that are swiped, folders, and a
// mode in which the icons wiggle and are moved (a long press, a second button, or Space on an icon).
//
// MODEL AND VIEW. The model (launcher-layout.ts) is the order: pages of items, folders, and the operations. What a
// device's screen, a pointer or an arrow key make of it is worked out in launcher-geometry.ts. This file is the one
// component that shows it and takes the presses. What is the person's (one for all their devices: `kept`, handed
// in, and handed back by `onKeep`): the layout. What is this device's only and is never kept: the columns and rows
// that fit, so the number of screens; which screen is in front; edit mode; the open folder; what is searched for; an
// item in the air.
//
// HOW A SCREEN IS DRAWN. One scroller (#pager) with CSS scroll snapping, one snap stop per screen, and every icon
// placed in it by a transform worked out from its place in the order. Nothing is ever placed by a stored x or y. The
// icons are in the document in the layout's order (so Tab goes through them in that order); while something is in
// the air only the transforms change, and the document's order is put right at the drop.
//
// AN ITEM IN THE AIR is a preview: the layout as it would be if dropped now, made with the model's own moves and
// nothing tidied; the screen draws the preview, and the drop keeps it (or makes the folder). A finger's or a
// mouse's drag and the keyboard's Space · arrows · Space are the same preview.
//
// THE HANDS (`makeHands`). Everything a pointer or a key does goes through listeners put on the component's own
// elements, and what a pointer needs between two of its events is held beside the component, not in React's state:
// a pointer's move draws nothing by itself. React draws when what is SEEN changes (an icon crossed into another
// cell, a folder opened), and then at once, because the next thing a hand does is measured against the document.
//
// POINTER EVENTS, one path for mouse, pen and finger. `touch-action`: the scroller is `pan-x` (a swipe pages, by
// the browser itself); in edit mode an icon is `none` (a drag moves the icon and never the page). A long-press
// that goes on into a drag in the same touch began under `pan-x`: that one case is held by a `touchmove` listener
// that is not passive.
//
// WHERE THE LAYOUT CANNOT BE KEPT (`fixed`: what keeps it cannot be written now) NOTHING IS ARRANGED. A long press, a
// second button and Space start nothing: a line says why, with one press that leads to where the whole reason is. A
// folder's name is no field then, and the same line stands under it. If the layout stops being keepable while it is
// being arranged, arranging ends there, and what was arranged and not kept is let go.
//
// NOT DONE HERE: a screen reader is told nothing while an item is moved by keys; a folder cannot be made, nor an app
// taken out of one, by keys; a folder with more apps than its panel shows scrolls down, it has no pages of its own.
import { type CSSProperties, type ReactNode, useLayoutEffect, useRef, useState, useSyncExternalStore } from "react";
import { createPortal, flushSync } from "react-dom";

import * as G from "./launcher-geometry";
import * as L from "./launcher-layout";
import "./launcher.css";

/** An app as the launcher shows it: its account, the name a person reads, its one line (the tip), and its picture's address where it has one. */
export type LauncherApp = { app: string; name: string; about: string; icon?: string };

export type LauncherProps = {
    /** The person's apps, as the network says them now. One that comes stands at the end of the last page; one that goes leaves its place. */
    apps: readonly LauncherApp[];
    /** The person's layout as it is kept (their setting, the same on every device); undefined: none is yet. */
    kept: L.Layout | undefined;
    /** The app that is the way to every other: it has no "Remove". */
    store?: string;
    /** "Remove" is offered (the network can be asked). */
    offer: boolean;
    /** The launcher is what the stage shows. Where it is not, nothing of it is in the air and nothing is being arranged. */
    shown: boolean;
    /** The keys are the launcher's now (nothing of the page's own lies over it). */
    hasKeys: () => boolean;
    /** A press on an app. */
    onOpen: (app: string) => void;
    /** "Remove", confirmed. Answers whether the app was removed; where it was not, its icon comes back. */
    onRemove: (app: string) => Promise<boolean>;
    /** The person is done arranging and the layout is not the kept one: keep this. Once per time arranged, never per move. */
    onKeep: (layout: L.Layout) => void;
    /**
     * THE LAYOUT CANNOT BE KEPT NOW: nothing is arranged, and nothing is handed to `onKeep`. `why`: one line that says
     * why; `go`: the words of the press beside it; `onGo`: that press (it leads to where the whole reason is, and what
     * can be done about it). Undefined: the layout can be arranged.
     */
    fixed?: { why: string; go: string; onGo: () => void };
};

/** An item in the air: by a pointer (a copy follows it) or by the keyboard (the icon itself is shown raised). */
type Air = { kind: "pointer" | "keys"; key: string; where: "screen" | "folder"; preview: L.Layout; onto: string | null };
/** What is seen. This device's own; the layout as the person last had or arranged it is `base`. */
type View = {
    base: L.Layout;
    mode: "normal" | "edit";
    typed: string;
    /** The folder that is open; the folder whose panel stays in the document, unseen, while an app is dragged out of it. */
    folder: string | null;
    gone: string | null;
    air: Air | null;
    /** The app "Remove" is asked for. */
    ask: string | null;
    /** The item whose copy is on its way back to its cell: the cell is not seen until it is there. */
    landing: string | null;
    geo: G.Geo | undefined;
    narrow: boolean;
    front: number;
    /** Apps whose "Remove" was pressed, until the network says they are gone (or says no). */
    removing: readonly string[];
    /** The line that says why nothing can be arranged is up (`fixed`): the person tried to arrange. */
    said: boolean;
};
/** A press that is down. `spent`: it became a long-press or a drag, and the click that ends it is not a press on anything. */
type Press = { id: number; type: string; x0: number; y0: number; x: number; y: number; slot: HTMLElement | null; icon: HTMLElement | null; key: string | null; where: "screen" | "folder"; spent: boolean; dragging: boolean; dead: boolean; timer: number };
/** A pointer's drag: what it needs between two of its events, and draws nothing. */
type Flight = { ghost: HTMLElement; source: HTMLElement; pointer: number; dx: number; dy: number; wish: string | null; ontoTimer: number; edge: -1 | 0 | 1; edgeTimer: number; outTimer: number };

const T = G.LAUNCHER_TIMES;
const within = (value: number, low: number, high: number): number => Math.min(high, Math.max(low, value));
const isFolderKey = (key: string): boolean => key.includes(":");
/** A layout as text, whatever made it: two that say the same are the same text. */
const textOf = (layout: L.Layout | undefined): string => (layout ? JSON.stringify(L.normalize(layout)) : "");
const hueOf = (account: string): number => {
    let hue = 0;
    for (const c of account) hue = (hue * 31 + c.charCodeAt(0)) % 360;
    return hue;
};

function makeHands(first: LauncherProps) {
    let props = first;
    let view: View = { base: first.kept ?? L.blank(), mode: "normal", typed: "", folder: null, gone: null, air: null, ask: null, landing: null, geo: undefined, narrow: false, front: 0, removing: [], said: false };
    /** The kept layout as last handed in; and whether the person has arranged anything since it was last handed back. */
    let keptText = textOf(first.kept);
    let dirty = false;
    /** Inside React's own work (an effect): what is asked to be drawn is drawn when React is done, not at once. */
    let quiet = false;
    const subs = new Set<() => void>();
    const emit = () => subs.forEach((draw) => draw());
    let els = undefined as unknown as { root: HTMLElement; find: HTMLInputElement; done: HTMLElement; pager: HTMLElement; track: HTMLElement; found: HTMLElement; panel: HTMLElement; scrim: HTMLElement; name: HTMLInputElement; grid: HTMLElement; confirm: HTMLElement; go: HTMLElement; air: HTMLElement; ghosts: HTMLElement; tip: HTMLElement };

    let press: Press | null = null;
    let flight: Flight | null = null;
    /**
     * The icon the last press went down on and came up from without having gone anywhere. The click that follows
     * is a press on THAT icon, whatever the browser says was under the pointer when it came up: an icon that
     * wiggles, or slides to its new place, is not under a still pointer at both ends, and a hand slips by a few
     * points over an icon's edge. (Such a click is the browser's on what the two ends share: the page behind.)
     */
    let pressed: HTMLElement | null = null;
    /** The click that ends a long-press or a drag is not a press on the icon. */
    let swallow = false;
    let swallowTimer = 0;
    /**
     * The click a Space bar makes when it is let go, after it picked an icon up or put one down: not a press. It is
     * that key's own click only: the next key or pointer that goes down ends it, whether such a click came or not
     * (an engine that makes none when the key's press was taken must not have the next Enter taken for it).
     */
    let noKeyClick = false;
    let tipTimer = 0;
    let tipFor: HTMLElement | null = null;
    let hoverAsked = false;
    /** The first item of the screen in front: what stays in front when the window changes its size. */
    let frontKey: string | null = null;
    const calm = matchMedia("(prefers-reduced-motion: reduce)");

    // -----------------------------------------------------------------------------------------------------
    // THE LAYOUT THAT IS SHOWN: the person's (`base`), held to the apps they have NOW. An app that came stands at the
    // end of the last page; one that went has left. Worked out, never kept: `base` changes only by the person's hand.
    let memo: { base: L.Layout; apps: string; removing: readonly string[]; layout: L.Layout } | undefined;
    const layoutOf = (v: View, p: LauncherProps): L.Layout => {
        const apps = p.apps.map((app) => app.app);
        const said = apps.join(" ");
        if (memo && memo.base === v.base && memo.apps === said && memo.removing === v.removing) return memo.layout;
        const layout = L.reconcile(
            v.base,
            apps.filter((app) => !v.removing.includes(app)),
        );
        memo = { base: v.base, apps: said, removing: v.removing, layout };
        return layout;
    };
    const layout = () => layoutOf(view, props);
    const shown = () => (view.air ? view.air.preview : layout());
    const query = () => G.queryOf(view.typed);
    const appOf = (app: string) => props.apps.find((one) => one.app === app);
    const nameOf = (app: string) => appOf(app)?.name || app;
    const count = () => (view.geo ? L.screens(shown(), view.geo.cap).length : 1);
    const current = () => within(Math.round(els.pager.scrollLeft / (view.geo?.W || 1)), 0, count() - 1);
    const goTo = (screen: number, smooth = true) => {
        if (!view.geo) return;
        els.pager.scrollTo({ left: within(screen, 0, count() - 1) * view.geo.W, behavior: smooth && !calm.matches ? "smooth" : "auto" });
    };
    const slotOf = (key: string, inFolder = false) => (inFolder ? els.grid : els.track).querySelector<HTMLElement>(`.slot[data-key="${CSS.escape(key)}"]`);
    const iconOf = (key: string, inFolder = false) => slotOf(key, inFolder)?.querySelector<HTMLElement>(".launch") ?? null;

    // -----------------------------------------------------------------------------------------------------
    // DRAWING. `set`: the view is now this, and the document shows it when `set` returns.
    /** Which screen is in front, and its first item. */
    const noteFront = () => {
        if (!view.geo) return;
        const all = L.screens(shown(), view.geo.cap);
        const front = within(Math.round(els.pager.scrollLeft / (view.geo.W || 1)), 0, all.length - 1);
        const item = all[front]?.items[0];
        frontKey = item === undefined ? null : L.keyOf(item);
        if (front === view.front) return;
        view = { ...view, front };
        if (quiet) emit();
        else flushSync(emit);
    };
    const set = (patch: Partial<View>) => {
        view = { ...view, ...patch };
        if (quiet) return emit();
        // (What had the keyboard keeps it, though its place in the document may have changed.)
        const had = document.activeElement instanceof HTMLElement && els.root.contains(document.activeElement) ? document.activeElement : null;
        flushSync(emit);
        if (had && had.isConnected && document.activeElement !== had) had.focus({ preventScroll: true });
        noteFront();
    };
    /** A drawing in which nothing is seen to slide (the screens were renumbered, or the window changed its size). */
    const setStill = (patch: Partial<View>, screen?: number) => {
        els.root.classList.add("still");
        set(patch);
        if (screen !== undefined && view.geo) els.pager.scrollLeft = within(screen, 0, count() - 1) * view.geo.W;
        void els.track.offsetWidth;
        els.root.classList.remove("still");
        noteFront();
    };
    /** The person's layout is now `next`. The screen that shows `key` (or the one that was in front) stays in front. */
    const commit = (next: L.Layout, key?: string, patch: Partial<View> = {}) => {
        const front = current();
        const changed = textOf(next) !== textOf(layout());
        if (changed) dirty = true;
        view = { ...view, ...patch, ...(changed ? { base: next } : {}) };
        const cap = view.geo?.cap ?? 1;
        const of = key ? L.screenOf(layout(), cap, key) : -1;
        const to = of >= 0 ? of : Math.min(front, L.screens(layout(), cap).length - 1);
        if (to !== front) setStill({}, to);
        else set({});
    };
    /** The person is done arranging: what they made is handed back, once, where it is not what is kept already. */
    const keep = () => {
        if (!dirty) return;
        dirty = false;
        const now = layout();
        if (textOf(now) !== keptText) props.onKeep(now);
    };

    // -----------------------------------------------------------------------------------------------------
    // WHAT FITS (launcher-geometry.ts `measure`), from the scroller's own size.
    const isNarrow = () => document.body.dataset.width === "narrow";
    const measure = (): boolean => {
        const narrow = isNarrow();
        const geo = G.measure(els.pager.clientWidth, els.pager.clientHeight, narrow);
        if (!geo) return false;
        view = { ...view, geo, narrow };
        return true;
    };
    const resize = () => {
        const W = els.pager.clientWidth;
        const H = els.pager.clientHeight;
        if (!W || !H) return;
        // (Told of a size that is the size it has: nothing to do, and a screen that is on its way is not stopped.)
        if (view.geo && isNarrow() === view.narrow && Math.abs(W - view.geo.W) < 1 && Math.abs(H - view.geo.H) < 1) return;
        // (The screen in front stays the one that shows the same first item.)
        const item = frontKey;
        if (!measure()) return;
        hideTip();
        setStill({ ask: null }, item === null ? 0 : Math.max(0, L.screenOf(shown(), view.geo?.cap ?? 1, item)));
    };

    // -----------------------------------------------------------------------------------------------------
    // EDIT MODE
    const enterEdit = () => {
        if (view.mode === "edit" || query()) return;
        hideTip();
        // (Nothing that was arranged could be kept: arranging does not start, and the line says why. In an open folder it stands already.)
        if (props.fixed) return view.folder ? undefined : set({ said: true });
        set({ mode: "edit" });
    };
    const leaveEdit = () => {
        if (view.mode !== "edit") return;
        if (view.air?.kind === "keys") dropHeld();
        set({ mode: "normal", ask: null });
        keep();
    };

    // -----------------------------------------------------------------------------------------------------
    // A FOLDER, OPEN
    const openFolder = (id: string, rename = false) => {
        const folder = G.itemOf(layout(), id);
        if (!L.isFolder(folder)) return;
        hideTip();
        els.grid.scrollTop = 0;
        set({ folder: id, gone: null, ask: null });
        els.name.value = folder.name;
        if (rename) {
            // (A folder that was just made: its name can be typed at once.)
            els.name.focus({ preventScroll: true });
            els.name.select();
        } else els.grid.querySelector<HTMLElement>(".launch")?.focus({ preventScroll: true });
    };
    const closeFolder = () => {
        const id = view.folder;
        if (!id) return;
        set({ folder: null, gone: null });
        iconOf(id)?.focus({ preventScroll: true });
        // (A name typed while nothing was being arranged: the folder's closing is the end of that.)
        if (view.mode !== "edit") keep();
    };
    /** The field shows the name as it is kept (the default, where it was emptied). */
    const settleName = () => {
        const folder = view.folder ? G.itemOf(layout(), view.folder) : undefined;
        if (L.isFolder(folder)) els.name.value = folder.name;
    };
    const onName = () => {
        if (!view.folder) return;
        commit(L.renameFolder(layout(), view.folder, els.name.value));
    };

    // -----------------------------------------------------------------------------------------------------
    // "REMOVE": asked at the icon. One press; a press anywhere else, or Escape, is "no".
    const askRemove = (slot: HTMLElement | null) => {
        const key = slot?.dataset.key;
        if (!slot || !key || isFolderKey(key) || key === props.store || !props.offer) return;
        set({ ask: key });
        const box = els.root.getBoundingClientRect();
        const at = slot.getBoundingClientRect();
        const own = els.confirm.getBoundingClientRect();
        const left = within(at.left + at.width / 2 - own.width / 2, box.left + 8, box.right - own.width - 8);
        // (Under the icon and its name; where there is no room under, over it.)
        const top = at.bottom + own.height > box.bottom - 8 ? at.top - own.height + 4 : at.bottom - 4;
        els.confirm.style.left = `${left - box.left}px`;
        els.confirm.style.top = `${top - box.top}px`;
        els.go.focus({ preventScroll: true });
    };
    const removeAsked = () => {
        const app = view.ask;
        if (!app) return;
        // (It leaves its place at once; the network's word that it is gone, or that it is not, comes after.)
        commit(L.removeApp(layout(), app), undefined, { ask: null, removing: [...view.removing, app] });
        els.done.focus({ preventScroll: true });
        const back = () => set({ removing: view.removing.filter((one) => one !== app) });
        void props.onRemove(app).then((removed) => (removed ? undefined : back()), back);
    };

    // -----------------------------------------------------------------------------------------------------
    // A TIP: the app's one line, for a mouse that rests on an icon (and for the keyboard's focus).
    const hideTip = () => {
        clearTimeout(tipTimer);
        tipTimer = 0;
        tipFor = null;
        els.tip.hidden = true;
    };
    const showTip = (icon: HTMLElement) => {
        tipTimer = 0;
        const key = icon.dataset.key;
        if (!icon.isConnected || tipFor !== icon || !key) return;
        const folder = isFolderKey(key) ? G.itemOf(layout(), key) : undefined;
        const text = L.isFolder(folder) ? folder.apps.map(nameOf).join(", ") : isFolderKey(key) ? "" : (appOf(key)?.about ?? "");
        if (!text) return;
        els.tip.textContent = text;
        els.tip.hidden = false;
        const box = els.air.getBoundingClientRect();
        const at = icon.getBoundingClientRect();
        const own = els.tip.getBoundingClientRect();
        const left = within(at.left + at.width / 2 - own.width / 2, box.left + 8, box.right - own.width - 8);
        const top = at.bottom + 2 + own.height > box.bottom - 8 ? at.top - own.height - 2 : at.bottom + 2;
        els.tip.style.left = `${left - box.left}px`;
        els.tip.style.top = `${top - box.top}px`;
    };
    const planTip = (icon: HTMLElement | null) => {
        if (icon === tipFor) return;
        hideTip();
        if (!icon || view.mode === "edit" || view.air || press) return;
        tipFor = icon;
        tipTimer = window.setTimeout(() => showTip(icon), T.tip);
    };

    // -----------------------------------------------------------------------------------------------------
    // THE POINTER. One path for a mouse, a pen and a finger.
    //   down, held still `long`        -> edit mode (the press may go on into a drag)
    //   down, moved before that        -> not a long-press: the browser's own swipe or scroll, or nothing
    //   in edit mode, down and moved   -> the icon is in the air
    // A click is the browser's own (so Enter and a tap are the same press); the one that ends a long-press or a
    // drag is swallowed.
    const endPress = () => {
        if (!press) return;
        clearTimeout(press.timer);
        press = null;
    };
    const onDown = (event: PointerEvent) => {
        if (!event.isPrimary || (event.pointerType === "mouse" && event.button !== 0)) return;
        swallow = false;
        noKeyClick = false;
        pressed = null;
        endPress();
        hideTip();
        const target = event.target as Element;
        if (view.ask && !target.closest("#confirm")) set({ ask: null });
        // (A press anywhere but on the line that says why nothing can be arranged takes that line away.)
        if (view.said && !target.closest(".lx-fixed")) set({ said: false });
        if (view.air?.kind === "keys") dropHeld();
        if (view.air || query() || target.closest("input, .badge, #confirm, #done, #dots")) return;
        const area = target.closest("#pager, #folder-panel");
        if (!area) return;
        const slot = target.closest<HTMLElement>(".slot");
        press = { id: event.pointerId, type: event.pointerType, x0: event.clientX, y0: event.clientY, x: event.clientX, y: event.clientY, slot, icon: target.closest<HTMLElement>(".launch"), key: slot?.dataset.key ?? null, where: area === els.pager ? "screen" : "folder", spent: false, dragging: false, dead: false, timer: 0 };
        if (view.mode !== "edit") {
            press.timer = window.setTimeout(() => {
                if (!press) return;
                press.timer = 0;
                press.spent = true;
                swallow = true;
                enterEdit();
            }, T.long);
        }
    };
    const onMove = (event: PointerEvent) => {
        if (!press || event.pointerId !== press.id || press.dead) return;
        press.x = event.clientX;
        press.y = event.clientY;
        if (press.dragging) {
            moveGhost();
            askHover();
            return;
        }
        const far = Math.hypot(press.x - press.x0, press.y - press.y0);
        if (press.timer) {
            // (It moved before the long-press: a swipe, a scroll, or a mouse on its way somewhere.)
            if (far > G.LAUNCHER_SLOP.still) {
                clearTimeout(press.timer);
                press.timer = 0;
                press.dead = true;
            }
            return;
        }
        if (view.mode === "edit" && press.slot && far > (press.type === "mouse" ? G.LAUNCHER_SLOP.mouse : G.LAUNCHER_SLOP.touch)) startDrag();
    };
    const pressOver = (event: PointerEvent, released: boolean) => {
        if (!press || event.pointerId !== press.id) return;
        const was = press;
        endPress();
        if (was.dragging && view.air?.kind === "pointer") {
            if (released) drop();
            else cancelDrag();
        }
        if (was.spent) {
            swallow = true;
            clearTimeout(swallowTimer);
            swallowTimer = window.setTimeout(() => (swallow = false), T.swallow);
        } else if (released && !was.dead) pressed = was.icon;
    };
    const onUp = (event: PointerEvent) => pressOver(event, true);
    const onCancel = (event: PointerEvent) => pressOver(event, false);
    /** A touch that began as a possible swipe (`pan-x`) and became a long-press: it must not turn the page now. */
    const onTouchMove = (event: TouchEvent) => {
        if (press && press.spent && event.cancelable) event.preventDefault();
    };
    /** The system's own long-press (a second button, a held finger on some phones) is the same wish. */
    const onMenu = (event: MouseEvent) => {
        const target = event.target as Element;
        if (target.closest("input")) return;
        if (!target.closest("#pager, #folder-panel")) return;
        event.preventDefault();
        enterEdit();
    };
    const onClick = (event: MouseEvent) => {
        const down = pressed;
        pressed = null;
        if (swallow) {
            swallow = false;
            event.preventDefault();
            return;
        }
        if (noKeyClick && event.detail === 0) return;
        const target = event.target as Element;
        if (target.closest(".lx-fixed-go")) {
            set({ said: false });
            return props.fixed?.onGo();
        }
        if (target.closest("#confirm-go")) return removeAsked();
        const badge = target.closest(".badge");
        if (badge) return askRemove(badge.closest<HTMLElement>(".slot"));
        if (target.closest("#done")) return leaveEdit();
        const dot = target.closest<HTMLElement>(".dot");
        if (dot) return goTo(Number(dot.dataset.n));
        const icon = target.closest<HTMLElement>(".launch") ?? (event.detail > 0 && down?.isConnected ? down : null);
        if (icon) {
            const key = icon.dataset.key ?? "";
            if (isFolderKey(key)) openFolder(key);
            // (While the icons are being arranged a press on an app does not open it.)
            else if (view.mode !== "edit" && key) {
                hideTip();
                props.onOpen(key);
            }
            return;
        }
        if (target === els.scrim) return closeFolder();
        if (target.closest("input, #confirm")) return;
        // (A press on empty space ends edit mode.)
        if (view.mode === "edit" && target.closest("#pager, #folder-panel")) leaveEdit();
    };

    // -----------------------------------------------------------------------------------------------------
    // AN ICON IN THE AIR (the pointer's). What is seen is the preview; a copy of the icon follows the pointer.
    const startDrag = () => {
        const slot = press?.slot;
        if (!press || !slot || !press.key || !slot.isConnected) return;
        hideTip();
        const at = slot.getBoundingClientRect();
        const ghost = document.createElement("div");
        ghost.className = "ghost";
        ghost.style.width = `${at.width}px`;
        ghost.style.height = `${at.height}px`;
        const copy = slot.querySelector(".wig")?.cloneNode(true);
        if (copy) ghost.append(copy);
        els.ghosts.append(ghost);
        flight = { ghost, source: slot, pointer: press.id, dx: press.x0 - at.left, dy: press.y0 - at.top, wish: null, ontoTimer: 0, edge: 0, edgeTimer: 0, outTimer: 0 };
        press.dragging = true;
        press.spent = true;
        swallow = true;
        try {
            slot.setPointerCapture(press.id);
        } catch {
            // (The moves still reach the window.)
        }
        moveGhost();
        set({ air: { kind: "pointer", key: press.key, where: press.where, preview: layout(), onto: null }, ask: null, landing: null });
        askHover();
    };
    const moveGhost = () => {
        if (!flight || !press) return;
        const box = els.air.getBoundingClientRect();
        flight.ghost.style.transform = `translate3d(${press.x - flight.dx - box.left}px, ${press.y - flight.dy - box.top}px, 0)`;
    };
    const askHover = () => {
        if (hoverAsked) return;
        hoverAsked = true;
        requestAnimationFrame(() => {
            hoverAsked = false;
            if (view.air?.kind === "pointer" && press?.dragging) hover();
        });
    };
    const hover = () => {
        const air = view.air;
        if (!air || !flight || !press || !view.geo) return;
        if (view.folder) {
            const panel = els.panel.getBoundingClientRect();
            if (press.x >= panel.left && press.x <= panel.right && press.y >= panel.top && press.y <= panel.bottom) {
                clearTimeout(flight.outTimer);
                flight.outTimer = 0;
                // (Inside the open folder: the cell under the pointer is where the app would be.)
                const grid = els.grid.getBoundingClientRect();
                const next = G.hoverFolder(air.preview, G.folderGeo(view.narrow), view.folder, press.x - grid.left, press.y - grid.top + els.grid.scrollTop, air.key);
                if (next !== air.preview) set({ air: { ...air, preview: next } });
            } else if (!flight.outTimer) flight.outTimer = window.setTimeout(leaveFolder, T.out);
            return;
        }
        const box = els.pager.getBoundingClientRect();
        edgeHold(G.edgeOf(view.geo, press.x - box.left));
        const over = G.hoverScreen(air.preview, view.geo, current(), press.x - box.left - view.geo.left, press.y - box.top - view.geo.top, air.key);
        wishOnto(over.wish);
        if (over.to) preview(over.to);
    };
    /** Held outside the folder: the folder closes, and the app is on the screen behind it, still in the air. */
    const leaveFolder = () => {
        const air = view.air;
        if (!flight || !air || air.kind !== "pointer" || !view.folder || !view.geo) return;
        flight.outTimer = 0;
        // (The folder's panel stays in the document, unseen, until the icon is let go: its cell is what the pointer holds.)
        set({ folder: null, gone: view.folder, air: { ...air, where: "screen", preview: G.outOfFolder(air.preview, view.geo.cap, current(), air.key) } });
        askHover();
    };
    const preview = (to: L.Place) => {
        const air = view.air;
        if (!air || !view.geo) return;
        const next = G.previewAt(air.preview, air.key, to);
        if (next === air.preview) return;
        // (If the screens before the one in front changed their number, the one in front stays in front.)
        const front = current();
        const same = G.sameScreen(air.preview, next, view.geo.cap, front);
        if (same >= 0 && same !== front) setStill({ air: { ...air, preview: next } }, same);
        else set({ air: { ...air, preview: next } });
    };
    const wishOnto = (key: string | null) => {
        const f = flight;
        if (!f || key === f.wish) return;
        clearTimeout(f.ontoTimer);
        f.wish = key;
        if (view.air?.onto) set({ air: { ...view.air, onto: null } });
        if (!key) return;
        f.ontoTimer = window.setTimeout(() => {
            if (flight !== f || f.wish !== key || !view.air) return;
            set({ air: { ...view.air, onto: key } });
        }, T.onto);
    };
    /** Held at the left or right edge: the neighbouring screen comes; past the last, a new page. */
    const edgeHold = (side: -1 | 0 | 1) => {
        const f = flight;
        if (!f || side === f.edge) return;
        clearTimeout(f.edgeTimer);
        f.edge = side;
        if (!side) return;
        f.edgeTimer = window.setTimeout(() => {
            if (flight !== f || !view.air || !view.geo) return;
            f.edge = 0;
            const turn = G.edgeTurn(view.air.preview, view.geo.cap, current(), side, view.air.key);
            if (!turn) return;
            if (turn.preview !== view.air.preview) {
                wishOnto(null);
                set({ air: { ...view.air, preview: turn.preview } });
            }
            goTo(turn.to);
        }, T.edge);
    };
    const endFlight = (): Flight | null => {
        const f = flight;
        if (!f) return null;
        clearTimeout(f.ontoTimer);
        clearTimeout(f.edgeTimer);
        clearTimeout(f.outTimer);
        flight = null;
        try {
            f.source.releasePointerCapture(f.pointer);
        } catch {
            // (It was let go already.)
        }
        return f;
    };
    /** The copy goes to where the icon now is (or into the folder that took it), and then it is the icon again. */
    const land = (f: Flight, key: string, into: string | null) => {
        const slot = into ? slotOf(into) : ((view.folder ? slotOf(key, true) : null) ?? slotOf(key));
        const ghost = f.ghost;
        const over = () => {
            ghost.remove();
            if (view.landing === key) set({ landing: null });
        };
        const to = slot?.getBoundingClientRect();
        if (!to || calm.matches) return over();
        if (!into) set({ landing: key });
        let ended = false;
        const end = () => {
            if (ended) return;
            ended = true;
            over();
        };
        ghost.classList.add("landing");
        ghost.addEventListener("transitionend", end, { once: true });
        window.setTimeout(end, T.land);
        const box = els.air.getBoundingClientRect();
        requestAnimationFrame(() => {
            ghost.style.transform = `translate3d(${to.left - box.left}px, ${to.top - box.top}px, 0)${into ? " scale(.4)" : ""}`;
            if (into) ghost.style.opacity = "0";
        });
    };
    const drop = () => {
        const air = view.air;
        const f = endFlight();
        if (!air || !f) return;
        const made = G.dropped(layout(), air.preview, air.key, air.onto);
        commit(made.next, air.key, { air: null, gone: null });
        land(f, air.key, made.into ?? null);
        // (A folder that was just made opens, its name ready to be typed.)
        if (made.made) openFolder(made.made, true);
    };
    const cancelDrag = () => {
        const air = view.air;
        const f = endFlight();
        if (!air || !f) return;
        set({ air: null, gone: null });
        const at = L.find(layout(), air.key);
        land(f, air.key, at?.folder && view.folder !== at.folder ? at.folder : null);
    };
    const onScroll = () => {
        hideTip();
        if (view.ask) set({ ask: null });
        noteFront();
        // (The screen moved under a pointer that did not: what is under it is other now.)
        if (view.air?.kind === "pointer" && press?.dragging) askHover();
    };
    const onLostCapture = (event: PointerEvent) => {
        // (After a drop this finds nothing in the air. Before one, the pointer was taken away from the cell that held
        // it: the icon goes back. A finger is held, to begin with, by what it touched: that one letting go, as the cell
        // takes hold, is not a loss.)
        if (view.air?.kind === "pointer" && press?.dragging && flight && event.target === flight.source) {
            press.dragging = false;
            press.dead = true;
            cancelDrag();
        }
    };

    // -----------------------------------------------------------------------------------------------------
    // THE KEYBOARD. Every icon is a button: Tab goes through them in the layout's order, Enter opens.
    //   arrows on an icon      -> the icon beside, above, below; past a screen's side, the next screen
    //   arrows elsewhere       -> the next screen
    //   Space on an icon       -> pick it up (edit mode); arrows move it; Space puts it down; Escape puts it back
    const focusMove = (icon: HTMLElement, arrow: G.Arrow) => {
        if (!view.geo) return;
        const grid = els.found.contains(icon) ? els.found : els.grid.contains(icon) ? els.grid : null;
        if (grid) {
            const list = [...grid.querySelectorAll<HTMLElement>(".launch")];
            const to = G.gridStep(list.length, grid === els.found ? view.geo.cols : G.folderGeo(view.narrow).cols, list.indexOf(icon), arrow);
            if (to !== undefined) list[to].focus();
            return;
        }
        const step = G.focusStep(layout(), view.geo, icon.dataset.key ?? "", arrow);
        if (!step) return;
        iconOf(step.key)?.focus({ preventScroll: step.turn !== undefined });
        if (step.turn !== undefined) goTo(step.turn);
    };
    const hold = (icon: HTMLElement) => {
        const key = icon.dataset.key;
        enterEdit();
        if (view.mode !== "edit" || !key) return;
        hideTip();
        set({ ask: null, air: { kind: "keys", key, where: els.grid.contains(icon) ? "folder" : "screen", preview: layout(), onto: null } });
    };
    const heldMove = (arrow: G.Arrow) => {
        const air = view.air;
        if (!air || !view.geo) return;
        const next = G.heldStep(air.preview, view.geo, G.folderGeo(view.narrow), air.key, arrow, air.where === "folder");
        if (!next) return;
        set({ air: { ...air, preview: next } });
        if (air.where !== "folder") goTo(L.screenOf(next, view.geo.cap, air.key));
    };
    const dropHeld = () => {
        const air = view.air;
        if (!air) return;
        commit(L.tidy(air.preview), air.key, { air: null });
    };
    const cancelHeld = () => {
        const air = view.air;
        if (!air) return;
        set({ air: null });
        if (air.where !== "folder") goTo(L.screenOf(layout(), view.geo?.cap ?? 1, air.key));
    };
    /** What Escape undoes, the nearest first. True when it undid something. */
    const escape = (): boolean => {
        if (view.ask) {
            const badge = slotOf(view.ask, Boolean(view.folder))?.querySelector<HTMLElement>(".badge");
            set({ ask: null });
            badge?.focus({ preventScroll: true });
        } else if (view.air?.kind === "pointer") {
            if (press) {
                press.dragging = false;
                press.dead = true;
            }
            cancelDrag();
        } else if (view.air?.kind === "keys") cancelHeld();
        else if (view.folder) closeFolder();
        else if (view.mode === "edit") leaveEdit();
        else if (view.said) set({ said: false });
        else if (query()) {
            els.find.value = "";
            search();
        } else return false;
        return true;
    };
    const onKey = (event: KeyboardEvent) => {
        noKeyClick = false;
        if (!props.shown || event.altKey || event.ctrlKey || event.metaKey) return;
        const target = event.target as Element;
        // (A key pressed in the page's own bar or one of its panels is theirs.)
        if (!(els.root.contains(target) || target === document.body || target === document.documentElement) || !props.hasKeys()) return;
        if (event.key === "Escape") {
            if (escape()) event.preventDefault();
            return;
        }
        if (target instanceof HTMLInputElement) {
            if (event.key !== "Enter") return;
            // (The key has done its work here: it is not also a press on whatever has the keyboard next.)
            event.preventDefault();
            if (target === els.name) target.blur();
            // (Enter in the search field opens the first app found.)
            else if (target === els.find) els.found.querySelector<HTMLElement>(".launch")?.click();
            return;
        }
        const icon = target.closest<HTMLElement>(".launch");
        if (view.air?.kind === "keys") {
            if (G.isArrow(event.key)) {
                event.preventDefault();
                heldMove(event.key);
            } else if (event.key === " " || event.key === "Enter") {
                event.preventDefault();
                noKeyClick = true;
                dropHeld();
            }
            return;
        }
        if (view.air) return;
        if (icon && event.key === " " && !query()) {
            event.preventDefault();
            noKeyClick = true;
            hold(icon);
        } else if (icon && G.isArrow(event.key)) {
            event.preventDefault();
            focusMove(icon, event.key);
        } else if (!icon && (event.key === "ArrowLeft" || event.key === "ArrowRight") && !view.folder && !query()) {
            event.preventDefault();
            goTo(current() + (event.key === "ArrowLeft" ? -1 : 1));
        }
    };
    const onKeyUp = (event: KeyboardEvent) => {
        if (event.key === " " || event.key === "Enter") window.setTimeout(() => (noKeyClick = false), 0);
    };
    const onOver = (event: PointerEvent) => {
        if (event.pointerType !== "mouse") return;
        planTip((event.target as Element).closest<HTMLElement>(".launch"));
    };
    const onOut = (event: PointerEvent) => {
        if (event.pointerType !== "mouse") return;
        const icon = (event.target as Element).closest(".launch");
        if (icon && !(event.relatedTarget instanceof Node && icon.contains(event.relatedTarget))) hideTip();
    };
    const onFocusIn = (event: FocusEvent) => {
        const icon = (event.target as Element).closest<HTMLElement>(".launch");
        if (icon && icon.matches(":focus-visible")) planTip(icon);
        else hideTip();
    };
    const onFocusOut = (event: FocusEvent) => {
        hideTip();
        // (An icon picked up by the keyboard is put down where it is when the focus leaves it.)
        const air = view.air;
        if (air?.kind === "keys" && event.target === iconOf(air.key, air.where === "folder")) dropHeld();
    };

    // -----------------------------------------------------------------------------------------------------
    // SEARCH
    const search = () => {
        const typed = els.find.value;
        if (G.queryOf(typed)) {
            leaveEdit();
            hideTip();
        }
        set({ typed });
    };
    /** The person looked away from the page: what was being arranged is arranged. */
    const onHidden = () => {
        if (document.visibilityState === "hidden") rest();
    };
    /** Nothing is in the air and nothing is being arranged any more. */
    const rest = () => {
        endPress();
        hideTip();
        if (view.air?.kind === "pointer") cancelDrag();
        if (view.mode === "edit") leaveEdit();
        else keep();
    };

    return {
        subscribe: (draw: () => void) => {
            subs.add(draw);
            return () => void subs.delete(draw);
        },
        snapshot: () => view,
        layoutOf,
        /** The component is in the document: its elements, and the listeners on them. Answers the way to take them off. */
        attach(root: HTMLElement, air: HTMLElement) {
            const one = <E extends HTMLElement>(inside: HTMLElement, selector: string) => inside.querySelector<E>(selector) as E;
            els = { root, air, find: one<HTMLInputElement>(root, "#find"), done: one(root, "#done"), pager: one(root, "#pager"), track: one(root, "#track"), found: one(root, "#found"), panel: one(root, "#folder-panel"), scrim: one(root, "#folder-scrim"), name: one<HTMLInputElement>(root, "#folder-name"), grid: one(root, "#folder-grid"), confirm: one(root, "#confirm"), go: one(root, "#confirm-go"), ghosts: one(air, ".ghosts"), tip: one(air, "#lx-tip") };
            const off = new AbortController();
            const on = { signal: off.signal };
            root.addEventListener("pointerdown", onDown, on);
            window.addEventListener("pointermove", onMove, on);
            window.addEventListener("pointerup", onUp, on);
            window.addEventListener("pointercancel", onCancel, on);
            root.addEventListener("touchmove", onTouchMove, { passive: false, signal: off.signal });
            root.addEventListener("contextmenu", onMenu, on);
            root.addEventListener("click", onClick, on);
            root.addEventListener("lostpointercapture", onLostCapture, on);
            root.addEventListener("pointerover", onOver, on);
            root.addEventListener("pointerout", onOut, on);
            root.addEventListener("focusin", onFocusIn, on);
            root.addEventListener("focusout", onFocusOut, on);
            els.pager.addEventListener("scroll", onScroll, on);
            els.find.addEventListener("input", search, on);
            els.name.addEventListener("input", onName, on);
            els.name.addEventListener("blur", settleName, on);
            // (Before the page's own: a key that closes one of its panels is not also a key here.)
            document.addEventListener("keydown", onKey, { capture: true, signal: off.signal });
            document.addEventListener("keyup", onKeyUp, on);
            document.addEventListener("visibilitychange", onHidden, on);
            const sized = new ResizeObserver(resize);
            sized.observe(els.pager);
            sized.observe(root);
            if (measure()) emit();
            return () => {
                off.abort();
                sized.disconnect();
                endPress();
                clearTimeout(tipTimer);
                clearTimeout(swallowTimer);
                endFlight()?.ghost.remove();
            };
        },
        /** React has drawn with `next`: what follows from it. */
        take(next: LauncherProps) {
            const was = props;
            props = next;
            quiet = true;
            try {
                // (Another of the person's devices arranged the apps: its layout stands here too, unless this one is being arranged now.)
                const text = textOf(next.kept);
                if (text !== keptText) {
                    keptText = text;
                    if (!dirty && next.kept) set({ base: next.kept });
                }
                // (What keeps the layout cannot be written FROM NOW ON: arranging ends here, what was arranged and not
                // kept is let go, and the line says why. After that none starts: `enterEdit`.)
                if (next.fixed && !was.fixed && (view.mode === "edit" || dirty)) {
                    endFlight()?.ghost.remove();
                    dirty = false;
                    set({ mode: "normal", air: null, gone: null, ask: null, base: next.kept ?? L.blank(), said: !view.folder });
                    settleName();
                }
                if (!next.fixed && view.said) set({ said: false });
                // (Gone from the person's apps: nothing waits for it any more.)
                if (view.removing.some((app) => !next.apps.some((one) => one.app === app))) set({ removing: view.removing.filter((app) => next.apps.some((one) => one.app === app)) });
                const now = layout();
                // (What was in the air, was asked about or stood open is no longer there.)
                if (view.air && !L.find(now, view.air.key)) {
                    endFlight()?.ghost.remove();
                    if (press) press.dead = true;
                    set({ air: null, gone: null });
                }
                if (view.ask && (!L.find(now, view.ask) || !next.offer)) set({ ask: null });
                if (view.folder && !L.isFolder(G.itemOf(shown(), view.folder))) set({ folder: null });
                if (was.shown && !next.shown) rest();
                if (!was.shown && next.shown && view.geo) {
                    // (The stage shows the launcher again: the screen that was in front is in front.)
                    const item = frontKey;
                    if (measure()) emit();
                    els.pager.scrollLeft = (item === null ? 0 : Math.max(0, L.screenOf(shown(), view.geo.cap, item))) * view.geo.W;
                    noteFront();
                }
            } finally {
                quiet = false;
            }
        },
    };
}

/** An app's picture where it has one (and it comes); otherwise the first letter of its name on a colour made from its account. */
export function Mark({ app }: { app: LauncherApp }) {
    const [failed, setFailed] = useState<string>();
    if (app.icon && failed !== app.icon) return <img className="mark icon" alt="" aria-hidden="true" draggable={false} src={app.icon} onError={() => setFailed(app.icon)} />;
    return (
        <span className="mark" aria-hidden="true" style={{ "--h": hueOf(app.app) } as CSSProperties}>
            {app.name.charAt(0).toUpperCase()}
        </span>
    );
}

export function Launcher(props: LauncherProps) {
    const [hands] = useState(() => makeHands(props));
    const view = useSyncExternalStore(hands.subscribe, hands.snapshot);
    const root = useRef<HTMLElement>(null);
    const air = useRef<HTMLDivElement>(null);
    useLayoutEffect(() => (root.current && air.current ? hands.attach(root.current, air.current) : undefined), [hands]);
    useLayoutEffect(() => hands.take(props));

    const layout = hands.layoutOf(view, props);
    const shown = view.air ? view.air.preview : layout;
    const geo = view.geo;
    const fgeo = G.folderGeo(view.narrow);
    const known = new Map(props.apps.map((app) => [app.app, app]));
    const appOf = (app: string): LauncherApp => known.get(app) ?? { app, name: app, about: "" };
    const query = G.queryOf(view.typed);
    const edit = view.mode === "edit";
    const fixed = props.fixed;
    /** Why nothing can be arranged, and the one press that leads on: under an open folder's name, or over the screen once the person tried to arrange. */
    const fixedLine = (id: string): ReactNode =>
        fixed ? (
            <div id={id} className="lx-fixed">
                <span id={`${id}-why`} role="status">
                    {fixed.why}
                </span>
                <button className="press quiet lx-fixed-go" type="button">
                    {fixed.go}
                </button>
            </div>
        ) : null;

    /** One icon in its cell. `x`, `y`: where the cell stands (worked out from the order); none: the cell lies in a grid of its own. */
    const cell = (item: L.Item, at?: { x: number; y: number }): ReactNode => {
        const key = L.keyOf(item);
        const folder = L.isFolder(item);
        const name = folder ? item.name : appOf(item).name;
        const lifted = (view.air?.kind === "pointer" && view.air.key === key) || view.landing === key;
        const held = view.air?.kind === "keys" && view.air.key === key;
        return (
            <div key={key} className={`slot${lifted ? " lifted" : ""}${held ? " held" : ""}${view.air?.onto === key ? " onto" : ""}`} data-key={key} style={at ? { transform: `translate3d(${at.x}px, ${at.y}px, 0)` } : undefined}>
                <div className="wig">
                    <button className="launch" type="button" data-key={key} aria-haspopup={folder ? "dialog" : undefined}>
                        {folder ? (
                            <span className="tile" aria-hidden="true">
                                {item.apps.slice(0, 4).map((app) => (
                                    <Mark key={app} app={appOf(app)} />
                                ))}
                            </span>
                        ) : (
                            <Mark app={appOf(item)} />
                        )}
                        <span className="name">{name}</span>
                    </button>
                    {/* (A folder has no badge: it goes when its last app has left it. Nor has the way to every other app.) */}
                    <button className="badge" type="button" hidden={folder || key === props.store || !props.offer} aria-label={`Remove ${name}`}>
                        <span aria-hidden="true">×</span>
                    </button>
                </div>
            </div>
        );
    };

    // THE SCREENS: where each item of what is shown stands; in the document in the LAYOUT's order (what only the
    // preview has on a page, an app on its way out of a folder, comes after).
    const all = geo ? L.screens(shown, geo.cap) : [];
    const places = new Map<string, { item: L.Item; x: number; y: number }>();
    if (geo) all.forEach((screen, n) => screen.items.forEach((item, slot) => places.set(L.keyOf(item), { item, ...G.cellAt(geo, n, slot) })));
    const order = layout.pages.flat().map(L.keyOf);
    const onScreens = [...order.filter((key) => places.has(key)), ...[...places.keys()].filter((key) => !order.includes(key))];

    // THE OPEN FOLDER (or the one an app is being dragged out of: as it was, unseen).
    const openId = view.folder ?? view.gone;
    const openItem = openId ? G.itemOf(view.folder ? shown : layout, openId) : undefined;
    const open = L.isFolder(openItem) ? openItem : undefined;
    const asIs = openId ? G.itemOf(layout, openId) : undefined;
    const inFolder = open ? [...(L.isFolder(asIs) ? asIs.apps.filter((app) => open.apps.includes(app)) : []), ...open.apps.filter((app) => !(L.isFolder(asIs) && asIs.apps.includes(app)))] : [];

    const found = G.foundIn(L.appsOf(layout), (app) => appOf(app).name, query);
    const under = Boolean(view.folder);
    const sizes = geo ? ({ "--cw": `${geo.cw}px`, "--rh": `${geo.rh}px`, "--cols": geo.cols } as CSSProperties) : undefined;

    return (
        <section id="launcher" ref={root} aria-label="Your apps" data-mode={view.mode} data-drag={view.air?.kind === "pointer" ? "1" : undefined} data-find={query ? "1" : undefined} style={sizes}>
            <div id="find-bar">
                <label id="find-row" inert={under}>
                    <span aria-hidden="true">⌕</span>
                    <input id="find" type="search" placeholder="Search apps" aria-label="Search apps" autoComplete="off" spellCheck={false} enterKeyHint="search" />
                </label>
                <button id="done" className="press" type="button" hidden={!edit}>
                    Done
                </button>
            </div>
            <div id="screens">
                <div id="pager" inert={under || Boolean(query)}>
                    <div id="track" style={{ "--screens": Math.max(1, all.length) } as CSSProperties}>
                        {all.map((_, n) => (
                            <div key={`snap ${n}`} className="snap" />
                        ))}
                        {onScreens.map((key) => {
                            const at = places.get(key);
                            return at ? cell(at.item, at) : null;
                        })}
                    </div>
                </div>
                <div id="found" hidden={!query} inert={under}>
                    {found.map((app) => cell(app))}
                </div>
            </div>
            <nav id="dots" aria-label="Pages" data-n={Math.max(1, all.length)} inert={under || Boolean(query)}>
                {all.map((_, n) => (
                    <button key={n} className="dot" type="button" data-n={n} aria-label={`Page ${n + 1}`} aria-current={n === view.front ? "true" : "false"} />
                ))}
            </nav>
            <div id="folder" hidden={!open} data-gone={view.folder ? undefined : "1"}>
                <div id="folder-scrim" />
                <section id="folder-panel" role="dialog" aria-modal="true" aria-label={open?.name ?? L.DEFAULT_FOLDER_NAME}>
                    {/* (Where the layout cannot be kept the name is no field: it is off, and the reason stands under it.) */}
                    <input id="folder-name" type="text" maxLength={L.MAX_FOLDER_NAME} placeholder={L.DEFAULT_FOLDER_NAME} aria-label="Folder name" autoComplete="off" spellCheck={false} enterKeyHint="done" disabled={Boolean(fixed)} aria-describedby={fixed ? "folder-fixed-why" : undefined} />
                    {open ? fixedLine("folder-fixed") : null}
                    <div id="folder-grid" style={{ height: `${G.folderHeight(fgeo, open?.apps.length ?? 0)}px` }}>
                        {open ? inFolder.map((app) => cell(app, G.folderCellAt(fgeo, open.apps.indexOf(app)))) : null}
                    </div>
                </section>
            </div>
            {view.said && !open ? fixedLine("lx-fixed") : null}
            <div id="confirm" hidden={!view.ask}>
                <button id="confirm-go" className="press bad" type="button" aria-label={view.ask ? `Remove ${appOf(view.ask).name}` : undefined}>
                    Remove
                </button>
            </div>
            {createPortal(
                // (Over everything, the bar too: the icon in the air and the tip. Neither takes a press.)
                <div className="lx-air" ref={air} data-onto={view.air?.onto ? "1" : undefined}>
                    <div className="ghosts" aria-hidden="true" inert />
                    <div id="lx-tip" role="tooltip" hidden />
                </div>,
                document.body,
            )}
        </section>
    );
}
