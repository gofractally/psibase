import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";

// THE ACCOUNT MENU'S ROW "＋ Create a new account" opens the Invite app's first page, where the store lists Invite.
// The dock's own page "New account" (one owned by the account signed in) stands ready on the stage and NOTHING OPENS
// IT YET. THE FAULTS: the row opening the page before the network can make such an account; the way to Invite gone;
// the page drawn in the drop-down.
const main = readFileSync(new URL("./main.ts", import.meta.url), "utf8");
const page = readFileSync(new URL("../index.html", import.meta.url), "utf8");

describe("the account menu's row to make an account", () => {
    it("opens the Invite app's first page, and nothing in the dock's pages asks for “New account”", () => {
        const row = main.split("\n").find((line) => line.includes('id: "me-new-account"')) ?? "";
        expect(row).toContain('"data-open": INVITE_APP, "data-path": "/"');
        expect(row).not.toContain("data-do");
        expect(main).toContain("...accountWays(isListed(INVITE_APP)).map((row) =>");
        expect(main).not.toContain('"data-do": "new-account"');
        expect(page).not.toContain('data-do="new-account"');
    });
    it("the page stands on the stage, not in what the bar opens", () => {
        const stage = page.slice(page.indexOf('<main id="stage">'), page.indexOf("</main>"));
        expect(stage).toContain('<section id="new-account" hidden');
        // (Put up the one way a page of the dock's own is: own-page.ts.)
        expect(main).toContain('const newAccountPage = ownPage(() => $("new-account"));');
        expect(main).toMatch(/newAccountPage\.put\(\(root\) =>\s*mountNewAccount\(root, el,/);
    });
});
