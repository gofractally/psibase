// The node admin's fields that take an account's name and are nobody's sign-in: what the pages' sources say of them.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";

const read = (path) => readFileSync(new URL(path, import.meta.url), "utf8");
/** The library's words (common-lib quiet-field.ts `WORDS_A_MANAGER_READS`). */
const WORDS = /user|name|account|login|log-in|sign-?in|e-?mail|password|passkey/i;
const quiet = read("../src/lib/quiet.ts");
/** A field's words, as src/lib/quiet.ts states them. */
const wordsOf = (name) => {
    const found = new RegExp(`export const ${name}: FieldWords = \\{ example: "([^"]*)"(?:, id: "([^"]*)")? \\};`).exec(quiet);
    assert.ok(found, name);
    return { example: found[1], id: found[2] };
};
/** The `<Input …/>` of a page that is given `words` (the whole element, as written). */
const inputWith = (page, words) => {
    const at = page.indexOf(`{...quietProps(${words})}`);
    assert.ok(at > 0, words);
    const from = page.lastIndexOf("<Input", at);
    return page.slice(from, page.indexOf("/>", at));
};

// THE FAULT: Safari laid its list of saved accounts over the producer's name at Create: its placeholder said
// "Block producer name". The other fields that take an account had the same kind of words ("Account name",
// `peer-user-account`, `blockProducerName`, "account:alice").
test("each field that takes an account's name: an example, an id with no word a manager reads, the library's attributes last, no name", () => {
    for (const [file, words, id, example] of [
        ["../src/components/forms/block-producer.tsx", "NEW_PRODUCER_WORDS", undefined, "prod"],
        ["../src/configuration/configuration-page.tsx", "NODE_PRODUCER_WORDS", "block-producer", "prod"],
        ["../src/peers/peers-page.tsx", "PEER_WORDS", "peer-who", "alice"],
        ["../src/configuration/signup-settings.tsx", "INVITER_WORDS", "signup-inviter", "alice"],
        ["../src/pages/usage-page.tsx", "QUOTA_WORDS", undefined, "ip:192.0.2.1"],
    ]) {
        assert.deepEqual(wordsOf(words), { example, id }, words);
        for (const word of [example, id]) if (word !== undefined) assert.doesNotMatch(word, WORDS, words);
        const input = inputWith(read(file), words);
        assert.ok(input.trimEnd().endsWith(`{...quietProps(${words})}`), `${file}: ${input.slice(-60)}`);
        assert.doesNotMatch(input, /placeholder=|\bname=|\bid=|aria-label=|autoComplete=|\.register\(/, file);
    }
});

test("the shared account field's placeholder is an example, and no page here describes a field in a placeholder", () => {
    assert.match(quiet, /export const ADMIN_EXAMPLE = quietWords\(\{ example: "alice" \}\)\.example;/);
    assert.match(read("../src/configuration/node-admins.tsx"), /placeholder=\{ADMIN_EXAMPLE\}/);
    for (const file of ["../src/components/forms/block-producer.tsx", "../src/configuration/configuration-page.tsx", "../src/peers/peers-page.tsx", "../src/configuration/node-admins.tsx", "../src/configuration/signup-settings.tsx", "../src/pages/usage-page.tsx"])
        for (const [, said] of read(file).matchAll(/placeholder="([^"]*)"/g)) assert.doesNotMatch(said, WORDS, `${file}: ${said}`);
});

test("what Create says of the producer's name is above its field, and a step or a dialog that goes leaves the field first", () => {
    const create = read("../src/components/forms/block-producer.tsx");
    assert.ok(create.indexOf("<FormDescription>") > 0 && create.indexOf("<FormDescription>") < create.indexOf("<FormControl>"));
    assert.match(create, /leaveField\(\);\s*return next\(\);/);
    assert.match(read("../src/pages/create-page.tsx"), /next=\{\(\) => \{[^}]*leaveField\(\);\s*return next\(\);/);
    assert.match(read("../src/peers/peers-page.tsx"), /if \(!show\) leaveField\(\);\s*setShowAddPeerUser\(show\);/);
    assert.match(read("../src/configuration/node-admins.tsx"), /if \(!show\) leaveField\(\);\s*setShowAddAdmin\(show\);/);
});
