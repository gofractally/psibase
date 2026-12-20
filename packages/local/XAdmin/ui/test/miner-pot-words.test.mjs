// What the admin page says of the miner's pot.
//
// yarn test (from packages/local/XAdmin/ui)
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";

import { POT_ASK, POT_FIELDS, amountWords, potWords, windowsPaid } from "../src/lib/miner-pot-words.ts";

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

// WHAT THE PAGE ASKS THE MINING SERVICE FOR IS WHAT ITS ANSWER HAS, read from the service's source. One name the
// service does not have fails the whole question, and the page then draws no pot and no "Pay the miner's pot"
// (gofractally/psibase#2743: the service's `tokenName` became `tokenLabel` and the page went on asking the old name).
// (The faults: the page asks a name the answer does not have; the service renames or drops one the page asks.)
test("every name the page asks of the mining service's rules is one its answer has", () => {
    const source = readFileSync(new URL("../../../../../packages/user/Mining/query-service/src/lib.rs", import.meta.url), "utf8");
    assert.match(source, /async fn rules\(&self\) -> Option<Rules>/, "the mining service no longer answers `rules` with a Rules");
    const from = source.indexOf("    struct Rules {\n");
    assert.ok(from > 0, "the mining service's source has no `struct Rules`");
    const body = source.slice(from, source.indexOf("\n    }\n", from));
    // A field is a line `name: Type,` of the struct; the answer names it in camel case.
    const has = [...body.matchAll(/^ {8}([a-z_0-9]+): /gm)].map((m) => m[1].replace(/_([a-z0-9])/g, (_, c) => c.toUpperCase()));
    assert.ok(has.length >= POT_FIELDS.length, `read only ${has.length} names from the service's Rules`);
    for (const name of POT_FIELDS) assert.ok(has.includes(name), `the page asks rules for "${name}", which the service's answer does not have (it has: ${has.join(", ")})`);
    assert.equal(POT_ASK, "{ rules { token tokenLabel precision pot holds } }");
});
