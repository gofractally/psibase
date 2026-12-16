import { afterEach, describe, expect, it, vi } from "vitest";
import { connectRoles, roles } from "./roles-hooks";
import { COULD_NOT_ASK } from "./roles-core";

/** The accounts service's answer through the dock's host, and what was asked of it. */
const node = (reply: () => Response) => {
    const asked: string[] = [];
    vi.stubGlobal("fetch", async (at: string) => (asked.push(at), reply()));
    return asked;
};
const json = (body: unknown, status = 200) => new Response(JSON.stringify(body), { status, headers: { "Content-Type": "application/json" } });
const noPlugin = () => Promise.reject(new Error("no supervisor yet"));

describe("which service is an account's own (roles-hooks authServiceOf): could not ask is not an answer", () => {
    afterEach(() => vi.unstubAllGlobals());
    it("BEFORE IT IS KNOWN WHO IS SIGNED IN nothing is sent, and the question FAILS: it does not answer 'none'", async () => {
        const asked = node(() => json({ data: { getAccount: { authService: "auth-sig" } } }));
        connectRoles(noPlugin, () => undefined);
        await expect(roles.authServiceOf("alice")).rejects.toThrow(COULD_NOT_ASK);
        // (Nor for a visitor.)
        connectRoles(noPlugin, () => null);
        await expect(roles.authServiceOf("alice")).rejects.toThrow(COULD_NOT_ASK);
        expect(asked).toEqual([]);
    });
    it("ONCE THE PERSON IS KNOWN it is asked through the dock's own host, and the answer is the service", async () => {
        const asked = node(() => json({ data: { getAccount: { authService: "auth-sig" } } }));
        connectRoles(noPlugin, () => "alice");
        expect(await roles.authServiceOf("alice")).toBe("auth-sig");
        expect(asked).toEqual(["/proxy/accounts/graphql"]);
    });
    it("ANSWERED, AND THERE IS NONE (no such account): undefined, an answer", async () => {
        node(() => json({ data: { getAccount: null } }));
        connectRoles(noPlugin, () => "alice");
        expect(await roles.authServiceOf("ghost")).toBeUndefined();
    });
    it("THE NODE REFUSED, or said nothing readable: the question fails; it is not 'none'", async () => {
        connectRoles(noPlugin, () => "alice");
        node(() => json({ error: "busy" }, 503));
        await expect(roles.authServiceOf("alice")).rejects.toThrow(COULD_NOT_ASK);
        node(() => json({ errors: [{ message: "no" }] }));
        await expect(roles.authServiceOf("alice")).rejects.toThrow(COULD_NOT_ASK);
    });
});

describe("the accounts an account may act as (roles-hooks rolesOf): only a list is an answer", () => {
    it("the registry's list is the answer, and an empty list is an answer of none", async () => {
        connectRoles(async () => [{ account: "union", auth_service: "auth-multi", level: "approve" }], () => "alice");
        expect((await roles.rolesOf("alice")).map((r) => r.account)).toEqual(["union"]);
        connectRoles(async () => [], () => "alice");
        expect(await roles.rolesOf("alice")).toEqual([]);
    });
    it("THE REGISTRY COULD NOT BE ASKED, or answered something that is no list: the question FAILS; it does not answer 'none'", async () => {
        connectRoles(noPlugin, () => "alice");
        await expect(roles.rolesOf("alice")).rejects.toThrow();
        connectRoles(async () => null, () => "alice");
        await expect(roles.rolesOf("alice")).rejects.toThrow(COULD_NOT_ASK);
    });
});
