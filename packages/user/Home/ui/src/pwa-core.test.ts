import fs from "node:fs";
import path from "node:path";
import { describe, expect, it } from "vitest";

import { APPLY_WINDOW_MS, BAR_GAP, IMPROVE, INSTALLED_NAMES, INSTALL_TITLES, KEEPS_TITLE, type Keeps, LEVELS, type Level, PWA_NOTE, type Way, WAYS_BUILD, browserOf, canInstall, chromeLabels, exampleOf, fitBar, improveAt, installTitle, installedGains, isIos, keepsOf, lastOf, levelName, levelOf, nextLevel, OFFLINE_GAIN, onComputer, placeOf, resumeAt, sheetStays, shellKeptOf, takesOverNow, wayOf } from "./pwa-core";

const IPHONE = "Mozilla/5.0 (iPhone; CPU iPhone OS 18_1 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.1 Mobile/15E148 Safari/604.1";
const IPHONE_CHROME = "Mozilla/5.0 (iPhone; CPU iPhone OS 18_1 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) CriOS/131.0.6778.73 Mobile/15E148 Safari/604.1";
/** (An iPad says it is a Mac; it is told apart by its touch points.) */
const MAC_SAFARI = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.1 Safari/605.1.15";
const CHROME = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";
const EDGE = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36 Edg/131.0.0.0";
const FIREFOX = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10.15; rv:133.0) Gecko/20100101 Firefox/133.0";
const FIREFOX_WINDOWS = "Mozilla/5.0 (Windows NT 10.0; Win64; x64; rv:133.0) Gecko/20100101 Firefox/133.0";
const FIREFOX_ANDROID = "Mozilla/5.0 (Android 14; Mobile; rv:133.0) Gecko/133.0 Firefox/133.0";
const ANDROID = "Mozilla/5.0 (Linux; Android 14; Pixel 8) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Mobile Safari/537.36";
const ANDROID_TABLET = "Mozilla/5.0 (Linux; Android 14; Pixel Tablet) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";
const SAMSUNG = "Mozilla/5.0 (Linux; Android 14; SM-S918B) AppleWebKit/537.36 (KHTML, like Gecko) SamsungBrowser/26.0 Chrome/122.0.0.0 Mobile Safari/537.36";
const CHROME_159 = CHROME.replace("Chrome/131", "Chrome/159");
const CHROME_WINDOWS = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";
const OPERA = `${CHROME_WINDOWS} OPR/116.0.0.0`;
const EDGE_ANDROID = "Mozilla/5.0 (Linux; Android 14; Pixel 8) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Mobile Safari/537.36 EdgA/131.0.0.0";
const IPAD = { userAgent: MAC_SAFARI, maxTouchPoints: 5 };
const dev = (userAgent: string, more: Partial<{ maxTouchPoints: number; standalone: boolean; canPrompt: boolean; brands: string[]; brave: boolean }> = {}) => ({ userAgent, maxTouchPoints: 0, standalone: false, canPrompt: false, ...more });
const ALL_WAYS: Way[] = ["installed", "prompt", "android", "ios", "mac-safari", "menu", "cannot", "unoffered"];

describe("how this browser installs a site: the browser's own words first, the user agent only for which example", () => {
    // THE MATRIX: a user agent, what the browser itself said, and the way.
    const matrix: [string, string, Parameters<typeof dev>[1], Way][] = [
        ["an iPhone, in the installed app, whatever else is true", IPHONE, { standalone: true, canPrompt: true }, "installed"],
        ["Chrome on a computer that offered its question", CHROME, { canPrompt: true }, "prompt"],
        ["Edge on a computer that offered its question", EDGE, { canPrompt: true }, "prompt"],
        ["Chrome on a computer that has not offered: its menu is shown", CHROME, {}, "menu"],
        ["Edge on a computer that has not offered", EDGE, {}, "menu"],
        ["Brave (Chrome's user agent, its own word)", CHROME, { brave: true }, "menu"],
        ["Opera on a computer", OPERA, {}, "menu"],
        ["Chrome on Android that offered its question", ANDROID, { canPrompt: true }, "android"],
        ["another maker's browser on Android that offered", SAMSUNG, { canPrompt: true }, "android"],
        ["Chrome on Android that has not offered: its menu is shown", ANDROID, {}, "menu"],
        ["Samsung Internet that has not offered", SAMSUNG, {}, "menu"],
        ["Safari on an iPhone", IPHONE, { maxTouchPoints: 5 }, "ios"],
        ["Chrome on an iPhone (the same Share sheet)", IPHONE_CHROME, { maxTouchPoints: 5 }, "ios"],
        ["an iPad that says it is a Mac", MAC_SAFARI, { maxTouchPoints: 5 }, "ios"],
        ["Safari on a Mac from 17", MAC_SAFARI, {}, "mac-safari"],
        ["Safari on a Mac before 17 (no Add to Dock): it cannot", MAC_SAFARI.replace("Version/18.1", "Version/16.6"), {}, "cannot"],
        ["Firefox on a Mac", FIREFOX, {}, "cannot"],
        ["Firefox on Windows", FIREFOX_WINDOWS, {}, "cannot"],
        ["Firefox on Android (it has a menu entry of its own: not said to be unable)", FIREFOX_ANDROID, {}, "menu"],
        ["something unknown", "Mozilla/5.0 (X11; Linux x86_64) SomethingElse/1.0", {}, "unoffered"],
    ];
    for (const [what, ua, more, way] of matrix) it(what, () => expect(wayOf(dev(ua, more))).toBe(way));

    it("an iPad is known by its touch points", () => expect(isIos({ userAgent: MAC_SAFARI, maxTouchPoints: 5 })).toBe(true));
    it("NO USER AGENT MAKES A BROWSER ONE THAT ASKS: the button exists only where the browser offered its question", () => {
        for (const ua of [CHROME, EDGE, ANDROID, ANDROID_TABLET, SAMSUNG, FIREFOX, FIREFOX_ANDROID, IPHONE, MAC_SAFARI]) {
            const way = wayOf(dev(ua));
            expect(way === "prompt" || way === "android", ua).toBe(false);
            expect(exampleOf(way, "Fractally", dev(ua)).button, ua).toBeUndefined();
        }
    });
    it("a row to install stands in Settings only where the dock can install or show how", () => {
        expect(ALL_WAYS.filter(canInstall)).toEqual(["prompt", "android", "ios", "mac-safari", "menu"]);
    });
});

