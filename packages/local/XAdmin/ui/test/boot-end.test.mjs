// What the boot's end says: one line for the packages, and what comes next, in order.
import assert from "node:assert/strict";
import { test } from "node:test";

import { SIGNUP_TAB_PLACE, handoverWords, heldSentence, installedLine, tabNamed, takeLabel } from "../src/lib/boot-end.ts";

// (The faults: a line that lists every package's name; a line that says "none failed" of a boot where one did.)
test("the packages are one line: how many, and that none failed and none was skipped; one that failed or was skipped is named in the line", () => {
    assert.equal(installedLine(76), "76 packages installed. None failed, none skipped.");
    assert.equal(installedLine(1), "1 package installed. None failed, none skipped.");
    assert.equal(installedLine(74, ["Chat"], ["Forum", "Mining"]), "74 packages installed. Failed: Chat. Skipped: Forum, Mining.");
    assert.equal(installedLine(75, [], ["Forum"]), "75 packages installed. None failed. Skipped: Forum.");
    assert.equal(installedLine(75, ["Chat"]), "75 packages installed. Failed: Chat. None skipped.");
});

// (The faults: a sentence or a button that names another account than the chain's producer; an end screen that
// lists things to do.)
test("the boot's end names the chain's own producer, in one sentence and on one button; and the hand-over's page in its words", () => {
    assert.equal(heldSentence("prod"), "prod is held by this node. Take it with your passkey to use it.");
    assert.equal(takeLabel("prod"), "Take prod with your passkey");
    assert.ok(heldSentence("alice").startsWith("alice is held") && takeLabel("alice") === "Take alice with your passkey");
    assert.deepEqual(handoverWords("prod"), { sending: "Handing prod over…", ready: "prod's passkey is ready", done: "prod is yours.", openHome: "Open Home as prod", failed: "prod was not handed over", refusedTitle: "Nothing was done" });
});

// (The fault: "Go to Sign-up" landing on Setup's first tab.)
test("the address the button opens names the Sign-up tab, and only that value names it", () => {
    assert.equal(tabNamed(SIGNUP_TAB_PLACE.split("?")[1]), "sign-up");
    for (const not of ["", "tab=", "tab=logs", "tab=Sign-up", "other=sign-up"]) assert.equal(tabNamed(not), undefined, not);
});
