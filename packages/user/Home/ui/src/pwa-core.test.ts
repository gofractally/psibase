import { describe, expect, it } from "vitest";

import { APPLY_WINDOW_MS, LATER_MS, LEVELS, cardDue, isIos, levelOf, levelRow, nextLevel, waysAt, lastOf, pitchOf, readKept, resumeAt, stepsOf, takesOverNow, wayOf } from "./pwa-core";

const IPHONE = "Mozilla/5.0 (iPhone; CPU iPhone OS 18_1 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.1 Mobile/15E148 Safari/604.1";
const IPAD = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.1 Safari/605.1.15";
const CHROME = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";
const FIREFOX = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10.15; rv:133.0) Gecko/20100101 Firefox/133.0";
const dev = (userAgent: string, more: Partial<{ maxTouchPoints: number; standalone: boolean; canPrompt: boolean }> = {}) => ({ userAgent, maxTouchPoints: 0, standalone: false, canPrompt: false, ...more });

describe("how this browser installs a site", () => {
    it("the installed app is installed, whatever else is true", () => expect(wayOf(dev(IPHONE, { standalone: true, canPrompt: true }))).toBe("installed"));
    it("a browser that offered its own question is asked it", () => expect(wayOf(dev(CHROME, { canPrompt: true }))).toBe("prompt"));
    it("a Chromium that has not offered (installed already, or not installable) is offered nothing", () => expect(wayOf(dev(CHROME))).toBe("none"));
    it("an iPhone, and an iPad that says it is a Mac, are told the steps", () => {
        expect(wayOf(dev(IPHONE, { maxTouchPoints: 5 }))).toBe("ios");
        expect(isIos({ userAgent: IPAD, maxTouchPoints: 5 })).toBe(true);
        expect(wayOf(dev(IPAD, { maxTouchPoints: 5 }))).toBe("ios");
    });
    it("Safari on a Mac from 17 has Add to Dock; Firefox has nothing", () => {
        expect(wayOf(dev(IPAD))).toBe("mac-safari");
        expect(wayOf(dev(IPAD.replace("Version/18.1", "Version/16.6")))).toBe("none");
        expect(wayOf(dev(FIREFOX))).toBe("none");
    });
    it("the steps name the network, and say that the installed app is signed in to once more", () => {
        expect(stepsOf("ios", "Fractally").join(" ")).toMatch(/Share.*Add to Home Screen.*Fractally.*sign in there once more/);
        expect(stepsOf("prompt", "x")).toEqual([]);
    });
});

describe("the invitation to install", () => {
    const at = { who: "alice", active: undefined, offline: false, welcomed: false };
    const NOW = 1_800_000_000_000;
    it("not installed: it is on the landing page of somebody signed in, wherever the dock can install or tell how", () => {
        expect(cardDue(at, "prompt", {}, NOW)).toBe(true);
        expect(cardDue(at, "ios", {}, NOW)).toBe(true);
        expect(cardDue(at, "mac-safari", {}, NOW)).toBe(true);
    });
    it("installed: never, whatever else is true", () => {
        expect(cardDue(at, "installed", {}, NOW)).toBe(false);
        expect(cardDue({ ...at, welcomed: true }, "installed", {}, NOW)).toBe(false);
        expect(pitchOf("installed", "Fractally", { kept: true })).toEqual({ headline: "", benefits: [], steps: [], after: "" });
    });
    it("nothing is offered where nothing can be installed, to nobody, behind an app, or with no network", () => {
        expect(cardDue(at, "none", {}, NOW)).toBe(false);
        expect(cardDue({ ...at, who: null }, "prompt", {}, NOW)).toBe(false);
        expect(cardDue({ ...at, active: "forum" }, "prompt", {}, NOW)).toBe(false);
        expect(cardDue({ ...at, offline: true }, "prompt", {}, NOW)).toBe(false);
    });
    it("dismissed: Not now keeps it away for 14 days on this device, and no longer", () => {
        expect(LATER_MS).toBe(14 * 24 * 60 * 60 * 1000);
        expect(cardDue(at, "prompt", { later: NOW }, NOW)).toBe(false);
        expect(cardDue(at, "prompt", { later: NOW - LATER_MS + 1 }, NOW)).toBe(false);
        expect(cardDue(at, "prompt", { later: NOW - LATER_MS }, NOW)).toBe(true);
        expect(cardDue(at, "ios", { later: NOW - 1000 }, NOW)).toBe(false);
    });
    it("a clock that was set back does not keep it away for longer", () => expect(cardDue(at, "prompt", { later: NOW + 1000 }, NOW)).toBe(true));
    it("the landing page a welcome ends at shows it once more, dismissed or not", () => expect(cardDue({ ...at, welcomed: true }, "prompt", { later: NOW }, NOW)).toBe(true));
    it("what is kept is read whatever is stored there", () => {
        expect(readKept(null)).toEqual({});
        expect(readKept("{")).toEqual({});
        expect(readKept('{"later":"yesterday"}')).toEqual({});
        expect(readKept('{"later":-5}')).toEqual({});
        expect(readKept('{"hinted":true}')).toEqual({});
        expect(readKept('{"later":1800000000000,"x":1}')).toEqual({ later: 1_800_000_000_000 });
    });
});

