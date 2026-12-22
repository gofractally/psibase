import { test } from "node:test";
import assert from "node:assert/strict";
import { createRounds } from "./rounds.js";
import { DROP_MS } from "./layout.js";

function setup() {
  const sent = [],
    drops = [],
    results = [];
  const worker = { postMessage: (m) => sent.push(m) };
  let busy = false,
    aim = 0,
    count = 0;
  const rounds = createRounds({
    worker,
    ticket: () => String(++count),
    release() {
      if (busy) return false;
      drops.push(aim);
      busy = true;
      return true;
    },
    result: (m) => results.push(m.id),
    progress() {},
    error: assert.fail,
  });
  return {
    rounds,
    sent,
    drops,
    results,
    finish(id, nextId) {
      worker.onmessage({ data: { kind: "complete", id, nextId } });
    },
    clear(x) {
      aim = x;
      busy = false;
      rounds.pump();
    },
  };
}

test("Auto play reserves exactly one next ticket and releases at the latest aim", () => {
  const { rounds, sent, drops, results, finish, clear } = setup();
  rounds.setAuto(true);
  assert.equal(sent[0].id, 1);
  assert.deepEqual(sent[1], { after: 1, next: { id: 2, ticket: "2", durationMs: DROP_MS } });
  clear(3);
  finish(1, 2);
  assert.deepEqual(drops, [0, 3]);
  assert.equal(sent.length, 3);
  assert.equal(sent[2].after, 2);
  assert.equal(sent[2].next.id, 3);
  rounds.setAuto(false);
  assert.deepEqual(sent[3], { after: 2, next: null });
  finish(2);
  clear(1);
  assert.deepEqual(results, [1, 2]);
  assert.deepEqual(drops, [0, 3]);
  assert.equal(rounds.mining, false);
});

test("A slow pegboard delays the next coin without restarting the worker", () => {
  const { rounds, sent, drops, results, finish, clear } = setup();
  rounds.setAuto(true);
  finish(1, 2);
  assert.equal(rounds.mining, true);
  rounds.pump();
  assert.deepEqual(drops, [0]);
  assert.equal(sent.length, 2);
  clear(-2);
  assert.deepEqual(drops, [0, -2]);
  assert.equal(sent[2].after, 2);
  finish(2, 3);
  finish(3);
  assert.deepEqual(results, [1, 2]);
  clear(4);
  assert.deepEqual(drops, [0, -2, 4]);
  assert.deepEqual(results, [1, 2, 3]);
  clear(1);
  assert.equal(sent[3].id, 4);
});

test("Hiding the page cancels both windows and ignores late results", () => {
  const { rounds, sent, drops, results, finish, clear } = setup();
  rounds.setAuto(true);
  rounds.setHidden(true);
  assert.equal(sent.at(-1), "stop");
  finish(1, 2);
  clear(2);
  assert.deepEqual(drops, [0]);
  rounds.setHidden(false);
  assert.equal(sent[3].id, 3);
  assert.deepEqual(drops, [0, 2]);
  finish(2, 3);
  assert.deepEqual(results, []);
});

test("Manual drops run once, and a stop racing a handoff cancels the extra window", () => {
  const { rounds, sent, drops, results, finish, clear } = setup();
  rounds.start();
  clear(1);
  assert.equal(sent.length, 1);
  finish(1);
  rounds.setAuto(true);
  rounds.setAuto(false);
  clear(2);
  finish(2, 3);
  assert.equal(sent.at(-1), "stop");
  assert.equal(rounds.mining, false);
  assert.deepEqual(drops, [0, 1]);
  assert.deepEqual(results, [1, 2]);
});
