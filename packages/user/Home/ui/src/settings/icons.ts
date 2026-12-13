// ICONS FOR SETTINGS. The glyphs are Lucide's (src/settings/lucide.ts: ISC, the set the Files, Chat and App Store pages
// already use), stroked as Lucide draws them: a 24 px grid, 2 px, round caps and joins. None is drawn here.
// A section's or a row's icon stands white on a TILE: a rounded square with continuous corners, filled with one of
// the system colours from lighter at the top to the colour itself (src/settings/settings.css).
import { data } from "@/data";

import { h } from "./dom";
import { LUCIDE } from "./lucide";

const NAMES = {
    general: "settings",
    apps: "layout-grid",
    limits: "fuel",
    keys: "key-round",
    connections: "arrow-left-right",
    install: "download",
    star: "star",
    ways: "monitor-smartphone",
    forget: "history",
    reach: "bell",
    ring: "phone-call",
    media: "video",
    host: "server",
    chevron: "chevron-right",
    back: "chevron-left",
    empty: "inbox",
    activity: "activity",
    applied: "circle-check",
    failed: "circle-x",
    refused: "hand",
    stopped: "shield-ban",
    waiting: "clock",
    expired: "timer-off",
    unknown: "circle-help",
    copy: "copy",
    search: "search",
    clear: "trash-2",
    out: "external-link",
    proof: "shield-check",
    quick: "zap",
} as const;
export type IconName = keyof typeof NAMES;
export type Colour = "blue" | "green" | "orange" | "red" | "indigo" | "gray" | "teal" | "pink";

const SVG = "http://www.w3.org/2000/svg";

export const icon = (name: IconName, cls = "icon"): SVGSVGElement => {
    const svg = document.createElementNS(SVG, "svg");
    for (const [key, value] of Object.entries({ viewBox: "0 0 24 24", fill: "none", stroke: "currentColor", "stroke-width": "2", "stroke-linecap": "round", "stroke-linejoin": "round", "aria-hidden": "true", class: cls })) svg.setAttribute(key, value);
    for (const [tag, attrs] of LUCIDE[NAMES[name]] ?? []) {
        const shape = document.createElementNS(SVG, tag);
        for (const [key, value] of Object.entries(attrs)) shape.setAttribute(key, value);
        svg.append(shape);
    }
    return svg;
};

/** A glyph, white, on its tile. `size`: "" (30 px, a section or an app), "small" (24 px, a row), "big" (a section's header). */
export const tile = (name: IconName, colour: Colour, size = ""): HTMLElement => {
    const box = document.createElement("span");
    box.className = `tile c-${colour}${size ? ` ${size}` : ""}`;
    box.setAttribute("aria-hidden", "true");
    box.append(icon(name));
    return box;
};

const HUES: Record<string, number> = { psitube: 4, chat: 152, forum: 262, mail: 40, appstore: 210, home: 232, ipfs: 205 };
const listed = new Map<string, Promise<string | null>>();

/**
 * AN APP'S ICON in the same tile: its listing's icon where the store has one (the store's rule: a full square, the
 * page cuts the corners), else its first letter on its colour, as the dock draws an app that has none.
 */
export const appTile = (app: string, label: string, size = ""): HTMLElement => {
    const box = document.createElement("span");
    box.className = `tile app${size ? ` ${size}` : ""}`;
    box.setAttribute("aria-hidden", "true");
    box.style.setProperty("--h", String(HUES[app] ?? 210));
    box.textContent = (label[0] ?? "?").toUpperCase();
    if (!listed.has(app))
        listed.set(
            app,
            data.storeApp(app).then(
                (found) => found?.icon ?? null,
                () => null,
            ),
        );
    void listed.get(app)!.then((address) => {
        if (!address) return;
        const picture = document.createElement("img");
        picture.src = address;
        picture.alt = "";
        box.classList.add("has-icon");
        box.replaceChildren(picture);
    });
    return box;
};

/** Where a pane has nothing: an icon and a sentence. */
export const empty = (name: IconName, words: string) => h("div", { class: "empty" }, h("span", { class: "empty-icon" }, icon(name)), h("p", {}, words));
/** Where what a pane shows is not built yet (the hook is a stub): said so, with what will stand here. Never a made-up figure. */
export const later = (name: IconName, words: string) => h("div", { class: "empty later" }, h("span", { class: "empty-icon" }, icon(name)), h("p", {}, h("b", {}, "Not available yet. "), words));
/** A hook failed: why; or, where nothing answers it yet, that. */
export const failed = (error: unknown, name: IconName, words: string): HTMLElement => (error instanceof Error && error.name === "NotYet" ? later(name, words) : h("p", { class: "said", role: "alert" }, error instanceof Error ? error.message : String(error)));
