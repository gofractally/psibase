import { test } from "node:test";
import assert from "node:assert/strict";
import { DEFAULT_OFFER, SYMBOL, figures } from "../src/goodwill.mjs";

test("the invite's favor is recorded in PSI", () => {
    assert.equal(SYMBOL, "PSI");
});
test("with a favor on record the offer is the same, and both can flow back", () => {
    assert.deepEqual(figures("200", "0"), { shown: "200", offer: "200", back: "400", already: null });
    assert.deepEqual(figures("150.5", ""), { shown: "150.5", offer: "150.5", back: "301", already: null });
});
test("with none on record no figure is made up for it: the offer stands alone", () => {
    for (const none of [undefined, null, "", "0", "0.00"])
        assert.deepEqual(figures(none, undefined), { shown: null, offer: DEFAULT_OFFER, back: DEFAULT_OFFER, already: null });
});
test("what is already extended is said, and is not offered again", () => {
    assert.equal(figures("200", "200").already, "200");
    assert.equal(figures(undefined, "50").already, "50");
});
