import { describe, expect, it } from "vitest";

import { nameOfTag, tagOfName } from "./addresses";

// (How one token's addresses are grouped, what a row is called, its terms
// in plain words and what its user can do with it were tested here while
// the page computed them. They are the wallet's client plugin's now:
// Tokens2/client-plugin/tests/groups.rs; what the page draws of them is
// components/balance-groups.test.tsx, from the cases every view is held to.)

const TAG = "000000000000000000000000000000a7";

describe("a tag that is a name", () => {
    it("is the name's bytes padded with zeros, and reads back", () => {
        const tag = tagOfName("savings");
        expect(tag).toBe("736176696e6773000000000000000000");
        expect(nameOfTag(tag!)).toBe("savings");
        expect(tagOfName("")).toBe("");
        expect(tagOfName(TAG)).toBe(TAG);
        expect(tagOfName("seventeen bytes!!")).toBeUndefined();
        // A tag that is not text is shown by its digits.
        expect(nameOfTag(TAG)).toBeUndefined();
    });
});
