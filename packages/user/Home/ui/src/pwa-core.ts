// The dock as an installed app: what is decided without a browser (pwa.ts
// does the rest). README, "Installed as an app".

/** What is kept on this device about installing: nothing of an account. */
export const PWA_KEY = "home.pwa.v1";
/** Where the installed app was when it was last put away: the dock's own address, for the next launch. */
export const LAST_KEY = "home.pwa.last";
/** This tab has been started already (the session's storage): a reload is not a launch. */
export const SESSION_KEY = "home.pwa.session";

/** How long "Not now" keeps the invitation away, on this device: 14 days. The way to install stays in Settings. */
export const LATER_MS = 14 * 24 * 60 * 60 * 1000;

export interface Kept {
    /** When "Not now" was pressed on the invitation to install (ms since 1970): it stays away for `LATER_MS` after that. */
    later?: number;
}

export const readKept = (text: string | null): Kept => {
    try {
        const kept = JSON.parse(text ?? "{}") as { later?: unknown } | null;
        return kept && typeof kept.later === "number" && Number.isFinite(kept.later) && kept.later > 0 ? { later: kept.later } : {};
    } catch {
        return {};
    }
};

/**
 * HOW THIS BROWSER INSTALLS A SITE, as far as its own words say.
 * - `installed`: this IS the installed app (its own window, no browser around it).
 * - `prompt`: the browser has offered its own install question (Chromium's `beforeinstallprompt`); one press asks it.
 * - `ios`: Safari and the other browsers of an iPhone or iPad: no question exists; the person does it from the Share
 *   sheet, and is told how.
 * - `mac-safari`: Safari on a Mac (17 and later): File, then "Add to Dock".
 * - `none`: nothing the dock can offer (Firefox; a Chromium that has not offered, or where it is installed already).
 */
export type Way = "installed" | "prompt" | "ios" | "mac-safari" | "none";

export type Device = { userAgent: string; maxTouchPoints: number; standalone: boolean; canPrompt: boolean };

export const isIos = (device: Pick<Device, "userAgent" | "maxTouchPoints">) =>
    /iPad|iPhone|iPod/.test(device.userAgent) || (/Macintosh/.test(device.userAgent) && device.maxTouchPoints > 1);

export const wayOf = (device: Device): Way => {
    if (device.standalone) return "installed";
    if (device.canPrompt) return "prompt";
    if (isIos(device)) return "ios";
    const ua = device.userAgent;
    const safari = /Safari\//.test(ua) && !/Chrome\/|Chromium\/|Edg\/|OPR\/|Firefox\//.test(ua);
    const version = Number(/Version\/(\d+)/.exec(ua)?.[1] ?? 0);
    if (safari && /Macintosh/.test(ua) && version >= 17) return "mac-safari";
    return "none";
};

/** How to install where the browser has no question of its own: the steps, in the browser's own names for them. */
export const stepsOf = (way: Way, network: string): string[] =>
    way === "ios"
        ? ["Tap the Share button of your browser.", "Choose “Add to Home Screen”.", `Open ${network} from your Home Screen and sign in there once more, with the same passkey.`]
        : way === "mac-safari"
          ? ["In Safari’s File menu, choose “Add to Dock”.", `Open ${network} from the Dock and sign in there once more, with the same passkey.`]
          : [];

/**
 * WHETHER THE INVITATION TO INSTALL IS ON THE LANDING PAGE NOW: for somebody signed in, at the dock's own page, in a
 * browser the dock can install from (its own question, or steps it can tell), and NEVER IN THE INSTALLED APP. After
 * "Not now" it stays away for 14 days on this device (a clock set back does not keep it away for longer); the one
 * exception is the landing page a new account's welcome ends at (`welcomed`), where it is shown once more.
 */
