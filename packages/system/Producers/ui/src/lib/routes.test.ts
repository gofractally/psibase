import { describe, expect, it } from "vitest";

import { type Route, pathOf, routeOf, sectionOf } from "./routes";

const EVERY: [string, Route][] = [
    ["/", { view: "overview" }],
    ["/decisions", { view: "decisions" }],
    ["/decision/12", { view: "decision", id: 12 }],
    ["/propose", { view: "propose" }],
    ["/propose/admit", { view: "propose", kind: "admit" }],
    ["/propose/admit/erin", { view: "propose", kind: "admit", what: "erin" }],
    ["/propose/set", { view: "propose", kind: "set" }],
    ["/propose/limit/calls", { view: "propose", kind: "limit", what: "calls" }],
    ["/propose/unfreeze/spammer", { view: "propose", kind: "unfreeze", what: "spammer" }],
    ["/producers", { view: "producers" }],
    ["/producer/erin", { view: "producer", account: "erin" }],
    ["/node", { view: "node" }],
    ["/node/key", { view: "node", part: "key" }],
    ["/node/leave", { view: "node", part: "leave" }],
    ["/releases", { view: "releases" }],
    ["/release/CDEFGHJKMNPQ", { view: "release", place: "CDEFGHJKMNPQ" }],
    ["/upgrade/5", { view: "upgrade", result: 5 }],
    ["/service/accounts", { view: "service", account: "accounts" }],
    ["/settings", { view: "settings" }],
    ["/repair", { view: "repair" }],
    ["/past", { view: "past" }],
    ["/done", { view: "done" }],
    ["/about", { view: "about" }],
    ["/about/keys", { view: "about", section: "keys" }],
];

describe("an address", () => {
    it("names one view, and the view writes back the same address", () => {
        for (const [path, route] of EVERY) {
            expect(routeOf(path), path).toEqual(route);
            expect(pathOf(route), path).toBe(path);
        }
    });

    it("that names nothing is the overview", () => {
        const none = [
            "/nothing",
            "/decision",
            "/decision/x",
            "/decision/-1",
            "/decision/012",
            "/decision/4294967296",
            "/decision/12/more",
            "/decisions/12",
            "/propose/other",
            "/propose/limit/memory",
            "/propose/most/3",
            "/node/other",
            "/release/cdefghjkmnpq",
            "/release/CDEFGHJKMNP",
            "/release/CDEFGHIJKLMN",
            "/producer/Not%20A%20Name",
            "/about/a/b",
            "/a/b/c/d",
        ];
        for (const path of none) expect(routeOf(path), path).toEqual({ view: "overview" });
    });

    it("of the build plan's three older names shows the same views", () => {
        expect(routeOf("/candidates")).toEqual({ view: "producers" });
        expect(routeOf("/candidate/erin")).toEqual({ view: "producer", account: "erin" });
        expect(routeOf("/register")).toEqual({ view: "node" });
    });

    it("is read the same with or without a slash at its end", () => {
        expect(routeOf("/decision/12/")).toEqual({ view: "decision", id: 12 });
        expect(routeOf("")).toEqual({ view: "overview" });
    });
});

describe("the row of links", () => {
    it("marks the entry a view belongs under", () => {
        expect(sectionOf({ view: "decision", id: 3 })).toBe("decisions");
        expect(sectionOf({ view: "propose" })).toBe("decisions");
        expect(sectionOf({ view: "node", part: "key" })).toBe("producers");
        expect(sectionOf({ view: "producer", account: "erin" })).toBe("producers");
        expect(sectionOf({ view: "upgrade", result: 5 })).toBe("releases");
        expect(sectionOf({ view: "service", account: "accounts" })).toBe("releases");
        expect(sectionOf({ view: "settings" })).toBe("settings");
    });
});
