import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";

// THE ACCOUNT MENU'S ROW "＋ Create a new account" opens the dock's own page "New account" (one owned by the account
// signed in). THE FAULTS: the row opening an app's page again (it opened the Invite app's first page); the press
// that opens nothing; the page drawn in the drop-down.
const main = readFileSync(new URL("./main.ts", import.meta.url), "utf8");
const page = readFileSync(new URL("../index.html", import.meta.url), "utf8");

describe("the account menu's row to make an account", () => {
    it("is a press of the dock's own, to its own page, and opens no app", () => {
        const row = main.split("\n").find((line) => line.includes('id: "me-new-account"')) ?? "";
        expect(row).toContain('"data-do": "new-account"');
        expect(row).not.toContain("data-open");
        expect(main).toMatch(/case "new-account":\s*return openNewAccount\(\);/);
    });
    it("the page stands on the stage, not in what the bar opens", () => {
        const stage = page.slice(page.indexOf('<main id="stage">'), page.indexOf("</main>"));
        expect(stage).toContain('<section id="new-account" hidden');
        // (Put up the one way a page of the dock's own is: own-page.ts.)
        expect(main).toContain('const newAccountPage = ownPage(() => $("new-account"));');
        expect(main).toMatch(/newAccountPage\.put\(\(root\) =>\s*mountNewAccount\(root, el,/);
    });
});
