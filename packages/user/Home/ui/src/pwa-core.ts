// The dock as an installed app: what is decided without a browser (pwa.ts
// does the rest). README, "Installed as an app".

/** Where the installed app was when it was last put away: the dock's own address, for the next launch. */
export const LAST_KEY = "home.pwa.last";
/** This tab has been started already (the session's storage): a reload is not a launch. */
export const SESSION_KEY = "home.pwa.session";

/**
 * HOW THIS BROWSER INSTALLS A SITE, as far as its own words say. FEATURES FIRST: that this is the installed app, and
 * that the browser offered its own install question, are the browser's word. The user agent is read only to choose
 * WHICH example is shown (an iPhone's Share sheet, Safari's File menu, Chrome's menu); it never makes a browser one
 * that can install.
 * - `installed`: this IS the installed app (its own window, no browser around it).
 * - `open`: THIS IS A TAB, AND THE APP IS ALREADY INSTALLED ON THIS DEVICE for this address (the browser's own word:
 *   `navigator.getInstalledRelatedApps()`, or it said a moment ago that it was installed from this tab). No install
 *   steps are shown: the person is told it is installed, and how to open it. It comes before every way of installing
 *   (a browser's offer included): what is installed is not installed again. README, decision 44.
 * - `prompt`: the browser has offered its own install question (Chromium's `beforeinstallprompt`) on a computer; one
 *   press asks it.
 * - `android`: the same question, offered on Android: the same press, drawn as a phone.
 * - `ios`: Safari and the other browsers of an iPhone or iPad: no question exists; the person does it from the Share
 *   sheet, and is shown how.
 * - `mac-safari`: Safari on a Mac (17 and later): File, then "Add to Dock".
 * - `menu`: a browser that installs from its own menu and HAS NOT OFFERED its question (Chrome, Edge and the other
 *   Chromium browsers; Firefox on Android): the person is shown exactly where in that browser's menu, and, for a
 *   Chromium browser, WHY it has not offered (install-core.ts `diagnose`).
 * - `cannot`: THIS PAGE cannot start or show an install here. Safari on a Mac before 17 installs no web app, which is
 *   said. Firefox on a computer: nothing is claimed of Firefox itself (a recent one on Windows may install a site
 *   as an app; none could be looked at here), only that this page cannot start it, and what to look for.
 * - `unoffered`: a browser this page does not know. Nothing is claimed.
 */
export type Way = "installed" | "open" | "prompt" | "android" | "ios" | "mac-safari" | "menu" | "cannot" | "unoffered";

/**
 * What a page can tell of its browser and device. `brands`: the names in `navigator.userAgentData.brands`, where the
 * browser has them (they tell Chrome from another Chromium browser); `brave`: Brave says so (`navigator.brave`), and
 * its user agent is Chrome's. `installedHere`: the browser said the app is installed on this device for this address.
 */
export type Device = { userAgent: string; maxTouchPoints: number; standalone: boolean; canPrompt: boolean; installedHere?: boolean; brands?: readonly string[]; brave?: boolean };

export const isIos = (device: Pick<Device, "userAgent" | "maxTouchPoints">) =>
    /iPad|iPhone|iPod/.test(device.userAgent) || (/Macintosh/.test(device.userAgent) && device.maxTouchPoints > 1);
const isAndroid = (userAgent: string) => /Android/.test(userAgent);

/** Which browser this is, as far as it says: read for the WORDS of an example only. */
export interface Browser {
    family: "chrome" | "edge" | "brave" | "opera" | "samsung" | "chromium" | "firefox" | "safari" | "other";
    os: "ios" | "android" | "mac" | "windows" | "chromeos" | "linux" | "other";
    /** The browser's own major version (Chrome's, Edge's, Safari's …); 0: not said. */
    major: number;
}
const BROWSER_NAMES: Readonly<Record<Browser["family"], string>> = { chrome: "Chrome", edge: "Edge", brave: "Brave", opera: "Opera", samsung: "Samsung Internet", chromium: "this browser", firefox: "Firefox", safari: "Safari", other: "this browser" };
export const browserName = (browser: Browser) => BROWSER_NAMES[browser.family];
const major = (ua: string, pattern: RegExp) => Number(pattern.exec(ua)?.[1] ?? 0);

