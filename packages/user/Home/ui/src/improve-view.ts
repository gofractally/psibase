// THE DOCK'S ONE OFFER OF A BETTER WAY, AS IT IS DRAWN (README, decisions 38 and 39): the bar's item and the row of
// the network's panel, and everything the sheet "Improve your experience" says. pwa.ts decides when each is there, puts
// them in the page and opens the sheet; the dummy-hooks page draws the same ones (launcher-mock.tsx).
//
// THE SHEET, top to bottom: its name and "Done"; the network, by its name and logo; where the person is (ways-core.ts
// `hereOf`); IN A BROWSER TAB, THE WARNING (ways-core.ts `HISTORY_WARNING`), marked with the offer's own triangle: the
// history kept on this device may be lost there, and the two ways out, each by the name its card has; then those two
// ways, a card each: the installed app (the next step from a tab) and the desktop app with its modes. The warning is
// the dock's, said once for every app, AND ONCE ON THE SHEET: under it the installed card does not say it again; in the
// installed app and on a node of the person's own it is not there.
//
// Built with the dock's own `el`, handed in, and a glyph handed in: nothing here touches a page until it is called,
// and the sheet and the row are tested without one. Every word is ways-core.ts's and pwa-core.ts's.
import { type Level, IMPROVE, PWA_NOTE, fitBar, installTitle, installedGains, keepsOf } from "./pwa-core";
import "./pwa.css";
import { APP, MODES, NOT_BUILT, hereOf, say, warningOf } from "./ways-core";

type El = <K extends keyof HTMLElementTagNameMap>(tag: K, attrs?: Record<string, string>, ...kids: (Node | string)[]) => HTMLElementTagNameMap[K];
type Device = Parameters<typeof keepsOf>[0];

const SVG = "http://www.w3.org/2000/svg";
/** The offer's glyph: a small triangle with a mark in it, drawn in lines (no fill). */
export const triangle = (): Node => {
    const svg = document.createElementNS(SVG, "svg");
    svg.setAttribute("viewBox", "0 0 24 24");
    svg.setAttribute("class", "tri");
    svg.setAttribute("aria-hidden", "true");
    const path = document.createElementNS(SVG, "path");
    path.setAttribute("d", "M12 4.5 21.5 20h-19zM12 10.5v4.5M12 17.6v.1");
    svg.append(path);
    return svg;
};

/** What is pressed to open the sheet, and to close it (pwa.ts hears them; so does the dummy-hooks page). */
export const IMPROVE_OPENS = "improve";
export const IMPROVE_CLOSES = "improve-close";

/** The glyph alone, as the bar's item: a `.btn`'s padding and the glyph. */
const UP_GLYPH = 32;
/**
 * The bar's item (`up`, in the bar `top`) is put where it touches nothing the bar holds (pwa-core.ts `fitBar`): with
 * its words where there is room, as the glyph alone where there is not, and not at all where there is none for that.
 * `shown` false: it is taken away.
 */
export const fitImprove = (el: El, glyph: () => Node, up: HTMLElement, top: HTMLElement, shown: boolean): void => {
    if (!shown) return void (up.hidden = true);
    if (!up.firstChild) up.append(glyph(), el("span", {}, IMPROVE));
    up.hidden = false;
    // (Measured with its words, whatever it shows now.)
    up.dataset.mode = "full";
    const bar = top.getBoundingClientRect();
    const ends = [...top.querySelectorAll<HTMLElement>(".l, .slash, #here")].filter((part) => part.offsetParent !== null).map((part) => part.getBoundingClientRect().right);
    const right = top.querySelector<HTMLElement>(".r")?.getBoundingClientRect().left ?? bar.right;
    const fit = fitBar({ width: bar.width, leftEnd: Math.max(0, ...ends) - bar.left, rightStart: right - bar.left }, { full: up.offsetWidth, glyph: UP_GLYPH });
    if (!fit) return void (up.hidden = true);
    up.dataset.mode = fit.mode;
    up.style.left = `${fit.left}px`;
};

