// @vitest-environment node
import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";

import { signsInHere } from "./signs-here";

describe("whether the sign-in page asks its own frame of the vault to sign an account in", () => {
    it("where the frame sees the vault's own storage it is asked, key or no key (no key there is no key anywhere: the passkey's case)", () => {
        expect(signsInHere({ top: true, shared: true, kept: true })).toBe(true);
        expect(signsInHere({ top: true, shared: true, kept: false })).toBe(true);
    });
    it("KEPT APART, WITH NO KEY OF THE ACCOUNT: the frame is not asked (the vault's own page has the key, or asks for the passkey itself)", () => {
        expect(signsInHere({ top: true, shared: false, kept: false })).toBe(false);
    });
    it("kept apart, and the frame keeps the account's key: it is asked as ever", () => {
        expect(signsInHere({ top: true, shared: false, kept: true })).toBe(true);
    });
    it("a frame that could not be asked what it keeps is asked to sign: its answer is the one that counts", () => {
        expect(signsInHere({ top: true, shared: false, kept: undefined })).toBe(true);
    });
    it("a page in a frame cannot go by the vault's own page, so it asks its own frame whatever it keeps", () => {
        expect(signsInHere({ top: false, shared: false, kept: false })).toBe(true);
    });
});

describe("the sign-in page's use of it", () => {
    const main = readFileSync(new URL("./main.ts", import.meta.url), "utf8");
    const enterApp = main.slice(main.indexOf("const enterApp = async ("), main.indexOf("const keyAgain = async ("));
    it("enterApp signs in through its own frame only where signsInHere says so, from the page's place and the vault frame's two answers", () => {
        expect(enterApp).toMatch(/if \(!signedIn && \(await signsHere\(account\)\)\) await loginFor\(destination\.app, account\);/);
        expect(enterApp).not.toMatch(/if \(!signedIn\) await loginFor/);
        const signsHere = main.slice(main.indexOf("const signsHere = async ("), main.indexOf("const enterApp = async ("));
        expect(signsHere).toMatch(/signsInHere\(\{ top, shared, kept: shared \? true : await vaultKeepsKey\(account\) \}\)/);
        expect(signsHere).toMatch(/const top = window\.top === window;/);
        expect(signsHere).toMatch(/const shared = !top \|\| \(await vaultSharesStorage\(\)\);/);
    });
});
