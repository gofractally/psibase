// HOW TO INSTALL, SHOWN: one component, wherever installing is offered (the sheet "Improve your experience" and the
// row in Settings, pwa.ts; the installed card of the page of ways, ways.ts). README, decisions 32 and 38.
//
//   - WHICH EXAMPLE is pwa-core.ts `wayOf`: the browser's own words first (this is the installed app; it offered its
//     install question), the user agent only to choose which hand-done example is drawn. THE STEPS ARE pwa-core.ts
//     `exampleOf`'s and are written nowhere else.
//   - THE FRAMES ARE DRAWN here, from elements (no captures, no pictures to fetch): three scenes for an example, one
//     at a time, with the step that goes with it marked. Where the person prefers reduced motion nothing moves: the
//     three scenes stand under one another, numbered, beside the same numbered steps.
//   - THE BROWSER'S OWN QUESTION (`beforeinstallprompt`) is held back here and asked by the component's one button.
//     This file is the only listener for it on the dock's host.
//   - WHERE A BROWSER THAT COULD OFFER HAS NOT (the way `menu`), the example shows that browser's own menu, and
//     under it WHY IT HAS NOT OFFERED: the page's own checks and a plain result (install.ts finds, install-core.ts
//     concludes). A failure that is the network's is said as the network's.
//   - WHERE THE APP IS INSTALLED ALREADY AND THIS IS A TAB (the way `open`), no steps are shown: that it is installed,
//     and how to open it. The browser is asked that (`navigator.getInstalledRelatedApps()`) when this file loads and
//     whenever the answer may have changed, so the example is the right one when it is first drawn. Where the
//     browser does not say, the steps carry the branch in words (`notes`). README, decision 44.
//
// What a reader hears: the stage is one picture whose text is the steps, and the steps follow as a list. Nothing is
// said by colour alone (the step that is on is also heavier and marked `aria-current`; the entry to press is also
// heavier and ringed).
import { gather, relatedNow } from "./install";
import { type Diagnosis, type Facts, diagnose } from "./install-core";
import { type Example, type Way, browserName, browserOf, exampleOf, shellKeptOf, wayOf } from "./pwa-core";
import { networkOf, providerOf } from "./ways-core";
import "./how.css";

type InstallQuestion = Event & { prompt(): Promise<unknown>; userChoice: Promise<{ outcome: "accepted" | "dismissed" }> };

const media = (query: string) => (typeof matchMedia === "function" ? matchMedia(query) : undefined);
/** Whether this is the installed app: a window of its own (Chromium, Safari's "Add to Dock"), or an iPhone's Home Screen app. */
export const standalone = () => !!media("(display-mode: standalone)")?.matches || !!media("(display-mode: window-controls-overlay)")?.matches || (navigator as { standalone?: boolean }).standalone === true;

let question: InstallQuestion | undefined;
let installedNow = false;
const changes = new Set<() => void>();
const accepts = new Set<() => void>();
const changed = () => {
    for (const fn of changes) fn();
};

window.addEventListener("beforeinstallprompt", (event) => {
    // (The browser's own small banner is not shown: the dock offers it, in its own place.)
    event.preventDefault();
    question = event as InstallQuestion;
    changed();
});
/** The browser's word that the app is installed on this device for this address (install.ts `relatedNow`). */
let installedHere = false;
const askInstalled = () =>
    void relatedNow().then((said) => {
        const now = said === "installed";
        if (now === installedHere) return;
        installedHere = now;
        changed();
    });
askInstalled();
// (It may have been installed or removed while this tab was not looked at.)
document.addEventListener("visibilitychange", () => {
    if (document.visibilityState === "visible") askInstalled();
});
window.addEventListener("appinstalled", () => {
    question = undefined;
    installedNow = true;
    for (const fn of accepts) fn();
    changed();
});
for (const query of ["(display-mode: standalone)", "(display-mode: window-controls-overlay)"]) media(query)?.addEventListener?.("change", changed);

/** What this page can tell of its browser and device (pwa-core.ts `Device`, without what changes). */
export const deviceNow = () => ({
    userAgent: navigator.userAgent,
    maxTouchPoints: navigator.maxTouchPoints ?? 0,
    brands: (navigator as { userAgentData?: { brands?: { brand: string }[] } }).userAgentData?.brands?.map((one) => one.brand),
    brave: !!(navigator as { brave?: unknown }).brave,
});

