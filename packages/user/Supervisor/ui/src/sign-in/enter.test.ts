// The sign-in page's last step where it was opened with a request of the
// vault's frame (sign-in/enter.ts; gofractally/psibase#2334, #2380).
import { describe, expect, it } from "vitest";

import { lastStep, vaultPageAddress } from "./enter";

const APP = "https://tokens.psibase.localhost";
const VAULT = "https://vault.psibase.localhost";
// A request as the vault's frame makes one: 111 characters of the URL-safe alphabet.
const REQUEST = "AQAE" + "aZ09_-".repeat(17) + "aZ09_";
const q = (params: Record<string, string>) => new URLSearchParams(params);

describe("the last step's address", () => {
    it("without `enter` is accept-session, as before: no fragment, no `again`, and a grant is sent nowhere", () => {
        expect(lastStep(APP, q({ app: "tokens", path: "/" }))).toEqual({ action: `${APP}/common/accept-session`, again: false });
        expect(lastStep(APP, q({ app: "tokens", path: "/", enterAgain: "1" }), "SEALED")).toEqual({ action: `${APP}/common/accept-session`, again: false });
        expect(lastStep(APP, q({ enter: "" }), "SEALED").action).toBe(`${APP}/common/accept-session`);
    });
    it("with `enter` is the app's entering page; the sealed grant, when there is one, is in the fragment and nowhere else", () => {
        expect(lastStep(APP, q({ enter: REQUEST }))).toEqual({ action: `${APP}/common/enter`, again: false });
        const withGrant = lastStep(APP, q({ enter: REQUEST }), "SEALED_grant-1");
        expect(withGrant.action).toBe(`${APP}/common/enter#grant=SEALED_grant-1`);
        const url = new URL(withGrant.action);
        expect(url.pathname + url.search).toBe("/common/enter");
        expect(url.hash).toBe("#grant=SEALED_grant-1");
        // The request itself is not sent back to the app.
        expect(withGrant.action).not.toContain(REQUEST);
    });
    it("says `again` on the second round, and only then", () => {
        expect(lastStep(APP, q({ enter: REQUEST, enterAgain: "1" })).again).toBe(true);
        expect(lastStep(APP, q({ enter: REQUEST, enterAgain: "0" })).again).toBe(false);
        expect(lastStep(APP, q({ enter: REQUEST })).again).toBe(false);
    });
});

describe("the address of the vault's own page", () => {
    const to = { account: "alice", app: "tokens", back: "https://supervisor.psibase.localhost/sign-in.html?app=tokens&path=%2F" };
    it("carries the request byte for byte, and what the vault's page needs besides", () => {
        const address = new URL(vaultPageAddress(VAULT, q({ app: "tokens", enter: REQUEST }), { ...to, handle: "ab".repeat(24), owner: "0", active: "3" }));
        expect(address.origin + address.pathname).toBe(`${VAULT}/grant.html`);
        expect(address.searchParams.get("enter")).toBe(REQUEST);
        expect(address.search).toContain(`enter=${REQUEST}`);
        expect(Object.fromEntries(address.searchParams)).toEqual({
            account: "alice",
            app: "tokens",
            enter: REQUEST,
            pk: "ab".repeat(24),
            owner: "0",
            active: "3",
            return: to.back,
        });
        expect(address.hash).toBe("");
    });
    it("has no request when this page was opened with none, and says when the account is one signed in from a key file", () => {
        const address = new URL(vaultPageAddress(VAULT, q({ app: "tokens" }), { ...to, keyFile: true }));
        expect(address.searchParams.has("enter")).toBe(false);
        expect(address.searchParams.get("keyfile")).toBe("1");
        expect(address.searchParams.has("pk")).toBe(false);
        expect(address.searchParams.has("owner")).toBe(false);
    });
    it("carries the mark of the vault's note where the vault was told that this page's record has the app entered as the account (`en`), as it was answered; and says nothing of a note where the vault was not told: a round a person pressed for, or one whose note was not left", () => {
        const mark = "AAECAwQFBgcICQoLDA0ODw";
        const told = new URL(vaultPageAddress(VAULT, q({ app: "tokens", enter: REQUEST }), { ...to, quiet: true, entered: mark }));
        expect(told.searchParams.get("en")).toBe(mark);
        expect(told.searchParams.get("quiet")).toBe("1");
        for (const not of [{ ...to }, { ...to, quiet: true }, { ...to, quiet: true, entered: undefined }, { ...to, entered: "" }, { ...to, handle: "ab".repeat(24), owner: "0", active: "3" }]) {
            const address = new URL(vaultPageAddress(VAULT, q({ app: "tokens", enter: REQUEST }), not));
            expect(address.searchParams.has("en"), JSON.stringify(not)).toBe(false);
        }
        // (The mark is in the address's query, not its fragment: the vault's page reads it as it reads the rest.)
        expect(told.hash).toBe("");
        expect(Object.fromEntries(told.searchParams)).toEqual({ account: "alice", app: "tokens", enter: REQUEST, quiet: "1", en: mark, return: to.back });
    });
});

describe("what is taken from an address", () => {
    it("a grant's text only in a grant's form", async () => {
        const { grantText } = await import("./enter");
        expect(grantText("AbC-_09.s1")).toBe("AbC-_09.s1");
        for (const bad of [null, undefined, "", "a b", "a#b", "a&mode=switch", "a%20", "<x>", "x".repeat(16385)]) expect(grantText(bad)).toBeUndefined();
    });
    it("a log-out only from a page of the app itself", async () => {
        const { sentByApp } = await import("./enter");
        expect(sentByApp("https://tokens.net.example/issuer", "https://tokens.net.example")).toBe(true);
        for (const from of ["", "https://evil.test/", "https://other.net.example/", "http://tokens.net.example/", "https://tokens.net.example.evil.test/", "not a url"]) expect(sentByApp(from, "https://tokens.net.example")).toBe(false);
    });
});
