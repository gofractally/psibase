// The dock as an installed app: what is decided without a browser (pwa.ts
// does the rest). README, "Installed as an app".

/** What is kept on this device about installing: nothing of an account. */
export const PWA_KEY = "home.pwa.v1";
/** Where the installed app was when it was last put away: the dock's own address, for the next launch. */
export const LAST_KEY = "home.pwa.last";
/** This tab has been started already (the session's storage): a reload is not a launch. */
export const SESSION_KEY = "home.pwa.session";

export interface Kept {
    /** The hint to install has been shown on this device: it is shown ONCE, whatever the person did with it. */
    hinted?: boolean;
}

export const readKept = (text: string | null): Kept => {
    try {
        const kept = JSON.parse(text ?? "{}") as { hinted?: unknown } | null;
        return kept && kept.hinted === true ? { hinted: true } : {};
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
 * WHETHER THE ONE-TIME HINT IS SHOWN NOW: to somebody signed in, at the dock's own page with nothing else going on
 * (a welcome that is over, no panel, no question), in a browser that can install, who has never been shown it.
 */
export const hintDue = (at: { who: string | null; active: string | undefined; welcome: boolean; busy: boolean; offline: boolean }, way: Way, kept: Kept): boolean =>
    !kept.hinted && !!at.who && !at.active && !at.welcome && !at.busy && !at.offline && (way === "prompt" || way === "ios");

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