// WHY THE BROWSER HAS NOT OFFERED: found once for a page, and again when something that bears on it changes (a
// worker took the page, the browser offered after all). The name the browser will show for the app is the
// manifest's, read with the rest.
let facts: Facts | undefined;
let finding: Promise<void> | undefined;
const find = () =>
    (finding ??= gather().then(
        (found) => {
            facts = found;
            changed();
        },
        () => undefined,
    ));
const findAgain = () => {
    finding = undefined;
    if (facts) void find();
};
navigator.serviceWorker?.addEventListener("controllerchange", () => {
    findAgain();
    // (The worker writes the app's id into the manifest, without which a browser on a computer does not answer.)
    askInstalled();
    // (What only the worker gives is said only while it holds the shell: `shellKept`.)
    changed();
});

declare const __HOME_WORKER__: boolean;
/** Whether the worker holds the shell: this build has one (`HOME_WORKER=off` has none), and it controls this page. */
export const shellKept = () => shellKeptOf({ build: typeof __HOME_WORKER__ === "undefined" || __HOME_WORKER__, controlled: !!navigator.serviceWorker?.controller });

export const installing = {
    /** How this browser installs, now. */
    way: (): Way => wayOf({ ...deviceNow(), standalone: standalone(), canPrompt: !!question, installedHere: installedNow || installedHere }),
    /** This is the installed app, or the browser said a moment ago that it was installed from here. */
    installed: () => installedNow || standalone(),
    /** The example for this browser and device. */
    example: (network: string): Example => exampleOf(installing.way(), network, { ...deviceNow(), standalone: standalone() }, facts?.manifest.name || undefined),
    /** Why the browser has not offered, where that is worked out for this example; undefined: not found yet, or not asked. */
    why: (network: string): Diagnosis | undefined => (facts ? diagnose(facts, { browser: browserOf(deviceNow()), network, provider: providerOf(networkOf(location.hostname)) }) : undefined),
    /** The manifest the browser reads was changed (the worker now sends the network's name and the app's id): the browser is asked again whether it is installed. */
    manifestChanged() {
        findAgain();
        askInstalled();
    },
    /** Asks the browser's own question, if it offered one. */
    async ask() {
        const ask = question;
        if (!ask) return;
        question = undefined;
        try {
            await ask.prompt();
            if ((await ask.userChoice).outcome === "accepted") for (const fn of accepts) fn();
        } catch {
            // The browser did not ask.
        }
        changed();
    },
    /** `fn` is called when the example would now be another (the browser offered, it was installed, the window became the app's). */
    onChange: (fn: () => void) => void changes.add(fn),
    /** `fn` is called when the person said yes to the browser's question, or the browser says it is installed. */
    onAccepted: (fn: () => void) => void accepts.add(fn),
};

// The component's one button, wherever a component stands.
document.addEventListener("click", (event) => {
    if ((event.target as Element).closest?.("[data-how='install']")) void installing.ask();
});

// ---------------------------------------------------------------------
// Drawing.

type Kid = Node | string;
const el = <K extends keyof HTMLElementTagNameMap>(tag: K, cls = "", ...kids: Kid[]) => {
    const made = document.createElement(tag);
    if (cls) made.className = cls;
    made.append(...kids);
    return made;
};
const box = (cls: string, ...kids: Kid[]) => el("div", cls, ...kids);
const word = (text: string, cls = "") => el("span", cls, text);
const SVG = "http://www.w3.org/2000/svg";
const icon = (d: string) => {
    const svg = document.createElementNS(SVG, "svg");
    svg.setAttribute("viewBox", "0 0 24 24");
    svg.setAttribute("class", "x-ic");
    const path = document.createElementNS(SVG, "path");
    path.setAttribute("d", d);
    svg.append(path);
    return svg;
};
const SHARE = "M12 15V3M8 7l4-4 4 4M6 11v9h12v-9";
const INSTALL = "M12 4v10M8 10l4 4 4-4M5 19h14";

