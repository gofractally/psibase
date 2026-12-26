import { describe, expect, it } from "vitest";

import { MAX_REVIEW_CHARS, addedSays, appAddress, categoryName, controlLabel, dateOf, hostOf, pathOf, ratingSays, reviewLength, reviewsSay, routeOf, why } from "./words";

describe("a rating's words", () => {
    it("says the average and the count, and nothing where there is no review", () => {
        expect(ratingSays("4.6", 212)).toBe("4.6 (212)");
        expect(ratingSays("5.0", "1200")).toBe("5.0 (1,200)");
        expect(ratingSays("", 0)).toBe("");
        expect(ratingSays("0.0", 0)).toBe("");
        expect(ratingSays("", 3)).toBe("");
        expect(reviewsSay(1)).toBe("1 review");
        expect(reviewsSay("2400")).toBe("2,400 reviews");
    });
    it("counts a review as the store does: characters, of the text as it is sent", () => {
        expect(MAX_REVIEW_CHARS).toBe(1000);
        expect(reviewLength("")).toBe(0);
        expect(reviewLength("  hi \n")).toBe(2);
        expect(reviewLength("a\r\nb")).toBe(3);
        // One character each, whatever they take to store.
        expect(reviewLength("é👍")).toBe(2);
        expect(reviewLength("👍".repeat(1000))).toBe(1000);
    });
});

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
        // The person's own no, and a question of another app's that still waits: the sentence, without the kind and the id.
        expect(why(new Error("declined: You did not let Chat keep files for you, so it was not added."))).toBe("You did not let Chat keep files for you, so it was not added.");
        expect(why(new Error("needs-user: ipfs add-chat: Chat would keep up to 256 KB in your files. Files asks you before it is added."))).toBe(
            "Chat would keep up to 256 KB in your files. Files asks you before it is added.",
        );
        // Any other kind stays as it came: the chain's word is said as the chain's.
        expect(why(new Error("chain: you have that app already"))).toBe("chain: you have that app already");
    });
});
