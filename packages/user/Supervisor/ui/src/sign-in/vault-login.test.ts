import { describe, expect, it, vi } from "vitest";

import type { HandOver } from "./last-step";
import { loginLeg, signInFromVault, signsAtVault } from "./vault-login";

const BACK = "https://supervisor.psibase.localhost/sign-in.html?app=wallet&path=%2F";
const NOW = 1_800_000_000_000;
const record = (over: Partial<HandOver> = {}): HandOver => ({
    token: "T",
    exp: 0,
    visitorOnly: true,
    app: "wallet",
    path: "/",
    at: NOW - 5_000,
    action: "https://wallet.psibase.localhost/common/enter",
    back: BACK,
    login: true,
    account: "alice7",
    ...over,
});
const here = { app: "wallet", path: "/", address: BACK, now: NOW };

describe("who signs the app's sign-in", () => {
    it("the vault's own page only where this page's frame of it is known to be apart and known to hold no key", () => {
        expect(signsAtVault({ top: true, shared: false, kept: false })).toBe(true);
    });

    it("this page's frame everywhere else: storage shared (0 more loads, as it was), the key kept here, the frame not asked, or this page framed", () => {
        expect(signsAtVault({ top: true, shared: true, kept: false })).toBe(false);
        expect(signsAtVault({ top: true, shared: true, kept: true })).toBe(false);
        expect(signsAtVault({ top: true, shared: false, kept: true })).toBe(false);
        expect(signsAtVault({ top: true, shared: false, kept: undefined })).toBe(false);
        expect(signsAtVault({ top: false, shared: false, kept: false })).toBe(false);
    });
});

describe("the return leg on which a sign-in is taken", () => {
    it("is this tab's own record of a hand-over that asked for one, for this app, path and address", () => {
        expect(loginLeg(record(), here)).toBe("alice7");
    });

    it("is not a visit with no record: `vg=1` in an address takes nothing", () => {
        expect(loginLeg(undefined, here)).toBeUndefined();
        expect(loginLeg(null, here)).toBeUndefined();
    });

    it("is not a record that asked for no sign-in, or names no account", () => {
        expect(loginLeg(record({ login: undefined }), here)).toBeUndefined();
        expect(loginLeg(record({ login: "1" as unknown as boolean }), here)).toBeUndefined();
        expect(loginLeg(record({ account: undefined }), here)).toBeUndefined();
        expect(loginLeg(record({ account: "" }), here)).toBeUndefined();
    });

    it("is not a record for another app, another path, or another address to come back to", () => {
        expect(loginLeg(record({ app: "chat" }), here)).toBeUndefined();
        expect(loginLeg(record({ path: "/other" }), here)).toBeUndefined();
        expect(loginLeg(record({ back: `${BACK}&x=1` }), here)).toBeUndefined();
        expect(loginLeg(record({ back: undefined }), here)).toBeUndefined();
    });

    it("is not a record from long ago, or from a time yet to come", () => {
        expect(loginLeg(record({ at: NOW - 10 * 60 * 1000 }), here)).toBeUndefined();
        expect(loginLeg(record({ at: NOW + 1 }), here)).toBeUndefined();
        expect(loginLeg(record({ at: NOW - 10 * 60 * 1000 + 1 }), here)).toBe("alice7");
    });
});

describe("taking the sign-in and giving the app's host its session", () => {
    it("takes for that app and account, once, and exchanges what it took at that app's host", async () => {
        const take = vi.fn(async () => "LOGIN");
        const exchange = vi.fn(async () => true);
        expect(await signInFromVault({ take, exchange }, "wallet", "alice7", "https://wallet.psibase.localhost")).toBe(true);
        expect(take.mock.calls).toEqual([["wallet", "alice7"]]);
        expect(exchange.mock.calls).toEqual([["https://wallet.psibase.localhost", "LOGIN"]]);
    });

    it("exchanges nothing where none waited, and says so", async () => {
        const exchange = vi.fn(async () => true);
        expect(await signInFromVault({ take: async () => undefined, exchange }, "wallet", "alice7", "https://w")).toBe(false);
        expect(await signInFromVault({ take: async () => Promise.reject(new Error("no frame")), exchange }, "wallet", "alice7", "https://w")).toBe(false);
        expect(exchange).not.toHaveBeenCalled();
    });

    it("says so where the sign-in was not accepted", async () => {
        expect(await signInFromVault({ take: async () => "LOGIN", exchange: async () => false }, "wallet", "alice7", "https://w")).toBe(false);
        expect(await signInFromVault({ take: async () => "LOGIN", exchange: async () => Promise.reject(new Error("net")) }, "wallet", "alice7", "https://w")).toBe(false);
    });
});
