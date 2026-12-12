import { describe, expect, it } from "vitest";

import { APPLY_WINDOW_MS, LATER_MS, cardDue, isIos, lastOf, pitchOf, readKept, resumeAt, stepsOf, takesOverNow, wayOf } from "./pwa-core";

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
        expect(pitchOf("installed", "Fractally", { kept: true })).toEqual({ headline: "", benefits: [], steps: [] });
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
