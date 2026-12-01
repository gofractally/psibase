import { describe, expect, it } from "vitest";

import { nameFromHandle, nameShapeProblem } from "./signup";

describe("the username proposed from a provider's handle", () => {
    it("is the handle in lowercase", () => {
        expect(nameFromHandle("OctoCat99")).toBe("octocat99");
    });
    it("drops what a username cannot have, and anything before its first letter", () => {
        expect(nameFromHandle("9-Lives_Cat.x")).toBe("livescatx");
        expect(nameFromHandle("--42")).toBe("");
    });
    it("is filled in even when it does not fit, so that it can be adjusted", () => {
        expect(nameFromHandle("bob")).toBe("bob");
        expect(nameFromHandle("a-very-long-handle")).toBe("a-very-long-handle");
    });
});

describe("the rule for a username, said plainly", () => {
    it("says how many characters are missing or too many", () => {
        expect(nameShapeProblem("bob")).toBe("A username is 8 to 10 characters: 5 more needed.");
        expect(nameShapeProblem("a-very-long-handle")).toBe("A username is 8 to 10 characters: 8 too many.");
    });
    it("says what else is wrong", () => {
        expect(nameShapeProblem("9livescat")).toBe("A username starts with a letter.");
        expect(nameShapeProblem("lives_cat")).toBe("Use lowercase letters, digits and hyphens.");
        expect(nameShapeProblem("livescat-")).toBe("A username cannot end with a hyphen.");
    });
    it("has nothing to say about a name that fits", () => {
        expect(nameShapeProblem("octocat99")).toBeUndefined();
        expect(nameShapeProblem("live-cats1")).toBeUndefined();
    });
});