/** Marks where to press: a ring around the middle of `target`. */
const press = <E extends HTMLElement>(target: E): E => {
    target.classList.add("x-press");
    target.append(el("i", "x-ring"));
    return target;
};
const page = () => box("x-pg", el("i"), el("i"), el("i"), el("i"));
const phone = (...kids: Kid[]) => box("x-phone", ...kids);
const desk = (...kids: Kid[]) => box("x-desk", ...kids);
/** A menu or a bubble of the browser's: its entries, the one to choose marked. */
const menu = (cls: string, entries: string[], hit: number) => box(`x-menu ${cls}`, ...entries.map((entry, i) => (i === hit ? press(box("x-hit", entry)) : box("", entry))));
const iosBar = (hit: boolean) => {
    const share = el("span", "x-tool", icon(SHARE));
    return box("x-bar x-bottom", word("‹"), word("›"), hit ? press(share) : share, word("▢"));
};
const app = (me = false) => el("span", me ? "x-app x-me" : "x-app");
const homeScreen = () => box("x-home", ...Array.from({ length: 6 }, () => app()), press(app(true)));
const macDock = () => box("x-dock", ...Array.from({ length: 4 }, () => app()), press(app(true)));
const safariMenu = (hit: boolean) => {
    const file = word("File");
    return box("x-bar x-menubar", el("b", "", "Safari"), hit ? press(file) : file, word("Edit"), word("View"));
};
const chromeTop = (host: string, tool: "install" | "none", hit: "install" | "dots" | "none", glyph = "⋮") => {
    const install = el("span", "x-tool", icon(INSTALL));
    const dots = word(glyph, "x-dots");
    return box("x-bar x-top", word("‹ ›"), word(host, "x-url"), ...(tool === "install" ? [hit === "install" ? press(install) : install] : []), hit === "dots" ? press(dots) : dots);
};

/** A browser's menu and the menu it opens beside it: the entry that opens the second, and the one to choose in it. */
const twoMenus = (first: string, second: string) => {
    const opens = box("x-hit x-opens", first);
    return [box("x-menu x-main", box("", "New Tab"), box("", "History"), opens), box("x-menu x-sub", box("", "Save Page As…"), box("", "Create Shortcut…"), press(box("x-hit", second)))];
};

/** The three scenes of a way that has steps, in the steps' order. */
const scenesOf = (example: Example, host: string): HTMLElement[] => {
    const way = example.way;
    const shown = example.menu;
    if (way === "menu" && shown) {
        const [first, second] = shown.path;
        if (stageFrame(example) === "phone") {
            // (A menu at the foot of the window, where the browser has it there.)
            const foot = shown.button === "≡";
            const bar = (hit: boolean) => (foot ? box("x-bar x-bottom", word("‹"), word("›"), hit ? press(word("≡")) : word("≡")) : chromeTop(host, "none", hit ? "dots" : "none", shown.button));
            return [phone(bar(true), page()), phone(bar(false), page(), menu(foot ? "x-sheet" : "x-more", ["New tab", "Bookmarks", first], 2)), phone(homeScreen())];
        }
        return [
            desk(chromeTop(host, shown.icon ? "install" : "none", "dots", shown.button), page()),
            desk(chromeTop(host, "none", "none", shown.button), page(), ...twoMenus(first, second ?? first)),
            desk(chromeTop(host, "none", "none", shown.button), page(), menu("x-bubble", ["Install app?", host, "Install"], 2)),
        ];
    }
    switch (way) {
        case "ios":
            return [phone(page(), iosBar(true)), phone(page(), iosBar(false), menu("x-sheet", ["Copy", "Add Bookmark", "Add to Home Screen", "Find on Page"], 2)), phone(homeScreen())];
        case "mac-safari":
            return [desk(safariMenu(true), page()), desk(safariMenu(false), page(), menu("x-drop", ["New Window", "Open Location…", "Add to Dock…", "Share"], 2)), desk(box("x-win"), macDock())];
        case "prompt":
            return [
                desk(chromeTop(host, "install", "install"), page()),
                desk(chromeTop(host, "install", "none"), page(), menu("x-bubble", ["Install app?", host, "Install"], 2)),
                desk(box("x-win", page())),
            ];
        case "android":
            return [phone(chromeTop(host, "none", "none"), page(), press(box("x-press-btn", example.button ?? ""))), phone(chromeTop(host, "none", "none"), page(), menu("x-sheet", ["Install app?", host, "Install"], 2)), phone(homeScreen())];
        default:
            return [];
    }
};

/** A phone or a computer is drawn. */
const stageFrame = (example: Example): "phone" | "desk" => (example.way === "ios" || example.way === "android" || (example.way === "menu" && /^On this (phone|tablet)/.test(example.title)) ? "phone" : "desk");

