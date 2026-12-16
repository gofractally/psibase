// Favor's fields that take somebody's name and are nobody's sign-in: what each says to a browser.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";

import { WORDS_A_MANAGER_READS } from "../../../CommonApi/common/packages/common-lib/src/quiet-field";
import { FOR_WHOM_WORDS, WHO_WORDS, quietProps } from "./quiet";

// (The bundle runs from .test-build/, beside src/.)
const forms = readFileSync(new URL("../src/forms.tsx", import.meta.url), "utf8");
const app = readFileSync(new URL("../src/app.tsx", import.meta.url), "utf8");
/** The one `<input …/>` that carries a test id, as it is written. */
const inputOf = (testid: string) => {
    const at = forms.indexOf(`data-testid="${testid}"`);
    assert.ok(at > 0, testid);
    const from = forms.lastIndexOf("<input", at);
    return forms.slice(from, forms.indexOf("/>", from));
};

// THE FAULT: Safari laid its list of saved accounts over "To whom", "Who showed you the favor" and "For whom": their
// placeholder said "account name".
test("the fields that take somebody's name say nothing a password manager takes for a sign-in", () => {
    for (const [testid, words, name] of [["field-account", WHO_WORDS, "WHO_WORDS"], ["field-from", FOR_WHOM_WORDS, "FOR_WHOM_WORDS"]] as const) {
        const props = quietProps(words);
        assert.equal(props.placeholder, "alice");
        assert.equal(props.name, undefined);
        assert.equal(props.id, undefined);
        assert.equal(props.autoComplete, "off");
        assert.equal(props.autoCorrect, "off");
        assert.equal(props.autoCapitalize, "none");
        assert.equal(props.spellCheck, false);
        for (const word of [props.placeholder, props["aria-label"]]) if (word !== undefined) assert.doesNotMatch(word, WORDS_A_MANAGER_READS);
        // As the page writes it: those words given LAST, and nothing of its own that a manager reads.
        const input = inputOf(testid);
        assert.ok(input.trimEnd().endsWith(`{...quietProps(${name})}`), input);
        assert.doesNotMatch(input.replace(/data-testid="[^"]*"/, ""), /placeholder=|\bname=|\bid=|aria-label=|autoComplete=/);
    }
    assert.doesNotMatch(forms, /placeholder="account name"/i);
});

test("a sheet that closes, and a change of place, leave the field first", () => {
    assert.match(app, /const close = useCallback\(\(\) => \{\s*leaveField\(\);\s*setSheet\(null\);/);
    assert.match(app, /const done = useCallback\(\(text: string\) => \{\s*leaveField\(\);\s*setSheet\(null\);/);
    assert.match(app, /const go = useCallback\(\(to: Route\) => \{\s*leaveField\(\);/);
});
