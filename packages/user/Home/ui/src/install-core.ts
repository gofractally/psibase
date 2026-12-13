// WHY THE BROWSER HAS NOT OFFERED TO INSTALL THE DOCK: what is concluded, without a browser (install.ts finds the
// facts; how.ts shows the result under the example of a browser's menu). README, decision 32.
//
// A Chromium browser offers its install question (`beforeinstallprompt`) when it finds the page installable and
// nothing holds the offer back. The page can check most of what makes it installable, and it says the result as a
// short list with a plain verdict:
//   - `ours`: a check FAILED that is the network's to get right (the address is not secure, the manifest, the
//     worker). Said as OUR FAULT, not the person's;
//   - `clear`: every check passed, so the cause is one the page cannot see. The possible ones are named, and none
//     is claimed.
// What cannot be checked truthfully is not guessed: a private window is LISTED as a possible cause, never detected.
//
// THAT IT IS INSTALLED ALREADY IS NOT A VERDICT HERE. Where the browser says so, no steps and no diagnosis are shown
// at all (pwa-core.ts, the way `open`; README, decision 44). A diagnosis is made only where the browser did NOT say
// so, and an empty answer of `navigator.getInstalledRelatedApps()` is no word that it is not installed (a private
// window answers empty, so does Chrome on a computer before 140, and so does any browser for a manifest that does
// not name the app by its id). So "installed already" is the FIRST of the causes the page cannot see, with what the
// person then finds in the menu ("Open in …" where "Install …" would be), and it is never ruled out.
//
// This file draws nothing and reads nothing of the browser.
import { type Browser, ALREADY_IN_MENU, browserName, chromeLabels } from "./pwa-core";

/** One icon of the manifest, and whether its file came (null: not asked for). */
export interface IconFact {
    sizes: string;
    type?: string;
    purpose?: string;
    loaded: boolean | null;
}

/** What the page found (install.ts `gather`). */
export interface Facts {
    /** The browser's word that this is a secure context (https, or this machine). */
    secure: boolean;
    manifest: {
        /** The page has `<link rel="manifest">`. */
        linked: boolean;
        /** What asking for it gave: it came and is JSON; it did not come (`status`: the answer's, 0 for none); it is not JSON. */
        fetched: "ok" | "failed" | "not-json";
        status?: number;
        name?: string;
        shortName?: string;
        startUrl?: string;
        display?: string;
        displayOverride?: readonly string[];
        icons: readonly IconFact[];
        preferRelated?: boolean;
    };
    worker: {
        /** The browser has service workers in this window. */
        supported: boolean;
        /** One is registered for the dock. */
        registered: boolean;
        /** It controls this page. */
        controlling: boolean;
        /** A request of this page was answered through it (it has a fetch handler); null: could not be told. */
        answers: boolean | null;
    };
}

export type CheckId = "secure" | "manifest" | "worker";
export interface Check {
    id: CheckId;
    /** `pass`; `fail` (ours to fix); `unknown` (could not be told, or is not a fault). */
    state: "pass" | "fail" | "unknown";
    text: string;
}

export interface Diagnosis {
    verdict: "ours" | "clear";
    /** The plain result. */
    headline: string;
    checks: Check[];
    /** `clear`: what may be holding the offer back, which the page cannot see. */
    causes: string[];
    /** What to do. */
    todo: string;
}

/** The displays a browser installs a window of its own for. */
const INSTALLABLE_DISPLAYS: ReadonlySet<string> = new Set(["standalone", "fullscreen", "minimal-ui", "window-controls-overlay", "tabbed"]);
/** The two sizes of icon a browser wants of an installable app. */
export const ICON_SIZES = [192, 512] as const;
const hasSize = (icon: IconFact, size: number) => icon.sizes.toLowerCase().split(/\s+/).includes(`${size}x${size}`);
/** The icon of that size a browser would take: one for any purpose (an icon that is only maskable does not count). */
export const iconOf = <T extends IconFact>(icons: readonly T[], size: number): T | undefined => icons.find((icon) => hasSize(icon, size) && (icon.purpose ?? "any").split(/\s+/).includes("any"));

