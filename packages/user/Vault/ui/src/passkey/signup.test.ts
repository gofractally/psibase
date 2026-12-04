// What the vault's page accepts from a sign-up service and reads of its
// answer (signup.ts; gofractally/psibase#2390).
import { describe, expect, it } from "vitest";

import { MAX_SAID, finaliseAddress, isTicket, loginData, readLine, sanitiseSaid } from "./signup";

const ROOT = "net.example:8080";

describe("the one address the page may tell", () => {
    it("is the sign-up service's finalise address on this network, and nothing else", () => {
        expect(finaliseAddress("https://x-signup.net.example:8080/finalise", ROOT, "https:")).toBe("https://x-signup.net.example:8080/finalise");
        for (const other of [
            null,
            "",
            "https://x-signup.net.example:8080/finalise?x=1",
            "https://x-signup.net.example:8080/finalise#x",
            "https://x-signup.net.example:8080/other",
            "https://x-signup.net.example/finalise",
            "http://x-signup.net.example:8080/finalise",
            "https://tokens.net.example:8080/finalise",
            "https://x-signup.net.example:8080.evil.test/finalise",
            "https://user@x-signup.net.example:8080/finalise",
            "https://evil.test/finalise",
            "javascript:alert(1)",
        ])
            expect(finaliseAddress(other, ROOT, "https:")).toBeUndefined();
    });
    it("takes a ticket only of the service's alphabet and length", () => {
        expect(isTicket("A".repeat(43))).toBe(true);
        expect(isTicket("short")).toBe(false);
        expect(isTicket("A".repeat(42) + "/")).toBe(false);
        expect(isTicket("A".repeat(129))).toBe(false);
        expect(isTicket(null)).toBe(false);
    });
});

describe("a line another host gave for the visitor", () => {
    it("is one line of plain text, cut to its length", () => {
        expect(sanitiseSaid("  Your account\n is being\tcreated \r\n")).toBe("Your account is being created");
        expect(sanitiseSaid("x".repeat(500)).length).toBe(MAX_SAID);
        expect(sanitiseSaid(undefined)).toBe("");
        expect(sanitiseSaid({ toString: () => "x" })).toBe("");
    });
    it("loses the characters that hide or reorder what is around it", () => {
        expect(sanitiseSaid("safe\u202eevil\u200b\u2066!")).toBe("safe evil !");
        expect(sanitiseSaid("a\u0000b\u007fc")).toBe("a b c");
    });
    it("keeps markup as the text it is (the page sets it as text)", () => {
        expect(sanitiseSaid('<a href="https://evil.test">Sign in</a>')).toBe('<a href="https://evil.test">Sign in</a>');
    });
});

describe("a line of the answer", () => {
    it("created, for the name that was asked", () => {
        expect(readLine('{"created":true,"account":"alice-name"}', "alice-name")).toEqual({ created: true });
        expect(readLine('{"created":true}', "alice-name")).toEqual({ created: true });
        expect(readLine('{"created":true,"account":"mallory1"}', "alice-name")).toEqual({ created: false, code: "refused" });
    });
    it("an error by its code; a code this page does not know is a refusal", () => {
        expect(readLine('{"error":"That name is taken","code":"name-taken"}', "a")).toEqual({ created: false, code: "name-taken" });
        expect(readLine('{"error":"x","code":"something-new"}', "a")).toEqual({ created: false, code: "refused" });
        expect(readLine('{"error":"x","code":"other-browser"}', "a")).toEqual({ created: false, code: "other-browser" });
        expect(readLine('{"error":"x"}', "a")).toEqual({ created: false, code: "refused" });
    });
    it("a status, made safe to show; anything else is not read", () => {
        expect(readLine('{"status":"waiting\\nfor confirmation"}', "a")).toEqual({ status: "waiting for confirmation" });
        expect(readLine("not json", "a")).toBeUndefined();
        expect(readLine("[1]", "a")).toBeUndefined();
        expect(readLine('"created"', "a")).toBeUndefined();
        expect(readLine("null", "a")).toBeUndefined();
    });
});

describe("the sign-in's argument", () => {
    it("is the root host as a record of one string", () => {
        expect(Array.from(loginData("ab"))).toEqual([4, 0, 0, 0, 4, 0, 0, 0, 0x61, 0x62]);
    });
});