export const cardDue = (at: { who: string | null; active: string | undefined; offline: boolean; welcomed: boolean }, way: Way, kept: Kept, now: number): boolean => {
    if (!at.who || at.active || at.offline) return false;
    if (way !== "prompt" && way !== "ios" && way !== "mac-safari") return false;
    if (at.welcomed || kept.later === undefined) return true;
    const since = now - kept.later;
    return since < 0 || since >= LATER_MS;
};

/** The small picture beside a line of the invitation (pwa.ts draws it). */
export type Glyph = "window" | "bolt" | "key" | "renew";

export interface Pitch {
    /** What is gained, in one line. */
    headline: string;
    /** Why: a glyph, a few words, and the sentence under them. Only what is true of this browser and this build. */
    benefits: { glyph: Glyph; title: string; text: string }[];
    /** The words of the one button that installs; undefined where the browser has no question (the steps are shown). */
    install?: string;
    steps: string[];
    /** Said under the buttons: where installing is found once this card is gone. */
    after: string;
}

/**
 * WHAT THE INVITATION SAYS. Every line is something this build does in this browser, and a line whose condition is
 * not met is left out:
 * - a window of its own, with the apps inside it: the manifest's `display: standalone`, and the dock frames each app;
 * - starts at once: ONLY when this build's worker keeps the shell on the device (`kept`: a worker controls the page);
 * - signed in: Chromium's installed app shares the browser's storage, so it is signed in as the browser is; Safari's
 *   has storage of its own, and is signed in to once with the same passkey (said as that, not as "stays signed in");
 * - storage: Safari does not clear an installed app's storage after a week unused, and Chromium grants an installed
 *   app's request to keep it (pwa.ts `keepStorage`, asked on install);
 * - nothing from a store, and it updates itself: ONLY with the worker (it fetches each new build).
 */
export const pitchOf = (way: Way, network: string, has: { kept: boolean }): Pitch => {
    if (way !== "prompt" && way !== "ios" && way !== "mac-safari") return { headline: "", benefits: [], steps: [], after: "" };
    const place = way === "ios" ? "Home Screen" : way === "mac-safari" ? "Dock" : "device";
    const benefits: Pitch["benefits"] = [
        {
            glyph: "window",
            title: "A window of its own",
            text: `It sits ${way === "prompt" ? "with your other apps" : `on your ${place}`} and opens without the browser's tabs and address bar. Every app you add opens inside it.`,
        },
        ...(has.kept ? [{ glyph: "bolt" as const, title: "Starts at once", text: "The app itself is kept on this device, so it is on screen before the network has answered." }] : []),
        way === "prompt"
            ? { glyph: "key" as const, title: "Already signed in", text: "It opens as the account you are using now, with the same passkey, and the browser is asked not to clear what it keeps for you." }
            : { glyph: "key" as const, title: "Your passkey is all it needs", text: "Sign in there once with the same passkey: no new account, no password. Safari does not clear an installed app's storage the way it clears a site's." },
        has.kept
            ? { glyph: "renew" as const, title: "No store, no updates to run", text: "It installs from this page in a moment, on a phone or a computer, and keeps itself up to date." }
            : { glyph: "renew" as const, title: "No store", text: "It installs from this page in a moment, on a phone or a computer." },
    ];
    return {
        headline: way === "ios" ? `Put ${network} on your Home Screen` : way === "mac-safari" ? `Put ${network} in your Dock` : `Install ${network} as an app`,
        benefits,
        install: way === "prompt" ? `Install ${network}` : undefined,
        steps: stepsOf(way, network),
        after: "You can install any time from the network menu.",
    };
};

/**
 * THE LEVEL (README, decision 39): how this device reaches the network, from the least a person can do to the most.
 * `web`: a tab of a browser. `installed`: the installed web app. `light`, `full`: the program (psibrowser) in one of
 * its two modes. Each step up is offered from the one below, less loudly the higher a person already is.
 */
export type Level = "web" | "installed" | "light" | "full";
export const LEVELS: readonly Level[] = ["web", "installed", "light", "full"];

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