/** WHY THE BROWSER HAS NOT OFFERED, drawn: the result in a line, the checks (each with a mark that is not only a colour), what may hold it back, what to do. */
const MARKS = { pass: "✓", fail: "✕", unknown: "?" } as const;
const STATES = { pass: "in order", fail: "not in order", unknown: "not known" } as const;
const whyOf = (found: Diagnosis | undefined, who: string, heading: "h3" | "h4") => {
    const made = box("x-why");
    made.dataset.verdict = found?.verdict ?? "checking";
    made.setAttribute("aria-live", "polite");
    made.append(el(heading, "x-head", `Why ${who} has not offered it`));
    if (!found) {
        made.append(el("p", "x-plain", "Checking…"));
        return made;
    }
    made.append(
        el("p", "x-verdict", found.headline),
        ...(found.causes.length ? [el("ul", "x-causes", ...found.causes.map((cause) => el("li", "", cause)))] : []),
        el(
            "ul",
            "x-checks",
            ...found.checks.map((check) => {
                const line = el("li", "", el("b", "", MARKS[check.state]), el("span", "", check.text));
                line.dataset.check = check.id;
                line.dataset.state = check.state;
                line.querySelector("b")?.setAttribute("aria-label", STATES[check.state]);
                return line;
            }),
        ),
        el("p", "x-todo", found.todo),
    );
    return made;
};

/** How long a scene stays. */
const SCENE_MS = 2200;
const still = () => !!media("(prefers-reduced-motion: reduce)")?.matches;
let ticking: ReturnType<typeof setInterval> | undefined;
/** ONE CLOCK for every example on the page: each stage goes to its next scene, and its list marks the step. It stops when none is left. */
const tick = () => {
    const stages = document.querySelectorAll<HTMLElement>(".x-stage");
    if (!stages.length) {
        clearInterval(ticking);
        return void (ticking = undefined);
    }
    // (Nothing moves for a person who asked for that, nor in a tab nobody is looking at.)
    if (still() || document.visibilityState !== "visible") return;
    for (const stage of stages) show(stage, (Number(stage.dataset.at ?? 0) + 1) % stage.children.length);
};
const show = (stage: HTMLElement, at: number) => {
    stage.dataset.at = String(at);
    stage.parentElement?.querySelectorAll(".x-steps li").forEach((step, i) => {
        step.classList.toggle("on", i === at);
        if (i === at) step.setAttribute("aria-current", "step");
        else step.removeAttribute("aria-current");
    });
};

/**
 * THE EXAMPLE, drawn: for this browser and device, as they are now. A new one is made when `installing.onChange`
 * says the example changed (it holds nothing and listens to nothing, so one that is thrown away costs nothing).
 * `level`: the heading's level where it stands.
 */
export const howTo = (network: string, heading: "h3" | "h4" = "h3"): HTMLElement => {
    const example = installing.example(network);
    const made = box("x");
    made.dataset.way = example.way;
    if (example.kind === "done") {
        made.append(box("x-done", el("b", "", "✓"), box("", el(heading, "x-head", example.title), el("p", "x-plain", example.text ?? ""))));
        return made;
    }
    if (example.kind === "open") {
        // (THE NAME A NEW INSTALL WOULD HAVE is the manifest's, read here as for the steps.)
        void find();
        made.append(
            box("x-done", el("b", "", "✓"), box("", el(heading, "x-head", example.title), el("p", "x-plain", example.text ?? ""))),
            ...(example.notes?.length ? [el("ul", "x-notes", ...example.notes.map((note) => el("li", "", note)))] : []),
        );
        return made;
    }
    if (example.kind === "plain") {
        made.append(el(heading, "x-head", example.title), el("p", "x-plain", example.text ?? ""));
        return made;
    }
    const scenes = scenesOf(example, location.hostname);
    const stage = box("x-stage", ...scenes.map((scene, i) => box("x-scene", el("span", "x-n", String(i + 1)), scene)));
    stage.dataset.at = "0";
    stage.dataset.frame = stageFrame(example);
    // (One picture to a reader, and its text is the steps.)
    stage.setAttribute("role", "img");
    stage.setAttribute("aria-label", example.steps.join(" "));
    const steps = el("ol", "x-steps", ...example.steps.map((step) => el("li", "", step)));
    made.append(el(heading, "x-head", `How to install: ${example.title}`), stage, steps);
    // (What else a person may meet there: it is installed already; an entry that is not the install.)
    if (example.notes?.length) made.append(el("ul", "x-notes", ...example.notes.map((note) => el("li", "", note))));
    show(stage, 0);
    // (The name in the steps is the manifest's as served: read for every example, not only a diagnosed one.)
    void find();
    if (example.button) {
        const button = el("button", "x-btn", example.button);
        button.type = "button";
        button.dataset.how = "install";
        made.append(button);
    }
    if (example.diagnosed) {
        const found = installing.why(network);
        const why = whyOf(found, browserName(browserOf(deviceNow())), heading);
        // (What is broken on the network's side is said BEFORE the steps: they are then beside the point.)
        if (found && found.verdict !== "clear") made.insertBefore(why, made.firstChild);
        else made.append(why);
    }
    ticking ??= setInterval(tick, SCENE_MS);
    return made;
};
