// A FINGERPRINT IN FOURS has one home, packages/shared-ui/lib/fingerprint.ts, which a built page takes by its path.
// A page served as plain files has only the chain's copy of this library to take it from: the library HANDS ON THAT
// FUNCTION (src/fingerprint.ts, which the library's index exports), and keeps no copy that could come to write
// another form.
import assert from "node:assert/strict";
import { test } from "node:test";

import { fingerprintWords as shared } from "../../../../../../shared-ui/lib/fingerprint.ts";
import { fingerprintWords } from "../src/fingerprint.ts";

test("what the library hands on as `fingerprintWords` is the shared function itself, not a copy of it", () => {
    assert.equal(fingerprintWords, shared);
});
