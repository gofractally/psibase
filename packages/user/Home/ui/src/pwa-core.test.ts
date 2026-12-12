import fs from "node:fs";
import path from "node:path";
import { describe, expect, it } from "vitest";

import { APPLY_WINDOW_MS, BAR_GAP, IMPROVE, LEVELS, LEVEL_NAMES, type Level, type Way, WAYS_BUILD, canInstall, exampleOf, fitBar, improveAt, isIos, lastOf, levelOf, nextLevel, onComputer, resumeAt, takesOverNow, wayOf } from "./pwa-core";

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
const dev = (userAgent: string, more: Partial<{ maxTouchPoints: number; standalone: boolean; canPrompt: boolean }> = {}) => ({ userAgent, maxTouchPoints: 0, standalone: false, canPrompt: false, ...more });
const ALL_WAYS: Way[] = ["installed", "prompt", "android", "ios", "mac-safari", "cannot", "unoffered"];

describe("how this browser installs a site: the browser's own words first, the user agent only for which example", () => {
    // THE MATRIX: a user agent, what the browser itself said, and the way.
    const matrix: [string, string, Parameters<typeof dev>[1], Way][] = [
        ["an iPhone, in the installed app, whatever else is true", IPHONE, { standalone: true, canPrompt: true }, "installed"],
        ["Chrome on a computer that offered its question", CHROME, { canPrompt: true }, "prompt"],
        ["Edge on a computer that offered its question", EDGE, { canPrompt: true }, "prompt"],
        ["Chrome on a computer that has not offered", CHROME, {}, "unoffered"],
        ["Chrome on Android that offered its question", ANDROID, { canPrompt: true }, "android"],
        ["another maker's browser on Android that offered", SAMSUNG, { canPrompt: true }, "android"],
        ["Chrome on Android that has not offered: nothing is claimed", ANDROID, {}, "unoffered"],
        ["Safari on an iPhone", IPHONE, { maxTouchPoints: 5 }, "ios"],
        ["Chrome on an iPhone (the same Share sheet)", IPHONE_CHROME, { maxTouchPoints: 5 }, "ios"],
        ["an iPad that says it is a Mac", MAC_SAFARI, { maxTouchPoints: 5 }, "ios"],
        ["Safari on a Mac from 17", MAC_SAFARI, {}, "mac-safari"],
        ["Safari on a Mac before 17 (no Add to Dock)", MAC_SAFARI.replace("Version/18.1", "Version/16.6"), {}, "unoffered"],
        ["Firefox on a Mac", FIREFOX, {}, "cannot"],
        ["Firefox on Windows", FIREFOX_WINDOWS, {}, "cannot"],
        ["Firefox on Android (it has a menu entry of its own: not said to be unable)", FIREFOX_ANDROID, {}, "unoffered"],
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
        expect(ALL_WAYS.filter(canInstall)).toEqual(["prompt", "android", "ios", "mac-safari"]);
    });
});

describe("the example of how to install", () => {
    const of = (way: Way, ua: string, standalone = false) => exampleOf(way, "Fractally", { userAgent: ua, standalone });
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
        expect(of("ios", MAC_SAFARI).title).toBe("On this iPad, in Safari");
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
        expect(chrome.steps.join(" ")).toMatch(/Install app.*when Chrome asks.*home screen/);
        expect(of("android", ANDROID_TABLET).title).toBe("On this tablet, in Chrome");
        const other = of("android", SAMSUNG);
        expect(other.title).toBe("On this phone");
        expect(other.steps.join(" ")).toMatch(/when the browser asks/);
    });
    it("Firefox on a computer: said plainly, nothing to press, and where it can be done", () => {
        const example = of("cannot", FIREFOX);
        expect(example).toMatchObject({ kind: "plain", title: "This browser cannot install it", steps: [] });
        expect(example.button).toBeUndefined();
        expect(example.text).toMatch(/Firefox on a computer does not install.*works here as a tab.*Safari, Chrome or Edge/);
    });
    it("not offered: nothing is claimed either way", () => {
        const example = of("unoffered", CHROME);
        expect(example).toMatchObject({ kind: "plain", title: "This browser has not offered to install it", steps: [] });
        expect(example.text).toMatch(/may be installed already.*may not allow it here.*browser’s menu/);
    });
    it("installed: said; and a tab it was just installed from is not called the installed app", () => {
        expect(of("installed", CHROME, true)).toMatchObject({ kind: "done", text: "You are using the installed app." });
        expect(of("installed", CHROME, false).text).toMatch(/is installed on this device/);
    });
    it("every way has an example, and one with steps has three", () => {
        for (const way of ALL_WAYS) {
            const example = of(way, CHROME);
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
            for (const step of ["Tap the Share", "Choose “Add to", "File menu", "sign in once, with", "sign in there once", "when the browser asks", "from your Home Screen", "from the Dock"]) expect(text.includes(step), `${name}: ${step}`).toBe(false);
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
        expect(LEVEL_NAMES).toEqual({ web: "Web", installed: "Installed (PWA)", light: "Desktop app, Light", full: "Desktop app, Full Validator" });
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
        expect(lastOf("/")).toBeNull();
        expect(lastOf("/?welcome=alice")).toBeNull();
        expect(lastOf("/@vserver/#get")).toBe("/@vserver/#get");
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
