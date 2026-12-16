// The account's sign-in to an app, signed and left by the vault's own page on the way there, and taken by the
// vault's frame under the sign-in page (enter/login.ts).
import { describe, expect, it, vi } from "vitest";

import type { Kind } from "../transit";
import { leaveLogin, maySignLogin, returnTo, takeLoginFor } from "./login";

/** The node's slots, one value each, gone once taken. */
const node = () => {
    const kept = new Map<string, string>();
    return {
        kept,
        put: vi.fn(async (kind: Kind, app: string, value: string) => (kept.set(`${kind}/${app}`, value), true)),
        take: vi.fn(async (kind: Kind, app: string) => {
            const value = kept.get(`${kind}/${app}`);
            kept.delete(`${kind}/${app}`);
            return value;
        }),
    };
};

describe("where the vault's page goes back to", () => {
    const root = "psibase.example";
    it("is the sign-in page of this network, by the same scheme", () => {
        expect(returnTo(`https://supervisor.${root}/sign-in.html?app=tokens&path=%2F`, "https:", root)?.href).toBe(`https://supervisor.${root}/sign-in.html?app=tokens&path=%2F`);
    });
    it("is nowhere else: another host, another page of that host, another scheme, a host that only ends alike, no address", () => {
        for (const value of [
            `https://tokens.${root}/sign-in.html`,
            `https://supervisor.${root}/switch.html`,
            `https://supervisor.${root}/`,
            `http://supervisor.${root}/sign-in.html`,
            `https://supervisor.${root}.evil.example/sign-in.html`,
            `https://evil.example/sign-in.html?x=supervisor.${root}`,
            "/sign-in.html",
            "",
            null,
        ])
            expect(returnTo(value, "https:", root), String(value)).toBeUndefined();
    });
});

describe("whether the visit signs the account's sign-in to the app", () => {
    const yes = { asked: true, back: true, noted: true, pressed: false };
    it("does where the address asks, the page has its way back, and the person chose the account for the app", () => {
        expect(maySignLogin(yes)).toBe(true);
    });
    it("does where there is no note and the person pressed this page's own question", () => {
        expect(maySignLogin({ ...yes, noted: false, pressed: true })).toBe(true);
    });
    it("does not with neither note nor press, whatever else the address says", () => {
        expect(maySignLogin({ ...yes, noted: false, pressed: false })).toBe(false);
    });
    it("does not where the address did not ask for it", () => {
        expect(maySignLogin({ ...yes, asked: false, pressed: true })).toBe(false);
    });
    it("does not where the page has no address it accepts to go back to", () => {
        expect(maySignLogin({ ...yes, back: false, pressed: true })).toBe(false);
    });
});

describe("leaving the sign-in", () => {
    it("signs for the account and the app named, and leaves it in THAT app's slot under the account's name", async () => {
        const n = node();
        const sign = vi.fn(async (account: string, app: string) => `signed-${account}-${app}`);
        expect(await leaveLogin("alice", "tokens", { sign, put: n.put })).toBe(true);
        expect(sign.mock.calls).toEqual([["alice", "tokens"]]);
        expect([...n.kept]).toEqual([["login/tokens", "alice.signed-alice-tokens"]]);
    });
    it("leaves nothing where no key here signs one", async () => {
        const n = node();
        expect(await leaveLogin("alice", "tokens", { sign: async () => undefined, put: n.put })).toBe(false);
        expect(n.put).not.toHaveBeenCalled();
    });
    it("signs nothing for what is not an account and an app", async () => {
        const n = node();
        const sign = vi.fn(async () => "x");
        for (const [account, app] of [["Alice", "tokens"], ["alice", "tokens/x"], ["", "tokens"], ["alice", ""]]) expect(await leaveLogin(account!, app!, { sign, put: n.put })).toBe(false);
        expect(sign).not.toHaveBeenCalled();
        expect(n.put).not.toHaveBeenCalled();
    });
});

describe("taking the sign-in for the sign-in page", () => {
    it("answers the account's own, once: a second take finds nothing", async () => {
        const n = node();
        n.kept.set("login/tokens", "alice.BYTES");
        expect(await takeLoginFor("tokens", "alice", n.take)).toBe("BYTES");
        expect(await takeLoginFor("tokens", "alice", n.take)).toBeUndefined();
        expect(n.kept.size).toBe(0);
    });
    it("answers nothing for another account, and what waited is gone all the same", async () => {
        const n = node();
        n.kept.set("login/tokens", "alice.BYTES");
        expect(await takeLoginFor("tokens", "bob", n.take)).toBeUndefined();
        expect(n.take).toHaveBeenCalledTimes(1);
        expect(n.kept.size).toBe(0);
        // (A name that only begins alike is another account.)
        n.kept.set("login/tokens", "alice2.BYTES");
        expect(await takeLoginFor("tokens", "alice", n.take)).toBeUndefined();
    });
    it("takes only the slot of the app asked for", async () => {
        const n = node();
        n.kept.set("login/tokens", "alice.BYTES");
        expect(await takeLoginFor("chat", "alice", n.take)).toBeUndefined();
        expect([...n.kept]).toEqual([["login/tokens", "alice.BYTES"]]);
    });
    it("asks nothing of the node for what is not an app and an account, and answers nothing for a value with no sign-in in it", async () => {
        const n = node();
        expect(await takeLoginFor("tokens", "Alice", n.take)).toBeUndefined();
        expect(await takeLoginFor("../x", "alice", n.take)).toBeUndefined();
        expect(n.take).not.toHaveBeenCalled();
        for (const value of ["alice.", "alice", ".BYTES"]) {
            n.kept.set("login/tokens", value);
            expect(await takeLoginFor("tokens", "alice", n.take), value).toBeUndefined();
        }
    });
});
