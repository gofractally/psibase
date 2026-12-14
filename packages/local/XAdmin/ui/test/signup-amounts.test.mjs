// The amounts the admin page gives the sign-up account, in the token's units.
//
// yarn test (from packages/local/XAdmin/ui)
import assert from "node:assert/strict";
import test from "node:test";

import { amountUnits } from "../src/lib/signup-amounts.ts";

test("a decimal amount is the token's units, exactly", () => {
    assert.equal(amountUnits("100", 4), 1000000n);
    assert.equal(amountUnits("2.5", 4), 25000n);
    assert.equal(amountUnits(" 0.0001 ", 4), 1n);
    assert.equal(amountUnits("7", 0), 7n);
    assert.equal(amountUnits("0", 4), 0n);
    // (The faults: a place rounded away, which pays another amount than was typed; a sign or a word taken for a number.)
    for (const bad of ["0.00001", "1.", ".5", "-1", "1e3", "", "ten", "1,000", "0x10"]) assert.throws(() => amountUnits(bad, 4), /amount|decimal places/, bad);
    assert.throws(() => amountUnits("18446744073709551616", 0), /more than a token can hold/);
    assert.equal(amountUnits("18446744073709551615", 0), 18446744073709551615n);
});
