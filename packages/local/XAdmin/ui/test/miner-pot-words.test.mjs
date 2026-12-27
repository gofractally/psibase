// What the admin page says of the miner's pot.
//
// yarn test (from packages/local/XAdmin/ui)
import assert from "node:assert/strict";
import test from "node:test";

import { POT_ASK, amountWords, potWords, windowsPaid } from "../src/lib/miner-pot-words.ts";

const pot = (holds, each) => ({ token: 1, tokenLabel: "psi", precision: 4, pot: each, holds });

test("an amount is said with its point where the token has it", () => {
    assert.equal(amountWords(0n, 4), "0");
    assert.equal(amountWords(10_000_000_000n, 4), "1,000,000");
    assert.equal(amountWords(125_000n, 4), "12.5");
    assert.equal(amountWords(1n, 4), "0.0001");
});

// FAULT: the windows counted from the wrong figure (the amount typed, or the pot itself), or rounded up, so
// that the operator is told the pot lasts longer than it does.
test("the windows a pot pays are what it holds over what one pays, rounded down", () => {
    assert.equal(windowsPaid(pot(10_000_000_000n, 1_000_000n)), 10_000n);
    assert.equal(windowsPaid(pot(1_999_999n, 1_000_000n)), 1n);
    assert.equal(windowsPaid(pot(999_999n, 1_000_000n)), 0n);
    assert.equal(windowsPaid(pot(5n, 0n)), undefined);
});

test("the sentence", () => {
    assert.equal(potWords(pot(10_000_000_000n, 1_000_000n)), "The pot holds 1,000,000 psi. A window pays 100: that is 10,000 more windows.");
    assert.equal(potWords(pot(1_000_000n, 1_000_000n)), "The pot holds 100 psi. A window pays 100: that is 1 more window.");
    assert.equal(potWords(pot(0n, 1_000_000n)), "The pot holds 0 psi. A window pays 100: that is 0 more windows.");
    assert.equal(potWords(pot(50_000n, 0n)), "The pot holds 5 psi. A window pays nothing now.");
});

// WHAT THE PAGE ASKS THE MINING SERVICE FOR, as it is sent. That every name asked is one the
// service's answer has (gofractally/psibase#2743: the service's `tokenName` became `tokenLabel`
// and the page went on asking the old name) was read here from the service's source. The mining
// app has its own repository now and its source is not in this tree: that side is held where
// the service is, against the question below.
// (The fault: the question changed here, and nobody who keeps the service was told.)
test("the question the page puts to the mining service's rules", () => {
    assert.equal(POT_ASK, "{ rules { token tokenLabel precision pot holds } }");
});
