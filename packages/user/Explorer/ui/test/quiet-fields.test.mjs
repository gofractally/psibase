// Explorer's search is nobody's sign-in to a browser: what the page's source says of it. (This package has no unit
// test setup: Node's own runner reads the sources.)
//   node --test packages/user/Explorer/ui/test/quiet-fields.test.mjs
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";

const read = (path) => readFileSync(new URL(path, import.meta.url), "utf8");
/** The library's words (common-lib quiet-field.ts `WORDS_A_MANAGER_READS`). */
const WORDS = /user|name|account|login|log-in|sign-?in|e-?mail|password|passkey/i;

// THE FAULT THIS HOLDS OFF: the search's placeholder DESCRIBED what is typed and named an account ("Block number,
// block ID, account, or public key"): a password manager reads that as a sign-in's field.
test("the search: an example as its placeholder, the library's attributes given last, nothing of its own a manager reads", () => {
    const words = /SEARCH_WORDS: FieldWords = \{ example: "([^"]*)" \}/.exec(read("../src/lib/quiet.ts"));
    assert.ok(words);
    assert.doesNotMatch(words[1], WORDS);
    const search = read("../src/components/global-search.tsx");
    const from = search.indexOf("<CommandInput");
    // (The element's end: the `/>` on a line of its own, after the handlers.)
    const input = search.slice(from, search.indexOf("\n                        />", from));
    assert.ok(input.trimEnd().endsWith("{...quietProps(SEARCH_WORDS)}"), input.slice(-80));
    assert.doesNotMatch(input, /placeholder=|\bname=|\bid=|aria-label=|autoComplete=/);
    assert.doesNotMatch(search, /placeholder="[^"]*account/i);
});

test("the search is left as it closes, and as the place changes", () => {
    assert.match(read("../src/components/global-search.tsx"), /if \(!to\) leaveField\(\);\s*setOpen\(to\);/);
    assert.match(read("../src/router.tsx"), /router\.subscribe\(leavingOnViewChange\(\)\);/);
});
