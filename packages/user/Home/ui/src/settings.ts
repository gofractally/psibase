// SETTINGS, AS A FULL FRAME OF THE DOCK'S OWN (the owner: "settings open in a full frame, never crammed into the user
// drop-down"). It stands on the stage where an app's page would be (own-page.ts). Wide: the sections down the side,
// one of them open beside. Narrow (700 px and under): the sections as a list, then a section with a row back to the
// list. In a role: that role's settings, one page.
//
// THE ROWS ARE THE DOCK'S (main.ts `settingsRows`): the same rows, with the same presses, that stood in the account's
// drop-down. This file lays them out and keeps nothing: what a press changes is the dock's to write, in the one place
// the settings are kept (settings-core.ts `settingsStoreFor`).
import type { Down } from "./own-page";
import { SECTIONS, type SectionId, type Shown } from "./settings-core";

type El = <K extends keyof HTMLElementTagNameMap>(tag: K, attrs?: Record<string, string>, ...kids: (Node | string)[]) => HTMLElementTagNameMap[K];

export type SettingsDeps = {
    /** What the address, the width and the account in use ask for now (settings-core.ts `shownFor`). */
    shown: () => Shown;
    /** A section's rows, as the dock draws them now. */
    rows: (section: SectionId | "role") => (Node | string)[];
    /** The title and the one line of the role's page. */
    role: () => { name: string; about: string };
    /** To a section (from the list), or back to the list (undefined). */
    go: (section: SectionId | undefined) => void;
};

/**
 * THE ROWS OF A SECTION, GATHERED INTO CARDS: a head becomes the title over a card, the rows after it go into the
 * card, a line of plain words stands outside the card as its note, and a rule only ends a card.
 */
const gather = (el: El, rows: (Node | string)[]): Node[] => {
    const out: Node[] = [];
    let card: HTMLElement | undefined;
    for (const kid of rows) {
        if (!(kid instanceof HTMLElement)) continue;
        if (kid.classList.contains("rule")) card = undefined;
        else if (kid.classList.contains("head")) {
            out.push(el("h3", { class: "st-group", ...(kid.id ? { id: kid.id } : {}) }, kid.textContent ?? ""));
            card = undefined;
        } else if (kid.classList.contains("said")) {
            out.push(kid);
            card = undefined;
        } else {
            if (!card) out.push((card = el("div", { class: "st-card" })));
            card.append(kid);
        }
    }
    return out;
};

const KEYS = ["data-do", "data-app", "data-domain", "data-host", "data-settings-go", "data-remove-key", "data-pwa", "id"];
const keyOf = (node: Element) => KEYS.map((name) => `${name}=${node.getAttribute(name) ?? ""}`).join("|");

export const settingsView = (el: El, deps: SettingsDeps) => {
    let root: HTMLElement | undefined;
    let drawn = "";
    let was: string | undefined;

    const draw = () => {
        if (!root) return;
        const shown = deps.shown();
        const of = shown.section === "role" ? deps.role() : SECTIONS.find((s) => s.id === shown.section);
        const list = shown.list
            ? el(
                  "nav",
                  { class: "st-list", "aria-label": "Settings" },
                  el("h1", { id: "st-top", tabindex: "-1" }, "Settings"),
                  el(
                      "div",
                      { class: shown.section ? "st-side" : "st-card" },
                      ...SECTIONS.map((s) =>
                          el(
                              "button",
                              { class: `item${shown.section === s.id ? " on" : ""}`, type: "button", "data-settings-go": s.id, ...(shown.section === s.id ? { "aria-current": "page" } : {}) },
                              el("div", {}, s.name, ...(shown.section ? [] : [el("small", {}, s.about)])),
                              ...(shown.section ? [] : [el("span", { class: "chev", "aria-hidden": "true" }, "›")]),
                          ),
                      ),
                  ),
              )
            : undefined;
        const main =
            shown.section && of
                ? el(
                      "div",
                      { class: "st-main" },
                      ...(shown.back ? [el("button", { class: "st-back", type: "button", "data-settings-go": "" }, el("span", { "aria-hidden": "true" }, "‹"), " Settings")] : []),
                      el("header", { class: "st-head" }, el("h2", { id: "st-title", tabindex: "-1" }, of.name), el("p", {}, `${of.about}.`)),
                      el("div", { class: "st-pane", "data-section": shown.section }, ...gather(el, deps.rows(shown.section))),
                  )
                : undefined;
        const holder = el("div", {}, ...(list ? [list] : []), ...(main ? [main] : []));
        root.className = shown.section ? (shown.list ? "st-two" : "st-one") : "st-only-list";
        // (Not drawn again under a press that is on its way: only when what it says changed.)
        if (holder.innerHTML === drawn) return;
        const focused = root.contains(document.activeElement) ? (document.activeElement as HTMLElement) : undefined;
        const key = focused ? keyOf(focused) : "";
        drawn = holder.innerHTML;
        root.replaceChildren(...holder.childNodes);
        // THE KEYBOARD GOES WHERE THE EYE WENT: to the section's title when another section (or the list) is shown;
        // otherwise it stays on the control that was pressed, which was drawn anew.
        const now = shown.section ?? "";
        if (was !== undefined && was !== now) root.querySelector<HTMLElement>(shown.section ? "#st-title" : "#st-top")?.focus({ preventScroll: true });
        else if (key) [...root.querySelectorAll<HTMLElement>("button, a")].find((b) => keyOf(b) === key)?.focus({ preventScroll: true });
        was = now;
    };

    const press = (event: Event) => {
        const to = (event.target as Element).closest<HTMLElement>("[data-settings-go]")?.dataset.settingsGo;
        if (to === undefined) return;
        deps.go(SECTIONS.find((s) => s.id === to)?.id);
    };

    return {
        /** Puts the frame in `into` (own-page.ts `put`). Answers the way to take it down. */
        mount(into: HTMLElement): Down {
            root = into;
            drawn = "";
            was = undefined;
            into.addEventListener("click", press);
            draw();
            return () => {
                into.removeEventListener("click", press);
                into.replaceChildren();
                root = undefined;
            };
        },
        /** Drawn again from what the dock holds now: called where the dock draws its panels. */
        draw,
    };
};
