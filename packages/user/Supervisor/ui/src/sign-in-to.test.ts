import { describe, expect, it } from "vitest";
import { type PluginCall, signInTo } from "./sign-in-to";

const CLAIM = { verifyService: "verify-sig", rawData: new Uint8Array([1, 2]) };

/** A call that answers from `answers` (by method) and lists what was called. */
const recorder = (answers: Record<string, (params: unknown[]) => unknown>) => {
    const calls: string[] = [];
    const call: PluginCall = async (service, plugin, intf, method, params) => {
        calls.push(`${service}:${plugin}/${intf}.${method}(${params.map((p) => (p === CLAIM ? "claim" : String(p))).join(",")})`);
        const answer = answers[method];
        if (!answer) throw new Error(`unexpected ${method}`);
        return answer(params);
    };
    return { call, calls };
};

describe("signing an account in to an app (`signInTo`)", () => {
    it("a recent token: used as it is, nothing else is asked", async () => {
        const { call, calls } = recorder({ "resume-for": () => true });
        await signInTo(call, "login-for", "favor", "alice");
        expect(calls).toEqual(["host:login/admin.resume-for(favor,alice,true)"]);
    });

    it("no recent token: the claim of the account's auth service's plugin is asked, and the login is signed for it", async () => {
        const { call, calls } = recorder({
            "resume-for": () => false,
            "get-account": () => ({ authService: "auth-sig" }),
            "login-claim": () => CLAIM,
            "adopt-vault-account-for": () => undefined,
        });
        await signInTo(call, "adopt-vault-account-for", "favor", "alice");
        expect(calls).toEqual([
            "host:login/admin.resume-for(favor,alice,true)",
            "accounts:query/api.get-account(alice)",
            "auth-sig:plugin/session.login-claim(alice)",
            "host:login/admin.adopt-vault-account-for(favor,alice,claim)",
        ]);
    });

    it("an auth service that signs no login: none is passed", async () => {
        const { call, calls } = recorder({
            "resume-for": () => false,
            "get-account": () => ({ authService: "auth-any" }),
            "login-claim": () => undefined,
            "login-for": () => undefined,
        });
        await signInTo(call, "login-for", "favor", "alice");
        expect(calls.at(-1)).toBe("host:login/admin.login-for(favor,alice,undefined)");
    });

    it("no claim to be had: a token that is still usable is used, or the failure stands", async () => {
        const failing = (resumes: boolean) =>
            recorder({
                "resume-for": (params) => params[2] === false && resumes,
                "get-account": () => ({ authService: "auth-sig" }),
                "login-claim": () => {
                    throw new Error("node unreachable");
                },
            });
        const live = failing(true);
        await signInTo(live.call, "login-for", "favor", "alice");
        expect(live.calls.at(-1)).toBe("host:login/admin.resume-for(favor,alice,false)");

        const none = failing(false);
        await expect(signInTo(none.call, "login-for", "favor", "alice")).rejects.toThrow("node unreachable");
        expect(none.calls.some((c) => c.includes("login-for("))).toBe(false);
    });

    it("no such account: refused, unless a usable token is held", async () => {
        const { call } = recorder({ "resume-for": () => false, "get-account": () => undefined });
        await expect(signInTo(call, "login-for", "favor", "nobody")).rejects.toThrow("There is no account named nobody.");
    });
});
