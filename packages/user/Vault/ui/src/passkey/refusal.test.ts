// @vitest-environment node
// A SIGN-UP THE CHAIN REFUSED with no code: the vault's window says what the invite's page says (go back, press
// again), and shows the chain's words, as the opener kept them, behind "Details".
import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";

import { MAX_DETAIL, plainDetail, readOutcome } from "./invite";

const page = readFileSync(new URL("./page.ts", import.meta.url), "utf8");
const html = readFileSync(new URL("../../passkey.html", import.meta.url), "utf8");

describe("what the opener answered", () => {
    it("a refusal with no code carries the chain's words", () => {
        expect(readOutcome({ created: false, code: "refused", detail: "trial_failed: assertion failed" })).toEqual({ created: false, code: "refused", detail: "trial_failed: assertion failed" });
        expect(readOutcome({ created: false, code: "something-new", detail: "words" })).toEqual({ created: false, code: "refused", detail: "words" });
    });
    it("a refusal WITH a code carries none, whatever the opener sends beside it", () => {
        for (const code of ["name-taken", "name-invalid", "ticket-unknown", "ticket-expired", "closed", "no-funds", "not-confirmed", "unreachable"]) expect(readOutcome({ created: false, code, detail: "words" })).toEqual({ created: false, code });
        expect(readOutcome({ created: true, detail: "words" })).toEqual({ created: true });
    });
    it("the words are one line of text, cut at the bound; what is not text is nothing", () => {
        expect(plainDetail("x".repeat(3000))!.length).toBe(MAX_DETAIL);
        expect(plainDetail("x".repeat(3000))!.endsWith("…")).toBe(true);
        expect(plainDetail("a\n b‮ c")).toBe("a b c");
        for (const none of [undefined, null, 7, {}, ["x"], "", "  \n "]) expect(plainDetail(none)).toBeUndefined();
        expect(readOutcome({ created: false, code: "refused", detail: { toString: () => "<b>x</b>" } })).toEqual({ created: false, code: "refused" });
        expect(readOutcome(undefined)).toEqual({ created: false, code: "refused" });
    });
});

describe("the vault's window (page.ts, passkey.html)", () => {
    it("says to go back and press again, as the invite's page does, and keeps the password manager's sentence", () => {
        expect(page).toContain('refused: () => "Go back and press Create passkey again.",');
        expect(page).not.toContain("The sign-up service refused the request");
        expect(page).toContain("Your password manager was told to remove the passkey made for ${account}.");
    });
    it("shows the words behind a closed Details, as text, for `refused` alone, and every other screen hides it", () => {
        expect(html).toMatch(/<details id="why" hidden>\s*<summary>Details<\/summary>\s*<p id="why-text"><\/p>\s*<\/details>/);
        expect(page).toContain('showWhy(code === "refused" ? outcome.detail : undefined);');
        expect(page).toMatch(/const showWhy = \(detail: string \| undefined\) => \{\s*const why = \$<HTMLDetailsElement>\("why"\);\s*why\.open = false;\s*\$\("why-text"\)\.textContent = detail \?\? "";\s*why\.hidden = !detail;/);
        expect(page).toMatch(/\$\("wait"\)\.hidden = true;\s*\$\("why"\)\.hidden = true;\s*\};/);
    });
});
