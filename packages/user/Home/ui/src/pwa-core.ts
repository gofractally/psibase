// The dock as an installed app: what is decided without a browser (pwa.ts
// does the rest). README, "Installed as an app".

/** Where the installed app was when it was last put away: the dock's own address, for the next launch. */
export const LAST_KEY = "home.pwa.last";
/** This tab has been started already (the session's storage): a reload is not a launch. */
export const SESSION_KEY = "home.pwa.session";

/**
 * HOW THIS BROWSER INSTALLS A SITE, as far as its own words say. FEATURES FIRST: that this is the installed app, and
 * that the browser offered its own install question, are the browser's word. The user agent is read only to choose
 * WHICH hand-done example is shown (an iPhone's Share sheet, Safari's File menu) or which picture is drawn around the
 * browser's own question; it never makes a browser one that can install.
 * - `installed`: this IS the installed app (its own window, no browser around it).
 * - `prompt`: the browser has offered its own install question (Chromium's `beforeinstallprompt`) on a computer; one
 *   press asks it.
 * - `android`: the same question, offered on Android: the same press, drawn as a phone.
 * - `ios`: Safari and the other browsers of an iPhone or iPad: no question exists; the person does it from the Share
 *   sheet, and is shown how.
 * - `mac-safari`: Safari on a Mac (17 and later): File, then "Add to Dock".
 * - `cannot`: Firefox on a computer: it installs no web app. Said plainly.
 * - `unoffered`: the browser has not offered (a Chromium where it is installed already or not allowed; Android before
 *   the browser says anything; an older Safari). NOTHING IS CLAIMED: the person is pointed at the browser's own menu.
 */
export type Way = "installed" | "prompt" | "android" | "ios" | "mac-safari" | "cannot" | "unoffered";

export type Device = { userAgent: string; maxTouchPoints: number; standalone: boolean; canPrompt: boolean };

export const isIos = (device: Pick<Device, "userAgent" | "maxTouchPoints">) =>
    /iPad|iPhone|iPod/.test(device.userAgent) || (/Macintosh/.test(device.userAgent) && device.maxTouchPoints > 1);
const isAndroid = (userAgent: string) => /Android/.test(userAgent);

