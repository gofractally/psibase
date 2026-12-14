// WHY THE BROWSER HAS NOT OFFERED TO INSTALL THE DOCK: what is concluded, without a browser (install.ts finds the
// facts; how.ts shows the result under the example of a browser's menu). README, decision 32.
//
// A Chromium browser offers its install question (`beforeinstallprompt`) when it finds the page installable and
// nothing holds the offer back. The page can check most of what makes it installable, and it says the result as a
// short list with a plain verdict:
//   - `installed`: the browser says it is installed already (`navigator.getInstalledRelatedApps`, which answers for
//     the dock because its manifest names itself in `related_applications`);
//   - `ours`: a check FAILED that is the network's to get right (the address is not secure, the manifest, the
//     worker). Said as OUR FAULT, not the person's;
//   - `clear`: every check passed, so the cause is one the page cannot see. The possible ones are named, and none
//     is claimed.
// What cannot be checked truthfully is not guessed: a private window is LISTED as a possible cause, never detected.
//
// This file draws nothing and reads nothing of the browser.
import { type Browser, browserName, chromeLabels } from "./pwa-core";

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
    /** The browser's answer about the installed app: it is installed; it is not, as far as it says; it does not say. */
    related: "installed" | "none" | "unknown";
}

export type CheckId = "secure" | "manifest" | "worker" | "installed";
export interface Check {
    id: CheckId;
    /** `pass`; `fail` (ours to fix); `unknown` (could not be told, or is not a fault). */
    state: "pass" | "fail" | "unknown";
    text: string;
}

export interface Diagnosis {
    verdict: "installed" | "ours" | "clear";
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

/** Where an installed web app is found on a device, said for the person. */
export const whereInstalled = (browser: Browser, app: string): string => {
    const open = browser.family === "chrome" && browser.os !== "android" ? ` In Chrome, the “${chromeLabels(browser, app).open}” button at the right end of the address bar opens it from this tab.` : "";
    switch (browser.os) {
        case "android":
            return "your home screen or your list of apps.";
        case "mac":
            return `Launchpad or Spotlight${browser.family === "chrome" ? " (Chrome keeps it in the folder “Chrome Apps” of your Applications)" : ""}.${open}`;
        case "windows":
            return `the Start menu.${open}`;
        case "chromeos":
            return `the Launcher.${open}`;
        default:
            return `your applications menu.${open}`;
    }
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
        facts.related === "installed"
            ? { id: "installed", state: "unknown", text: "Already installed: yes, the browser says so" }
            : facts.related === "none"
              ? { id: "installed", state: "pass", text: "Already installed: not as far as the browser says" }
              : { id: "installed", state: "unknown", text: "Already installed: this browser does not say" },
    ];
    if (facts.related === "installed")
        return {
            verdict: "installed",
            headline: `It is already installed on this device: open it from ${whereInstalled(at.browser, app)}`,
            checks,
            causes: [],
            todo: "This tab keeps working beside it. A browser does not offer to install what is installed.",
        };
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
            `You closed its offer before: ${Named} then holds the offer back for a while.`,
            `This is a private window: ${named} installs nothing from one. A page cannot tell that it is in one.`,
            ...(facts.related === "unknown" ? ["It is installed already: this browser does not tell a page."] : []),
            `${Named} has not decided yet: it offers a little after the page has loaded.`,
        ],
        todo: "What to do: install it from the menu, as shown above. That works whenever these checks pass, except in a private window.",
    };
};
