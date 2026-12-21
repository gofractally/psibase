// What every file of the page's new parts is held to, read as it is written: no clock of the device, and none of
// the words Favor does not use for what it keeps.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";

// (The bundle runs from .test-build/, beside src/.)
const source = (name: string) => readFileSync(new URL(`../src/${name}`, import.meta.url), "utf8");

/** The parts added for the requests, a new tie, the unit picker, the settings and what a screen says besides its rows. */
const NEW = ["requests.tsx", "units.tsx", "new-tie.tsx", "who.ts", "settings.tsx", "states.tsx"];
/** The files of the drawn screens that those parts extended (when a request has run out; a typed secret), and the one a day is written in. */
const EXTENDED = ["picture.ts", "record.tsx", "words.ts"];

// THE RULE: whether a request has run out is the chain's to say, by its own time as the plugin's answer gives it
// (picture.ts `ranOut`). A page that asked the device what time it is would say "ran out" of a request the chain
// still takes, or offer one it refuses, on any device whose clock is off.
/** Every way a file would read the device's clock. */
const CLOCK = {
    "Date.now": /\bDate\s*\.\s*now\b/,
    "new Date()": /\bnew\s+Date\s*(\(\s*\)|(?![\s(]))/,
    "new Date": /\bnew\s+Date\s*$/m,
    "performance.now": /\bperformance\s*\.\s*now\b/,
    "Date()": /\bDate\s*\(\s*\)/,
} as const;

test("no clock of the device is read: no Date.now(), no new Date() with nothing given, no performance.now()", () => {
    for (const name of [...NEW, ...EXTENDED]) {
        const text = source(name);
        for (const [what, reads] of Object.entries(CLOCK)) assert.doesNotMatch(text, reads, `${name}: ${what}`);
    }
    // A day is written from the seconds it is given, and from nothing else (words.ts `whenOf`).
    assert.match(source("words.ts"), /whenOf = \(seconds: number\): string =>\s*new Date\(seconds \* 1000\)/);
});

test("the test that holds the rule catches what it is for", () => {
    assert.match("const now = Date.now() / 1000;", CLOCK["Date.now"]);
    assert.match("const now = Date . now ();", CLOCK["Date.now"]);
    assert.match("return new Date().getTime();", CLOCK["new Date()"]);
    assert.match("return new Date( ).getTime();", CLOCK["new Date()"]);
    assert.match("return new Date;", CLOCK["new Date()"]);
    assert.match("const now = new Date\n    ();", CLOCK["new Date"]);
    assert.match("const t = performance.now();", CLOCK["performance.now"]);
    assert.match("const day = Date();", CLOCK["Date()"]);
    // What is not a reading of the clock is let be: a day made from the seconds given, and plain words.
    for (const reads of Object.values(CLOCK)) {
        assert.doesNotMatch("new Date(seconds * 1000).toLocaleString()", reads);
        assert.doesNotMatch("// up to date. Now, the update is said.", reads);
    }
});

test("the new parts use none of the words Favor does not use, in what they say or in what they are called", () => {
    const UNWANTED = /\b(debt|owe[sd]?|iou|collect\w*|repay\w*|line of credit|credit\w*|score|rank\w*)\b/i;
    for (const name of NEW) assert.doesNotMatch(source(name), UNWANTED, name);
    // A person is "they": no part says he or she of anybody.
    for (const name of NEW) assert.doesNotMatch(source(name), /\b(he|she|him|her|his|hers)\b/i, name);
});
