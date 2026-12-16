// THE PERSON SIGNS OUT in the dock (main.ts, the account's menu): the role they were in goes with them.
import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";

const main = readFileSync(new URL("./main.ts", import.meta.url), "utf8");

describe("Home's Sign out", () => {
    it("forgets the role kept for this tab BEFORE the account is signed out: the next log-in starts as the person", () => {
        expect(main).toMatch(/case "sign-out":\s*(?:(?:\/\/[^\n]*|forgetFragment\(tabKeeper\(\)\);)\n\s*)*forgetKeptRole\(\);\s*return void account\.signOut\(\);/);
        const forget = main.slice(main.indexOf("const forgetKeptRole = () => {"), main.indexOf("const keepRole = () => {"));
        expect(forget).toMatch(/if \(who\) sessionStorage\.removeItem\(ROLE_KEY\(who\)\);/);
    });

    it("a role's stack is taken up at the start only from what is kept under the signed-in account's own name", () => {
        expect(main).toMatch(/rolePath = stackOnStart\(knownWho\(true, account_\), \(account\) => sessionStorage\.getItem\(ROLE_KEY\(account\)\)\);/);
    });
});
