// node --test test/
import assert from "node:assert/strict";
import { test } from "node:test";

import { beginErrorWords, providerErrorWords } from "../src/common.js";

test("each way the provider can send the visitor back has its words; an unknown one a plain line", () => {
    assert.equal(providerErrorWords("other-browser"), "This sign-up was started in another browser; start again here.");
    assert.match(providerErrorWords("has-account"), /has an account already\. Log in with its username/);
    assert.match(providerErrorWords("cancelled"), /cancelled/);
    assert.match(providerErrorWords("timeout"), /too long/);
    for (const other of ["", "something-new", "<b>x</b>", undefined, "constructor", "toString"]) assert.equal(providerErrorWords(other), "That sign-in did not complete. Try again.");
});

test("a sign-up that could not be begun: closed, an unknown provider, a bad address, and anything else", () => {
    assert.equal(beginErrorWords(403, "x", "net.example"), "net.example isn't creating new accounts right now.");
    assert.match(beginErrorWords(404, "x", "n"), /no longer offered/);
    assert.match(beginErrorWords(400, "x", "n"), /Start again from the app/);
    assert.equal(beginErrorWords(500, "The service's own words", "n"), "The service's own words");
    assert.equal(beginErrorWords(500, undefined, "n"), "Something went wrong. Try again.");
});
