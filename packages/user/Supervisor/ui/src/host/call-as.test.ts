// @vitest-environment node
// A call made as a named account is made by that account's host or not at
// all (call-as.ts).
import { describe, expect, it } from "vitest";

import { isClientPluginRequest } from "@psibase/common-lib/messaging";

import { refusedAs } from "./call-as";

describe("a call made as a named account", () => {
    it("is made when the host runs as that account, and as nobody for nobody", () => {
        expect(refusedAs("alice", "alice")).toBeUndefined();
        expect(refusedAs("", "")).toBeUndefined();
    });
    it("is refused when the host runs as anybody else, and says as whom", () => {
        expect(refusedAs("alice", "bob")).toBe("this app is entered as bob, not as alice: nothing was done");
        expect(refusedAs("alice", "")).toBe("this app is entered as nobody, not as alice: nothing was done");
        expect(refusedAs("", "bob")).toBe("this app is entered as bob, not as nobody: nothing was done");
        // A name is the whole name.
        expect(refusedAs("alice", "alice2")).toBeDefined();
        expect(refusedAs("Alice", "alice")).toBeDefined();
    });
    it("without a name is made as before", () => {
        expect(refusedAs(undefined, "bob")).toBeUndefined();
        expect(refusedAs(undefined, "")).toBeUndefined();
    });
    it("the name is text or absent: a request that carries anything else is not a request", () => {
        const call = { type: "CLIENT_PLUGIN_REQUEST", channel: "c", action: "call", id: 1, method: "credit", args: "{}" };
        expect(isClientPluginRequest(call)).toBe(true);
        expect(isClientPluginRequest({ ...call, as: "alice" })).toBe(true);
        expect(isClientPluginRequest({ ...call, as: "" })).toBe(true);
        for (const as of [null, 7, ["alice"], { toString: () => "alice" }]) expect(isClientPluginRequest({ ...call, as })).toBe(false);
    });
});
