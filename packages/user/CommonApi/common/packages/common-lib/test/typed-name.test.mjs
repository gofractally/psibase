// What is typed into a field where a new account's name is chosen (src/typed-name.ts): kept to what a name may be
// by the facts of the rule a page hands over, and the caret left where the person is.
import assert from "node:assert/strict";
import { test } from "node:test";

const { cleanName, keepTyped } = await import("../src/typed-name.ts");

/** A rule as a client plugin answers one: small letters, digits and the hyphen, 24 at the most. */
const RULE = { min: 8, max: 24, allowed: "abcdefghijklmnopqrstuvwxyz0123456789-", firstLetter: false, lastHyphen: false, digit: false, reserved: ["x-", "-"], doubleHyphen: false };
const clean = (typed, rule = RULE) => cleanName(rule, typed);

/** A field, as far as the piece goes: what it holds, where the caret is, and what was done to it. */
const field = (value, caret) => {
    const done = [];
    let held = value;
    let at = caret;
    return {
        done,
        get value() {
            return held;
        },
        set value(next) {
            done.push(`value ${next}`);
            held = next;
            // (As a browser does: a field that is written to has its caret at its end.)
            if (at !== null) at = next.length;
        },
        get selectionStart() {
            return at;
        },
        setSelectionRange: (start, end) => {
            done.push(`caret ${start} ${end}`);
            at = start;
        },
    };
};

test("a capital is its small letter, and a space or an underscore the hyphen a person means", () => {
    assert.equal(clean("Rent Fund_9"), "rent-fund-9");
    assert.equal(clean("Our_Team 12!"), "our-team-12");
    // (Where a name has no hyphen, a space is nothing a name has.)
    assert.equal(clean("Rent Fund_9", { ...RULE, allowed: "abcdefghijklmnopqrstuvwxyz0123456789" }), "rentfund9");
});

test("a character no name has is not taken, wherever it is typed or pasted", () => {
    assert.equal(clean("a!b@c#1.2é"), "abc12");
    assert.equal(clean("  https://alice.example/  "), "httpsaliceexample-");
});

test("the characters a name has are the rule's, not a list of this piece's", () => {
    assert.equal(clean("abc-123", { ...RULE, allowed: "abc" }), "abc");
    assert.equal(clean("ab.cd", { ...RULE, allowed: `${RULE.allowed}.` }), "ab.cd");
    // (An underscore a name has is itself, and no hyphen.)
    assert.equal(clean("a_b c", { ...RULE, allowed: `${RULE.allowed}_` }), "a_b-c");
});

test("two hyphens do not stand together unless the rule lets them", () => {
    assert.equal(clean("a--b---c"), "a-b-c");
    assert.equal(clean("a  b"), "a-b");
    assert.equal(clean("a--b---c", { ...RULE, doubleHyphen: true }), "a--b---c");
});

test("what a name may not start with is not taken: the character that would complete it is the one dropped", () => {
    assert.equal(clean("-abc"), "abc");
    assert.equal(clean("x-ray"), "xray");
    assert.equal(clean("x--ray"), "xray");
    // (And again where what is left starts so too.)
    assert.equal(clean("-x-ray"), "xray");
    assert.equal(clean("ax-ray"), "ax-ray");
    assert.equal(clean("x-ray", { ...RULE, reserved: [] }), "x-ray");
});

test("a name starts with a letter where the rule says so, and with a digit where it does not", () => {
    assert.equal(clean("9lives"), "9lives");
    assert.equal(clean("9-9lives", { ...RULE, firstLetter: true }), "lives");
    assert.equal(clean("42", { ...RULE, firstLetter: true }), "");
});

test("nothing past the longest a name may be is taken, and the longest is the rule's", () => {
    assert.equal(clean("abcdefghijklmnopqrstuvwxyz0123"), "abcdefghijklmnopqrstuvwx");
    assert.equal(clean("Ourteam of the year 2026 and on"), "ourteam-of-the-year-2026");
    assert.equal(clean("abcdefghijkl", { ...RULE, max: 5 }), "abcde");
});

test("what typing alone cannot give a name is left: a short name, and a hyphen at its end", () => {
    assert.equal(clean("ab"), "ab");
    assert.equal(clean("rent-"), "rent-");
});

test("a field that holds a name already is not written to, and its caret is left alone", () => {
    const input = field("rent-fund", 4);
    assert.equal(keepTyped(input, clean), "rent-fund");
    assert.deepEqual(input.done, []);
});

test("a capital typed in the middle is made small there, and the caret stays after it", () => {
    // "rent-fund" with "X" typed after "rent": the caret is after the X.
    const input = field("rentX-fund", 5);
    assert.equal(keepTyped(input, clean), "rentx-fund");
    assert.equal(input.value, "rentx-fund");
    assert.equal(input.selectionStart, 5);
});

test("a character that is not taken leaves the caret where it was typed, not at the end", () => {
    const input = field("rent!-fund", 5);
    assert.equal(keepTyped(input, clean), "rent-fund");
    assert.deepEqual(input.done, ["value rent-fund", "caret 4 4"]);
});

test("what is pasted into the middle is cleaned, and the caret stays after what was pasted", () => {
    // "My Club " pasted at the start of "fund": the caret is after the paste.
    const input = field("My Club fund", 8);
    assert.equal(keepTyped(input, clean), "my-club-fund");
    assert.equal(input.selectionStart, 8);
    // A paste that is cut at the longest: the caret is at the end of what is kept, never past it.
    const long = field("abcdefghijklmnopqrstuvwxyz0123", 30);
    assert.equal(keepTyped(long, clean), "abcdefghijklmnopqrstuvwx");
    assert.equal(long.selectionStart, 24);
});

test("the caret is never put past what the field holds, whatever the cleaner", () => {
    // A cleaner that keeps less of all that is typed than of its start: what follows the last "/" of an address.
    const afterSlash = (typed) => typed.slice(typed.lastIndexOf("/") + 1);
    const input = field("alice/bob", 5);
    assert.equal(keepTyped(input, afterSlash), "bob");
    assert.equal(input.selectionStart, 3);
});

test("a field that says no caret is written to and given none", () => {
    const input = field("Rent", null);
    assert.equal(keepTyped(input, clean), "rent");
    assert.deepEqual(input.done, ["value rent"]);
});
