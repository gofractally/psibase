import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";

// THE DOCK'S ASKING WINDOW, ITS FOOT'S BUTTONS (Approve, Cancel, Back) AT A PHONE'S WIDTH. The compact row under a
// layer's own page takes the buttons' least height away (`min-height: 0`) with a selector that outranks the dock's
// rule for narrow screens (dock.css `body[data-width="narrow"] .press`). THE FAULT (measured by walk at 390 wide:
// Approve 79x29, Cancel 68x29): no rule that gives it back there. What is drawn is measured by the walks
// (e2e/roles.mjs k1; auth-delg's owned.mjs d0); this holds the rule in the style sheet, and where it stands.
const css = readFileSync(new URL("./roles.css", import.meta.url), "utf8");
const rules = css.split("\n").filter((line) => line.includes("#ask-role-foot .press"));

describe("the asking window's buttons at a phone's width", () => {
    it("the compact row's rule is followed by one for narrow screens, of the same row and more specific, that makes them 44 high", () => {
        const compact = rules.findIndex((line) => line.startsWith("#ask[data-own]") && /min-height:\s*0/.test(line));
        const narrow = rules.findIndex((line) => line.startsWith('body[data-width="narrow"] #ask[data-own]') && /min-height:\s*44px/.test(line));
        expect(compact).toBeGreaterThanOrEqual(0);
        expect(narrow).toBeGreaterThan(compact);
        // (The same row, named the same way: nothing of the compact rule's selector is missing from the narrow one.)
        expect(rules[narrow].split("{")[0].trim()).toBe(`body[data-width="narrow"] ${rules[compact].split("{")[0].trim()}`);
    });
});