/** What is wrong with the manifest for installing; empty: nothing. */
export const manifestProblems = (manifest: Facts["manifest"]): string[] => {
    if (!manifest.linked) return ["the page names no manifest"];
    if (manifest.fetched === "failed") return [`the manifest did not come${manifest.status ? ` (the answer was ${manifest.status})` : ""}`];
    if (manifest.fetched === "not-json") return ["the manifest is not JSON"];
    const problems: string[] = [];
    if (!manifest.name?.trim() && !manifest.shortName?.trim()) problems.push("it has no name");
    if (!manifest.startUrl?.trim()) problems.push("it has no start address");
    if (![manifest.display ?? "", ...(manifest.displayOverride ?? [])].some((display) => INSTALLABLE_DISPLAYS.has(display))) problems.push(manifest.display ? `its display is “${manifest.display}”, which opens no window of its own` : "it names no display");
    for (const size of ICON_SIZES) {
        const icon = iconOf(manifest.icons, size);
        if (!icon) problems.push(`it has no ${size} px icon`);
        else if (icon.loaded === false) problems.push(`its ${size} px icon did not come`);
    }
    if (manifest.preferRelated) problems.push("it tells the browser to prefer another app");
    return problems;
};

export const diagnose = (facts: Facts, at: { browser: Browser; network: string; provider: string; app?: string }): Diagnosis => {
    const named = browserName(at.browser);
    const Named = named.charAt(0).toUpperCase() + named.slice(1);
    const app = at.app ?? facts.manifest.name ?? at.network;
    const problems = manifestProblems(facts.manifest);
    const worker = facts.worker;
    const checks: Check[] = [
        facts.secure ? { id: "secure", state: "pass", text: "Secure address" } : { id: "secure", state: "fail", text: "The address is not secure (https): a browser installs only from a secure address" },
        problems.length
            ? { id: "manifest", state: "fail", text: `App manifest: ${problems.join("; ")}` }
            : { id: "manifest", state: "pass", text: "App manifest: a name, a start address, a window of its own, icons of 192 and 512 px" },
        !worker.supported
            ? { id: "worker", state: "unknown", text: "Service worker: this window has none (a private window, or they are switched off)" }
            : !worker.registered
              ? { id: "worker", state: "fail", text: "Service worker: none is registered" }
              : !worker.controlling
                ? { id: "worker", state: "unknown", text: "Service worker: registered, but not in control of this page (a forced reload does that). Load the page again the ordinary way" }
                : worker.answers === false
                  ? { id: "worker", state: "fail", text: "Service worker: in control, but it does not answer this page’s requests" }
                  : { id: "worker", state: "pass", text: worker.answers ? "Service worker: registered, in control, and answering this page’s requests" : "Service worker: registered and in control" },
    ];
    if (checks.some((check) => check.state === "fail")) {
        const any = at.browser.family === "chrome" && at.browser.os !== "android" ? ` You can still try the menu, as shown above: Chrome installs any page with “${chromeLabels(at.browser, app).anyPage}”.` : "";
        return {
            verdict: "ours",
            headline: `This is our fault, not yours. ${at.network} is not set up as it must be for a browser to install it, so ${named} does not offer it.`,
            checks,
            causes: [],
            todo: `It is for the ${at.provider} to put right, and nothing on your device is wrong.${any}`,
        };
    }
    return {
        verdict: "clear",
        headline: `Everything this page can check is in order: ${named} can install ${at.network}. It has not offered to, which leaves causes this page cannot see:`,
        checks,
        causes: [
            `It is installed already, and ${named} did not tell this page: ${ALREADY_IN_MENU.charAt(0).toLowerCase()}${ALREADY_IN_MENU.slice(1)}`,
            `You closed its offer before: ${Named} then holds the offer back for a while.`,
            `This is a private window: ${named} installs nothing from one. A page cannot tell that it is in one.`,
            `${Named} has not decided yet: it offers a little after the page has loaded.`,
        ],
        todo: "What to do: install it from the menu, as shown above. That works whenever these checks pass, except in a private window.",
    };
};