/** The chooser page, and its part for a level. */
export const WAYS_PAGE = "/ways.html";
export const waysAt = (level?: Level) => (level === "light" || level === "full" ? `${WAYS_PAGE}#way-${level}` : level === "installed" ? `${WAYS_PAGE}#way-installed` : WAYS_PAGE);

export interface LevelRow {
    level: Level;
    /** Where the person is, in a line. */
    title: string;
    /** A quiet check mark: this level is one a person chose to install. */
    mark: boolean;
    /** The one-line gain of the next step, or what cannot be done here. */
    line?: string;
    /** The press that installs (`install`: the browser's own question) or shows the steps (`how`); only on the web. */
    install?: { act: "install" | "how"; label: string };
    /** The steps, where the browser has no question of its own. */
    steps: string[];
    /** The way to the chooser page: loud words on the web, calmer ones above. */
    link?: { label: string; href: string };
}

/**
 * THE ROW OF THE NETWORK'S PANEL that says the level and offers the next one. It is always there, and nothing takes
 * it away: it is where installing is found after the landing page's invitation was answered "Not now".
 * HOW HARD EACH STEP IS PUSHED: web to installed, a primary press and the gain in a line; installed to the program,
 * one calm line and a link; light to full, a quiet link; full, nothing. Every line is true of this build (the
 * statements about the program are ways-core.ts's own).
 */
export const levelRow = (level: Level, network: string, way: Way, has: { kept: boolean }): LevelRow => {
    if (level === "full") return { level, title: "Full node: every page and every answer from your own copy", mark: true, steps: [] };
    if (level === "light") return { level, title: "Light app: pages checked on this device", mark: true, steps: [], link: { label: "Full node: private, and fast queries", href: waysAt("full") } };
    if (level === "installed")
        return { level, title: "Installed app", mark: true, line: "Next: the desktop app checks pages against the network itself.", steps: [], link: { label: "The desktop app", href: `${WAYS_PAGE}#way-app` } };
    const gain = has.kept ? "The installed app has a window of its own and starts at once." : "The installed app has a window of its own, with every app inside it.";
    const link = { label: "Other ways", href: WAYS_PAGE };
    const title = `You are using ${network} in a browser tab`;
    if (way === "prompt") return { level, title, mark: false, line: gain, install: { act: "install", label: "Install the app" }, steps: [], link };
    if (way === "ios" || way === "mac-safari") return { level, title, mark: false, line: gain, install: { act: "how", label: "Install the app" }, steps: stepsOf(way, network), link };
    // (Firefox; a Chromium that has not offered, or where it is installed already and this is a tab beside it.)
    return { level, title, mark: false, line: "This browser has not offered to install it here.", steps: [], link };
};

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

/**
 * What is kept for the next launch when the app is put away at `path`: the address, ONLY WHILE AN APP OF THE DOCK IS
 * IN FRONT (`front`) AND THE ADDRESS IS THAT APP'S. The dock's own page: nothing. An address that names an account
 * which is not one of the dock's apps (the dock shows a plain line for it and frames nothing): nothing either, so
 * the installed app does not start at that line the next time.
 */
export const lastOf = (path: string, front: string | undefined): string | null => (front && /^[a-z0-9-]+$/.test(front) && path.startsWith(`/@${front}/`) ? path.slice(0, 2100) : null);

/**
 * A NEW BUILD OF THE SHELL IS READY. Whether it takes over NOW (the page is loaded again, on the new build) or waits
 * for the person ("Update", or the next launch): now only while the launch is young and nobody has touched anything,
 * and never at an address that carries something to be read once (a return from signing in, an invite's welcome).
 */
export const APPLY_WINDOW_MS = 5000;
export const takesOverNow = (at: { sinceStart: number; touched: boolean; search: string; busy: boolean }): boolean =>
    at.sinceStart <= APPLY_WINDOW_MS && !at.touched && !at.search && !at.busy;
