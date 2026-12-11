import { describe, expect, it } from "vitest";

import { addedSays, appAddress, categoryName, controlLabel, dateOf, hostOf, pathOf, routeOf, why } from "./words";

describe("the page's words", () => {
    it("says dates, counts and categories plainly", () => {
        expect(dateOf(1796860800)).toBe("10 Dec 2026");
        expect(addedSays(0, false)).toBe("Added by 0");
        expect(addedSays(1, false)).toBe("Added by 1");
        expect(addedSays("12345", false)).toBe("Added by 12,345");
        expect(addedSays(7, true)).toBe("On every dock");
        expect(categoryName("games")).toBe("Games");
    });

    it("marks only what is not an ordinary account, and never as a warning", () => {
        expect(controlLabel("")).toBe("");
        expect(controlLabel("robot")).toBe("No key");
        expect(controlLabel("lock")).toBe("More than one key");
        expect(controlLabel("other")).toBe("Controlled another way");
    });

    it("reads the address", () => {
        expect(routeOf("/")).toEqual({ app: null });
        expect(routeOf("/app/todo")).toEqual({ app: "todo", terms: false });
        expect(routeOf("/app/todo/")).toEqual({ app: "todo", terms: false });
        expect(routeOf("/app/todo/terms")).toEqual({ app: "todo", terms: true });
        expect(pathOf({ app: "todo", terms: true })).toBe("/app/todo/terms");
        expect(routeOf("/app/To%20Do")).toEqual({ app: null });
        expect(routeOf("/app/a/b")).toEqual({ app: null });
        expect(pathOf({ app: "todo" })).toBe("/app/todo");
        expect(pathOf({ app: null })).toBe("/");
        expect(appAddress("todo", { protocol: "https:", host: "appstore.mynet.localhost:8941" })).toBe("https://todo.mynet.localhost:8941/");
        expect(hostOf("https://GitHub.com/x")).toBe("github.com");
        expect(hostOf("javascript:alert(1)")).toBe("");
    });

    it("turns a failure into a sentence", () => {
        expect(why(new Error("that app is not in the store"))).toBe("that app is not in the store");
        expect(why({ message: "sign in first" })).toBe("sign in first");
        expect(why("")).toBe("That did not work.");
    });
});
