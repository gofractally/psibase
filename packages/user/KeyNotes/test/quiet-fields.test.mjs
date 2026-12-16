// Key notes' page (site/index.html): its fields that take an account are nobody's sign-in to a browser.
//   node --test packages/user/KeyNotes/test/quiet-fields.test.mjs
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";

const page = readFileSync(new URL("../site/index.html", import.meta.url), "utf8");
/** The library's words (common-lib quiet-field.ts `WORDS_A_MANAGER_READS`). */
const WORDS = /user|name|account|login|log-in|sign-?in|e-?mail|password|passkey/i;
const inputs = page.match(/<input\b[^>]*>/g) ?? [];
const said = (field, what) => new RegExp(`\\s${what}="([^"]*)"`).exec(field)?.[1];

// THE FAULT THIS HOLDS OFF: a field that takes an account read by a password manager as a sign-in's first field.
test("To, From and By: an example as the placeholder, the managers' opt-outs, and nothing a manager reads", () => {
    const fields = ["to", "from", "by"].map((id) => inputs.find((field) => said(field, "id") === id));
    for (const field of fields) {
        assert.ok(field);
        assert.equal(said(field, "placeholder"), "alice");
        for (const [what, value] of [["type", "text"], ["autocomplete", "off"], ["autocorrect", "off"], ["autocapitalize", "none"], ["spellcheck", "false"], ["data-1p-ignore", "true"], ["data-lpignore", "true"], ["data-bwignore", "true"], ["data-form-type", "other"]]) assert.equal(said(field, what), value, what);
    }
});

test("no field of the page has a name, or a manager's word in its id, placeholder or aria-label", () => {
    assert.ok(inputs.length >= 5);
    for (const field of inputs) {
        assert.doesNotMatch(field, /\sname=/);
        for (const what of ["id", "placeholder", "aria-label"]) assert.doesNotMatch(said(field, what) ?? "", WORDS, `${what} of ${field}`);
    }
});
