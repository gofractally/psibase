import { describe, expect, it } from "vitest";

import { keepingOf } from "./keeping";

const SAFARI = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.1 Safari/605.1.15";
const CHROME = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";
const CHROME_IOS = "Mozilla/5.0 (iPhone; CPU iPhone OS 18_1 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) CriOS/131.0.0.0 Mobile/15E148 Safari/604.1";
const FIREFOX = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10.15; rv:133.0) Gecko/20100101 Firefox/133.0";

describe("keepingOf", () => {
    it("names Safari only for a tab of Safari", () => {
        expect(keepingOf({ userAgent: SAFARI, standalone: false, persisted: false })).toEqual({ where: "tab", safari: true, persisted: false });
        for (const userAgent of [CHROME, CHROME_IOS, FIREFOX]) expect(keepingOf({ userAgent, standalone: false, persisted: false }).safari).toBe(false);
    });
    it("names no browser in the installed app", () => {
        expect(keepingOf({ userAgent: SAFARI, standalone: true, persisted: false })).toEqual({ where: "installed", safari: false, persisted: false });
    });
    it("passes on what the browser said of keeping", () => {
        expect(keepingOf({ userAgent: CHROME, standalone: false, persisted: true }).persisted).toBe(true);
    });
});
