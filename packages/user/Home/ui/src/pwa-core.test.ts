import { describe, expect, it } from "vitest";

import { APPLY_WINDOW_MS, hintDue, isIos, lastOf, readKept, resumeAt, stepsOf, takesOverNow, wayOf } from "./pwa-core";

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

describe("the one hint", () => {
    const at = { who: "alice", active: undefined, welcome: false, busy: false, offline: false };
    it("is due to somebody signed in, at the dock's own page, who was never shown it", () => {
        expect(hintDue(at, "prompt", {})).toBe(true);
        expect(hintDue(at, "ios", {})).toBe(true);
    });
    it("is never shown twice", () => expect(hintDue(at, "prompt", { hinted: true })).toBe(false));
    it("is not shown in the installed app, nor where nothing can be installed", () => {
        expect(hintDue(at, "installed", {})).toBe(false);
        expect(hintDue(at, "none", {})).toBe(false);
        expect(hintDue(at, "mac-safari", {})).toBe(false);
    });
    it("waits for the welcome to be over and for nothing else to be going on", () => {
        expect(hintDue({ ...at, who: null }, "prompt", {})).toBe(false);
        expect(hintDue({ ...at, active: "forum" }, "prompt", {})).toBe(false);
        expect(hintDue({ ...at, welcome: true }, "prompt", {})).toBe(false);
        expect(hintDue({ ...at, busy: true }, "prompt", {})).toBe(false);
        expect(hintDue({ ...at, offline: true }, "prompt", {})).toBe(false);
    });
    it("what is kept is read whatever is stored there", () => {
        expect(readKept(null)).toEqual({});
        expect(readKept("{")).toEqual({});
        expect(readKept('{"hinted":"yes"}')).toEqual({});
        expect(readKept('{"hinted":true,"x":1}')).toEqual({ hinted: true });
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
