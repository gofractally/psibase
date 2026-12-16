import { describe, expect, it } from "vitest";

import { joinLink } from "./handed-link";

const forum = { protocol: "https:", host: "forum.net.example:8443" };

describe("the invite link Forum hands out", () => {
    it("is the join page's address in Home, with the secret after #", () => {
        expect(joinLink("/c/cats", "s3cret-AbC_1", forum)).toBe("https://home.net.example:8443/@forum/c/cats/join#s3cret-AbC_1");
    });
    it("is never an address of Forum's own host", () => {
        expect(new URL(joinLink("/c/cats", "s3cret", forum)).host).toBe("home.net.example:8443");
    });
});