describe("what the invitation says", () => {
    const text = (way: Parameters<typeof pitchOf>[0], kept: boolean) => {
        const pitch = pitchOf(way, "Fractally", { kept });
        return [pitch.headline, ...pitch.benefits.map((line) => `${line.title}. ${line.text}`)].join(" ");
    };
    it("where the browser has its own question: one button that installs, no steps, three or four reasons", () => {
        const pitch = pitchOf("prompt", "Fractally", { kept: true });
        expect(pitch.headline).toBe("Install Fractally as an app");
        expect(pitch.install).toBe("Install Fractally");
        expect(pitch.steps).toEqual([]);
        expect(pitch.benefits.map((line) => line.glyph)).toEqual(["window", "bolt", "key", "renew"]);
        expect(text("prompt", true)).toMatch(/window of its own.*Every app you add opens inside it.*Already signed in.*same passkey/);
    });
    it("an iPhone: the steps of the Share sheet and no button that could not install", () => {
        const pitch = pitchOf("ios", "Fractally", { kept: true });
        expect(pitch.headline).toBe("Put Fractally on your Home Screen");
        expect(pitch.install).toBeUndefined();
        expect(pitch.steps.join(" ")).toMatch(/Share.*Add to Home Screen/);
        // (Its installed app has storage of its own: it is NOT said to be signed in already.)
        expect(text("ios", true)).toMatch(/Sign in there once with the same passkey/);
        expect(text("ios", true)).not.toMatch(/Already signed in/);
    });
    it("Safari on a Mac: Add to Dock", () => {
        const pitch = pitchOf("mac-safari", "Fractally", { kept: true });
        expect(pitch.headline).toBe("Put Fractally in your Dock");
        expect(pitch.steps.join(" ")).toMatch(/File menu.*Add to Dock/);
    });
    it("a build whose worker keeps nothing does not say it starts at once or updates itself", () => {
        expect(text("prompt", true)).toMatch(/Starts at once/);
        expect(text("prompt", true)).toMatch(/keeps itself up to date/);
        expect(text("prompt", false)).not.toMatch(/Starts at once|up to date/);
        expect(pitchOf("prompt", "Fractally", { kept: false }).benefits).toHaveLength(3);
    });
});