/** The offer as the first row of the network's panel, on a narrow window: the glyph where a row's mark is, the words, a chevron. */
export const improveRow = (el: El, glyph: () => Node): HTMLElement =>
    el("button", { class: "item", type: "button", id: "pwa-improve", "data-pwa": IMPROVE_OPENS, "aria-haspopup": "dialog" }, el("span", { class: "tri-box" }, glyph()), el("span", { class: "name" }, IMPROVE), el("span", { class: "grow" }), el("span", { class: "dim", "aria-hidden": "true" }, "›"));

/** What the sheet is drawn from. */
export type ImproveSaid = {
    /** How this device reaches the network (pwa-core.ts `levelOf`). */
    level: Level;
    /** What the page can tell of its browser and device. */
    device: Device;
    /** The network, by the name the bar has for it, and its logo where it has one. */
    network: string;
    logo?: string;
    /** Who "the provider" is: the network's root host. */
    host: string;
    /** Whether the worker holds the shell: what only it gives is said only then. */
    shellKept: boolean;
    /** How to install, shown for this browser and device (how.ts). */
    how: Node;
    /** On a computer: the desktop app's download and the way to how it is built (downloads.ts). None: a line to read says where it is had. */
    download?: Node;
};

/** Everything the sheet says, in its order. */
export const improveSheet = (el: El, glyph: () => Node, said: ImproveSaid): Node[] => {
    const keeps = keepsOf(said.device);
    const warning = warningOf(said.level);
    return [
        el("div", { class: "up-top" }, el("h2", { id: "improve-head" }, IMPROVE), el("button", { class: "up-done", type: "button", "data-pwa": IMPROVE_CLOSES }, "Done")),
        el("p", { class: "up-net", id: "improve-net" }, ...(said.logo ? [el("img", { class: "up-logo", src: said.logo, alt: "" })] : []), el("b", {}, said.network)),
        el("p", { class: "up-here", id: "improve-here" }, say(hereOf(said.level, said.device), said.host)),
        // (IN A BROWSER TAB ONLY: what may be lost there, and the two ways out, which are the two cards under it.)
        ...(warning ? [el("p", { class: "up-warn", id: "improve-warn" }, glyph(), el("span", {}, warning))] : []),
        el(
            "div",
            { class: "up-cards" },
            el(
                "section",
                { class: "up-card first", id: "improve-installed", "aria-labelledby": "improve-installed-head" },
                ...(said.level === "web" ? [el("span", { class: "up-tag" }, "Next step")] : []),
                // (The title is the device's own name for it; the technical name is a quiet note beside it, never in it.)
                el("div", { class: "up-title" }, el("h3", { id: "improve-installed-head" }, installTitle(said.device)), el("small", { class: "up-note" }, PWA_NOTE)),
                // (THE FIRST REASON FIRST, said for this browser: what a tab forgets and the installed app keeps. UNDER THE
                // WARNING, which has said that what is kept here may be lost in a tab and that installing keeps it, the
                // card says only what the warning does not: how this browser clears a tab's and not the installed app's.)
                el("ul", { id: "improve-gains" }, warning ? el("li", { class: "up-lead" }, keeps.how) : el("li", { class: "up-lead" }, el("b", {}, keeps.title), " ", keeps.text), ...installedGains(said.shellKept).map((gain) => el("li", gain.lesser ? { class: "up-lesser" } : {}, gain.text))),
                said.how,
            ),
            el(
                "section",
                { class: "up-card", id: "improve-app", "aria-labelledby": "improve-app-head" },
                el("h3", { id: "improve-app-head" }, APP.title),
                el("p", {}, say(APP.brief, said.host)),
                ...MODES.map((mode) => el("div", { class: "up-mode", "data-mode": mode.id }, el("b", {}, mode.title), el("span", {}, say(mode.brief, said.host)), ...(mode.built ? [] : [el("i", {}, NOT_BUILT)]))),
                said.download ?? el("p", { id: "improve-elsewhere" }, el("b", {}, APP.elsewhere.lead), " ", APP.elsewhere.rest(said.network)),
            ),
        ),
    ];
};