export const browserOf = (device: Pick<Device, "userAgent" | "maxTouchPoints" | "brands" | "brave">): Browser => {
    const ua = device.userAgent;
    const os: Browser["os"] = isIos(device) ? "ios" : isAndroid(ua) ? "android" : /CrOS/.test(ua) ? "chromeos" : /Windows/.test(ua) ? "windows" : /Macintosh|Mac OS X/.test(ua) ? "mac" : /Linux|X11/.test(ua) ? "linux" : "other";
    if (os === "ios") {
        // (Every browser of an iPhone is WebKit with the same Share sheet; the name is for the title only.)
        const family = /CriOS\//.test(ua) ? "chrome" : /FxiOS\//.test(ua) ? "firefox" : /EdgiOS\//.test(ua) ? "edge" : /OPiOS\/|OPT\//.test(ua) ? "opera" : "safari";
        return { family, os, major: family === "safari" ? major(ua, /Version\/(\d+)/) : 0 };
    }
    if (/Firefox\//.test(ua)) return { family: "firefox", os, major: major(ua, /Firefox\/(\d+)/) };
    if (/Edg(?:A|e)?\//.test(ua)) return { family: "edge", os, major: major(ua, /Edg(?:A|e)?\/(\d+)/) };
    if (/OPR\//.test(ua)) return { family: "opera", os, major: major(ua, /OPR\/(\d+)/) };
    if (/SamsungBrowser\//.test(ua)) return { family: "samsung", os, major: major(ua, /SamsungBrowser\/(\d+)/) };
    if (/Chrom(?:e|ium)\//.test(ua)) {
        const chrome = major(ua, /Chrom(?:e|ium)\/(\d+)/);
        if (device.brave || device.brands?.some((brand) => brand === "Brave")) return { family: "brave", os, major: chrome };
        // (A Chromium browser that keeps Chrome's user agent says who it is in its brands, where it has them.)
        if (device.brands?.length && !device.brands.some((brand) => brand.startsWith("Google Chrome"))) return { family: "chromium", os, major: chrome };
        return { family: "chrome", os, major: chrome };
    }
    if (/Safari\//.test(ua)) return { family: "safari", os, major: major(ua, /Version\/(\d+)/) };
    return { family: "other", os, major: 0 };
};
/** The browsers built on Chromium: they install from their menu, and offer `beforeinstallprompt` when they will. */
export const isChromium = (browser: Browser) => browser.family === "chrome" || browser.family === "edge" || browser.family === "brave" || browser.family === "opera" || browser.family === "samsung" || browser.family === "chromium";

export const wayOf = (device: Device): Way => {
    if (device.standalone) return "installed";
    if (device.installedHere) return "open";
    const browser = browserOf(device);
    if (device.canPrompt) return browser.os === "android" ? "android" : "prompt";
    if (browser.os === "ios") return "ios";
    // (Firefox on Android has a menu entry of its own; on a computer this page can start nothing and knows no entry.)
    if (browser.family === "firefox") return browser.os === "android" ? "menu" : "cannot";
    if (browser.family === "safari") return browser.os === "mac" && browser.major >= 17 ? "mac-safari" : browser.os === "mac" ? "cannot" : "unoffered";
    return isChromium(browser) ? "menu" : "unoffered";
};

/** The ways the dock can install by, or show how: where a row "Install" stands in Settings. */
export const canInstall = (way: Way) => way === "prompt" || way === "android" || way === "ios" || way === "mac-safari" || way === "menu";
/** The ways the component has something to show a person in a tab: how to install, or that it is installed and how to open it. */
export const showsHow = (way: Way) => canInstall(way) || way === "open";

// ---------------------------------------------------------------------
// WHAT INSTALLING IS CALLED (README, decision 39). ONE SOURCE: the sheet's card, the page of ways, the row in
// Settings, the level's name and the table's column all take it from here. The owner's words on a phone or a
// tablet, "Install to Home Screen"; where the Home Screen is the wrong place for the device, the right one, said
// the same way. "progressive web app" is the technical name, shown small beside the title and never in it.

/** Where an installed web app is put on this device. */
export type Place = "home-screen" | "dock" | "app";
export const placeOf = (device: Pick<Device, "userAgent" | "maxTouchPoints" | "brands" | "brave">): Place => {
    const browser = browserOf(device);
    if (browser.os === "ios" || browser.os === "android") return "home-screen";
    return browser.os === "mac" && browser.family === "safari" ? "dock" : "app";
};
export const INSTALL_TITLES: Readonly<Record<Place, string>> = { "home-screen": "Install to Home Screen", dock: "Install to your Dock", app: "Install as an app" };
export const INSTALLED_NAMES: Readonly<Record<Place, string>> = { "home-screen": "Installed to Home Screen", dock: "Installed to your Dock", app: "Installed as an app" };
/** The quiet annotation beside the title. */
export const PWA_NOTE = "progressive web app";
export const installTitle = (device: Parameters<typeof placeOf>[0]) => INSTALL_TITLES[placeOf(device)];
/**
 * THE INSTALLED CARD OF THE SHEET, AND THE ROW IN SETTINGS, in a tab: what they are called and what stands over them.
 * Where the app is installed already (the way `open`) they do not say "Install …": the card is the installed app's
 * by its name on this device ("Installed as an app"), marked as there already, and the row says that it opens it.
 */
export const installedCard = (way: Way, device: Parameters<typeof placeOf>[0], network: string): { title: string; tag: string; row: string } =>
    way === "open"
        ? { title: INSTALLED_NAMES[placeOf(device)], tag: "Already on this device", row: `${network} is already installed here: how to open it` }
        : { title: INSTALL_TITLES[placeOf(device)], tag: "Next step", row: `${network} as an app of its own, a ${PWA_NOTE}: how` };

// WHAT INSTALLING GIVES, THE FIRST REASON FIRST: a browser forgets what a site
// has stored, and the installed app does not. The lead has a title and a text
// that says, FOR THIS BROWSER, when a tab's data is cleared and why the
// installed app's is not. Each clause is held to what that browser does:
//
//   - Safari (and WebKit on an iPhone or iPad) deletes a site's
//     script-writable storage after seven days of use without a visit to the
//     site; a web app on the Home Screen or in the Dock is exempt.
//   - Chromium evicts a site's data under storage pressure unless the origin
//     is persistent, and makes an installed app's origin persistent when the
//     page asks (`navigator.storage.persist()`: pwa.ts asks on install).
//   - Firefox evicts under storage pressure too, and makes an origin
//     persistent only when THE PERSON allows it: installing changes nothing,
//     and the text says so.
//
// NO LARGER QUOTA IS CLAIMED ANYWHERE: an installed app's quota is the same
// as its site's in Chromium and in Safari 17, so the words are "not cleared
// to make room", never "more room". (README decision 43, with what of this
// was checked on a device: none of it.)
export interface Keeps {
    title: string;
    text: string;
}
export const KEEPS_TITLE = "Keeps what is yours.";
const WHERE_KEPT: Readonly<Record<Place, string>> = { "home-screen": "An app on your Home Screen", dock: "An app in your Dock", app: "The installed app" };
export const keepsOf = (device: Parameters<typeof placeOf>[0]): Keeps => {
    const browser = browserOf(device);
    const where = WHERE_KEPT[placeOf(device)];
    const name = browserName(browser);
    const kept = "keeps your settings and data on this device";
    const text = (() => {
        if (browser.family === "safari" && (browser.os === "ios" || browser.os === "mac"))
            return `Safari clears what a site has stored on this device when about seven days of using Safari pass without a visit to it. ${where} is not cleared that way: it ${kept}.`;
        // (Another browser on an iPhone is WebKit too; that the same seven days hold in it is not known here, so it is "may".)
        if (browser.os === "ios") return `A browser tab may clear what a site has stored on this device when the site has not been visited for about a week. ${where} is not cleared that way: it ${kept}.`;
        // (Whether installing changes it in Firefox is not known here, so nothing is said of that: what is said holds either way.)
        if (browser.family === "firefox") return `Firefox may clear what a site has stored on this device when the device runs short of room, until you allow it to keep it (“Keep what is stored here”, in Settings): then it ${kept}.`;
        if (isChromium(browser)) return `${name} may clear what a site has stored on this device when the device runs short of room. ${where} asks ${name === "This browser" ? "the browser" : name} to keep it, which it grants an installed app: it is then not cleared to make room, and ${kept}.`;
        return `A browser tab may clear what a site has stored on this device when the site has not been visited for a while, or the device runs short of room. ${where} asks the browser not to, and where the browser grants that it ${kept}.`;
    })();
    return { title: KEEPS_TITLE, text };
};
/**
 * AFTER THE LEAD, in the owner's order: settings, then offline IN HIS WORDS, then the two lesser points, each by
 * itself and last (a window of its own; a faster start).
 *
 * WHAT ONLY THE WORKER GIVES IS SAID ONLY WHERE THE WORKER HOLDS THE SHELL (`shell`): opening with no network, and
 * the faster start. In a build with no worker (`HOME_WORKER=off`), or before this build's worker controls the page,
 * neither is true, and a person who installed on that word would get the browser's error page with no network.
 */
export interface Gain {
    text: string;
    /** A lesser point: shown last and quieter. */
    lesser?: boolean;
    /** True only where the worker holds the shell. */
    shell?: boolean;
}
export const OFFLINE_GAIN = "Opens with no network (some apps inside still need it today).";
const GAINS: readonly Gain[] = [
    { text: "Remembers your settings from one visit to the next." },
    { text: OFFLINE_GAIN, shell: true },
    { text: "A window of its own: apps stay inside it.", lesser: true },
    { text: "Starts faster.", lesser: true, shell: true },
];
/** Whether the worker holds the shell: this build has one, and it controls this page. */
export const shellKeptOf = (now: { build: boolean; controlled: boolean }) => now.build && now.controlled;
export const installedGains = (shellKept: boolean): readonly Gain[] => GAINS.filter((gain) => shellKept || !gain.shell);

// ---------------------------------------------------------------------
// THE BROWSER'S OWN LABELS. Each was READ IN THE BROWSER'S FILES where that could be done, and is keyed by the
// version it was read in; the rest are from memory and are listed as not verified in README, decision 32.

/**
 * Chrome's menu on a computer. READ in the English strings of Chrome 131, 158 and 159 for macOS (`locale.pak`):
 * the submenu is "Cast, save, and share" ("Save and Share" where Chrome has no Cast), its entry "Install <name>…"
 * for a page Chrome takes for an installable app and "Install page as app…" for any other page; 131 on a Mac wrote
 * them in title case. Before 131 nothing was read: the submenu is named as it was in 131.
 *
 * FOR AN APP THAT IS INSTALLED the same submenu has "Open in <name>" where "Install <name>…" would be (159: "Open in
 * $1"), and the installed app's own menu has "Uninstall <name>…" (159: "Uninstall $1…"), whose question has the box
 * "Also delete data from Chrome (<site>)" (159, Chromium's file: "Also delete data from Chromium ($1)"). THE NAME IN
 * THEM IS THE ONE THE APP WAS INSTALLED UNDER, which a page cannot read (the browser's answer carries no name), and
 * which is not the manifest's name of today when the network was named since. So these are written with "…" and
 * never with a name: a guessed name is a label the person does not find. "Create shortcut…" (159: "Create
 * &shortcut…") is in the same submenu and is NOT the install.
 */
export const chromeLabels = (browser: Pick<Browser, "major" | "os">, app: string) => {
    const title = browser.os === "mac" && browser.major > 0 && browser.major < 158;
    return {
        share: title ? "Cast, Save, and Share" : "Cast, save, and share",
        shareNoCast: "Save and Share",
        install: `Install ${app}…`,
        anyPage: title ? "Install Page as App…" : "Install page as app…",
        question: "Install app?",
        openIn: "Open in …",
        uninstall: "Uninstall …",
        alsoDelete: "Also delete data from Chrome (…)",
        shortcut: title ? "Create Shortcut…" : "Create shortcut…",
    };
};

/** Where an installed web app is found on a device, said for the person. */
export const whereInstalled = (browser: Browser): string => {
    switch (browser.os) {
        case "android":
            return "your home screen or your list of apps";
        case "ios":
            return "your Home Screen";
        case "mac":
            return browser.family === "safari" ? "your Dock" : `Launchpad or Spotlight${browser.family === "chrome" ? " (Chrome keeps it in the folder “Chrome Apps” of your Applications)" : ""}`;
        case "windows":
            return "the Start menu";
        case "chromeos":
            return "the Launcher";
        default:
            return "your applications menu";
    }
};

// ---------------------------------------------------------------------
// ALREADY INSTALLED (README, decision 44). A browser that has the app installed for this address shows NO "Install …":
// the same place says "Open in …". The owner met exactly that (Chrome on a Mac, 2026-12-12: the dock was installed
// under the network's earlier name, the sheet showed install steps with the new one, and the menu had no such entry).
// So it is said in two ways, and one of them always:
//   - the browser SAYS it is installed (the way `open`): no steps; that it is installed, how to open it, how it gets
//     its new name, and what is not the app;
//   - the browser DOES NOT SAY (it has no way to, it is a private window, it is before the version that tells): the
//     steps stand, and under them the branch, in plain words (`notes`).

/** The branch under the steps of a browser whose menu has the entry: said the same way wherever it applies. */
export const ALREADY_IN_MENU = "If the menu says “Open in …” instead of “Install …”, it is already installed: choose that.";
/**
 * THE EXAMPLE OF HOW TO INSTALL, for one way: what `how.ts` draws, wherever installing is offered (the sheet, the row
 * in Settings, the page of ways). THE STEPS ARE WRITTEN HERE AND NOWHERE ELSE, in the browser's own names for them.
 * - `steps`: three drawn scenes with a step each; `button` where the browser has its own question (the press asks it);
 * - `plain`: a statement, no picture (nothing can be installed, or the browser is not known);
 * - `done`: installed.
 */
export interface Example {
    way: Way;
    kind: "steps" | "plain" | "done" | "open";
    title: string;
    /** One for each scene. */
    steps: string[];
    /** The words of the press that asks the browser's own question. */
    button?: string;
    /** `plain`, `done` and `open`: what is said. */
    text?: string;
    /** `steps`: what else a person may meet, under the steps (it is installed already; an entry that is not the install). `open`: the lines after the first. */
    notes?: string[];
    /** `menu`: what is drawn: the menu's button as the browser draws it, and the entries pressed, in order. */
    menu?: { button: "⋮" | "···" | "≡"; path: string[]; icon: boolean };
    /** `menu`: this browser offers its own question when it will, so WHY IT HAS NOT is worked out and shown (install-core.ts). */
    diagnosed?: boolean;
}

/**
 * `app`: THE NAME THE BROWSER WILL SHOW FOR A NEW INSTALL: the name in the manifest as it is served now (how.ts reads
 * it); until that has been read, the network's, which is what the manifest is given (decision 28). Every step that
 * names the app, an entry of the browser's with its name, or the dock's own button says THIS name and no other; a
 * name the app was installed under before is not known to a page and is never guessed (`ALREADY_IN_MENU`: "…").
 */
export const exampleOf = (way: Way, network: string, device: Pick<Device, "userAgent" | "standalone" | "maxTouchPoints" | "brands" | "brave">, app = network): Example => {
    const ua = device.userAgent;
    const browser = browserOf(device);
    switch (way) {
        case "ios": {
            const thing = /iPhone|iPod/.test(ua) ? "iPhone" : "iPad";
            // (Chrome, Firefox and Edge there have the same Share sheet; only Safari is named when it is Safari.)
            const safari = browser.family === "safari";
            return {
                way,
                kind: "steps",
                title: `On this ${thing}${safari ? ", in Safari" : ""}`,
                steps: ["Tap the Share button.", "Choose “Add to Home Screen”.", `Open ${app} from your Home Screen and sign in once, with the same passkey.`],
                // (The Share sheet offers to add it whether it is there or not, and a page is not told.)
                notes: ["If it is already on your Home Screen, it is installed: open it from there. Adding it again makes a second icon, signed in apart."],
            };
        }
        case "mac-safari":
            return {
                way,
                kind: "steps",
                title: "On this Mac, in Safari",
                steps: ["Open Safari’s File menu.", "Choose “Add to Dock”.", `Open ${app} from the Dock and sign in once, with the same passkey.`],
                notes: ["If Safari shows “Open in …” at the top of the page, or it is in your Dock already, it is installed: open that."],
            };
        case "prompt":
            return {
                way,
                kind: "steps",
                title: "In this browser",
                button: `Install ${app}`,
                steps: [`Press “Install ${app}” below.`, "Say “Install” when the browser asks.", `${app} opens in a window of its own, signed in as you are now.`],
            };
        case "android": {
            // (Named only when it is Chrome and no other maker's browser.)
            const chrome = browser.family === "chrome";
            return {
                way,
                kind: "steps",
                title: `On this ${/Mobile/.test(ua) ? "phone" : "tablet"}${chrome ? ", in Chrome" : ""}`,
                button: `Install ${app}`,
                steps: [`Press “Install ${app}” below.`, `Say “Install” when ${chrome ? "Chrome" : "the browser"} asks.`, `Open ${app} from your home screen.`],
            };
        }
        case "menu": {
            const named = browserName(browser);
            const In = browser.family === "chromium" ? "In this browser" : `In ${named}`;
            if (browser.os === "android") {
                const thing = /Mobile/.test(ua) ? "phone" : "tablet";
                const last = `Open ${app} from your home screen.`;
                const onScreen = "If it is already on your home screen, it is installed: open it from there.";
                if (browser.family === "firefox")
                    return { way, kind: "steps", title: `On this ${thing}, in Firefox`, menu: { button: "⋮", path: ["Add app to Home screen"], icon: false }, steps: ["Tap the ⋮ menu.", "Choose “Add app to Home screen” (older versions say “Install”).", last], notes: [onScreen] };
                if (browser.family === "samsung")
                    return { way, kind: "steps", title: `On this ${thing}, in Samsung Internet`, diagnosed: true, menu: { button: "≡", path: ["Add to", "Home screen"], icon: false }, steps: ["Tap the ≡ menu at the bottom.", "Choose “Add to”, then “Home screen”.", last], notes: [onScreen] };
                if (browser.family === "chrome")
                    return {
                        way,
                        kind: "steps",
                        title: `On this ${thing}, in Chrome`,
                        diagnosed: true,
                        menu: { button: "⋮", path: ["Add to Home screen", "Install"], icon: false },
                        steps: ["Tap the ⋮ menu at the top right.", "Choose “Add to Home screen”, then “Install” (older versions say “Install app” in the menu).", last],
                        notes: ["If the menu says “Open …” with the app’s name instead of “Add to Home screen”, it is already installed: choose that."],
                    };
                return { way, kind: "steps", title: `On this ${thing}, ${In.charAt(0).toLowerCase()}${In.slice(1)}`, diagnosed: true, menu: { button: "⋮", path: ["Add to Home screen"], icon: false }, steps: ["Open the browser’s menu.", "Choose “Add to Home screen” or “Install app”, whichever it has.", last], notes: [onScreen] };
            }
            const where = browser.os === "mac" ? "On this Mac" : "On this computer";
            const last = `Say “Install”. ${app} opens in a window of its own, signed in as you are now.`;
            if (browser.family === "chrome") {
                const label = chromeLabels(browser, app);
                return {
                    way,
                    kind: "steps",
                    title: `${where}, in Chrome`,
                    diagnosed: true,
                    menu: { button: "⋮", path: [label.share, label.install], icon: true },
                    steps: [
                        "Look at the right end of the address bar. If an install icon is there (a screen with an arrow), press it. If not, open the ⋮ menu at the top right.",
                        `In the menu choose “${label.share}” (without Cast it says “${label.shareNoCast}”), then “${label.install}”. If the entry says “${label.anyPage}” instead, that installs it too.`,
                        last,
                    ],
                    notes: [
                        ALREADY_IN_MENU,
                        `“${label.shortcut}” in the same menu is not the install: it makes a shortcut to this page, like a bookmark, with no window of its own (unless its box has “Open as window” and you tick it). Do not press it instead.`,
                    ],
                };
            }
            if (browser.family === "edge")
                return {
                    way,
                    kind: "steps",
                    title: `${where}, in Edge`,
                    diagnosed: true,
                    menu: { button: "···", path: ["Apps", `Install ${app}`], icon: true },
                    steps: ["Open the ··· menu at the top right (“Settings and more”).", `Choose “Apps”, then “Install ${app}” (it may say “Install this site as an app”).`, last],
                    notes: ["If “Apps” says “Open in …” instead of “Install …”, it is already installed: choose that. (“Manage apps”, in the same place, lists what is installed.)"],
                };
            // (Brave, Opera and the other Chromium browsers: their menus were not read, so no entry is promised by its exact place.)
            return {
                way,
                kind: "steps",
                title: `${where}, ${In.charAt(0).toLowerCase()}${In.slice(1)}`,
                diagnosed: true,
                menu: { button: "≡", path: ["Save and share", `Install ${app}…`], icon: true },
                steps: ["Open the browser’s main menu.", `Look for “Install ${app}…” or “Install page as app…”: browsers built on Chromium keep it under “Save and share”.`, last],
                notes: [ALREADY_IN_MENU],
            };
        }
        case "open": {
            // THE BROWSER SAID IT IS INSTALLED, and this is a tab. Only a Chromium browser says so (and only it says
            // "installed" to a page), so the words are its; any other is told the little that holds anywhere.
            const named = browserName(browser);
            const Named = named.charAt(0).toUpperCase() + named.slice(1);
            const title = "Already installed";
            const places = whereInstalled(browser);
            if (browser.os === "android" || browser.os === "ios") {
                const thing = browser.os === "ios" ? (/iPhone|iPod/.test(ua) ? "iPhone" : "iPad") : /Mobile/.test(ua) ? "phone" : "tablet";
                const chrome = browser.os === "android" && browser.family === "chrome";
                return {
                    way,
                    kind: "open",
                    title,
                    steps: [],
                    text: `${network} is already installed on this ${thing}, so there is nothing to install. Open it from ${places}.${chrome ? " In Chrome’s ⋮ menu, “Open …” with its name stands where “Add to Home screen” would be." : ""}`,
                    notes:
                        browser.os === "android"
                            ? [`Is it there under an earlier name? ${Named} brings an installed app’s name up to date by itself, after a while. To have the name it has now (${app}) at once, uninstall the app (press and hold its icon) and install it again from this page.`]
                            : [],
                };
            }
            if (!isChromium(browser)) return { way, kind: "open", title, steps: [], text: `${network} is already installed on this device, so there is nothing to install. Open it from ${places}.`, notes: [] };
            const elsewhere = `It is also in ${places}.`;
            const renamed = (how: string, kept: string) =>
                `Is it there under an earlier name? ${Named} keeps the name an app was installed under until it reads the app’s details again. To have the name it has now (${app}) at once: ${how}, then install it again from this page. ${kept}`;
            if (browser.family === "chrome") {
                const label = chromeLabels(browser, app);
                return {
                    way,
                    kind: "open",
                    title,
                    steps: [],
                    text: `${network} is already installed on this device, so Chrome has no “Install …” for it here. To open it, press the open-in-app icon at the right end of the address bar; or open the ⋮ menu at the top right, choose “${label.share}” (without Cast it says “${label.shareNoCast}”), then “${label.openIn}”. Chrome names the app there as it was installed.`,
                    notes: [
                        elsewhere,
                        renamed(`open the installed app, open its ⋮ menu and choose “${label.uninstall}”`, `What it has stored on this device stays, unless you tick “${label.alsoDelete}” when Chrome asks.`),
                        `“${label.shortcut}” in the same menu is not the app: it makes a shortcut to this page, like a bookmark. Do not press it instead.`,
                    ],
                };
            }
            if (browser.family === "edge")
                return {
                    way,
                    kind: "open",
                    title,
                    steps: [],
                    text: `${network} is already installed on this device, so Edge has no “Install …” for it here. To open it, open the ··· menu at the top right (“Settings and more”), choose “Apps”, then “Open in …”. “Manage apps”, in the same place, lists what is installed.`,
                    notes: [elsewhere, renamed("uninstall it (“Apps”, “Manage apps”, then the app’s own “Uninstall”)", "What it has stored on this device stays, unless you choose to clear its data when Edge asks.")],
                };
            return {
                way,
                kind: "open",
                title,
                steps: [],
                text: `${network} is already installed on this device, so the browser has no “Install …” for it here. To open it, look in the browser’s menu, where “Install …” would be, for “Open in …”.`,
                notes: [elsewhere, renamed("uninstall it from the installed app’s own menu", "What it has stored on this device stays, unless you choose to clear its data when the browser asks.")],
            };
        }
        case "cannot":
            return browser.family === "safari"
                ? { way, kind: "plain", title: "This Safari cannot install it", steps: [], text: `Safari installs a web app from version 17 (macOS Sonoma); this is Safari ${browser.major || "of an earlier version"}. ${network} works here as a tab. To install it, update Safari, or open this address in Chrome or Edge.` }
                : {
                      way,
                      kind: "plain",
                      title: "This page cannot start the install in Firefox",
                      steps: [],
                      // (True whether this Firefox installs web apps or not; its entry is not named, since none was seen.)
                      text: `Firefox gives a page no way to start an install, and this page does not know where your Firefox keeps one. If your Firefox can install a site as an app, it shows that itself: look in the address bar and in the Firefox menu for an entry about installing this site or adding it as an app. ${network} works here as a tab all the same. Safari, Chrome and Edge can install it, and this page shows how in each.`,
                  };
        case "unoffered":
            return {
                way,
                kind: "plain",
                title: "This page does not know this browser",
                steps: [],
                text: `It could not tell which browser this is, so it cannot show where its install entry is. Look in the browser’s menu for “Install” or “Add to Home Screen” (if it says “Open in …” there instead, it is already installed: choose that). In Chrome, Edge or Safari this page shows exactly where.`,
            };
        case "installed":
            return { way, kind: "done", title: "Installed", steps: [], text: "You are using the installed app." };
    }
};

/**
 * THE LEVEL (README, decision 39): how this device reaches the network, from the least a person can do to the most.
 * `web`: a tab of a browser. `installed`: the installed web app. `light`, `full`: the desktop app
 * (psibrowser) in a mode it has today; its `full` runs every block itself, which is the mode named Full Validator.
 * (The third mode, Full State, is not built into the app, so no device is at it: ways-core.ts `MODES`.)
 */
export type Level = "web" | "installed" | "light" | "full";
export const LEVELS: readonly Level[] = ["web", "installed", "light", "full"];
/**
 * What each level is called, wherever it is said (the sheet, the page of ways and its table). The installed app's
 * name is the device's ("Installed to Home Screen", "Installed to your Dock", "Installed as an app": `INSTALLED_NAMES`).
 */
export const levelName = (level: Level, device: Parameters<typeof placeOf>[0]): string =>
    level === "installed" ? INSTALLED_NAMES[placeOf(device)] : level === "web" ? "Web" : level === "light" ? "Desktop app, Light" : "Desktop app, Full Validator";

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

/** The second card of the sheet has its presses (the download, "How to build it") only on a computer: a wide window that is no phone's or tablet's. */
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

/**
 * WHETHER THE SHEET MAY BE UP. It is a modal dialog, so it yields to what the dock itself must show a person:
 * nobody signed in (the account signed out under it), or an approval page raised over the app in front.
 */
export const sheetStays = (now: { who: string | null; asking: boolean }) => !!now.who && !now.asking;