describe("the level: how this device reaches the network", () => {
    const seen = (more: Partial<{ userAgent: string; standalone: boolean; light: string | null }> = {}) => ({ userAgent: CHROME, standalone: false, light: null, ...more });
    it("a tab of a browser, the installed app, and the program by its own word", () => {
        expect(levelOf(seen())).toBe("web");
        expect(levelOf(seen({ standalone: true }))).toBe("installed");
        expect(levelOf(seen({ userAgent: `${IPAD} psibrowser/0.1.0 (light)` }))).toBe("light");
        expect(levelOf(seen({ userAgent: `${IPAD} psibrowser/0.1.0 (full)` }))).toBe("full");
        // (Its word counts over the display mode: the program's window may look like an installed app.)
        expect(levelOf(seen({ userAgent: `${IPAD} psibrowser/1.2 (full)`, standalone: true }))).toBe("full");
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
});

describe("the row of the network's panel", () => {
    it("web, where the browser offers: the gain, ONE primary press that installs, and the other ways", () => {
        const row = levelRow("web", "Fractally", "prompt", { kept: true });
        expect(row.title).toBe("You are using Fractally in a browser tab");
        expect(row.mark).toBe(false);
        expect(row.line).toMatch(/window of its own and starts at once/);
        expect(row.install).toEqual({ act: "install", label: "Install the app" });
        expect(row.link).toEqual({ label: "Other ways", href: "/ways.html" });
    });
    it("web, dismissed card or not: the row knows nothing of Not now, and still offers to install", () => {
        // (The card's 14 days are `cardDue`'s; nothing of what is kept is given to the row.)
        const NOW = 1_800_000_000_000;
        expect(cardDue({ who: "alice", active: undefined, offline: false, welcomed: false }, "prompt", { later: NOW }, NOW)).toBe(false);
        expect(levelRow("web", "Fractally", "prompt", { kept: true }).install?.act).toBe("install");
        expect(pitchOf("prompt", "Fractally", { kept: true }).after).toBe("You can install any time from the network menu.");
    });
    it("web, an iPhone and Safari on a Mac: the same press shows the steps", () => {
        const ios = levelRow("web", "Fractally", "ios", { kept: true });
        expect(ios.install).toEqual({ act: "how", label: "Install the app" });
        expect(ios.steps.join(" ")).toMatch(/Share.*Add to Home Screen/);
        expect(levelRow("web", "Fractally", "mac-safari", { kept: true }).steps.join(" ")).toMatch(/Add to Dock/);
    });
    it("web, where nothing can be installed: said, with no press that could do nothing", () => {
        const row = levelRow("web", "Fractally", "none", { kept: true });
        expect(row.install).toBeUndefined();
        expect(row.line).toBe("This browser has not offered to install it here.");
        expect(row.link?.href).toBe("/ways.html");
    });
    it("web, a build whose worker keeps nothing does not say it starts at once", () => expect(levelRow("web", "Fractally", "prompt", { kept: false }).line).not.toMatch(/at once/));
    it("installed: a check mark, and the next step in one calm line with a link, no press", () => {
        const row = levelRow("installed", "Fractally", "installed", { kept: true });
        expect(row.title).toBe("Installed app");
        expect(row.mark).toBe(true);
        expect(row.install).toBeUndefined();
        expect(row.line).toMatch(/^Next: the desktop app/);
        expect(row.link).toEqual({ label: "The desktop app", href: "/ways.html#way-app" });
    });
    it("the light app: a quiet link to the full node, nothing more", () => {
        const row = levelRow("light", "Fractally", "none", { kept: false });
        expect(row.title).toMatch(/^Light app/);
        expect(row.install).toBeUndefined();
        expect(row.line).toBeUndefined();
        expect(row.link).toEqual({ label: "Full node: private, and fast queries", href: "/ways.html#way-full" });
    });
    it("the full node: where it is, and nothing is offered", () => {
        const row = levelRow("full", "Fractally", "none", { kept: false });
        expect(row.title).toMatch(/^Full node/);
        expect(row.install ?? row.link ?? row.line).toBeUndefined();
    });
    it("the chooser page's parts", () => {
        expect(waysAt()).toBe("/ways.html");
        expect(waysAt("full")).toBe("/ways.html#way-full");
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
