// What a page is told it is waiting for (src/progress-strip.ts,
// src/messaging/progress.ts). Runs on Node's built-in TypeScript support.
import assert from "node:assert/strict";
import { mock, test } from "node:test";

import { isSupervisorProgress } from "../src/messaging/progress.ts";
import { SETTLE_MS, Waits, describe } from "../src/progress-strip.ts";

test("a wait starts with the first call and ends when none has been under way for a moment", () => {
    mock.timers.enable({ apis: ["setTimeout"] });
    const told = [];
    const waits = new Waits((p) => told.push(p.step));
    const first = waits.begin();
    const second = waits.begin();
    assert.deepEqual(told, ["waiting"]);
    first();
    mock.timers.tick(SETTLE_MS * 2);
    assert.deepEqual(told, ["waiting"], "one call is still under way");
    second();
    mock.timers.tick(SETTLE_MS - 1);
    assert.deepEqual(told, ["waiting"]);
    mock.timers.tick(1);
    assert.deepEqual(told, ["waiting", "idle"]);
    mock.timers.reset();
});

test("calls made one after another are one wait", () => {
    mock.timers.enable({ apis: ["setTimeout"] });
    const told = [];
    const waits = new Waits((p) => told.push(p.step));
    waits.begin()();
    mock.timers.tick(SETTLE_MS - 10);
    const next = waits.begin();
    mock.timers.tick(SETTLE_MS * 3);
    assert.deepEqual(told, ["waiting"], "the second call began before the first wait had settled");
    next();
    next(); // said twice: counted once
    mock.timers.tick(SETTLE_MS);
    assert.deepEqual(told, ["waiting", "idle"]);
    waits.begin();
    assert.deepEqual(told, ["waiting", "idle", "waiting"]);
    mock.timers.reset();
});

test("the words name the step, the service and how many are done, and no total", () => {
    assert.equal(describe({ step: "components", done: 9 }), "fetching components (9 so far)");
    assert.equal(describe({ step: "asking", service: "accounts" }), "asking accounts");
    assert.equal(describe({ step: "vault" }), "waiting for your vault");
    assert.equal(describe({ step: "waiting" }), "");
    assert.equal(describe(undefined), "");
});

test("only the supervisor's reports are taken as reports", () => {
    const m = (payload) => ({ type: "SUPERVISOR_PROGRESS", payload });
    assert.ok(isSupervisorProgress(m({ step: "components", done: 3 })));
    assert.ok(isSupervisorProgress(m({ step: "asking", service: "tokens2" })));
    assert.ok(isSupervisorProgress(m({ step: "vault" })));
    for (const bad of [
        undefined,
        { type: "SUPERVISOR_PROGRESS" },
        m({ step: "components", done: -1 }),
        m({ step: "components", done: "3" }),
        m({ step: "asking", service: "<b>x</b>" }),
        m({ step: "asking" }),
        m({ step: "idle" }),
        { type: "OTHER", payload: { step: "vault" } },
    ])
        assert.ok(!isSupervisorProgress(bad), JSON.stringify(bad));
});
