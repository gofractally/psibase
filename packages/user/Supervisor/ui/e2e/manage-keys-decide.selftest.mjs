// WHAT TWO STEPS OF manage-keys.mjs DECIDE (./manage-keys-decide.mjs), HELD WITHOUT A BROWSER AND WITHOUT A CHAIN:
// each condition of the two decisions with a reading planted against it, and the readings that are as they should
// be.
//
// I. THE WALLET'S LIST AFTER A SIGN-UP (`giftInList`): one row of the network's token, the gift as the person's
//    own, no line of something waiting.
// II. A PUSH WITH A KEY THAT IS NOT THE ACCOUNT'S (`refusedForSignature`): refused, in the node's words for a missing
//    authorization, of that account for that action.
//
// EVERY LINE HERE WAS SEEN RED with the condition it holds taken out of the function (which one is said at the
// line).
//
// NOT HELD HERE (they need a chain and a browser, and manage-keys.mjs walks them): that the walk reads the row, its
// amount and its waiting line from the wallet's page, and the client's words from the client.
//
//       node e2e/manage-keys-decide.selftest.mjs
import { giftInList, refusedForSignature } from "./manage-keys-decide.mjs";

let passed = 0;
let failed = 0;
/** One line: `found()` is what the function gave, `as(found)` whether that is what the line holds. */
const hold = (name, found, as) => {
    let got;
    try {
        got = found();
    } catch (e) {
        got = `(it threw: ${e?.message ?? e})`;
    }
    if (as(got)) {
        passed += 1;
        console.log(`ok   ${name}`);
    } else {
        failed += 1;
        console.log(`FAIL ${name} — it gave ${JSON.stringify(got)}`);
    }
};
const nothing = (got) => got === "";
const says = (words) => (got) => typeof got === "string" && words.test(got);

// ------------------------------------------------------------------ I: the wallet's list
const PSI = { token: "psi", gift: "100.0000" };
const list = (read) => () => giftInList(read, PSI);
hold("the list as a sign-up leaves it: one row, the gift as the person's own, no line of something waiting", list({ rows: 1, amount: "100.0000", waiting: undefined }), nothing);
hold("the same, where the row's waiting line was read as an empty text", list({ rows: 1, amount: "100.0000", waiting: "" }), nothing);
// (Red with the condition on the rows taken out: the next two.)
hold("NO ROW of the network's token: said, with the count", list({ rows: 0, amount: undefined, waiting: undefined }), says(/^the wallet's list has 0 rows of psi, not one$/));
hold("TWO ROWS of it: said, with the count", list({ rows: 2, amount: "100.0000", waiting: undefined }), says(/^the wallet's list has 2 rows of psi, not one$/));
// (Red with the condition on the amount taken out: the next three.)
hold("ANOTHER AMOUNT as the person's own: said, with the amount and the gift", list({ rows: 1, amount: "0.0000", waiting: undefined }), says(/^the row of psi says "0\.0000" is the person's own, not 100\.0000$/));
hold("an amount that only BEGINS as the gift does: said", list({ rows: 1, amount: "100.00001", waiting: undefined }), says(/^the row of psi says "100\.00001" is the person's own, not 100\.0000$/));
hold("NO AMOUNT that is the person's own in the row: said", list({ rows: 1, amount: undefined, waiting: undefined }), says(/^the row of psi says no amount that is the person's own, not 100\.0000$/));
// (Red with the condition on the waiting line taken out.)
hold("A LINE OF SOMETHING WAITING beside the gift: said, with the line", list({ rows: 1, amount: "100.0000", waiting: "5.0000 waiting from @bob" }), says(/^the row of psi says that something waits: "5\.0000 waiting from @bob"$/));
// (Red with the conditions on the amount AND on the waiting line taken out.)
hold("the list of an account that accepted nothing (what a sign-up left before): not taken for the gift", list({ rows: 1, amount: undefined, waiting: "100.0000 waiting from @genesis: accept psi's terms to claim it" }), (got) => typeof got === "string" && got !== "");

// ------------------------------------------------------------------ II: a push with another key
const AS = { account: "alice1", action: "genesis::get_token" };
const push = (pushed, as = AS) => () => refusedForSignature(pushed, as);
const REFUSED = "Error: Failed to push transaction | Authorization for alice1 -> genesis::get_token failed";
hold("refused in the node's words for the account's missing authorization, for that action", push({ ok: false, out: REFUSED }), nothing);
// (Red with the condition on `ok` taken out.)
hold("TAKEN: said, whatever the client printed", push({ ok: true, out: REFUSED }), says(/^the client's action went through with a key that is not the account's$/));
// (Red with the condition on the node's words taken out: the next two.)
hold("FAILED FOR SOMETHING ELSE (a key file the client cannot read): not taken for the refusal, and the client's words are said", push({ ok: false, out: "Error: other.pem is not a private key" }), says(/^the push with another key failed, and not in the node's words for a missing authorization: Error: other\.pem is not a private key$/));
hold("failed, and the client said nothing: not taken for the refusal", push({ ok: false, out: "" }), says(/not in the node's words for a missing authorization: \(the client said nothing\)$/));
// (Red with the condition on the account and the action taken out: the next three.)
hold("the authorization refused is ANOTHER ACCOUNT's: said, with the node's words", push({ ok: false, out: "Authorization for bob1 -> genesis::get_token failed" }), says(/^the node refused another authorization than alice1's for genesis::get_token: "Authorization for bob1 -> genesis::get_token failed"$/));
hold("the authorization refused is for ANOTHER ACTION: said", push({ ok: false, out: "Authorization for alice1 -> tokens::credit failed" }), says(/^the node refused another authorization than alice1's for genesis::get_token: /));
hold("an account the node writes as the text of its number, with nobody to spell it: not taken for the account", push({ ok: false, out: "Authorization for #1a2b3c4d5e6f7 -> genesis::get_token failed" }), says(/^the node refused another authorization than alice1's/));
hold("the same, spelled as the walk names that account: the refusal", push({ ok: false, out: "Authorization for #1a2b3c4d5e6f7 -> genesis::get_token failed" }, { ...AS, spelled: (said) => (said === "#1a2b3c4d5e6f7" ? "alice1" : said) }), nothing);

console.log(`\n${passed} passed, ${failed} failed`);
process.exit(failed ? 1 : 0);
