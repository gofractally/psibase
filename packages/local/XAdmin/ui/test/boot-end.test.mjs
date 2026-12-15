// What the boot's end says: one line for the packages, and what comes next, in order.
import assert from "node:assert/strict";
import { test } from "node:test";

import { SIGNUP_TAB_PLACE, installedLine, nextSteps, tabNamed, takeLabel } from "../src/lib/boot-end.ts";

// (The faults: a line that lists every package's name; a line that says "none failed" of a boot where one did.)
test("the packages are one line: how many, and that none failed and none was skipped; one that failed or was skipped is named in the line", () => {
    assert.equal(installedLine(76), "76 packages installed. None failed, none skipped.");
    assert.equal(installedLine(1), "1 package installed. None failed, none skipped.");
    assert.equal(installedLine(74, ["Chat"], ["Forum", "Mining"]), "74 packages installed. Failed: Chat. Skipped: Forum, Mining.");
    assert.equal(installedLine(75, [], ["Forum"]), "75 packages installed. None failed. Skipped: Forum.");
    assert.equal(installedLine(75, ["Chat"]), "75 packages installed. Failed: Chat. None skipped.");
});

// (The fault: steps that name another account than the chain's producer, or that put the hand-over first.)
test("what comes next names the chain's own producer, the hand-over last, and says the account cannot be logged in to before it", () => {
    const next = nextSteps("prod");
    assert.deepEqual(next.steps, ["Open sign-up and pay the sign-up account: Setup, Sign-up. (Do this first: after step 2 this page can no longer do it for you.)", "Take prod with your passkey: the button below."]);
    assert.equal(next.held, "prod is held by this node until step 2: you cannot log in as it before then.");
    assert.ok(nextSteps("alice").steps[1].startsWith("Take alice with") && nextSteps("alice").held.startsWith("alice is held"));
    assert.equal(takeLabel("prod"), "Take prod with your passkey");
});

// (The fault: "Go to Sign-up" landing on Setup's first tab.)
test("the address the button opens names the Sign-up tab, and only that value names it", () => {
    assert.equal(tabNamed(SIGNUP_TAB_PLACE.split("?")[1]), "sign-up");
    for (const not of ["", "tab=", "tab=logs", "tab=Sign-up", "other=sign-up"]) assert.equal(tabNamed(not), undefined, not);
});
