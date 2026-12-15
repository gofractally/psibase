// The gate of the admin pages has THREE answers to "who is this, and is the
// vault open": yes, no, and NOT KNOWN (the node did not answer). Not known
// is neither of the others.
import assert from "node:assert/strict";
import { test } from "node:test";

import { NOT_KNOWN, TRIES, afterRead, notKnownWords, pagesTakeNoPress } from "../src/lib/gate-hold.ts";

const admin = (vaultKnown) => ({ screen: "admin", vaultKnown });

test("an answer is taken, whatever it is and whatever the pages were doing", () => {
    for (const inside of [true, false]) {
        // An admin, the vault read (open or locked: the screen for it is the answer's own).
        assert.equal(afterRead(inside, admin(true)), "answer");
        // Not an admin: the sign-in screen, the enrolment, a node not armed. The vault is not asked then.
        for (const screen of ["sign-in", "enroll", "not-armed", "open"]) assert.equal(afterRead(inside, { screen, vaultKnown: false }), "answer", screen);
    }
});

test("NOT KNOWN, on pages that are shown: they stay as they are and the node is asked again", () => {
    // (The fault: one dropped read of the vault, or one unanswered "who is this", throwing somebody who was
    // signed in and unlocked to a sign-in screen that says "This node is locked", out of what they were doing.)
    assert.equal(afterRead(true, "silent"), "keep");
    assert.equal(afterRead(true, admin(false)), "keep");
});

test("NOT KNOWN, with no pages shown: no page is drawn on it, and no sign-in screen says the node is locked", () => {
    // (The faults: the admin pages drawn before the vault is known to be open; "This node is locked" said of
    // a node that only did not answer.)
    assert.equal(afterRead(false, "silent"), "unreachable");
    assert.equal(afterRead(false, admin(false)), "unreachable");
});

test("after a few unanswered tries the page says so, in words, and goes on asking", () => {
    assert.equal(TRIES, 3);
    assert.equal(notKnownWords(0), undefined);
    assert.equal(notKnownWords(1), undefined);
    assert.equal(notKnownWords(TRIES - 1), undefined);
    assert.equal(notKnownWords(TRIES), NOT_KNOWN);
    assert.equal(notKnownWords(TRIES + 40), NOT_KNOWN);
    assert.equal(NOT_KNOWN, "This node did not answer. Trying again…");
});

test("while it is not known the pages take no press, from the first unanswered read", () => {
    assert.equal(pagesTakeNoPress(0, false), false);
    // (The fault: an action sent as an admin by a page that no longer knows it is one.)
    assert.equal(pagesTakeNoPress(1, false), true);
    assert.equal(pagesTakeNoPress(TRIES + 1, false), true);
    // Pages that hold work nowhere else (a chain being booted) keep their own controls: "Send it again".
    assert.equal(pagesTakeNoPress(1, true), false);
});