describe("which browser this is, for the words of an example", () => {
    const matrix: [string, Parameters<typeof browserOf>[0], [string, string, number]][] = [
        ["Chrome on a Mac", dev(CHROME), ["chrome", "mac", 131]],
        ["Chrome that says so in its brands", dev(CHROME_159, { brands: ["Chromium", "Google Chrome", "Not/A)Brand"] }), ["chrome", "mac", 159]],
        ["a Chromium browser with Chrome's user agent and brands of its own", dev(CHROME_159, { brands: ["Chromium", "Not/A)Brand"] }), ["chromium", "mac", 159]],
        ["a headless Chromium", dev(CHROME_159.replace("Chrome/", "HeadlessChrome/"), { brands: ["Chromium"] }), ["chromium", "mac", 159]],
        ["Brave by its own word", dev(CHROME, { brave: true }), ["brave", "mac", 131]],
        ["Brave by its brands", dev(CHROME, { brands: ["Chromium", "Brave"] }), ["brave", "mac", 131]],
        ["Edge on Windows", dev(EDGE), ["edge", "windows", 131]],
        ["Edge on Android", dev(EDGE_ANDROID), ["edge", "android", 131]],
        ["Opera", dev(OPERA), ["opera", "windows", 116]],
        ["Samsung Internet", dev(SAMSUNG), ["samsung", "android", 26]],
        ["Chrome on Android", dev(ANDROID), ["chrome", "android", 131]],
        ["Chrome on a Chromebook", dev("Mozilla/5.0 (X11; CrOS x86_64 14541.0.0) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36"), ["chrome", "chromeos", 131]],
        ["Chrome on Linux", dev("Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36"), ["chrome", "linux", 131]],
        ["Safari on a Mac", dev(MAC_SAFARI), ["safari", "mac", 18]],
        ["Safari on an iPhone", dev(IPHONE, { maxTouchPoints: 5 }), ["safari", "ios", 18]],
        ["Chrome on an iPhone", dev(IPHONE_CHROME, { maxTouchPoints: 5 }), ["chrome", "ios", 0]],
        ["an iPad that says it is a Mac", IPAD, ["safari", "ios", 18]],
        ["Firefox", dev(FIREFOX), ["firefox", "mac", 133]],
        ["Firefox on Android", dev(FIREFOX_ANDROID), ["firefox", "android", 133]],
        ["something unknown", dev("Mozilla/5.0 (X11; Linux x86_64) SomethingElse/1.0"), ["other", "linux", 0]],
    ];
    for (const [what, device, [family, os, major]] of matrix) it(what, () => expect(browserOf(device)).toEqual({ family, os, major }));
});