export const wayOf = (device: Device): Way => {
    if (device.standalone) return "installed";
    const ua = device.userAgent;
    if (device.canPrompt) return isAndroid(ua) ? "android" : "prompt";
    if (isIos(device)) return "ios";
    // (Firefox on Android has a menu entry of its own; on a computer it has nothing.)
    if (/Firefox\//.test(ua)) return isAndroid(ua) ? "unoffered" : "cannot";
    const safari = /Safari\//.test(ua) && !/Chrome\/|Chromium\/|Edg\/|OPR\//.test(ua);
    const version = Number(/Version\/(\d+)/.exec(ua)?.[1] ?? 0);
    if (safari && /Macintosh/.test(ua) && version >= 17) return "mac-safari";
    return "unoffered";
};

/** The ways the dock can install by, or show how: where a row "Install" stands in Settings. */
export const canInstall = (way: Way) => way === "prompt" || way === "android" || way === "ios" || way === "mac-safari";

/**
 * THE EXAMPLE OF HOW TO INSTALL, for one way: what `how.ts` draws, wherever installing is offered (the sheet, the row
 * in Settings, the page of ways). THE STEPS ARE WRITTEN HERE AND NOWHERE ELSE, in the browser's own names for them.
 * - `steps`: three drawn scenes with a step each; `button` where the browser has its own question (the press asks it);
 * - `plain`: a statement, no picture (nothing can be installed, or nothing was offered);
 * - `done`: installed.
 */
export interface Example {
    way: Way;
    kind: "steps" | "plain" | "done";
    title: string;
    /** One for each scene. */
    steps: string[];
    /** The words of the press that asks the browser's own question. */
    button?: string;
    /** `plain` and `done`: what is said. */
    text?: string;
}

export const exampleOf = (way: Way, network: string, device: Pick<Device, "userAgent" | "standalone">): Example => {
    const ua = device.userAgent;
    switch (way) {
        case "ios": {
            const thing = /iPhone|iPod/.test(ua) ? "iPhone" : "iPad";
            // (Chrome, Firefox and Edge there have the same Share sheet; only Safari is named when it is Safari.)
            const safari = !/CriOS|FxiOS|EdgiOS|OPiOS/.test(ua);
            return {
                way,
                kind: "steps",
                title: `On this ${thing}${safari ? ", in Safari" : ""}`,
                steps: ["Tap the Share button.", "Choose “Add to Home Screen”.", `Open ${network} from your Home Screen and sign in once, with the same passkey.`],
            };
        }
        case "mac-safari":
            return { way, kind: "steps", title: "On this Mac, in Safari", steps: ["Open Safari’s File menu.", "Choose “Add to Dock”.", `Open ${network} from the Dock and sign in once, with the same passkey.`] };
        case "prompt":
            return {
                way,
                kind: "steps",
                title: "In this browser",
                button: `Install ${network}`,
                steps: [`Press “Install ${network}” below.`, "Say “Install” when the browser asks.", `${network} opens in a window of its own, signed in as you are now.`],
            };
        case "android": {
            // (Named only when the user agent says Chrome and no other maker's browser.)
            const chrome = /Chrome\//.test(ua) && !/EdgA\/|SamsungBrowser\/|OPR\/|YaBrowser\//.test(ua);
            return {
                way,
                kind: "steps",
                title: `On this ${/Mobile/.test(ua) ? "phone" : "tablet"}${chrome ? ", in Chrome" : ""}`,
                button: `Install ${network}`,
                steps: [`Press “Install ${network}” below (or the ⋮ menu, “Install app”).`, `Say “Install” when ${chrome ? "Chrome" : "the browser"} asks.`, `Open ${network} from your home screen.`],
            };
        }
        case "cannot":
            return {
                way,
                kind: "plain",
                title: "This browser cannot install it",
                steps: [],
                text: `Firefox on a computer does not install a web app like this one. ${network} works here as a tab. To install it, open this address in Safari, Chrome or Edge.`,
            };
        case "unoffered":
            return {
                way,
                kind: "plain",
                title: "This browser has not offered to install it",
                steps: [],
                text: "It may be installed already (this would then be a tab beside it), or the browser may not allow it here. Look in the browser’s menu for “Install” or “Open in app”.",
            };
        case "installed":
            // (Installed a moment ago from this very tab: the tab is still a tab.)
            return { way, kind: "done", title: "Installed", steps: [], text: device.standalone ? "You are using the installed app." : `${network} is installed on this device. Open it from where your apps are.` };
    }
};

/**
 * THE LEVEL (README, decision 39): how this device reaches the network, from the least a person can do to the most.
 * `web`: a tab of a browser. `installed`: the installed web app (a PWA). `light`, `full`: the desktop app
 * (psibrowser) in a mode it has today; its `full` runs every block itself, which is the mode named Full Validator.
 * (The third mode, Full State, is not built into the app, so no device is at it: ways-core.ts `MODES`.)
 */
export type Level = "web" | "installed" | "light" | "full";
export const LEVELS: readonly Level[] = ["web", "installed", "light", "full"];
/** What each level is called, wherever it is said (the sheet, the page of ways and its table). */
export const LEVEL_NAMES: Readonly<Record<Level, string>> = { web: "Web", installed: "Installed (PWA)", light: "Desktop app, Light", full: "Desktop app, Full Validator" };

/** What a page can tell about how it is being used. */
export interface LevelSeen {
    userAgent: string;
    /** The browser says this is the installed app (its display mode, or an iPhone's `navigator.standalone`). */
    standalone: boolean;
    /** What a reply of this host said in the header `Psibase-Light` (psibrowser's light mode marks every reply); null: nothing. */
    light: string | null;
}

/** THE PROGRAM SAYS WHICH IT IS in the user agent of its web view: `psibrowser/<version> (light)` or `(full)`. */
const PROGRAM = /(?:^|\s)psibrowser\/[0-9A-Za-z.+-]+ \((light|full)\)/;

/**
 * WHICH LEVEL THIS IS. The program's own word first (its user agent), then the mark of its light mode on a reply,
 * then the browser's word that this is the installed app; with none of them it is a tab of a browser. (A psibrowser
 * that does not yet say what it is in its user agent reads as light when its replies are marked, and otherwise as
 * the web: its full mode cannot be told from a tab until it does.)
 */
export const levelOf = (seen: LevelSeen): Level => {
    const said = PROGRAM.exec(seen.userAgent)?.[1];
    if (said === "light" || said === "full") return said;
    if (seen.light === "verified" || seen.light === "unverified") return "light";
    return seen.standalone ? "installed" : "web";
};

/** The level above, or undefined at the top. */
export const nextLevel = (level: Level): Level | undefined => LEVELS[LEVELS.indexOf(level) + 1];

/** The page of ways, and its part that says how the desktop app is built. */
export const WAYS_PAGE = "/ways.html";
export const WAYS_BUILD = `${WAYS_PAGE}#way-build`;

/** The words of the one offer the dock makes of a better way to use the network (the bar's item, the panel's row, the sheet's name). */
export const IMPROVE = "Improve your experience";

/**
 * WHERE THE OFFER IS (README, decisions 38 and 39). ONLY AT THE LEVEL `web`, a tab of a browser, and only for
 * somebody signed in: one quiet item at the top centre of the bar on a wide window (`bar`), the first row of the
 * network's panel on a narrow one (`row`). In the installed app and in the desktop app there is none.
 */
export const improveAt = (at: { level: Level; width: "narrow" | "wide"; who: string | null }): "bar" | "row" | undefined =>
    at.level !== "web" || !at.who ? undefined : at.width === "narrow" ? "row" : "bar";

/** The room kept clear on each side of the bar's item. */
export const BAR_GAP = 12;
/**
 * WHERE THE BAR'S ITEM GOES, so that it never touches what the bar already holds. `leftEnd`: where the bar's left
 * part ends (the network, the open app); `rightStart`: where its right part begins (the account, a window's note).
 * At the bar's centre with its words if that is clear; else at the centre as the glyph alone (its name stays, for a
 * reader); else the glyph as near the centre as the room allows; with no room for the glyph, nothing.
 */
export const fitBar = (bar: { width: number; leftEnd: number; rightStart: number }, item: { full: number; glyph: number }): { mode: "full" | "glyph"; left: number } | undefined => {
    const from = bar.leftEnd + BAR_GAP;
    const to = bar.rightStart - BAR_GAP;
    for (const mode of ["full", "glyph"] as const) {
        const left = (bar.width - item[mode]) / 2;
        if (left >= from && left + item[mode] <= to) return { mode, left: Math.round(left) };
    }
    if (to - from < item.glyph) return undefined;
    return { mode: "glyph", left: Math.round(Math.min(Math.max((bar.width - item.glyph) / 2, from), to - item.glyph)) };
};

/** The second card of the sheet has a press ("How to build it") only on a computer: a wide window that is no phone's or tablet's. */
export const onComputer = (at: { width: "narrow" | "wide"; userAgent: string; maxTouchPoints: number }) => at.width === "wide" && !isIos(at) && !isAndroid(at.userAgent);

/**
 * WHERE THE INSTALLED APP STARTS: where it was put away, when it is launched at its start address. Only an address of
 * an app in the dock (`/@<app>/…`), only for the installed app, only for the launch itself (not a reload, not an
 * address somebody opened). Undefined: as the address says.
 */
export const resumeAt = (launch: { standalone: boolean; first: boolean; path: string; search: string; hash: string; last: string | null }): string | undefined => {
    if (!launch.standalone || !launch.first || launch.path !== "/" || launch.search || launch.hash) return undefined;
    const last = launch.last;
    if (typeof last !== "string" || last.length > 2100 || !/^\/@[a-z0-9-]+\//.test(last) || last.includes("\\") || last.startsWith("//")) return undefined;
    return last;
};

/** What is kept for the next launch when the app is put away at `path` (the dock's own page: nothing). */
export const lastOf = (path: string): string | null => (/^\/@[a-z0-9-]+\//.test(path) ? path.slice(0, 2100) : null);

/**
 * A NEW BUILD OF THE SHELL IS READY. Whether it takes over NOW (the page is loaded again, on the new build) or waits
 * for the person ("Update", or the next launch): now only while the launch is young and nobody has touched anything,
 * and never at an address that carries something to be read once (a return from signing in, an invite's welcome).
 */
export const APPLY_WINDOW_MS = 5000;
export const takesOverNow = (at: { sinceStart: number; touched: boolean; search: string; busy: boolean }): boolean =>
    at.sinceStart <= APPLY_WINDOW_MS && !at.touched && !at.search && !at.busy;
