// HOW SAFELY THIS DEVICE KEEPS WHAT IS PUT ON IT, read from the browser alone (no network, no dock): whether the
// page is in the installed app or in a tab, whether that tab's browser is Safari, and whether the browser has said
// it will not clear this storage on its own. The live data layer's `keeping` is this; the dummy one plays each case.
import type { Keeping } from "./api";

/** What the browser says of itself. */
export interface Seen {
    userAgent: string;
    /** The page is drawn in an installed app's window (display-mode standalone, or iOS's `navigator.standalone`). */
    standalone: boolean;
    /** `navigator.storage.persisted()`. */
    persisted: boolean;
}

/** Safari itself: every other browser's name for itself has "Safari" in it too, beside its own. */
const isSafari = (userAgent: string) => /Safari\//.test(userAgent) && !/Chrome|Chromium|CriOS|FxiOS|EdgiOS|OPiOS|Edg\/|OPR\/|Android/.test(userAgent);

export const keepingOf = (seen: Seen): Keeping => ({
    where: seen.standalone ? "installed" : "tab",
    // (Safari's week applies to a tab of Safari, not to an app put on the Home Screen or in the Dock.)
    safari: !seen.standalone && isSafari(seen.userAgent),
    persisted: seen.persisted,
});

export const keeping = async (): Promise<Keeping> =>
    keepingOf({
        userAgent: navigator.userAgent,
        standalone: ["standalone", "fullscreen", "minimal-ui", "window-controls-overlay"].some((mode) => window.matchMedia(`(display-mode: ${mode})`).matches) || (navigator as { standalone?: boolean }).standalone === true,
        persisted: (await navigator.storage?.persisted?.().catch(() => false)) ?? false,
    });