describe("what installing is called: one source, the device's own place for it", () => {
    // THE MATRIX: a device, where an installed web app goes on it, the card's title, the level's name.
    const matrix: [string, Parameters<typeof placeOf>[0], string, string][] = [
        ["an iPhone", dev(IPHONE, { maxTouchPoints: 5 }), "Install to Home Screen", "Installed to Home Screen"],
        ["an iPad", IPAD, "Install to Home Screen", "Installed to Home Screen"],
        ["Chrome on an iPhone", dev(IPHONE_CHROME, { maxTouchPoints: 5 }), "Install to Home Screen", "Installed to Home Screen"],
        ["an Android phone", dev(ANDROID), "Install to Home Screen", "Installed to Home Screen"],
        ["an Android tablet", dev(ANDROID_TABLET), "Install to Home Screen", "Installed to Home Screen"],
        ["Samsung Internet", dev(SAMSUNG), "Install to Home Screen", "Installed to Home Screen"],
        ["Firefox on Android", dev(FIREFOX_ANDROID), "Install to Home Screen", "Installed to Home Screen"],
        ["Safari on a Mac", dev(MAC_SAFARI), "Install to your Dock", "Installed to your Dock"],
        ["Chrome on a Mac", dev(CHROME), "Install as an app", "Installed as an app"],
        ["Edge on Windows", dev(EDGE), "Install as an app", "Installed as an app"],
        ["Firefox on a computer", dev(FIREFOX), "Install as an app", "Installed as an app"],
        ["something unknown", dev("Mozilla/5.0 (X11; Linux x86_64) SomethingElse/1.0"), "Install as an app", "Installed as an app"],
    ];
    for (const [what, device, title, level] of matrix)
        it(what, () => {
            expect(installTitle(device)).toBe(title);
            expect(levelName("installed", device)).toBe(level);
        });
    it("the owner's words stand on a phone and a tablet, and the technical name is a note, never in a title", () => {
        expect(INSTALL_TITLES["home-screen"]).toBe("Install to Home Screen");
        expect(PWA_NOTE).toBe("progressive web app");
        for (const name of [...Object.values(INSTALL_TITLES), ...Object.values(INSTALLED_NAMES)]) expect(name).not.toMatch(/PWA|progressive|web app/i);
    });
    // THE FIRST REASON TO INSTALL, said for each browser as that browser does it.
    describe("keeps what is yours: what a tab forgets, and the installed app does not", () => {
        const UA = {
            iphone: "Mozilla/5.0 (iPhone; CPU iPhone OS 18_1 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.1 Mobile/15E148 Safari/604.1",
            iphoneChrome: "Mozilla/5.0 (iPhone; CPU iPhone OS 18_1 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) CriOS/131.0.0.0 Mobile/15E148 Safari/604.1",
            macSafari: "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.1 Safari/605.1.15",
            macChrome: "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36",
            winEdge: "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36 Edg/131.0.0.0",
            android: "Mozilla/5.0 (Linux; Android 14; Pixel 8) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Mobile Safari/537.36",
            firefox: "Mozilla/5.0 (X11; Linux x86_64; rv:133.0) Gecko/20100101 Firefox/133.0",
            other: "Something/1.0",
        };
        const on = (userAgent: string, maxTouchPoints = 0) => keepsOf({ userAgent, maxTouchPoints });
        const matrix: [string, Keeps, string][] = [
            ["Safari on an iPhone", on(UA.iphone, 5), "Safari clears what a site has stored on this device when about seven days of using Safari pass without a visit to it. An app on your Home Screen is not cleared that way: it keeps your settings and data on this device."],
            ["Safari on a Mac", on(UA.macSafari), "Safari clears what a site has stored on this device when about seven days of using Safari pass without a visit to it. An app in your Dock is not cleared that way: it keeps your settings and data on this device."],
            ["another browser on an iPhone: only \"may\"", on(UA.iphoneChrome, 5), "A browser tab may clear what a site has stored on this device when the site has not been visited for about a week. An app on your Home Screen is not cleared that way: it keeps your settings and data on this device."],
            ["Chrome on a computer", on(UA.macChrome), "Chrome may clear what a site has stored on this device when the device runs short of room. The installed app asks Chrome to keep it, which it grants an installed app: it is then not cleared to make room, and keeps your settings and data on this device."],
            ["Edge", on(UA.winEdge), "Edge may clear what a site has stored on this device when the device runs short of room. The installed app asks Edge to keep it, which it grants an installed app: it is then not cleared to make room, and keeps your settings and data on this device."],
            ["Chrome on Android", on(UA.android, 5), "Chrome may clear what a site has stored on this device when the device runs short of room. An app on your Home Screen asks Chrome to keep it, which it grants an installed app: it is then not cleared to make room, and keeps your settings and data on this device."],
            ["Firefox: what is said holds whether or not installing changes it there", on(UA.firefox), "Firefox may clear what a site has stored on this device when the device runs short of room, until you allow it to keep it (“Keep what is stored here”, in Settings): then it keeps your settings and data on this device."],
            ["a browser that is not known: nothing is promised", on(UA.other), "A browser tab may clear what a site has stored on this device when the site has not been visited for a while, or the device runs short of room. The installed app asks the browser not to, and where the browser grants that it keeps your settings and data on this device."],
        ];
        for (const [what, keeps, text] of matrix)
            it(what, () => {
                expect(keeps.title).toBe("Keeps what is yours.");
                expect(keeps.text).toBe(text);
            });
        it("HOW A TAB'S IS CLEARED AND THE INSTALLED APP'S IS NOT, by itself (`how`): the text without what it comes to, for where the dock's warning has said the rest", () => {
            expect(matrix.map(([what, keeps]) => [what, keeps.how])).toEqual([
                ["Safari on an iPhone", "Safari clears what a site has stored on this device when about seven days of using Safari pass without a visit to it. An app on your Home Screen is not cleared that way."],
                ["Safari on a Mac", "Safari clears what a site has stored on this device when about seven days of using Safari pass without a visit to it. An app in your Dock is not cleared that way."],
                ["another browser on an iPhone: only \"may\"", "A browser tab may clear what a site has stored on this device when the site has not been visited for about a week. An app on your Home Screen is not cleared that way."],
                ["Chrome on a computer", "Chrome may clear what a site has stored on this device when the device runs short of room. The installed app asks Chrome to keep it, which it grants an installed app."],
                ["Edge", "Edge may clear what a site has stored on this device when the device runs short of room. The installed app asks Edge to keep it, which it grants an installed app."],
                ["Chrome on Android", "Chrome may clear what a site has stored on this device when the device runs short of room. An app on your Home Screen asks Chrome to keep it, which it grants an installed app."],
                ["Firefox: what is said holds whether or not installing changes it there", "Firefox may clear what a site has stored on this device when the device runs short of room, until you allow it to keep it (“Keep what is stored here”, in Settings)."],
                ["a browser that is not known: nothing is promised", "A browser tab may clear what a site has stored on this device when the site has not been visited for a while, or the device runs short of room. The installed app asks the browser not to."],
            ]);
            for (const [what, keeps] of matrix) {
                // (It is the text's own beginning, word for word; and it does not say what the warning says: that the app keeps what is here.)
                expect(keeps.text.startsWith(keeps.how.slice(0, -1)), what).toBe(true);
                expect(keeps.how, what).not.toMatch(/keeps your settings and data|Keeps what is yours/);
            }
        });
        it("SEVEN DAYS IS SAFARI'S ALONE; running short of room is the others'; and NO LARGER QUOTA is claimed of any", () => {
            for (const [what, keeps] of matrix) {
                expect(/seven days/.test(keeps.text), what).toBe(/^Safari on/.test(what));
                expect(keeps.text, what).not.toMatch(/more room|much more|little room|bigger|larger|more space|quota/i);
                // (The old line is folded into the lead: asked of the browser once, and said once.)
                expect(keeps.text.match(/asks/g)?.length ?? 0, what).toBeLessThanOrEqual(1);
            }
        });
        it("then, in the owner's order: settings, offline IN HIS WORDS, and the two lesser points last, each by itself", () => {
            expect(installedGains(true)).toEqual([
                { text: "Remembers your settings from one visit to the next." },
                { text: "Opens with no network (some apps inside still need it today).", shell: true },
                { text: "A window of its own: apps stay inside it.", lesser: true },
                { text: "Starts faster.", lesser: true, shell: true },
            ]);
            expect(OFFLINE_GAIN).toBe("Opens with no network (some apps inside still need it today).");
            const texts = installedGains(true).map((gain) => gain.text).join(" ");
            expect(texts).not.toMatch(/clear|clean-up|grants|works? offline|Faster starts, and/i);
            // (The lesser ones are after every other.)
            expect(installedGains(true).map((gain) => !!gain.lesser)).toEqual([false, false, true, true]);
        });
        it("WHAT ONLY THE WORKER GIVES IS NOT SAID WHERE IT DOES NOT HOLD THE SHELL: a build with no worker, or a page it does not control yet", () => {
            expect(installedGains(false).map((gain) => gain.text)).toEqual(["Remembers your settings from one visit to the next.", "A window of its own: apps stay inside it."]);
            expect(installedGains(false).map((gain) => gain.text).join(" ")).not.toMatch(/no network|faster/i);
            // A HOME_WORKER=off build: no worker of this build, whatever still controls the page (the one being removed).
            expect(shellKeptOf({ build: false, controlled: true })).toBe(false);
            expect(shellKeptOf({ build: false, controlled: false })).toBe(false);
            // This build's worker has not taken the page yet (the first load of a browser).
            expect(shellKeptOf({ build: true, controlled: false })).toBe(false);
            expect(shellKeptOf({ build: true, controlled: true })).toBe(true);
        });
    });
    it("the sheet yields to what the dock itself must show: an approval raised, or nobody signed in", () => {
        expect(sheetStays({ who: "alice", asking: false })).toBe(true);
        expect(sheetStays({ who: "alice", asking: true })).toBe(false);
        expect(sheetStays({ who: null, asking: false })).toBe(false);
    });
    it("THE STRINGS ARE IN ONE PLACE: no other file of the dock's page writes a title of installing, or \"PWA\" for a person to read", () => {
        const here = path.dirname(new URL(import.meta.url).pathname);
        const files = [...fs.readdirSync(here).filter((name) => /\.ts$/.test(name) && !/\.test\.ts$/.test(name) && name !== "pwa-core.ts").map((name) => path.join(here, name)), path.join(here, "../index.html"), path.join(here, "../ways.html")];
        for (const file of files) {
            const text = fs.readFileSync(file, "utf8");
            // (Comments may say them; what is written to be shown may not.)
            const code = text.replace(/\/\/.*$/gm, "").replace(/\/\*[\s\S]*?\*\//g, "").replace(/<!--[\s\S]*?-->/g, "");
            for (const title of [...Object.values(INSTALL_TITLES), ...Object.values(INSTALLED_NAMES), PWA_NOTE, KEEPS_TITLE, ...installedGains(true).map((gain) => gain.text)]) expect(code.includes(title), `${path.basename(file)}: ${title}`).toBe(false);
            expect(/["`“][^"`\n]*\bPWA\b[^"`\n]*["`”]/.test(code), `${path.basename(file)}: PWA in a string`).toBe(false);
        }
    });
    it("the other levels are named as they were", () => {
        expect(LEVELS.map((level) => levelName(level, dev(CHROME)))).toEqual(["Web", "Installed as an app", "Desktop app, Light", "Desktop app, Full Validator"]);
    });
});

describe("the example of how to install", () => {
    const of = (way: Way, ua: string, standalone = false, more: Partial<{ maxTouchPoints: number; brands: string[]; brave: boolean }> = {}) => exampleOf(way, "Fractally", { userAgent: ua, standalone, maxTouchPoints: 0, ...more });
    it("an iPhone: three steps of the Share sheet, no button that could not install", () => {
        const example = of("ios", IPHONE);
        expect(example.kind).toBe("steps");
        expect(example.title).toBe("On this iPhone, in Safari");
        expect(example.steps).toHaveLength(3);
        expect(example.steps.join(" ")).toMatch(/Share.*Add to Home Screen.*Fractally.*sign in once, with the same passkey/);
        expect(example.button).toBeUndefined();
        // (Its installed app has storage of its own: it is NOT said to be signed in already.)
        expect(example.steps.join(" ")).not.toMatch(/signed in as you are/);
    });
    it("an iPad, and a browser there that is not Safari, are called what they are", () => {
        expect(of("ios", MAC_SAFARI, false, { maxTouchPoints: 5 }).title).toBe("On this iPad, in Safari");
        expect(of("ios", IPHONE_CHROME).title).toBe("On this iPhone");
    });
    it("Safari on a Mac: File, Add to Dock, and signing in once", () => {
        const example = of("mac-safari", MAC_SAFARI);
        expect(example.steps).toHaveLength(3);
        expect(example.steps.join(" ")).toMatch(/File menu.*Add to Dock.*sign in once/);
        expect(example.button).toBeUndefined();
    });
    it("the browser's own question on a computer: one button, and the steps say what it does", () => {
        const example = of("prompt", CHROME);
        expect(example.button).toBe("Install Fractally");
        expect(example.steps).toHaveLength(3);
        expect(example.steps[0]).toContain(`“${example.button}”`);
        expect(example.steps.join(" ")).toMatch(/window of its own, signed in as you are now/);
    });
    it("the same on Android, drawn as a phone or a tablet; Chrome is named only when it is Chrome", () => {
        const chrome = of("android", ANDROID);
        expect(chrome.title).toBe("On this phone, in Chrome");
        expect(chrome.button).toBe("Install Fractally");
        expect(chrome.steps.join(" ")).toMatch(/Install Fractally.*when Chrome asks.*home screen/);
        expect(of("android", ANDROID_TABLET).title).toBe("On this tablet, in Chrome");
        const other = of("android", SAMSUNG);
        expect(other.title).toBe("On this phone");
        expect(other.steps.join(" ")).toMatch(/when the browser asks/);
    });
    it("Firefox on a computer: NOTHING IS CLAIMED OF FIREFOX (a recent one on Windows may install a site as an app): only that this page cannot start it, what to look for, and then who else can", () => {
        const example = of("cannot", FIREFOX);
        expect(example).toMatchObject({ kind: "plain", title: "This page cannot start the install in Firefox", steps: [] });
        expect(example.button).toBeUndefined();
        expect(example.text).toBe(
            "Firefox gives a page no way to start an install, and this page does not know where your Firefox keeps one. If your Firefox can install a site as an app, it shows that itself: look in the address bar and in the Firefox menu for an entry about installing this site or adding it as an app. Fractally works here as a tab all the same. Safari, Chrome and Edge can install it, and this page shows how in each.",
        );
        // True either way: it never says Firefox cannot, and sends nobody to another browser before saying what to look for.
        expect(`${example.title} ${example.text}`).not.toMatch(/does not install|cannot install|open this address in/i);
        expect(example.text!.indexOf("look in the address bar")).toBeLessThan(example.text!.indexOf("Safari, Chrome and Edge"));
        expect(of("cannot", FIREFOX_WINDOWS).text).toBe(example.text);
    });
    it("Safari on a Mac before 17: said plainly, with the version it needs", () => {
        const example = of("cannot", MAC_SAFARI.replace("Version/18.1", "Version/16.6"));
        expect(example).toMatchObject({ kind: "plain", title: "This Safari cannot install it", steps: [] });
        expect(example.text).toMatch(/from version 17 \(macOS Sonoma\); this is Safari 16\./);
    });
    it("a browser the page does not know: nothing is claimed, and nothing is said to have been offered or not", () => {
        const example = of("unoffered", "Mozilla/5.0 (X11; Linux x86_64) SomethingElse/1.0");
        expect(example).toMatchObject({ kind: "plain", title: "This page does not know this browser", steps: [] });
        expect(example.text).not.toMatch(/may be installed already|has not offered/);
    });

    // A BROWSER THAT HAS NOT OFFERED IS SHOWN ITS OWN MENU: exact where the labels were read, and never a button.
    it("Chrome on a computer: the address bar's icon, then the menu's path in the labels of its version", () => {
        const now = of("menu", CHROME_159);
        expect(now).toMatchObject({ kind: "steps", title: "On this Mac, in Chrome", diagnosed: true });
        expect(now.button).toBeUndefined();
        expect(now.steps[0]).toMatch(/right end of the address bar.*install icon.*⋮ menu at the top right/);
        expect(now.steps[1]).toBe("In the menu choose “Cast, save, and share” (without Cast it says “Save and Share”), then “Install Fractally…”. If the entry says “Install page as app…” instead, that installs it too.");
        expect(now.menu).toEqual({ button: "⋮", path: ["Cast, save, and share", "Install Fractally…"], icon: true });
        // (131 on a Mac wrote them in title case: read in its strings.)
        const then = of("menu", CHROME);
        expect(then.steps[1]).toMatch(/“Cast, Save, and Share”.*“Install Fractally…”.*“Install Page as App…”/);
        expect(of("menu", CHROME_WINDOWS).title).toBe("On this computer, in Chrome");
        expect(of("menu", CHROME_WINDOWS).steps[1]).toMatch(/“Cast, save, and share”/);
    });
    it("the name in Chrome's entry is the one the browser will show: the manifest's, where the page has read it", () => {
        expect(exampleOf("menu", "psinet.example", { userAgent: CHROME_159, standalone: false, maxTouchPoints: 0 }, "Psinet").menu!.path[1]).toBe("Install Psinet…");
        expect(chromeLabels({ major: 159, os: "mac" }, "Psinet")).toMatchObject({ install: "Install Psinet…", question: "Install app?", open: "Open in Psinet" });
    });
    it("Edge: its own menu, Apps, and the entry", () => {
        const example = of("menu", EDGE);
        expect(example.title).toBe("On this computer, in Edge");
        expect(example.steps.join(" ")).toMatch(/··· menu.*“Apps”, then “Install Fractally”/);
        expect(example.menu!.button).toBe("···");
    });
    it("Android: Chrome, Samsung Internet, Firefox, and any other, each by its own menu", () => {
        expect(of("menu", ANDROID)).toMatchObject({ title: "On this phone, in Chrome", diagnosed: true });
        expect(of("menu", ANDROID).steps.join(" ")).toMatch(/⋮ menu.*“Add to Home screen”, then “Install”.*home screen/);
        expect(of("menu", ANDROID_TABLET).title).toBe("On this tablet, in Chrome");
        expect(of("menu", SAMSUNG).steps.join(" ")).toMatch(/≡ menu.*“Add to”, then “Home screen”/);
        expect(of("menu", FIREFOX_ANDROID).title).toBe("On this phone, in Firefox");
        // (Firefox offers no install question of the kind a page can wait for: nothing is worked out about one.)
        expect(of("menu", FIREFOX_ANDROID).diagnosed).toBeUndefined();
        expect(of("menu", EDGE_ANDROID).title).toBe("On this phone, in Edge");
    });
    it("Brave, Opera and a Chromium browser that is not named: no entry is promised by an exact place", () => {
        for (const [ua, more, title] of [[CHROME, { brave: true }, "On this Mac, in Brave"], [OPERA, {}, "On this computer, in Opera"], [CHROME_159, { brands: ["Chromium"] }, "On this Mac, in this browser"]] as const) {
            const example = of("menu", ua, false, more as { brave?: boolean; brands?: string[] });
            expect(example.title).toBe(title);
            expect(example.steps[1]).toMatch(/^Look for “Install Fractally…” or “Install page as app…”/);
        }
    });
    it("installed: said; and a tab it was just installed from is not called the installed app", () => {
        expect(of("installed", CHROME, true)).toMatchObject({ kind: "done", text: "You are using the installed app." });
        expect(of("installed", CHROME, false).text).toMatch(/is installed on this device/);
    });
    it("every way has an example, and one with steps has three", () => {
        for (const way of ALL_WAYS) {
            const example = of(way, way === "cannot" ? FIREFOX : CHROME);
            expect(example.way).toBe(way);
            expect(example.steps.length, way).toBe(example.kind === "steps" ? 3 : 0);
        }
    });
    it("THE STEPS ARE WRITTEN ONCE: no other file of the dock's page says them", () => {
        const here = path.dirname(new URL(import.meta.url).pathname);
        const others = fs.readdirSync(here).filter((name) => /\.(ts|css)$/.test(name) && !/\.test\.ts$/.test(name) && name !== "pwa-core.ts");
        expect(others).toContain("pwa.ts");
        expect(others).toContain("how.ts");
        expect(others).toContain("ways.ts");
        const index = fs.readFileSync(path.join(here, "../index.html"), "utf8");
        for (const [name, text] of [...others.map((name): [string, string] => [name, fs.readFileSync(path.join(here, name), "utf8")]), ["index.html", index] as [string, string]]) {
            // (how.ts draws the entries of the browsers' menus, which carry the same names; a STEP is a sentence.)
            for (const step of ["Tap the Share", "Choose “Add to", "File menu", "sign in once, with", "sign in there once", "when the browser asks", "from your Home Screen", "from the Dock", "save, and share", "Save and Share", "page as app", "then “Install"]) expect(text.includes(step), `${name}: ${step}`).toBe(false);
        }
    });
});

describe("the level: how this device reaches the network", () => {
    const seen = (more: Partial<{ userAgent: string; standalone: boolean; light: string | null }> = {}) => ({ userAgent: CHROME, standalone: false, light: null, ...more });
    it("a tab of a browser, the installed app, and the program by its own word", () => {
        expect(levelOf(seen())).toBe("web");
        expect(levelOf(seen({ standalone: true }))).toBe("installed");
        expect(levelOf(seen({ userAgent: `${MAC_SAFARI} psibrowser/0.1.0 (light)` }))).toBe("light");
        expect(levelOf(seen({ userAgent: `${MAC_SAFARI} psibrowser/0.1.0 (full)` }))).toBe("full");
        // (Its word counts over the display mode: the program's window may look like an installed app.)
        expect(levelOf(seen({ userAgent: `${MAC_SAFARI} psibrowser/1.2 (full)`, standalone: true }))).toBe("full");
    });
    it("light mode is also known by the mark on a reply; another value of the header is nobody's mark", () => {
        expect(levelOf(seen({ light: "verified" }))).toBe("light");
        expect(levelOf(seen({ light: "unverified" }))).toBe("light");
        expect(levelOf(seen({ light: "yes" }))).toBe("web");
    });
    it("a name that only looks like the program's is not its word", () => {
        expect(levelOf(seen({ userAgent: `${CHROME} notpsibrowser/1 (full)` }))).toBe("web");
        expect(levelOf(seen({ userAgent: `${CHROME} psibrowser/1 (turbo)` }))).toBe("web");
    });
    it("the ladder goes web, installed, light, full", () => {
        expect(LEVELS).toEqual(["web", "installed", "light", "full"]);
        expect(nextLevel("web")).toBe("installed");
        expect(nextLevel("light")).toBe("full");
        expect(nextLevel("full")).toBeUndefined();
    });
    it("the names: Web, Installed (PWA), and the desktop app by its mode; the app's full mode is the Full Validator", () => {
        expect(LEVELS.map((level) => levelName(level, dev(IPHONE, { maxTouchPoints: 5 })))).toEqual(["Web", "Installed to Home Screen", "Desktop app, Light", "Desktop app, Full Validator"]);
    });
});

describe("the one offer of a better way: where it is", () => {
    const at = (level: Level, width: "narrow" | "wide", who: string | null = "alice") => improveAt({ level, width, who });
    it("in a tab of a browser: the bar's item on a wide window, the panel's first row on a narrow one", () => {
        expect(at("web", "wide")).toBe("bar");
        expect(at("web", "narrow")).toBe("row");
    });
    it("NOWHERE in the installed app or the desktop app, at any width", () => {
        for (const level of ["installed", "light", "full"] as const) for (const width of ["wide", "narrow"] as const) expect(at(level, width), `${level} ${width}`).toBeUndefined();
    });
    it("to nobody: the bar of somebody signed out has the network and Sign in", () => {
        expect(at("web", "wide", null)).toBeUndefined();
        expect(at("web", "narrow", null)).toBeUndefined();
    });
    it("its words, and where its second card's press leads", () => {
        expect(IMPROVE).toBe("Improve your experience");
        expect(WAYS_BUILD).toBe("/ways.html#way-build");
    });
    it("the press to how the desktop app is built: on a computer only", () => {
        expect(onComputer({ width: "wide", userAgent: CHROME, maxTouchPoints: 0 })).toBe(true);
        expect(onComputer({ width: "wide", userAgent: FIREFOX, maxTouchPoints: 0 })).toBe(true);
        expect(onComputer({ width: "narrow", userAgent: CHROME, maxTouchPoints: 0 })).toBe(false);
        expect(onComputer({ width: "wide", userAgent: ANDROID_TABLET, maxTouchPoints: 5 })).toBe(false);
        expect(onComputer({ width: "wide", userAgent: MAC_SAFARI, maxTouchPoints: 5 })).toBe(false);
        expect(onComputer({ width: "narrow", userAgent: IPHONE, maxTouchPoints: 5 })).toBe(false);
    });
});

describe("the bar's item never touches what the bar holds", () => {
    const item = { full: 190, glyph: 32 };
    it("at the centre with its words when that is clear", () => {
        expect(fitBar({ width: 1280, leftEnd: 300, rightStart: 1100 }, item)).toEqual({ mode: "full", left: 545 });
    });
    it("the words go and the glyph stays at the centre when the words would touch", () => {
        // (701 wide: the centre is 350.5; the left part ends at 250, so the words, 255.5 to 445.5, would be 5.5 from it.)
        expect(fitBar({ width: 701, leftEnd: 250, rightStart: 560 }, item)).toEqual({ mode: "glyph", left: 335 });
        expect(fitBar({ width: 701, leftEnd: 200, rightStart: 440 }, item)).toEqual({ mode: "glyph", left: 335 });
    });
    it("beside the centre when the centre is taken, and nothing when there is no room", () => {
        expect(fitBar({ width: 701, leftEnd: 380, rightStart: 560 }, item)).toEqual({ mode: "glyph", left: 392 });
        expect(fitBar({ width: 701, leftEnd: 100, rightStart: 340 }, item)).toEqual({ mode: "glyph", left: 296 });
        expect(fitBar({ width: 701, leftEnd: 500, rightStart: 540 }, item)).toBeUndefined();
    });
    it("whatever the bar holds, the item is clear of both parts by the gap", () => {
        for (let width = 701; width <= 1400; width += 37)
            for (let leftEnd = 60; leftEnd < width; leftEnd += 41)
                for (let rightStart = leftEnd; rightStart <= width; rightStart += 43) {
                    const fit = fitBar({ width, leftEnd, rightStart }, item);
                    if (!fit) {
                        expect(rightStart - leftEnd - 2 * BAR_GAP, `${width} ${leftEnd} ${rightStart}`).toBeLessThan(item.glyph);
                        continue;
                    }
                    expect(fit.left, `${width} ${leftEnd} ${rightStart}`).toBeGreaterThanOrEqual(leftEnd + BAR_GAP);
                    expect(fit.left + item[fit.mode], `${width} ${leftEnd} ${rightStart}`).toBeLessThanOrEqual(rightStart - BAR_GAP);
                }
    });
});

describe("where the installed app starts", () => {
    const launch = { standalone: true, first: true, path: "/", search: "", hash: "", last: "/@forum/c/bitcoin-discussion" };
    it("where it was put away", () => expect(resumeAt(launch)).toBe("/@forum/c/bitcoin-discussion"));
    it("only the installed app, only at its start address, only at the launch", () => {
        expect(resumeAt({ ...launch, standalone: false })).toBeUndefined();
        expect(resumeAt({ ...launch, first: false })).toBeUndefined();
        expect(resumeAt({ ...launch, path: "/@tokens/" })).toBeUndefined();
        expect(resumeAt({ ...launch, search: "?welcome=alice&invite=1z" })).toBeUndefined();
        expect(resumeAt({ ...launch, hash: "#x" })).toBeUndefined();
    });
    it("only to an address of an app in the dock", () => {
        for (const last of [null, "", "/", "//evil.example/", "https://evil.example/", "/@Forum/", "/sign-in.html", "/@forum", `/@forum/${"x".repeat(3000)}`]) expect(resumeAt({ ...launch, last }), String(last)).toBeUndefined();
    });
    it("the dock's own page is not kept: the app then starts there", () => {
        expect(lastOf("/", undefined)).toBeNull();
        expect(lastOf("/?welcome=alice", undefined)).toBeNull();
        expect(lastOf("/@vserver/#get", "vserver")).toBe("/@vserver/#get");
    });
    it("an address of an account that is not an app in front is not kept (the dock framed nothing for it)", () => {
        // (`/@alice/some/page`: the person's own account's site. The dock shows a line and a link; no app is in front.)
        expect(lastOf("/@alice/some/page?x=1", undefined)).toBeNull();
        // (Nor an address that is not the app in front's own, whatever it names.)
        expect(lastOf("/@alice/some/page?x=1", "tokens")).toBeNull();
        expect(lastOf("/@tokens-evil/x", "tokens")).toBeNull();
        expect(lastOf("/@tokens/send", "tokens")).toBe("/@tokens/send");
    });
});

describe("when a new build takes over", () => {
    const young = { sinceStart: 800, touched: false, search: "", busy: false };
    it("at once while the launch is young and nobody has touched anything", () => expect(takesOverNow(young)).toBe(true));
    it("not under somebody's hands, not later, not over an address read once, not over a question", () => {
        expect(takesOverNow({ ...young, touched: true })).toBe(false);
        expect(takesOverNow({ ...young, sinceStart: APPLY_WINDOW_MS + 1 })).toBe(false);
        expect(takesOverNow({ ...young, search: "?welcome=alice&invite=1z" })).toBe(false);
        expect(takesOverNow({ ...young, busy: true })).toBe(false);
    });
});

// AN APP'S NAME IS WHAT THE TREE'S SHARED RULE SAYS (gofractally/psibase#2845; packages/shared-ui/lib/account-form.ts
// `appNamePattern`): 1 to 24 characters, a letter first, single hyphens only between letters and digits.
describe("where the installed app starts: the app of the address, by the tree's shared rule (#2845)", () => {
    const launch = { standalone: true, first: true, path: "/", search: "", hash: "" };
    const longest = "abcdefghijklmnopqrstuvwx";
    it("what is no app's name was kept, and started at, as an app's address: a digit first, a hyphen at its end, two together, more than 24 characters", () => {
        for (const not of ["4you", "tokens-", "to--kens", `${longest}y`]) {
            expect(lastOf(`/@${not}/send`, not), not).toBeNull();
            expect(resumeAt({ ...launch, last: `/@${not}/send` }), not).toBeUndefined();
        }
        // (An address that names no app is not started at, as before. An app of the longest name is one.)
        expect(resumeAt({ ...launch, last: "/@/send" })).toBeUndefined();
        expect(lastOf(`/@${longest}/send`, longest)).toBe(`/@${longest}/send`);
        expect(resumeAt({ ...launch, last: `/@${longest}/send` })).toBe(`/@${longest}/send`);
    });
});
