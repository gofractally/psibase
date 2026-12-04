// A check made for one user never reads with another account's token (host/frame.ts `tokenFor`).
import { describe, expect, it } from "vitest";

import { tokenFor } from "./frame";

describe("the token a user's work is done with", () => {
    it("is the key store's only while the app is entered as that user", () => {
        expect(tokenFor({ user: "alice", token: "t-alice" }, "alice")).toBe("t-alice");
        expect(tokenFor({ user: "bob", token: "t-bob" }, "alice")).toBeUndefined();
        expect(tokenFor({ user: undefined, token: "t-guest" }, "alice")).toBeUndefined();
        expect(tokenFor({ user: "alice", token: undefined }, "alice")).toBeUndefined();
    });
});
